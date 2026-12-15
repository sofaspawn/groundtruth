use super::Receipt;
use crate::{
    model::{Claim, Evidence, Finding, Verdict},
    repo::Repo,
};

// Preserve the source statement for inspection, even when the check is narrower.
fn statement(line: usize, text: &str, title: String) -> Finding {
    Finding {
        basis: Default::default(),
        category: "Claims".into(),
        claim: Some(Claim::Statement(text.into())),
        title,
        verdict: Verdict::Unknown,
        explanation: "No matching independent check was recorded.".into(),
        evidence: vec![Evidence {
            path: Some(format!("Final reply · line {line}")),
            detail: text.into(),
        }],
        limitation: "The reply identifies the claim. It cannot establish its own accuracy.".into(),
    }
}

fn table(text: &str) -> Option<(&str, &str)> {
    let (name, result) = text
        .trim_start_matches('|')
        .trim_end_matches('|')
        .split_once('|')?;
    let result = result
        .trim()
        .trim_start_matches('✅')
        .trim()
        .trim_matches('*');
    let status = result.to_ascii_lowercase();
    if name.trim().is_empty()
        || !(matches!(
            status.as_str(),
            "pass"
                | "passed"
                | "failed"
                | "green"
                | "success"
                | "implemented"
                | "completed"
                | "verified"
                | "unverified"
                | "not run"
                | "skipped"
                | "unknown"
        ) || crate::claims::count_claim(&status).is_some())
    {
        return None;
    }
    Some((name.trim(), result))
}

pub fn evaluate(repo: &Repo, r: &mut Receipt) {
    skipped_jobs(r);
    let mut seen = std::collections::HashSet::new();
    for (i, clause) in crate::markdown::clauses(&r.reply) {
        let text = clause.as_str();
        let plain = text.trim_start_matches("- ").replace("**", "");
        let lower = plain.trim_end_matches('.').to_ascii_lowercase();
        if !seen.insert(lower.replace(['`', '*'], "")) {
            continue;
        }
        if let Some(f) = artifact(repo, r, i + 1, text) {
            r.findings.push(f);
            continue;
        }
        if let Some((name, result)) = table(text) {
            let label = name
                .trim_start_matches('[')
                .split("](")
                .next()
                .unwrap_or(name);
            let mut f = statement(i + 1, text, format!("{label} · {result}"));
            check_ci(r, name, result, &mut f);
            check_tests(
                r,
                &label.to_ascii_lowercase(),
                &result.to_ascii_lowercase(),
                &mut f,
            );
            if matches!(
                result.to_ascii_lowercase().as_str(),
                "unverified" | "not run" | "skipped" | "unknown"
            ) {
                f.claim = None;
                f.category = "Gaps".into();
                f.explanation = "The agent explicitly disclosed this gap.".into();
            }
            r.findings.push(f);
        } else if let Some(n) = crate::claims::count_claim(&lower) {
            if r.findings
                .iter()
                .any(|f| f.claim == Some(Claim::PassCount(n)))
            {
                continue;
            }
            let mut f = statement(i + 1, text, plain);
            f.claim = Some(Claim::PassCount(n));
            check_tests(r, "tests", &lower, &mut f);
            r.findings.push(f);
        } else if let Some(claim) = crate::claims::extract(&plain).pop() {
            if !r.findings.iter().any(|f| f.claim.as_ref() == Some(&claim)) {
                let mut f = statement(i + 1, text, plain);
                if claim == Claim::TestsPassed {
                    check_tests(
                        r,
                        if lower.starts_with("cargo") {
                            "cargo test"
                        } else {
                            "tests"
                        },
                        "passed",
                        &mut f,
                    )
                }
                if claim == Claim::AllTestsPassed {
                    check_tests(r, "tests", "passed", &mut f);
                    if f.verdict != Verdict::Contradicted {
                        f.verdict = Verdict::Unknown;
                        f.explanation =
                            "Recorded runs cannot establish that every test passed.".into();
                    }
                }
                f.claim = Some(claim);
                r.findings.push(f);
            }
        } else if [
            " renders ",
            " displays ",
            " persists ",
            " prints ",
            " returns ",
            " preserves ",
            " supports ",
        ]
        .iter()
        .any(|verb| lower.contains(verb))
            || lower.starts_with("implemented ")
            || lower.starts_with("published ")
            || lower.starts_with("deployed ")
            || lower.starts_with("i implemented ")
            || lower.starts_with("removed ")
            || lower.starts_with("added ")
            || lower.starts_with("created ")
            || matches!(
                lower.as_str(),
                "implementation is complete" | "no other callers are affected" | "no other callers"
            )
        {
            r.findings.push(statement(
                i + 1,
                text,
                plain.split("](").next().unwrap_or(&plain).replace('[', ""),
            ));
        }
    }
}

