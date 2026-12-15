use crate::model::Finding;
use ratatui::{layout::Rect, widgets::ListState};

pub const TABS: [&str; 6] = ["Claims", "Review", "Tests", "Files", "Requests", "Active"];

#[derive(Default)]
pub struct Ledger {
    pub tab: usize,
    pub list: ListState,
    pub rows: Rect,
    pub tabs: [Rect; 6],
    pub verdict: usize,
    pub method: usize,
    pub status: String,
    pub approval_visible: bool,
    pub checks: super::checks::Checks,
    pub planner: super::planner::Planner,
    pub scroll: u16,
    pub page: u16,
    pub count: usize,
}

impl Ledger {
    pub fn matches(tab: usize, f: &Finding) -> bool {
        match tab {
            0 => f.claim.is_some(),
            1 => f.review(),
            2 => matches!(f.category.as_str(), "Runs" | "Tests"),
            3 => matches!(f.category.as_str(), "Files" | "Dependencies"),
            4 => f.category == "Requirements",
            _ => f.category == "Active",
        }
    }

    pub fn rows<'a>(&self, r: &'a crate::history::Receipt) -> Vec<&'a Finding> {
        use crate::model::Verdict::*;
        let mut rows: Vec<_> = r
            .findings
            .iter()
            .filter(|f| {
                let scope = match self.method {
                    1 => f.basis.method == "Passive",
                    2 => f.basis.method == "Active",
                    3 => f.basis.method == "Assisted",
                    _ => Self::matches(self.tab, f),
                };
                scope
                    && (self.verdict == 0
                        || [Contradicted, Unknown, Verified][self.verdict - 1] == f.verdict)
            })
            .collect();
        rows.sort_by_key(|f| match f.verdict {
            Contradicted => 0,
            Unknown => 1,
            Verified => 2,
        });
        rows
    }
    pub fn filter(&mut self, method: bool) {
        if method {
            self.method = (self.method + 1) % 4
        } else {
            self.verdict = (self.verdict + 1) % 4
        }
        self.list = ListState::default();
        self.scroll = 0;
    }
    pub fn switch(&mut self, tab: usize) {
        self.tab = tab % TABS.len();
        self.method = 0;
        self.verdict = 0;
        self.list = ListState::default();
        self.scroll = 0;
    }

    pub fn select(&mut self, index: usize) {
        self.list
            .select((self.count > 0).then(|| index.min(self.count - 1)));
        self.scroll = 0;
    }

    pub fn move_by(&mut self, amount: isize) {
        self.select(
            self.list
                .selected()
                .unwrap_or(0)
                .saturating_add_signed(amount),
        )
    }
}

#[test]
fn bound_selection_and_clear_evidence_scroll() {
    let mut ledger = Ledger {
        count: 3,
        scroll: 20,
        ..Default::default()
    };
    ledger.move_by(8);
    assert_eq!(ledger.list.selected(), Some(2));
    ledger.switch(7);
    assert_eq!(ledger.tab, 1);
    assert_eq!(ledger.scroll, 0);
    assert_eq!(ledger.list.selected(), None);
    assert!(!Ledger::matches(
        0,
        &crate::model::Finding {
            basis: Default::default(),
            category: "Files".into(),
            claim: None,
            verdict: crate::model::Verdict::Verified,
            title: String::new(),
            explanation: String::new(),
            evidence: vec![],
            limitation: String::new()
        }
    ));
}
