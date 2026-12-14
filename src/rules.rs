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
const RULES: &[Rule] = &[files, dependencies, tests];

pub fn audit(session: Session, current: &Snapshot) -> Report {
    let claims = session.events.iter().rev().find_map(|e| match &e.kind {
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
        .filter(|k| session.baseline.get(*k) != current.get(*k))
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
    findings.sort_by_key(|f| match f.verdict {
        Verdict::Contradicted => 0,
        Verdict::Unknown => 1,
        Verdict::Verified => 2,
    });
    Report {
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
        let Claim::Modified(path) = claim else {
            continue;
        };
        if ctx.changed.contains(path) {
            continue;
        }
        let known = ctx.current.contains_key(path);
        out.push(Finding {
            category: "Files",
            claim: Some(claim.clone()),
            title: format!("Modified {path}"),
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
            limitation: FILE_LIMIT,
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
            .find(|c| **c == Claim::Modified(path.clone()))
            .cloned();
        let explanation = if claim.is_some() {
            "Net change confirmed against session baseline."
        } else {
            "Observed change without a matching recognized file claim."
        };
        out.push(Finding {
            category: "Files",
            claim,
            title: format!("{change} {path}"),
            verdict: Verdict::Verified,
            explanation: explanation.into(),
            evidence: vec![Evidence {
                path: Some(path.clone()),
                detail: format!(
                    "SHA-256 {} → {}",
                    before.map_or("absent", |v| &v.digest),
                    after.map_or("absent", |v| &v.digest)
                ),
            }],
            limitation: FILE_LIMIT,
        });
    }
}

fn dependencies(ctx: &Context, out: &mut Vec<Finding>) {
    let mut evidence = vec![];
    let mut uncertain = false;
    let mut changed = false;
    let empty = Default::default();
    for &path in &ctx.changed {
        if !is_manifest(path) {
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
        out.push(Finding{category:"Dependencies",title:if expected{"Dependency changes"}else{"Dependencies unchanged"}.into(),claim,verdict,
            explanation:"Compared declared dependencies with the session baseline.".into(),evidence:evidence.clone(),
            limitation:"Standard Cargo and package.json dependency tables only. Excludes lockfiles, patches and resolved versions."});
    }
}

fn tests(ctx: &Context, out: &mut Vec<Finding>) {
    let events = &ctx.session.events;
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
    let mut claims: Vec<_> = ctx
        .claims
        .iter()
        .filter(|c| matches!(c, Claim::TestsPassed | Claim::AllTestsPassed))
        .cloned()
        .map(Some)
        .collect();
    if claims.is_empty() {
        claims.push(None)
    }
    for claim in claims {
        let mut evidence = vec![];
        let all = claim == Some(Claim::AllTestsPassed);
        let mut verdict = Verdict::Unknown;
        let mut reason = "No recorded Cargo test run.";
        if let Some((index, id, command, before)) = start {
            evidence.push(Evidence {
                path: None,
                detail: format!("{command} · started {}", events[index].at),
            });
            reason = "Run in progress or result missing.";
            if let Some((code, after, passed, failed)) =
                events[index + 1..].iter().find_map(|e| match &e.kind {
                    EventKind::TestFinished {
                        id: run,
                        code,
                        after,
                        passed,
                        failed,
                    } if run == id => Some((*code, after, *passed, *failed)),
                    _ => None,
                })
            {
                let current = fingerprint(ctx.current);
                evidence.push(Evidence{path:None,detail:format!("Exit {code:?} · {passed} passed · {failed} failed\nBefore {before}\nAfter  {after}\nNow    {current}")});
                reason = if before != after {
                    "Working tree changed during the run."
                } else if after != &current {
                    "Stale result. Working tree changed after testing."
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
        out.push(Finding{category:"Tests",claim,verdict,title:if all{"All tests passed"}else{"Recorded tests passed"}.into(),
            explanation:reason.into(),evidence,limitation:"Latest recorded Cargo run and standard libtest output only. Filters, ignored tests, environment and transient edits can limit coverage."});
    }
}
