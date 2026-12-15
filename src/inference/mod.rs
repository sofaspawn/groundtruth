//! Untrusted proposals. No executable strings, verdicts or model-supplied oracles.
mod http;
mod review;
use anyhow::{Result, ensure};
pub use http::Client;
pub use review::reviews;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Deserialize, Serialize, PartialEq)]
pub enum Strategy {
    InspectPath,
    PythonOutput,
    PythonTests,
    Welcome,
    Unsupported,
}

#[derive(Debug, Deserialize, Serialize, PartialEq)]
pub enum Kind {
    Factual,
    Behavioral,
    Subjective,
    Unsupported,
}
#[derive(Debug, Deserialize, Serialize, PartialEq)]
pub enum Origin {
    Prompt,
    Reply,
    Inferred,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    pub origin: Origin,
    pub quote: String,
    pub kind: Kind,
    pub missing: String,
    pub strategy: Strategy,
}
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Plan {
    pub items: Vec<Proposal>,
}
#[derive(Serialize)]
pub struct Usage {
    pub provider: String,
    pub model: String,
    pub input: Option<u64>,
    pub output: Option<u64>,
}
pub trait Provider {
    fn request(&self, data: Value, schema: Value) -> Result<(String, Usage)>;
}

fn schema() -> Value {
    json!({"type":"object","additionalProperties":false,"required":["items"],"properties":{"items":{"type":"array","items":{"type":"object","additionalProperties":false,"required":["quote","origin","kind","missing","strategy"],"properties":{
    "quote":{"type":"string"},"missing":{"type":"string"},
    "origin":{"type":"string","enum":["Prompt","Reply","Inferred"]},
    "kind":{"type":"string","enum":["Factual","Behavioral","Subjective","Unsupported"]},
    "strategy":{"type":"string","enum":["InspectPath","PythonOutput","PythonTests","Welcome","Unsupported"]}
    }}}}})
}

pub fn investigate(
    provider: &dyn Provider,
    prompt: &str,
    reply: &str,
) -> Result<Option<(Plan, Usage)>> {
    if prompt.trim().is_empty() && reply.trim().is_empty() {
        return Ok(None);
    }
    ensure!(
        prompt.len() + reply.len() <= 8192,
        "Planning input exceeds 8 KiB"
    );
    let (raw, usage) = provider.request(json!({"Prompt":prompt,"Reply":reply}), schema())?;
    let plan: Plan = serde_json::from_str(&raw)?;
    ensure!(plan.items.len() <= 12, "Plan exceeds 12 items");
    for item in &plan.items {
        let source = if item.origin == Origin::Reply {
            reply
        } else {
            prompt
        };
        ensure!(
            !item.quote.trim().is_empty()
                && item.quote.len() <= 256
                && source.contains(&item.quote)
                && item.missing.len() <= 256
                && !item.missing.trim().is_empty()
                && !item.missing.contains(char::is_control),
            "Invalid proposal"
        );
        ensure!(
            !matches!(item.kind, Kind::Subjective | Kind::Unsupported)
                || item.strategy == Strategy::Unsupported,
            "Unsupported strategy"
        );
    }
    Ok(Some((plan, usage)))
}

#[test]
fn rejects_fake_quotes_commands_and_verdicts() {
    struct Fake(&'static str);
    impl Provider for Fake {
        fn request(&self, _: Value, _: Value) -> Result<(String, Usage)> {
            Ok((
                self.0.into(),
                Usage {
                    provider: "fake".into(),
                    model: "test".into(),
                    input: None,
                    output: None,
                },
            ))
        }
    }
    let valid = r#"{"items":[{"quote":"logo","origin":"Prompt","kind":"Behavioral","missing":"screen","strategy":"Welcome"}]}"#;
    assert!(
        investigate(&Fake(valid), "show logo", "")
            .unwrap()
            .is_some()
    );
    assert!(investigate(&Fake(valid), "show list", "").is_err());
    assert!(investigate(&Fake("invalid"), "", "").unwrap().is_none());
    for key in ["command", "verdict"] {
        assert!(
            serde_json::from_str::<Plan>(
                &valid.replace("\"quote\"", &format!("\"{key}\":\"true\",\"quote\""))
            )
            .is_err()
        )
    }
}

pub fn unresolved(r: &crate::history::Receipt) -> (String, String) {
    use crate::{active::Probe, model::Verdict};
    let filter = |s: &str| {
        let body = s.split("<t3_context").next().unwrap_or_default();
        crate::markdown::lines(body)
            .filter_map(|(_, line)| {
                let normalized = line.trim_matches(['-', '*', ' ', '.']);
                if Probe::from_text(normalized) != Probe::Unsupported {
                    return None;
                }
                let claims = crate::claims::extract(normalized);
                let settled = !claims.is_empty()
                    && claims.iter().all(|claim| {
                        r.findings.iter().any(|f| {
                            f.claim.as_ref() == Some(claim) && f.verdict != Verdict::Unknown
                        })
                    });
                if settled
                    || r.findings.iter().any(|f| {
                        f.verdict != Verdict::Unknown
                            && (f.title.eq_ignore_ascii_case(normalized)
                                || f.evidence.iter().any(|e| {
                                    e.path
                                        .as_deref()
                                        .is_some_and(|p| p.starts_with("Final reply"))
                                        && e.detail == line
                                }))
                    })
                {
                    None
                } else {
                    Some(line)
                }
            })
            .collect::<Vec<_>>()
            .join("\n")
    };
    (filter(&r.prompt), filter(&r.reply))
}

#[test]
fn never_plan_supported_contracts() {
    let r = crate::history::Receipt {
        prompt: "python3 app.py prints \"hello\"".into(),
        ..Default::default()
    };
    assert_eq!(unresolved(&r), (String::new(), String::new()));
}
