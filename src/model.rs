use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FileState {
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
    },
    Summary(Vec<Claim>),
    Ended,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum Claim {
    Statement(String),
    Modified(String),
    DependenciesChanged(bool),
    TestsPassed,
    AllTestsPassed,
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

#[derive(Debug, Serialize, Deserialize)]
pub struct Finding {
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
