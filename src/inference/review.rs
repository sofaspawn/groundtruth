use super::*;
use crate::{active::Probe, model::*};

impl Proposal {
    // Never use a model-selected substring as a behavioral oracle.
    fn action(&self, source: &str) -> Probe {
        let exact = source.lines().any(|s| {
            s.trim().trim_start_matches("- ").trim_end_matches('.')
                == self.quote.trim_end_matches('.')
        });
        match (&self.strategy, Probe::from_text(&self.quote)) {
            (Strategy::Welcome, _) if self.origin != Origin::Inferred => Probe::Welcome,
            (Strategy::InspectPath, path @ (Probe::Path(_) | Probe::Contains(..)))
                if exact && self.origin != Origin::Inferred =>
            {
                path
            }
            (Strategy::InspectPath, _) if self.origin != Origin::Inferred => {
                Probe::quoted_path(&self.quote)
            }
            (Strategy::PythonOutput, case @ Probe::Output(..))
                if exact && self.origin == Origin::Prompt =>
            {
                case
            }
            (Strategy::PythonTests, tests @ Probe::Tests(_))
                if exact && self.origin == Origin::Prompt =>
            {
                tests
            }
            _ => Probe::Unsupported,
        }
    }
}

pub fn reviews(plan: &Plan, usage: &Usage, prompt: &str, reply: &str) -> Vec<Finding> {
    let tokens = |n: Option<u64>| n.map_or("?".into(), |v| v.to_string());
    let attribution = format!(
        "{} · {} · {} in / {} out tokens",
        usage.provider,
        usage.model,
        tokens(usage.input),
        tokens(usage.output)
    );
    let mut findings = vec![];
    for p in &plan.items {
        if p.kind == Kind::Subjective {
            continue;
        }
        let source = if p.origin == Origin::Reply {
            reply
        } else {
            prompt
        };
        let action = p.action(source);
        let basis = Basis {
            method: "Assisted".into(),
            source: attribution.clone(),
            state: "Text only".into(),
            kind: format!("{:?} · {:?}", p.origin, p.kind),
        };
        let evidence = vec![
            Evidence {
                path: Some("Proposed check · a to review".into()),
                detail: action.command(),
            },
            Evidence {
                path: Some(format!("{:?}", p.origin)),
                detail: p.quote.clone(),
            },
        ];
        findings.push(Finding {
            category:"Active".into(), claim:None,title:p.quote.clone(),
            verdict:Verdict::Unknown,basis,evidence,
            explanation:format!("Suggested evidence · {}",p.missing),
            limitation:"Model interpretation only. A self-check tests the running Groundtruth binary exclusively.".into()
        });
    }
    findings
}

#[test]
fn model_cannot_promote_an_inferred_check() {
    let mut p = Proposal {
        origin: Origin::Inferred,
        kind: Kind::Behavioral,
        quote: "Run unittest".into(),
        missing: "results".into(),
        strategy: Strategy::PythonTests,
    };
    assert_eq!(p.action("Run unittest"), Probe::Unsupported);
    p.origin = Origin::Prompt;
    assert_eq!(p.action("Do not Run unittest"), Probe::Unsupported);
    assert_eq!(p.action("Run unittest"), Probe::Tests("test*.py".into()));
}

#[test]
fn only_observation_can_resolve_a_proposed_path() {
    let temp = tempfile::tempdir().unwrap();
    std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(temp.path())
        .output()
        .unwrap();
    let repo = crate::repo::Repo::open(temp.path()).unwrap();
    let quote = "The renderer lives in `view.rs`";
    let plan = Plan {
        items: vec![Proposal {
            origin: Origin::Reply,
            kind: Kind::Factual,
            quote: quote.into(),
            missing: "inspect path".into(),
            strategy: Strategy::InspectPath,
        }],
    };
    let usage = Usage {
        provider: "fixture".into(),
        model: "fixture".into(),
        input: Some(10),
        output: Some(20),
    };
    let rows = reviews(&plan, &usage, "", quote);
    assert_eq!(rows[0].verdict, Verdict::Unknown);
    let check = Probe::select(&rows[0]);
    assert_eq!(check, Probe::Path("view.rs".into()));
    let run = || check.execute(&repo, quote, &Default::default());
    assert_eq!(run().verdict, Verdict::Unknown);
    std::fs::write(temp.path().join("view.rs"), "").unwrap();
    let observed = run();
    assert_eq!(observed.verdict, Verdict::Verified);
    assert_ne!(observed.title, quote);
}
