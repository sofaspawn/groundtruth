//! One confirmation and one bounded background queue per open ledger.
use super::home::Browser;
use crate::{
    active::{self, Probe},
    model::Finding,
    repo::Repo,
};
use crossterm::event::KeyCode;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};

struct Job {
    index: usize,
    subject: String,
    probe: Probe,
}
#[derive(Default)]
pub struct Checks {
    pending: Vec<Job>,
    receiver: Option<mpsc::Receiver<(usize, anyhow::Result<Finding>)>>,
    cancel: Arc<AtomicBool>,
    total: usize,
    done: usize,
}
impl Drop for Checks {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
}
impl Checks {
    pub fn busy(&self) -> bool {
        self.receiver.is_some()
    }
    pub fn confirmation(&self) -> Vec<String> {
        self.pending.iter().map(|j| j.probe.command()).collect()
    }
}

pub fn key(browser: &mut Browser, repo: &Repo, key: KeyCode) -> bool {
    let (Some(view), Some(h), Some(idx)) = (
        &mut browser.ledger,
        &browser.history,
        browser.selection.selected(),
    ) else {
        return false;
    };
    let Some(r) = h.receipts.get(idx) else {
        return false;
    };
    if !view.checks.pending.is_empty() {
        let jobs = std::mem::take(&mut view.checks.pending);
        if key != KeyCode::Char('y') || !view.approval_visible {
            view.status = "Cancelled".into();
            return true;
        }
        let repo = repo.clone();
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        view.checks = Checks {
            receiver: Some(rx),
            cancel: cancel.clone(),
            total: jobs.len(),
            done: 0,
            pending: vec![],
        };
        let keys: Vec<_> = jobs
            .iter()
            .map(|j| active::identity(&h.receipts[j.index]))
            .collect();
        std::thread::spawn(move || {
            for (j, id) in jobs.into_iter().zip(keys) {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let result = active::record(&repo, &id, &j.subject, &j.probe, &cancel);
                if tx.send((j.index, result)).is_err() {
                    break;
                }
            }
        });
        view.status = format!("Running 0/{} · x Cancel", view.checks.total);
        return true;
    }
    if key == KeyCode::Char('x') {
        view.checks.cancel.store(true, Ordering::Relaxed);
        return true;
    }
    let KeyCode::Char(action @ ('a' | 'A' | 'D')) = key else {
        return false;
    };
    if view.planner.busy() || view.checks.receiver.is_some() {
        return true;
    }
    let mut jobs = vec![];
    if action == 'A' {
        for (index, turn) in h.receipts.iter().enumerate() {
            if index != idx
                && (r.session.is_empty()
                    || r.session != turn.session
                    || r.provider != turn.provider)
            {
                continue;
            }
            for (f, probe) in active::targets(turn) {
                jobs.push(Job {
                    index,
                    subject: f.title.clone(),
                    probe,
                });
                if jobs.len() == 4 {
                    break;
                }
            }
            if jobs.len() == 4 {
                break;
            }
        }
    } else if action == 'D' {
        jobs.push(Job {
            index: idx,
            subject: "Groundtruth self-check".into(),
            probe: Probe::Welcome,
        });
    } else if let Some(f) = view
        .list
        .selected()
        .and_then(|i| view.rows(r).get(i).copied())
    {
        let probe = Probe::select(f);
        if probe != Probe::Unsupported {
            jobs.push(Job {
                index: idx,
                subject: f.title.clone(),
                probe,
            })
        }
    }
    if jobs.is_empty() {
        view.status = "No permitted check · evidence remains unchanged".into()
    }
    view.approval_visible = false;
    view.checks.pending = jobs;
    true
}

pub fn poll(browser: &mut Browser) -> bool {
    let (Some(view), Some(h)) = (&mut browser.ledger, &mut browser.history) else {
        return false;
    };
    let c = &mut view.checks;
    let Some(rx) = &c.receiver else { return false };
    match rx.try_recv() {
        Ok((index, Ok(f))) => {
            c.done += 1;
            h.receipts[index].findings.push(f);
            view.status = format!("Running {}/{} · x Cancel", c.done, c.total)
        }
        Ok((_, Err(e))) => {
            c.cancel.store(true, Ordering::Relaxed);
            view.status = format!("Record failed · {e}");
            c.receiver = None;
        }
        Err(mpsc::TryRecvError::Empty) => return false,
        Err(_) => {
            c.receiver = None;
            let label = if c.cancel.load(Ordering::Relaxed) {
                "Cancelled"
            } else if c.done == c.total {
                "Completed"
            } else {
                "Interrupted"
            };
            view.status = format!(
                "{label} {}/{} · results in each turn’s Active tab",
                c.done, c.total
            );
            view.switch(5);
        }
    }
    true
}
