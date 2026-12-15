//! Extract only explicit requests. Keep source lines and avoid retaining full prompts.
use crate::model::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Requirement {
    pub line: usize,
    pub text: String,
}

pub fn extract(prompt: &str) -> Vec<Requirement> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (i, raw) in crate::markdown::lines(prompt.split("<t3_context").next().unwrap_or_default()) {
        let raw = raw.trim_start_matches(['-', '*', '+', ' ']);
        let raw = raw
            .split_once(". ")
            .filter(|(n, _)| n.parse::<u32>().is_ok())
            .map_or(raw, |(_, s)| s);
        for text in raw.split(". ").flat_map(|s| s.split("; ")) {
            let text = text.trim().trim_end_matches('.');
            let lower = text.to_ascii_lowercase();
            if text.len() > 240
                || text.contains('|')
                || text.ends_with('?')
                || lower.contains("secret")
                || lower.contains("password")
                || lower.contains("token")
            {
                continue;
            }
            if ([
                "add ",
                "remove ",
                "delete ",
                "update ",
                "modify ",
                "create ",
                "implement ",
                "show ",
                "display ",
                "preserve ",
                "support ",
                "allow ",
                "prevent ",
                "do not ",
                "don't ",
                "never ",
                "ensure ",
                "verify ",
                "run ",
                "persist ",
                "render ",
                "keep ",
                "enable ",
                "disable ",
                "require ",
            ]
            .iter()
            .any(|p| lower.starts_with(p))
                || [" must ", " should ", " prints ", " returns ", " exists"]
                    .iter()
                    .any(|p| lower.contains(p)))
                && seen.insert(lower)
            {
                out.push(Requirement {
                    line: i + 1,
                    text: text.into(),
                });
                if out.len() == 32 {
                    return out;
                }
            }
        }
    }
    out
}

fn operation(text: &str) -> Option<Claim> {
    let (verb, path) = text.split_once(' ')?;
    if !path.contains(['.', '/']) {
        return None;
    }
    let action = match verb.to_ascii_lowercase().as_str() {
        "add" | "create" => "Added",
        "remove" | "delete" => "Deleted",
        "modify" | "update" => "Modified",
        _ => return None,
    };
    crate::claims::extract(&format!("{action} {path}")).pop()
}

pub fn append(
    out: &mut Vec<Finding>,
    requirements: &[Requirement],
    pair: Option<(&Snapshot, &Snapshot)>,
) {
    for req in requirements {
        if out
            .iter()
            .any(|f| f.category == "Requirements" && f.title == req.text)
        {
            continue;
        }
        let mut f = Finding {
            basis: Default::default(),
            category: "Requirements".into(),
            claim: None,
            title: req.text.clone(),
            verdict: Verdict::Unknown,
            explanation: "No independent check for this requested outcome.".into(),
            evidence: vec![Evidence {
                path: Some(format!("Prompt · line {}", req.line)),
                detail: req.text.clone(),
            }],
            limitation: "Explicit request. An absent report does not establish noncompliance."
                .into(),
        };
        if let (Some((before, after)), Some(op)) = (pair, operation(&req.text)) {
            let (path, ok) = match &op {
                Claim::Added(p) => (p, !before.contains_key(p) && after.contains_key(p)),
                Claim::Deleted(p) => (p, before.contains_key(p) && !after.contains_key(p)),
                Claim::Modified(p) => (
                    p,
                    before
                        .get(p)
                        .zip(after.get(p))
                        .is_some_and(|(a, b)| a.digest != b.digest),
                ),
                _ => unreachable!(),
            };
            let digest = |s: &Snapshot| s.get(path).map_or("absent".into(), |v| v.digest.clone());
            f.evidence.push(Evidence {
                path: Some(path.clone()),
                detail: format!("{} → {}", digest(before), digest(after)),
            });
            f.explanation = "Compared requested file operation with the net turn delta.".into();
            f.limitation =
                "Git-visible paths only. Cannot identify the author or reverted edits.".into();
            if before.contains_key(path) || after.contains_key(path) {
                f.verdict = if ok {
                    Verdict::Verified
                } else {
                    Verdict::Contradicted
                }
            }
        }
        out.push(f)
    }
}

#[test]
fn explicit_only() {
    let req = extract(
        "## Tasks\n- Create a.rs\n- Do not remove the repo\n```\nRun fake\n```\nLooks great",
    );
    assert_eq!(req.len(), 2);
    let mut out = vec![];
    append(&mut out, &req, None);
    assert!(out.iter().all(|f| f.verdict == Verdict::Unknown));
}
