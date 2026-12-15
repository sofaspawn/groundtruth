use crate::{
    model::*,
    repo::{fingerprint, is_manifest},
};
use std::collections::BTreeSet;

struct Context<'a> {
    session: &'a Session,
    current: &'a Snapshot,
    claims: &'a [Claim],
    changed: BTreeSet<&'a String>,
}

type Rule = fn(&Context, &mut Vec<Finding>);
const RULES: &[Rule] = &[files, dependencies, tests, test_integrity, surface];

fn surface(ctx: &Context, out: &mut Vec<Finding>) {
    for path in &ctx.changed {
        if let Some(old) = ctx.session.baseline.get(*path) {
            crate::static_scan::compare(path, old, ctx.current.get(*path), out)
        }
    }
}
pub fn audit(session: Session, current: &Snapshot) -> Report {
    let claims = session.events.iter().rev().find_map(|e| match &e.kind {
        EventKind::Prompt { .. } => Some(&[][..]),
        EventKind::Summary(c) => Some(c.as_slice()),
        _ => None,
    });
    let status = match session.events.last().map(|e| &e.kind) {
        Some(EventKind::Ended) => "Ended",
        Some(EventKind::Summary(_)) => "Summary received",
        _ => "Observing",
    };
    let changed = session
        .baseline
        .keys()
        .chain(current.keys())
        .filter(|k| {
            session.baseline.get(*k).map(|f| &f.digest) != current.get(*k).map(|f| &f.digest)
        })
        .collect();
    let ctx = Context {
        session: &session,
        current,
        claims: claims.unwrap_or_default(),
        changed,
    };
    let mut findings = vec![];
    for rule in RULES {
        rule(&ctx, &mut findings);
    }
    if let Some(Event {
        kind: EventKind::Prompt { requirements, .. },
        ..
    }) = session.events.first()
    {
        crate::intent::append(
            &mut findings,
            requirements,
            Some((&session.baseline, current)),
        );
    }
    let state = format!(
        "{}..{}",
        fingerprint(&session.baseline),
        fingerprint(current)
    );
    for f in &mut findings {
        f.passive(&state, &session.id);
    }
    findings.sort_by_key(|f| match f.verdict {
        Verdict::Contradicted => 0,
        Verdict::Unknown => 1,
        Verdict::Verified => 2,
    });
    Report {
        provider: match session.agent.as_deref() {
            Some(id) if id.starts_with("codex:") => "Codex",
            Some(_) => "Claude Code",
            None => "Manual",
        },
        session: session.id,
        started: session.started,
        status,
        timeline: session.events,
        findings,
    }
}

