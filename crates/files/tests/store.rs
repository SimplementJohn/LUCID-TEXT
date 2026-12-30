use std::{fs, path::PathBuf, thread};

use files::{Encoding, LineEnding, Preferences, SavedTab, Session, Store};
use tempfile::{TempDir, tempdir};

fn store() -> (TempDir, Store) {
    let folder = tempdir().unwrap();
    // Not there yet, as at the first start.
    let store = Store::at(folder.path().join("Lucid Text"));
    (folder, store)
}

fn session(text: &str) -> Session {
    let file = tempfile::NamedTempFile::new().unwrap();
    Session {
        tabs: vec![
            SavedTab {
                path: Some("C:/é/a.md".into()),
                stamp: Some(files::stamp(file.path()).unwrap()),
                encoding: Encoding::Utf16BeNoBom,
                line_ending: LineEnding::Mixed,
                caret: 12,
                top_line: 3.5,
                preview: 2,
                language: Some("Markdown".into()),
                text: None,
            },
            SavedTab {
                text: Some(text.into()),
                ..SavedTab::default()
            },
        ],
        active: 1,
    }
}

#[test]
fn nothing_yet() {
    let (_folder, store) = store();
    assert_eq!(store.session(), None);
    assert_eq!(store.preferences(), Preferences::default());
    assert!(store.recent().is_empty());
    store.clear_session().unwrap();
    store.clear_recent().unwrap();
    assert!(!store.folder().exists());
}

#[test]
fn a_session_comes_back() {
    let (_folder, store) = store();
    let kept = session("never\r\nsaved \u{1F980}\n");
    store.save_session(&kept).unwrap();
    assert_eq!(store.session(), Some(kept));
}

#[test]
fn a_damaged_session_leaves_the_previous_one() {
    let (_folder, store) = store();
    let file = store.folder().join("session.json");
    store.save_session(&session("one")).unwrap();
    store.save_session(&session("two")).unwrap();
    let good = fs::read(&file).unwrap();
    for damaged in [
        &good[..good.len() / 2],
        b"",
        b"null",
        b"{}",
        b"{\"version\":99,\"session\":{\"tabs\":[]}}",
    ] {
        fs::write(&file, damaged).unwrap();
        assert_eq!(store.session(), Some(session("one")));
    }
    // Writing again neither loses the good copy nor the one that nobody could read.
    fs::write(&file, b"{\"version\":99}").unwrap();
    store.save_session(&session("three")).unwrap();
    assert_eq!(store.session(), Some(session("three")));
    fs::write(&file, b"?").unwrap();
    assert_eq!(store.session(), Some(session("one")));
    assert_eq!(
        fs::read(store.folder().join("session.unreadable.json")).unwrap(),
        b"{\"version\":99}"
    );
}

#[test]
fn a_damaged_tab_keeps_what_can_be_read() {
    let (_folder, store) = store();
    fs::create_dir_all(store.folder()).unwrap();
    let text = r#"{"version":1,"later":0,"session":{"active":9,"tabs":[
        {"text":"mine","encoding":"Utf64","caret":-1,"top_line":null,"colour":"red"}, 7, {"text":"other"}]}}"#;
    fs::write(store.folder().join("session.json"), text).unwrap();
    let session = store.session().unwrap();
    let texts: Vec<_> = session.tabs.iter().map(|tab| tab.text.as_deref()).collect();
    assert_eq!(texts, [Some("mine"), None, Some("other")]);
    assert_eq!(session.active, 2);
}

#[test]
fn numbers_that_json_does_not_have() {
    let (_folder, store) = store();
    let mut kept = session("mine");
    kept.tabs[1].top_line = f32::NAN;
    store.save_session(&kept).unwrap();
    kept.tabs[1].top_line = 0.;
    assert_eq!(store.session(), Some(kept));
}

#[test]
fn clearing_leaves_no_text() {
    let (_folder, store) = store();
    let secret = "a text to forget";
    for _ in 0..3 {
        store.save_session(&session(secret)).unwrap();
    }
    fs::write(store.folder().join("session.json"), secret).unwrap();
    store.save_session(&session(secret)).unwrap();
    // Of a program that was stopped while writing.
    fs::write(store.folder().join("session.json.a1b2.tmp"), secret).unwrap();
    store.save_preferences(&Preferences::default()).unwrap();
    store.clear_session().unwrap();
    assert_eq!(store.session(), None);
    let mut left: Vec<_> = fs::read_dir(store.folder())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    left.sort();
    assert_eq!(left, ["lock", "preferences.json"]);
}