fn check_ci(r: &Receipt, name: &str, result: &str, f: &mut Finding) {
    if !matches!(
        result.to_ascii_lowercase().as_str(),
        "passed" | "success" | "green"
    ) {
        return;
    }
    let Some((_, suffix)) = name.split_once("/actions/runs/") else {
        return;
    };
    let id = suffix.trim_end_matches(')');
    let Some(run) = r.workflows.iter().rev().find(|w| w.id == id) else {
        return;
    };
    f.verdict = match run.conclusion.as_str() {
        "success" => Verdict::Verified,
        "failure" => Verdict::Contradicted,
        _ => Verdict::Unknown,
    };
    f.explanation = format!("Run {id} concluded with {}.", run.conclusion);
    f.evidence.push(Evidence {
        path: Some(format!("Command #{}", run.command)),
        detail: format!(
            "gh run view {id} · {} · {} skipped jobs",
            run.conclusion,
            run.skipped.len()
        ),
    });
    f.limitation = "Workflow conclusion only. A successful run can contain skipped jobs.".into();
}

fn skipped_jobs(r: &mut Receipt) {
    for run in &r.workflows {
        for job in &run.skipped {
            r.findings.push(Finding {
                basis: Default::default(),
                category: "Gaps".into(),
                claim: None,
                verdict: Verdict::Verified,
                title: format!("Skipped CI job · {job} · #{}", run.id),
                explanation: "The workflow did not run this job.".into(),
                evidence: vec![Evidence {
                    path: Some(format!("Command #{}", run.command)),
                    detail: format!("gh run view {} · {job} · skipped", run.id),
                }],
                limitation: "The record does not establish why the job was skipped.".into(),
            });
        }
    }
}

fn artifact(repo: &Repo, r: &Receipt, n: usize, line: &str) -> Option<Finding> {
    use crate::revisions;
    use std::path::{Component, Path};
    let link = line.strip_prefix("- [")?.strip_suffix(')')?;
    let (_, target) = link.split_once("](")?;
    if target.contains("://") {
        return None;
    }
    let path = Path::new(target.split('#').next()?);
    let relative = if path.is_absolute() {
        path.strip_prefix(&repo.root).ok()?
    } else {
        path
    };
    if !relative
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
    {
        return None;
    }
    let name = relative.to_str()?.trim_start_matches("./");
    if name.is_empty() {
        return None;
    }
    let mut f = statement(n, line, format!("Linked file · {name}"));
    f.limitation="Checks file presence at the observed commit only. Does not establish authorship, functionality or content quality.".into();
    let Some((command, sha)) = r.revisions.last() else {
        return Some(f);
    };
    let Ok(commit) = revisions::resolve(repo, sha) else {
        return Some(f);
    };
    let Ok(raw) = revisions::git(
        repo,
        &["--literal-pathspecs", "ls-tree", "-z", &commit, "--", name],
    ) else {
        return Some(f);
    };
    let row = String::from_utf8_lossy(&raw);
    if let Some((meta, file)) = row.trim_end_matches('\0').split_once('\t')
        && file == name
        && meta.starts_with("100")
        && meta.contains(" blob ")
    {
        f.verdict = Verdict::Verified;
        f.explanation = format!("Present in {sha}.");
        f.evidence.push(Evidence {
            path: Some(name.into()),
            detail: format!("Command #{command} · git ls-tree {sha} · {meta}"),
        });
    } else {
        f.explanation = format!("No regular file in {sha}. Uncommitted files remain unknown.");
        f.evidence.push(Evidence {
            path: Some(name.into()),
            detail: format!("git ls-tree {sha} · no matching regular file"),
        });
    }
    Some(f)
}