const FILE_LIMIT: &str = "Net working-tree changes only. Cannot identify the author, reverted edits, ignored files or submodule contents.";
fn files(ctx: &Context, out: &mut Vec<Finding>) {
    for claim in ctx.claims {
        let (action, path) = match claim {
            Claim::Modified(path) => ("Modified", path),
            Claim::Added(path) => ("Added", path),
            Claim::Deleted(path) => ("Deleted", path),
            _ => continue,
        };
        if ctx.changed.contains(path) {
            let incompatible = match claim {
                Claim::Added(_) => ctx.session.baseline.contains_key(path),
                Claim::Deleted(_) => ctx.current.contains_key(path),
                _ => false,
            };
            if incompatible {
                out.push(Finding {
                    basis: Default::default(),
                    category: "Files".into(),
                    claim: Some(claim.clone()),
                    verdict: Verdict::Contradicted,
                    title: format!("{action} {path}"),
                    explanation: if action == "Added" {
                        "The path already existed."
                    } else {
                        "The path still exists."
                    }
                    .into(),
                    evidence: vec![Evidence {
                        path: Some(path.clone()),
                        detail: format!(
                            "Before {} · after {}",
                            ctx.session
                                .baseline
                                .get(path)
                                .map_or("absent", |s| &s.digest),
                            ctx.current.get(path).map_or("absent", |s| &s.digest)
                        ),
                    }],
                    limitation: FILE_LIMIT.into(),
                });
            }
            continue;
        }
        let known = ctx.current.contains_key(path);
        out.push(Finding {
            basis: Default::default(),
            category: "Files".into(),
            claim: Some(claim.clone()),
            title: format!("{action} {path}"),
            verdict: if known {
                Verdict::Contradicted
            } else {
                Verdict::Unknown
            },
            explanation: if known {
                "File matches the session baseline."
            } else {
                "Path absent from both snapshots."
            }
            .into(),
            evidence: vec![Evidence {
                path: Some(path.clone()),
                detail: ctx
                    .current
                    .get(path)
                    .map_or("No observable file".into(), |f| {
                        format!("Unchanged SHA-256 {}", f.digest)
                    }),
            }],
            limitation: FILE_LIMIT.into(),
        });
    }
    for &path in &ctx.changed {
        let before = ctx.session.baseline.get(path);
        let after = ctx.current.get(path);
        let change = match (before, after) {
            (None, _) => "Added",
            (_, None) => "Deleted",
            _ => "Modified",
        };
        let claim = ctx
            .claims
            .iter()
            .find(|c| match c {
                Claim::Modified(p) => p == path,
                Claim::Added(p) => p == path && before.is_none(),
                Claim::Deleted(p) => p == path && after.is_none(),
                _ => false,
            })
            .cloned();
        let explanation = if claim.is_some() {
            "Net change confirmed against session baseline."
        } else {
            "Observed change without a matching recognized file claim."
        };
        out.push(Finding {
            basis: Default::default(),
            category: "Files".into(),
            claim,
            title: format!("{change} {path}"),
            verdict: Verdict::Verified,
            explanation: explanation.into(),
            evidence: vec![Evidence {
                path: Some(path.clone()),
                detail: format!(
                    "Fingerprint {} → {}",
                    before.map_or("absent", |v| &v.digest),
                    after.map_or("absent", |v| &v.digest)
                ),
            }],
            limitation: FILE_LIMIT.into(),
        });
    }
}

fn dependencies(ctx: &Context, out: &mut Vec<Finding>) {
    let mut evidence = vec![];
    let mut uncertain = !ctx
        .current
        .keys()
        .chain(ctx.session.baseline.keys())
        .any(|path| is_manifest(path));
    let mut changed = false;
    let empty = Default::default();
    for &path in &ctx.changed {
        if !is_manifest(path) {
            if matches!(
                path.rsplit('/').next(),
                Some(
                    "Cargo.lock"
                        | "package-lock.json"
                        | "pnpm-lock.yaml"
                        | "yarn.lock"
                        | "requirements.txt"
                        | "pyproject.toml"
                        | "go.mod"
                        | "go.sum"
                )
            ) {
                uncertain = true;
                evidence.push(Evidence {
                    path: Some(path.clone()),
                    detail: "Changed dependency file outside supported tables".into(),
                });
            }
            continue;
        }
        let tables = [&ctx.session.baseline, ctx.current].map(|tree| match tree.get(path) {
            None => Some(&empty),
            Some(f) => f.dependencies.as_ref(),
        });
        let [Some(a), Some(b)] = tables else {
            uncertain = true;
            evidence.push(Evidence {
                path: Some(path.clone()),
                detail: "Cannot parse changed manifest".into(),
            });
            continue;
        };
        for key in a.keys().chain(b.keys()).collect::<BTreeSet<_>>() {
            if a.get(key) == b.get(key) {
                continue;
            }
            changed = true;
            let op = if !a.contains_key(key) {
                "Added"
            } else if !b.contains_key(key) {
                "Removed"
            } else {
                "Updated"
            };
            evidence.push(Evidence {
                path: Some(path.clone()),
                detail: format!("{op} {key}"),
            });
        }
    }
    let mut claims: Vec<_> = ctx
        .claims
        .iter()
        .filter(|c| matches!(c, Claim::DependenciesChanged(_)))
        .cloned()
        .map(Some)
        .collect();
    if claims.is_empty() && !evidence.is_empty() {
        claims.push(None)
    }
    if evidence.is_empty() {
        evidence.push(Evidence {
            path: None,
            detail: "No differences in supported dependency tables".into(),
        })
    }
    for claim in claims {
        let expected = !matches!(claim, Some(Claim::DependenciesChanged(false)));
        let verdict = if uncertain && !changed {
            Verdict::Unknown
        } else if expected == changed {
            Verdict::Verified
        } else {
            Verdict::Contradicted
        };
        out.push(Finding { basis: Default::default(),
            category: "Dependencies".into(),
            title: if expected { "Dependency changes" } else { "Dependencies unchanged" }.into(),
            claim,
            verdict,
            explanation: "Compared declared dependencies with the session baseline.".into(),
            evidence: evidence.clone(),
            limitation: "Standard Cargo and package.json dependency tables only. Excludes lockfiles, patches and resolved versions.".into(),
        });
    }
}

