use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FileState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub surface: Option<crate::static_scan::Surface>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signals: Option<crate::test_signals::Signals>,
    pub digest: String,
    pub dependencies: Option<BTreeMap<String, String>>,
}

pub type Snapshot = BTreeMap<String, FileState>;

#[derive(Debug, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub started: u64,
    pub agent: Option<String>,
    pub baseline: Snapshot,
    pub events: Vec<Event>,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct Event {
    pub at: u64,
    pub kind: EventKind,
}

#[derive(Debug, Serialize, Deserialize)]
pub enum EventKind {
    Started,
    Prompt {
        turn: String,
        requirements: Vec<crate::intent::Requirement>,
    },
    Tool {
        phase: String,
        name: String,
        #[serde(default)]
        cargo_test: bool,
    },
    TestStarted {
        id: String,
        command: String,
        before: String,
    },
    TestFinished {
        id: String,
        code: Option<i32>,
        after: String,
        passed: usize,
        failed: usize,
        #[serde(default)]
        skipped: usize,
    },
    Summary(Vec<Claim>),
    Ended,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Claim {
    Statement(String),
    Modified(String),
    Added(String),
    Deleted(String),
    DependenciesChanged(bool),
    TestsPassed,
    AllTestsPassed,
    PassCount(usize),
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, Copy)]
pub enum Verdict {
    Verified,
    Contradicted,
    Unknown,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Evidence {
    pub path: Option<String>,
    pub detail: String,
}

#[derive(Clone, Default, Debug, Serialize, Deserialize)]
pub struct Basis {
    pub method: String,
    pub state: String,
    pub source: String,
    pub kind: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Finding {
    #[serde(default)]
    pub basis: Basis,
    pub category: String,
    pub claim: Option<Claim>,
    pub verdict: Verdict,
    pub title: String,
    pub explanation: String,
    pub evidence: Vec<Evidence>,
    pub limitation: String,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub provider: &'static str,
    pub session: String,
    pub started: u64,
    pub status: &'static str,
    pub timeline: Vec<Event>,
    pub findings: Vec<Finding>,
}

#[derive(Default, Serialize, Debug)]
pub struct Totals {
    pub verified: usize,
    pub contradicted: usize,
    pub unknown: usize,
    pub review: usize,
    pub files: usize,
}

impl Totals {
    pub fn count(findings: &[Finding]) -> Self {
        let mut totals = Self::default();
        for f in findings {
            if f.claim.is_some() {
                match f.verdict {
                    Verdict::Verified => totals.verified += 1,
                    Verdict::Contradicted => totals.contradicted += 1,
                    Verdict::Unknown => totals.unknown += 1,
                }
            }
            if f.review() {
                totals.review += 1
            }
            if f.category == "Files" && f.verdict == Verdict::Verified {
                totals.files += 1
            }
        }
        totals
    }
}

impl Finding {
    pub fn passive(&mut self, state: &str, source: &str) {
        let recorded = matches!(self.category.as_str(), "Tests" | "Runs" | "Gaps")
            || self.evidence.iter().any(|e| {
                e.path
                    .as_deref()
                    .is_some_and(|p| p.starts_with("Command #"))
            });
        let kind = match self.category.as_str() {
            "Risks" => "risk",
            "Requirements" => "explicit requirement",
            "Claims" if !recorded => crate::claims::assertion(&self.title.to_lowercase())
                .unwrap_or("unresolved assertion"),
            _ if recorded => "execution record",
            _ => "static analysis",
        };
        self.basis = Basis {
            method: "Passive".into(),
            state: state.into(),
            source: source.into(),
            kind: kind.into(),
        };
    }
    pub fn review(&self) -> bool {
        matches!(self.category.as_str(), "Risks" | "Gaps")
            || (self.category == "Requirements"
                && self.explanation.starts_with("Possibly unreported"))
            || (self.category == "Dependencies" && self.claim.is_none())
            || (self.category == "Tests"
                && (self.explanation.starts_with("Stale")
                    || self.explanation.contains("changed during")))
    }
}
