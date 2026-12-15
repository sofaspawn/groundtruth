mod checks;
mod home;
mod ledger;
mod planner;
mod receipt;
mod render;
mod state;
mod theme;
mod welcome;
use crate::{inspect, repo::Repo};
use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use state::App;
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

pub fn run() -> Result<()> {
    use event::{
        DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    };
    let mut terminal = ratatui::init();
    let result = (|| {
        crossterm::execute!(std::io::stdout(), EnableMouseCapture, EnableBracketedPaste)?;
        let mut welcome = welcome::Welcome::default();
        while let Some((repo, installed)) = welcome.choose(&mut terminal)? {
            if dashboard(&mut terminal, repo, installed)? {
                break;
            }
        }
        Ok(())
    })();
    let _ = crossterm::execute!(
        std::io::stdout(),
        DisableBracketedPaste,
        DisableMouseCapture
    );
    ratatui::restore();
    result
}

fn dashboard(terminal: &mut ratatui::DefaultTerminal, repo: Repo, installed: bool) -> Result<bool> {
    let project = repo
        .root
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut live = false;
    let target = repo.clone();
    let mut browser = home::Browser {
        installed,
        monitor: "Checking repository…".into(),
        ..Default::default()
    };
    let (results, history) = mpsc::channel();
    let (reload, requests) = mpsc::sync_channel(1);
    let source = repo.clone();
    thread::spawn(move || {
        while requests.recv().is_ok() {
            if results.send(crate::history::load(&source)).is_err() {
                break;
            }
        }
    });
    reload.send(())?;
    let (send, receive) = mpsc::sync_channel(1);
    let (inspect_now, inspections) = mpsc::sync_channel(1);
    thread::spawn(move || {
        while inspections.recv().is_ok() {
            let report = inspect(&repo, true).map_err(|e| format!("{e:#}"));
            if send.send(report).is_err() {
                break;
            }
        }
    });
    let mut app = App::default();
    let mut dirty = true;
    let mut small = false;
    let mut next = Instant::now();
    loop {
        if (live || browser.ledger.is_none()) && Instant::now() >= next {
            let _ = inspect_now.try_send(());
            next = Instant::now() + Duration::from_secs(2);
        }
        if browser.ledger.is_none()
            && let Ok(data) = history.try_recv()
        {
            browser.history = Some(data);
            browser.move_by(0);
            dirty = true;
        }
        if let Ok(update) = receive.try_recv() {
            browser.monitor = match &update {
                Ok(report) => {
                    let n = crate::model::Totals::count(&report.findings);
                    format!(
                        "● {}  ·  {}  ·  Events {}  ·  Files {}  ·  Review {}",
                        report.provider,
                        report.status,
                        report.timeline.len(),
                        n.files,
                        n.review
                    )
                }
                Err(_) => "Inspection unavailable · Press l for details".into(),
            };
            app.update(update);
            dirty = true;
        }
        dirty |= planner::poll(&mut browser);
        dirty |= checks::poll(&mut browser);
        if dirty {
            terminal.draw(|frame| {
                small = theme::compact_warning(frame);
                if small {
                    return;
                }
                if live {
                    render::draw(frame, &mut app)
                } else {
                    browser.draw(frame, &project)
                }
            })?;
            dirty = false;
        }
        if event::poll(Duration::from_millis(100))? {
            match event::read()? {
                Event::Key(key) if key.kind != KeyEventKind::Release => {
                    if small && !matches!(key.code, KeyCode::Char('q' | 'c')) {
                        continue;
                    }
                    if !live && planner::key(&mut browser, &target, key.code) {
                        dirty = true;
                        continue;
                    }
                    if !live && checks::key(&mut browser, &target, key.code) {
                        dirty = true;
                        continue;
                    }
                    if !live && let Some(view) = &mut browser.ledger {
                        match key.code {
                            KeyCode::Up | KeyCode::Char('k') => view.move_by(-1),
                            KeyCode::Down | KeyCode::Char('j') => view.move_by(1),
                            KeyCode::Char('v') => view.filter(false),
                            KeyCode::Char('m') => view.filter(true),
                            KeyCode::PageUp => view.scroll = view.scroll.saturating_sub(view.page),
                            KeyCode::PageDown => {
                                view.scroll = view.scroll.saturating_add(view.page)
                            }
                            KeyCode::Tab | KeyCode::Right => view.switch(view.tab + 1),
                            KeyCode::BackTab | KeyCode::Left => {
                                view.switch(view.tab + ledger::TABS.len() - 1)
                            }
                            KeyCode::Char(n @ '1'..='6') => view.switch(n as usize - '1' as usize),
                            KeyCode::Esc => browser.ledger = None,
                            _ => {}
                        }
                    } else if !live {
                        match key.code {
                            KeyCode::Esc | KeyCode::Char('p') => return Ok(false),
                            KeyCode::Up | KeyCode::Char('k') => browser.move_by(-1),
                            KeyCode::Down | KeyCode::Char('j') => browser.move_by(1),
                            KeyCode::Enter if browser.selection.selected().is_some() => {
                                browser.ledger = Some(Default::default())
                            }
                            KeyCode::Char('r') => {
                                let _ = reload.try_send(());
                            }
                            _ => {}
                        }
                    }
                    if key.code == KeyCode::Char('l') {
                        next = Instant::now();
                        live = !live
                    } else if live && key.code == KeyCode::Esc && !app.expanded {
                        live = false
                    } else if (live || matches!(key.code, KeyCode::Char('q' | 'c'))) && app.key(key)
                    {
                        break;
                    }
                    dirty = true;
                }
                Event::Mouse(mouse) if !live && !small => {
                    if browser.ledger.as_ref().is_none_or(|v| {
                        v.checks.confirmation().is_empty() && !v.planner.confirming()
                    }) {
                        browser.mouse(mouse);
                    }
                    dirty = true;
                }
                Event::Resize(..) => dirty = true,
                _ => {}
            }
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::{App, render};
    use crate::{model::*, rules};
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn navigate_live_report_and_timeline() {
        let session = Session {
            id: "demo".into(),
            agent: None,
            started: 1,
            baseline: Snapshot::new(),
            events: vec![Event {
                at: 1,
                kind: EventKind::Started,
            }],
        };
        let mut app = App::default();
        app.update(Ok(rules::audit(session, &Snapshot::new())));
        let mut terminal = Terminal::new(TestBackend::new(90, 24)).unwrap();
        for (key, expected) in [
            (KeyCode::Enter, "Evidence & limits"),
            (KeyCode::Char('v'), "No matching findings"),
            (KeyCode::Char('v'), "No recorded Cargo test run"),
            (KeyCode::Tab, "Timeline"),
            (KeyCode::Tab, "Findings"),
            (KeyCode::Char('c'), "Tests · Unknown"),
            (KeyCode::Char('c'), "No matching findings"),
        ] {
            assert!(!app.key(KeyEvent::new(key, KeyModifiers::NONE)));
            terminal
                .draw(|frame| render::draw(frame, &mut app))
                .unwrap();
            let screen: String = terminal
                .backend()
                .buffer()
                .content
                .iter()
                .map(|cell| cell.symbol())
                .collect();
            assert!(screen.contains(expected), "{screen}");
        }
        assert!(app.key(KeyEvent::new(KeyCode::Char('q'), KeyModifiers::NONE)));
    }
}