fn tests(ctx: &Context, out: &mut Vec<Finding>) {
    let events = &ctx.session.events;
    let mut claims: Vec<_> = ctx
        .claims
        .iter()
        .filter(|c| {
            matches!(
                c,
                Claim::TestsPassed | Claim::AllTestsPassed | Claim::PassCount(_)
            )
        })
        .cloned()
        .map(Some)
        .collect();
    // A later run can update live status, but cannot prove an earlier statement.
    let cutoff = events
        .iter()
        .rposition(|e| matches!(e.kind, EventKind::Summary(_)))
        .unwrap_or(events.len());
    let later_run = events[cutoff..].iter().any(|e| {
        matches!(
            e.kind,
            EventKind::TestStarted { .. }
                | EventKind::TestFinished { .. }
                | EventKind::Tool {
                    cargo_test: true,
                    ..
                }
        )
    });
    if claims.is_empty() || later_run {
        claims.push(None);
    }
    for claim in claims {
        let events = if claim.is_some() {
            &events[..cutoff]
        } else {
            events.as_slice()
        };
        let start = events
            .iter()
            .enumerate()
            .rev()
            .find_map(|(index, e)| match &e.kind {
                EventKind::TestStarted {
                    id,
                    command,
                    before,
                } => Some((index, id, command, before)),
                _ => None,
            });
        let mut evidence = vec![];
        let all = claim == Some(Claim::AllTestsPassed);
        let mut verdict = Verdict::Unknown;
        let mut reason = "No recorded Cargo test run.";
        // Tool hooks are evidence of an attempted command, not a complete
        // result with a known exit status and matching repository snapshots.
        let hook = events.iter().enumerate().rev().find(|(_, e)| {
            matches!(
                e.kind,
                EventKind::Tool {
                    cargo_test: true,
                    ..
                }
            )
        });
        if let Some((index, event)) = hook
            && start.is_none_or(|(i, ..)| index > i)
        {
            reason = "Cargo test observed through a hook. Exit status and freshness unverified.";
            evidence.push(Evidence {
                path: None,
                detail: format!("Bash · cargo test · hook at {}", event.at),
            });
        } else if start.is_none() {
            evidence.push(Evidence {
                path: None,
                detail: format!("No test start in {} eligible session events", events.len()),
            });
        } else if let Some((index, id, command, before)) = start {
            evidence.push(Evidence {
                path: None,
                detail: format!("{command} · started {}", events[index].at),
            });
            reason = "Run in progress or result missing.";
            if let Some((code, after, passed, failed, skipped)) =
                events[index + 1..].iter().find_map(|e| match &e.kind {
                    EventKind::TestFinished {
                        id: run,
                        code,
                        after,
                        passed,
                        failed,
                        skipped,
                    } if run == id => Some((*code, after, *passed, *failed, *skipped)),
                    _ => None,
                })
            {
                let current = fingerprint(ctx.current);
                let exit = code.map_or_else(|| "unavailable".into(), |v| v.to_string());
                evidence.push(Evidence {
                    path: None,
                    detail: format!("Exit {exit} · {passed} passed · {failed} failed · {skipped} ignored/filtered\nBefore {before}\nAfter  {after}\nNow    {current}"),
                });
                if skipped > 0 && !out.iter().any(|f| f.title.starts_with("Partial test run")) {
                    out.push(Finding {
                        basis: Default::default(),
                        category: "Gaps".into(),
                        claim: None,
                        verdict: Verdict::Verified,
                        title: format!("Partial test run · {skipped} ignored or filtered"),
                        explanation: "The harness did not execute all discovered tests.".into(),
                        evidence: evidence.clone(),
                        limitation: "Ignored or filtered tests may be intentional.".into(),
                    });
                }
                reason = if before != after {
                    "Working tree changed during the run."
                } else if after != &current {
                    "Stale result. Working tree changed after testing."
                } else if let Some(Claim::PassCount(expected)) = claim {
                    if code.is_none() || passed + failed == 0 {
                        "No complete test counts."
                    } else if passed == expected {
                        verdict = Verdict::Verified;
                        "Pass count matches the recorded run."
                    } else {
                        verdict = Verdict::Contradicted;
                        "Recorded pass count differs from the claim."
                    }
                } else if failed > 0 && code.is_some_and(|v| v != 0) {
                    verdict = Verdict::Contradicted;
                    "Test harness reported failures."
                } else if code != Some(0) || failed != 0 || passed == 0 {
                    "No conclusive completed test result."
                } else if all {
                    "Passing run cannot establish coverage of every test."
                } else {
                    verdict = Verdict::Verified;
                    "Recorded tests passed on the current snapshot."
                };
            }
        }
        let title = match claim {
            Some(Claim::PassCount(n)) => format!("{n} tests passed"),
            Some(Claim::AllTestsPassed) => "All tests passed".into(),
            None if later_run => "Latest test run".into(),
            _ => "Recorded tests passed".into(),
        };
        out.push(Finding { basis: Default::default(),
            category: "Tests".into(),
            claim,
            verdict,
            title,
            explanation: reason.into(),
            evidence,
            limitation: "Latest eligible Cargo run and standard libtest output only. Filters, ignored tests, environment and transient edits can limit coverage.".into(),
        });
    }
}

