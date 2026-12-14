mod home;
mod ledger;
mod receipt;
mod render;
mod state;
use crate::{inspect, repo::Repo};
use anyhow::Result;
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use state::App;
use std::{
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

pub fn run(repo: Repo) -> Result<()> {
    let project = repo
        .root
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut live = false;
    let mut browser = home::Browser::default();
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
            let report = inspect(&repo).map_err(|e| format!("{e:#}"));
            if send.send(report).is_err() {
                break;
            }
        }
    });
    let mut terminal = ratatui::init();
    let result = (|| -> Result<()> {
        crossterm::execute!(std::io::stdout(), event::EnableMouseCapture)?;
        let mut app = App::default();
        let mut dirty = true;
        let mut next = Instant::now();
        loop {
            if live && Instant::now() >= next {
                let _ = inspect_now.try_send(());
                next = Instant::now() + Duration::from_secs(2);
            }
            if let Ok(data) = history.try_recv() {
                browser.history = Some(data);
                browser.move_by(0);
                dirty = true;
            }
            if let Ok(update) = receive.try_recv() {
                app.update(update);
                dirty = true;
            }
            if dirty {
                terminal.draw(|frame| {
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
                        if !live && let Some(scroll) = browser.scroll {
                            browser.scroll = match key.code {
                                KeyCode::Up | KeyCode::Char('k') => Some(scroll.saturating_sub(1)),
                                KeyCode::Down | KeyCode::Char('j') => {
                                    Some(scroll.saturating_add(1))
                                }
                                KeyCode::PageUp => Some(scroll.saturating_sub(10)),
                                KeyCode::PageDown => Some(scroll.saturating_add(10)),
                                KeyCode::Esc => None,
                                _ => Some(scroll),
                            }
                        } else if !live {
                            match key.code {
                                KeyCode::Up | KeyCode::Char('k') => browser.move_by(-1),
                                KeyCode::Down | KeyCode::Char('j') => browser.move_by(1),
                                KeyCode::Enter if browser.selection.selected().is_some() => {
                                    browser.scroll = Some(0)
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
                        } else if (live || matches!(key.code, KeyCode::Char('q' | 'c')))
                            && app.key(key)
                        {
                            break;
                        }
                        dirty = true;
                    }
                    Event::Mouse(mouse) if !live => {
                        browser.mouse(mouse);
                        dirty = true;
                    }
                    Event::Resize(..) => dirty = true,
                    _ => {}
                }
            }
        }
        Ok(())
    })();
    let _ = crossterm::execute!(std::io::stdout(), event::DisableMouseCapture);
    ratatui::restore();
    result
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
