use super::*;
use crossterm::event::KeyCode::*;

fn press(w: &mut Welcome, code: KeyCode) -> Option<Job> {
    w.key(KeyEvent::new(code, KeyModifiers::NONE))
}

#[test]
fn hooks_require_explicit_confirmation() {
    let mut w = Welcome::default();
    w.update(Ok(Update::Configure("/example".into(), false)));
    press(&mut w, Char('j'));
    assert!(press(&mut w, Enter).is_none());
    assert!(w.page == Page::Permission);
    assert!(press(&mut w, Enter).is_none());
    assert!(press(&mut w, Char('n')).is_none());
    assert!(w.page == Page::Setup);
    press(&mut w, Enter);
    assert!(matches!(
        press(&mut w, Char('y')),
        Some(Job::Save(_, Setup::Codex))
    ));
}

#[test]
fn editing_paths_handles_unicode_and_shortcut_characters() {
    let mut w = Welcome::default();
    press(&mut w, Char('a'));
    w.insert("répo/目录");
    press(&mut w, Left);
    press(&mut w, Backspace);
    press(&mut w, Char('q'));
    assert_eq!(w.input, "répo/q录");
    assert!(matches!(press(&mut w,Enter),Some(Job::Check(path)) if path==w.input));
}

#[test]
fn resize_keeps_selection_and_confirmation_visible() {
    use ratatui::{Terminal, backend::TestBackend};
    let mut w = Welcome::default();
    w.projects.roots = (0..20)
        .map(|i| PathBuf::from(format!("/example/project-{i}")))
        .collect();
    press(&mut w, Char('G'));
    fn screen(w: &mut Welcome, width: u16, height: u16) -> String {
        let mut t = Terminal::new(TestBackend::new(width, height)).unwrap();
        t.draw(|f| w.draw(f)).unwrap();
        t.backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect()
    }
    for (width, height) in [(120, 40), (44, 15), (80, 24)] {
        let text = screen(&mut w, width, height);
        assert!(text.contains("project-19"));
        assert!(text.contains("Add"));
    }
    press(&mut w, Char('d'));
    assert!(screen(&mut w, 44, 15).contains("project-19"));
    assert!(press(&mut w, Esc).is_none());
    assert_eq!(w.list.selected(), Some(19));
    press(&mut w, Char('d'));
    assert!(
        matches!(press(&mut w,Char('y')),Some(Job::Forget(path)) if path.ends_with("project-19"))
    );
}
