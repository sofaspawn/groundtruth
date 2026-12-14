mod render;
mod state;
use crate::{inspect, repo::Repo};
use anyhow::Result;
use crossterm::event::{self, Event, KeyEventKind};
use state::App;
use std::{sync::mpsc, thread, time::Duration};

pub fn run(repo: Repo) -> Result<()> {
    let (send, receive) = mpsc::sync_channel(1);
    thread::spawn(move || {
        loop {
            let report = inspect(&repo).map_err(|e| format!("{e:#}"));
            if send.send(report).is_err() {
                break;
            }
            thread::sleep(Duration::from_secs(2));
        }
    });
    let mut terminal = ratatui::init();
    let result = (|| -> Result<()> {
        let mut app = App::default();
        let mut dirty = true;
        loop {
            if let Ok(update) = receive.try_recv() {
                app.update(update);
                dirty = true;
            }
            if dirty {
                terminal.draw(|frame| render::draw(frame, &mut app))?;
                dirty = false;
            }
            if event::poll(Duration::from_millis(100))? {
                match event::read()? {
                    Event::Key(key) if key.kind != KeyEventKind::Release => {
                        if app.key(key) {
                            break;
                        }
                        dirty = true;
                    }
                    Event::Resize(..) => dirty = true,
                    _ => {}
                }
            }
        }
        Ok(())
    })();
    ratatui::restore();
    result
}