#[test]
fn preferences_come_back_field_by_field() {
    let (_folder, store) = store();
    let changed = Preferences {
        forget_tabs: true,
        auto_save: true,
        wrap: true,
        text_size: 18.5,
        ink: false,
        automatic_updates: false,
        preview_side: files::Side::Below,
        openings: [(
            "markdown".to_owned(),
            files::Opening {
                view: Some(files::View::Side),
                side: Some(files::Side::Left),
                light: None,
            },
        )]
        .into(),
        extensions: [(
            "log".to_owned(),
            files::Rule {
                wrap: Some(true),
                language: Some("INI".to_owned()),
            },
        )]
        .into(),
        language: Some("ko".to_owned()),
        theme: Some("light".to_owned()),
        material: Some("glass".to_owned()),
        window: Some([-10, 20, 800, 600]),
    };
    store.save_preferences(&changed).unwrap();
    assert_eq!(store.preferences(), changed);
    let read = |fields: &str| {
        let text = format!("{{\"version\":1,\"preferences\":{fields}}}");
        fs::write(store.folder().join("preferences.json"), text).unwrap();
        store.preferences()
    };
    let expected = Preferences {
        forget_tabs: false,
        ..Preferences::default()
    };
    // The choices of 0.15.
    let light = read(r#"{"light_pages":true,"light_diagrams":false}"#).openings;
    let kinds: Vec<_> = light
        .iter()
        .map(|(kind, opening)| (kind.as_str(), opening.light))
        .collect();
    assert_eq!(kinds, [("docx", Some(true)), ("pdf", Some(true))]);
    assert_eq!(
        read(r#"{"forget_tabs":false,"text_size":"big","window":[1],"ink":3,"new":{}}"#),
        expected
    );
    assert_eq!(read(r#"{"forget_tabs":false}"#), expected);
    assert_eq!(read("[]"), Preferences::default());
    assert_eq!(read(r#"{"text_size":1e30}"#).text_size, 100.);
}

#[test]
fn damaged_preferences_do_not_erase_the_kept_tabs() {
    let (_folder, store) = store();
    assert!(store.preferences().forget_tabs, "of a new user");
    store.save_session(&Session::default()).unwrap();
    assert!(!store.preferences().forget_tabs);
    fs::write(store.folder().join("preferences.json"), "{").unwrap();
    assert!(!store.preferences().forget_tabs);
}

#[test]
fn recent_files_are_few_and_once() {
    let (folder, store) = store();
    let file = |index: usize| folder.path().join(format!("file {index}.txt"));
    for index in 0..20 {
        store.add_recent(&file(index)).unwrap();
    }
    store.add_recent(&file(10)).unwrap();
    let recent = store.recent();
    assert_eq!(recent.len(), 15);
    assert_eq!(recent[..3], [file(10), file(19), file(18)]);
    let upper = folder.path().join("FILE 10.TXT");
    store.add_recent(&upper).unwrap();
    let count = store.recent().len();
    assert_eq!(store.recent()[0], upper);
    let same = |path: &PathBuf| path.to_string_lossy().to_lowercase().ends_with("file 10.txt");
    assert_eq!(
        store.recent().iter().filter(|path| same(path)).count(),
        if cfg!(windows) { 1 } else { 2 }
    );
    assert_eq!(count, 15);
    store.clear_recent().unwrap();
    assert!(store.recent().is_empty());
}

#[test]
fn the_tabs_belong_to_one_program() {
    let (_folder, store) = store();
    let first = store.own();
    assert!(first.is_some());
    assert!(store.own().is_none());
    drop(first);
    assert!(store.own().is_some());
}

#[test]
fn a_path_that_is_no_unicode() {
    #[cfg(windows)]
    let path: std::ffi::OsString = std::os::windows::ffi::OsStringExt::from_wide(&[0x43, 0x3A, 0x5C, 0xD800, 0x61]);
    #[cfg(unix)]
    let path: std::ffi::OsString = std::os::unix::ffi::OsStringExt::from_vec(b"/a\xFF".to_vec());
    let (_folder, store) = store();
    let mut kept = session("mine");
    kept.tabs[0].path = Some(path.clone().into());
    store.save_session(&kept).unwrap();
    assert_eq!(store.session(), Some(kept));
    store.add_recent(path.as_ref()).unwrap();
    assert_eq!(store.recent(), [PathBuf::from(path)]);
}

/// Each has its own handles, as other programs would.
#[test]
fn many_at_once() {
    let (folder, store) = store();
    thread::scope(|scope| {
        for writer in 0..5 {
            let store = Store::at(store.folder().to_owned());
            let file = folder.path().join(format!("{writer}"));
            scope.spawn(move || {
                for turn in 0..20 {
                    store.add_recent(&file).unwrap();
                    store.save_session(&session(&format!("{writer} {turn}"))).unwrap();
                    assert!(store.session().is_some());
                    store.save_preferences(&Preferences::default()).unwrap();
                }
            });
        }
    });
    assert_eq!(store.recent().len(), 5);
    assert!(!store.folder().join("session.unreadable.json").exists());
}
