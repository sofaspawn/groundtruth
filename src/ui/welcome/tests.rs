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

fn refresh(w: &mut Welcome) {
    for _ in 0..200 {
        w.completion.refresh(&w.input);
        if !w.completion.loading() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("Folder lookup timed out")
}

#[test]
fn tab_completes_folders_and_descends_into_nested_paths() {
    let root = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(root.path().join("My Projects/项目")).unwrap();
    std::fs::create_dir(root.path().join(".hidden")).unwrap();
    std::fs::write(root.path().join("my notes"), "").unwrap();
    let mut w = Welcome::default();
    press(&mut w, Char('a'));
    w.insert(&format!("{}/", root.path().display()));
    refresh(&mut w);
    assert_eq!(w.completion.matches, ["My Projects"]);
    w.insert(".");
    refresh(&mut w);
    assert_eq!(w.completion.matches, [".hidden"]);
    press(&mut w, Backspace);
    w.insert("my");
    refresh(&mut w);
    press(&mut w, Tab);
    w.insert("项");
    refresh(&mut w);
    press(&mut w, Tab);
    assert_eq!(
        w.input,
        format!("{}/My Projects/项目/", root.path().display())
    );
    assert_eq!(w.cursor, w.input.len());
    assert!(matches!(press(&mut w,Enter),Some(Job::Check(path)) if path==w.input));
}

#[test]
fn only_explicit_selection_changes_enter_and_edits_clear_it() {
    let root = tempfile::tempdir().unwrap();
    for name in ["app-one", "app-two"] {
        std::fs::create_dir(root.path().join(name)).unwrap()
    }
    let mut w = Welcome::default();
    press(&mut w, Char('a'));
    w.insert(&format!("{}/app", root.path().display()));
    refresh(&mut w);
    assert!(matches!(press(&mut w,Enter),Some(Job::Check(p)) if p==w.input));
    press(&mut w, Down);
    press(&mut w, Down);
    w.insert("-o");
    refresh(&mut w);
    assert_eq!(w.completion.selected, None);
    assert_eq!(w.completion.matches, ["app-one"]);
    press(&mut w, Backspace);
    refresh(&mut w);
    press(&mut w, Up);
    assert!(matches!(press(&mut w,Enter),Some(Job::Check(p)) if p.ends_with("/app-two/")));
}