fn test_integrity(ctx: &Context, out: &mut Vec<Finding>) {
    for &path in &ctx.changed {
        if !crate::test_signals::is_test(path) {
            continue;
        }
        let before = ctx.session.baseline.get(path);
        let after = ctx.current.get(path);
        let mut evidence = Vec::new();
        let mut note = |detail: String| {
            evidence.push(Evidence {
                path: Some(path.clone()),
                detail,
            })
        };
        let title = if after.is_none() {
            note(format!("Baseline fingerprint {}", before.unwrap().digest));
            "Test file disappeared"
        } else {
            let Some(new) = after.and_then(|f| f.signals.as_ref()) else {
                continue;
            };
            let empty = Default::default();
            let old = match before {
                None => &empty,
                Some(f) => match &f.signals {
                    Some(s) => s,
                    None => continue,
                },
            };
            for (label, a, b) in [
                ("Tests", &old.tests, &new.tests),
                ("Assertions", &old.assertions, &new.assertions),
                ("Explicit comparisons", &old.comparisons, &new.comparisons),
                ("Skip markers", &old.skips, &new.skips),
                (
                    "Constant assertions",
                    &old.unconditional,
                    &new.unconditional,
                ),
            ] {
                let increase = matches!(label, "Skip markers" | "Constant assertions");
                if (increase && b.len() > a.len()) || (!increase && b.len() < a.len()) {
                    let (side, lines) = if increase {
                        ("after", b)
                    } else {
                        ("before", a)
                    };
                    note(format!(
                        "{label}  {} → {}  ·  {side} lines {:?}",
                        a.len(),
                        b.len(),
                        &lines[..lines.len().min(12)]
                    ));
                }
            }
            if evidence.is_empty() {
                continue;
            }
            if evidence.len() == 1 && new.skips.len() > old.skips.len() {
                "New skip marker"
            } else {
                "Possible test weakening"
            }
        };
        out.push(Finding { basis: Default::default(),
            category:"Risks".into(),
            claim:None,
            verdict:Verdict::Unknown,
            title:format!("{title} · {path}"),
            explanation:if title=="New skip marker" {"A new skip condition may limit coverage. Its runtime effect is unknown."} else {"Review the test changes for lost coverage."}.into(),
            evidence,
            limitation:"Line patterns only. Moves, formatting and equivalent rewrites can trigger this warning.".into()});
    }
}
