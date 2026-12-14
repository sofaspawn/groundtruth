use super::Receipt;
use crate::{
    model::{Claim, Evidence, Finding, Verdict},
    repo::Repo,
};

// Preserve the source statement for inspection, even when the check is narrower.
fn statement(line: usize, text: &str, title: String) -> Finding {
    Finding {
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
        .strip_prefix('|')?
        .trim_end_matches('|')
        .split_once('|')?;
    let result = result
        .trim()
        .trim_start_matches('✅')
        .trim()
        .trim_matches('*');
    if result.contains('|')
        || result.is_empty()
        || result.chars().all(|c| matches!(c, '-' | ':'))
        || matches!(
            result.to_ascii_lowercase().as_str(),
            "status" | "result" | "outcome" | "check"
        )
    {
        return None;
    }
    Some((name.trim(), result))
}

pub fn evaluate(_repo: &Repo, r: &mut Receipt) {
    skipped_jobs(r);
    let mut fenced = false;
    for (i, line) in r.reply.lines().enumerate() {
        let text = line.trim();
        if text.starts_with("```") {
            fenced = !fenced;
            continue;
        }
        if fenced || text.is_empty() {
            continue;
        }
        let plain = text.trim_start_matches("- ").replace("**", "");
        let lower = plain.trim_end_matches('.').to_ascii_lowercase();
        if let Some((name, result)) = table(text) {
            let label = name
                .trim_start_matches('[')
                .split("](")
                .next()
                .unwrap_or(name);
            let mut f = statement(i + 1, text, format!("{label} · {result}"));
            check_ci(r, name, result, &mut f);
            if matches!(
                result.to_ascii_lowercase().as_str(),
                "unverified" | "not run" | "skipped" | "unknown"
            ) {
                f.claim = None;
                f.category = "Gaps".into();
                f.explanation = "The agent explicitly disclosed this gap.".into();
            }
            r.findings.push(f);
        } else if let Some(claim) = crate::claims::extract(&plain).pop() {
            if !r.findings.iter().any(|f| f.claim.as_ref() == Some(&claim)) {
                let mut f = statement(i + 1, text, plain);
                f.claim = Some(claim);
                r.findings.push(f);
            }
        } else if lower.starts_with("implemented ")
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
