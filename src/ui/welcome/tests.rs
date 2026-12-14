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
