//! Inference and execution require separate confirmations.
use super::home::Browser;
use crate::{active, inference, model::Finding, repo::Repo};
use crossterm::event::KeyCode;
use std::sync::mpsc;

struct Request {
    model: String,
    prompt: String,
    reply: String,
    index: usize,
    id: String,
}
type Response = anyhow::Result<(usize, Vec<Finding>, String)>;
#[derive(Default)]
pub struct Planner {
    pending: Option<Request>,
    running: Option<mpsc::Receiver<Response>>,
}
impl Planner {
    pub fn confirming(&self) -> bool {
        self.pending.is_some()
    }
    pub fn busy(&self) -> bool {
        self.running.is_some()
    }
}

pub fn key(browser: &mut Browser, repo: &Repo, key: KeyCode) -> bool {
    let (Some(view), Some(history), Some(index)) = (
        &mut browser.ledger,
        &browser.history,
        browser.selection.selected(),
    ) else {
        return false;
    };
    let planner = &mut view.planner;
    if let Some(req) = planner.pending.take() {
        if key != KeyCode::Char('y') || !view.approval_visible {
            view.status = "Cancelled".into();
            return true;
        }
        let repo = repo.clone();
        let (tx, rx) = mpsc::channel();
        planner.running = Some(rx);
        view.status = "Planning · Ollama · 1 request · 30s limit".into();
        std::thread::spawn(move || {
            let _ = tx.send(plan(&repo, req));
        });
        return true;
    }
    if key != KeyCode::Char('i') || !view.checks.confirmation().is_empty() {
        return false;
    }
    if planner.busy() || view.checks.busy() {
        return true;
    }
    let Ok(model) = std::env::var("GROUNDTRUTH_OLLAMA_MODEL") else {
        view.status = "Set GROUNDTRUTH_OLLAMA_MODEL first".into();
        return true;
    };
    let turn = &history.receipts[index];
    let (prompt, reply) = inference::unresolved(turn);
    if prompt.is_empty() && reply.is_empty() {
        view.status = "No unresolved input".into();
        return true;
    }
    view.approval_visible = false;
    planner.pending = Some(Request {
        model,
        prompt,
        reply,
        index,
        id: active::identity(turn),
    });
    true
}

fn plan(repo: &Repo, r: Request) -> Response {
    let client = inference::Client {
        provider: "ollama",
        model: &r.model,
        network: false,
    };
    let Some((plan, usage)) = inference::investigate(&client, &r.prompt, &r.reply)? else {
        anyhow::bail!("No input")
    };
    let rows = inference::reviews(&plan, &usage, &r.prompt, &r.reply);
    active::save_reviews(repo, &r.id, &rows)?;
    let status = format!(
        "{} proposals · {} output tokens · a Review",
        rows.len(),
        usage.output.map_or("?".into(), |v| v.to_string())
    );
    Ok((r.index, rows, status))
}

pub fn poll(browser: &mut Browser) -> bool {
    let (Some(view), Some(history)) = (&mut browser.ledger, &mut browser.history) else {
        return false;
    };
    let Some(rx) = &view.planner.running else {
        return false;
    };
    match rx.try_recv() {
        Ok(Ok((index, rows, status))) => {
            history.receipts[index].findings.extend(rows);
            view.switch(5);
            view.status = status;
        }
        Ok(Err(e)) => view.status = format!("Plan failed · {e}"),
        Err(mpsc::TryRecvError::Empty) => return false,
        Err(_) => view.status = "Planner interrupted".into(),
    }
    view.planner.running = None;
    true
}