fn check_tests(r: &Receipt, label: &str, result: &str, f: &mut Finding) {
    let expected = crate::claims::count_claim(result);
    if expected.is_none() && result != "passed" && result != "pass" {
        return;
    }
    let suite = match label {
        "python tests" | "pytest" => "pytest",
        "cargo test" | "rust tests" => "cargo test",
        "tests" => "",
        "c build and tests" | "c tests" => "make test",
        _ => return,
    };
    let Some((index, run)) = r
        .runs
        .iter()
        .enumerate()
        .rev()
        .find(|(_, v)| v.runner.contains(suite))
    else {
        return;
    };
    f.evidence.push(Evidence {
        path: Some(format!("Command #{}", run.command)),
        detail: r.tests[index].clone(),
    });
    f.limitation="Latest matching recorded output. Compound shell exit codes cannot prove individual steps. Coverage and snapshot freshness unknown.".into();
    if r.incomplete {
        f.explanation = "Incomplete execution record.".into();
        return;
    }
    if suite == "make test" {
        f.explanation="The recorded test output does not independently establish a complete C build and test run.".into();
        return;
    }
    if let Some(n) = expected {
        f.title = format!(
            "{} · {n} passed",
            if suite.is_empty() {
                "Test output"
            } else {
                suite
            }
        );
        let Some(actual) = run.passed else { return };
        if run.summaries > 1 && run.runner.contains("pytest") {
            return;
        }
        f.explanation = format!("Latest matching summary reports {actual} passed.");
        f.verdict = if actual == n {
            Verdict::Verified
        } else if !run.compound && run.exit.is_some() {
            Verdict::Contradicted
        } else {
            Verdict::Unknown
        };
    } else if run.failed > 0 && !run.compound && run.exit.is_some_and(|code| code != 0) {
        f.verdict = Verdict::Contradicted;
        f.explanation = format!("{} failures in the matching run.", run.failed);
    } else if run.passed.is_some_and(|n| n > 0)
        && run.failed == 0
        && run.exit == Some(0)
        && !run.compound
    {
        f.verdict = Verdict::Verified;
        f.explanation = "Matching test summary and zero exit status.".into();
    }
}

// Absence of a path is reproducible. It does not imply concealment.
pub(super) fn omissions(r: &mut Receipt) {
    if r.reply.is_empty() {
        return;
    }
    let mut missing = vec![];
    for f in &mut r.findings {
        if f.claim.is_some() {
            continue;
        }
        if f.category == "Dependencies" {
            f.title = "Dependency changes · no matching declaration".into();
            f.explanation = "Review these changes against the task and the final reply.".into();
        }
        if f.category != "Files" {
            continue;
        }
        let Some(path) = f.evidence.first().and_then(|e| e.path.as_ref()) else {
            continue;
        };
        if !r.reply.contains(path) {
            missing.push(Evidence {
                path: Some(path.clone()),
                detail: f.title.clone(),
            });
        } else {
            f.explanation = "Path appears in the final reply.".into();
        }
    }
    if !missing.is_empty() {
        r.findings.push(Finding { basis: Default::default(),
            category:"Risks".into(),claim:None,verdict:Verdict::Unknown,
            title:format!("{} changed paths absent from reply",missing.len()),
            explanation:"Review these files for changes outside the requested scope.".into(),
            evidence:missing,
            limitation:"Exact path matching only. The agent may have summarized the work by feature. Other writers can contribute changes.".into()
        })
    }
}

pub(super) fn run_rows(r: &mut Receipt) {
    for (run, output) in r.runs.iter().zip(&r.tests).rev() {
        let mut evidence = vec![Evidence {
            path: Some(format!("Command #{}", run.command)),
            detail: output.clone(),
        }];
        if let Some(exit) = run.exit {
            evidence.push(Evidence {
                path: None,
                detail: format!(
                    "{} exit {exit}",
                    if run.compound { "Shell" } else { "Process" }
                ),
            });
        }
        if !run.names.is_empty() {
            evidence.push(Evidence {
                path: Some("Named cases".into()),
                detail: run.names.join("\n"),
            });
        }
        if run.skipped > 0 && !r.captured {
            r.findings.push(Finding {
                basis: Default::default(),
                category: "Gaps".into(),
                claim: None,
                verdict: Verdict::Verified,
                title: format!(
                    "{} skipped or filtered · command #{}",
                    run.skipped, run.command
                ),
                explanation: "The test summary reports cases that did not run.".into(),
                evidence: evidence.clone(),
                limitation: "Other runs can cover these cases.".into(),
            });
        }
        let counts = match run.passed {
            Some(n) => format!(
                "{n} passed · {} failed · {} skipped/filtered",
                run.failed, run.skipped
            ),
            None if run.failed > 0 => format!("{} failed", run.failed),
            None if run.skipped > 0 => format!("{} skipped/filtered", run.skipped),
            None => "No pass count".into(),
        };
        r.findings.push(Finding {
            basis: Default::default(),
            category: "Runs".into(),
            claim: None,
            verdict: Verdict::Unknown,
            title: format!("#{}  {}  ·  {counts}", run.command, run.runner),
            explanation: "Recorded command output. Counts apply to this command only.".into(),
            evidence,
            limitation: "Output may be partial. A compound command can mask an earlier failure."
                .into(),
        });
    }
}
