use crate::model::Finding;
use ratatui::{layout::Rect, widgets::ListState};

pub const TABS: [&str; 4] = ["Claims", "Review", "Tests", "Files"];

#[derive(Default)]
pub struct Ledger {
    pub tab: usize,
    pub list: ListState,
    pub rows: Rect,
    pub tabs: [Rect; 4],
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
            _ => matches!(f.category.as_str(), "Files" | "Dependencies"),
        }
    }

    pub fn switch(&mut self, tab: usize) {
        self.tab = tab % TABS.len();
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
    ledger.switch(5);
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
