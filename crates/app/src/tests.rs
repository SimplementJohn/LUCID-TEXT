//! The window as a user has it, without a screen: keys, files and dialogs. Everything is in a temporary folder.

use std::{fs, path::PathBuf};

use files::{Preferences, Store};
use gpui_kit::{AppContext as _, ClipboardItem, Entity, Focusable as _, TestAppContext, VisualTestContext};
use tempfile::TempDir;

use crate::{
    Arguments,
    command::{self, Command},
    document::View,
    early::Early,
    notice::{Notice, Refusal},
    workspace::Workspace,
};

struct Bench<'a> {
    folder: TempDir,
    workspace: Entity<Workspace>,
    cx: &'a mut VisualTestContext,
}

/// With kept tabs and `Ctrl+S`, unless the folder says something else already.
fn start<'a>(folder: TempDir, files: &[&str], cx: &'a mut TestAppContext) -> Bench<'a> {
    let store = Store::at(folder.path().join("store"));
    if !folder.path().join("store/preferences.json").exists() {
        let preferences = Preferences {
            forget_tabs: false,
            auto_save: false,
            ..Preferences::default()
        };
        store.save_preferences(&preferences).unwrap();
    }
    let arguments = Arguments {
        // No network.
        measure: true,
        files: files.iter().map(|name| folder.path().join(name)).collect(),
        ..Default::default()
    };
    cx.update(|cx| {
        if !cx.has_global::<Ready>() {
            cx.set_global(Ready);
            gpui_kit::init(cx);
            command::bind_keys(cx);
            editor::init(cx);
        }
    });
    let mut workspace = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let kept = Some(store.clone()).filter(|store| !store.preferences().forget_tabs);
        let early = Early::new(kept, &arguments.files);
        let view = cx.new(|cx| Workspace::new(arguments, store.preferences(), Some(store), None, early, window, cx));
        workspace = Some(view.clone());
        gpui_kit::base::Root::new(view, window, cx)
    });
    let mut bench = Bench {
        folder,
        workspace: workspace.unwrap(),
        cx,
    };
    bench.settle();
    bench
}

struct Ready;
impl gpui_kit::Global for Ready {}

impl Bench<'_> {
    /// Long enough for the session to be written.
    fn settle(&mut self) {
        self.cx.run_until_parked();
        self.cx.executor().advance_clock(std::time::Duration::from_secs(3));
        self.cx.run_until_parked();
    }

    fn keys(&mut self, keys: &str) {
        self.cx.simulate_keystrokes(keys);
        self.cx.run_until_parked();
    }

    fn command(&mut self, command: Command) {
        let workspace = self.workspace.clone();
        self.cx
            .update(|window, cx| workspace.update(cx, |workspace, cx| workspace.run(command, window, cx)));
        self.cx.run_until_parked();
    }

    fn write(&mut self, text: &str) {
        self.cx.simulate_input(text);
        self.cx.run_until_parked();
    }

    fn path(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    fn texts(&mut self) -> Vec<String> {
        self.workspace.read_with(self.cx, |workspace, cx| {
            let editors = workspace.documents.iter().filter_map(|document| document.editor());
            editors.map(|editor| editor.read(cx).text().to_string()).collect()
        })
    }

    fn asks(&mut self) -> bool {
        self.workspace
            .read_with(self.cx, |workspace, _| workspace.dialog.is_some())
    }

    fn is_modified(&mut self) -> bool {
        self.workspace
            .read_with(self.cx, |workspace, cx| workspace.active().unwrap().is_modified(cx))
    }

    fn closes(&mut self) -> bool {
        let workspace = self.workspace.clone();
        self.cx
            .update(|window, cx| workspace.update(cx, |workspace, cx| workspace.may_close(window, cx)))
    }

    /// As after an installation.
    fn go_on_elsewhere(&mut self) {
        let workspace = self.workspace.clone();
        self.cx.update(|window, cx| {
            workspace.update(cx, |workspace, cx| {
                workspace.go_on_with("never-started".into(), window, cx);
            });
        });
        self.cx.run_until_parked();
    }

    fn forget(&mut self, on: bool) {
        self.workspace
            .update(self.cx, |workspace, cx| workspace.set_forget(on, cx));
        self.settle();
    }
}

#[gpui_kit::test]
fn ctrl_s_writes_at_once_and_asks_nothing(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("a.txt"), "one\r\ntwo\r\n").unwrap();
    let mut bench = start(folder, &["a.txt"], cx);
    assert_eq!(bench.texts(), ["one\ntwo\n"]);
    bench.write("X");
    assert!(bench.is_modified());
    bench.keys("ctrl-s");
    assert!(!bench.asks() && !bench.is_modified());
    assert_eq!(fs::read(bench.path("a.txt")).unwrap(), b"Xone\r\ntwo\r\n");
}

#[gpui_kit::test]
fn a_file_changed_elsewhere_is_never_overwritten_without_a_question(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("a.txt"), "mine").unwrap();
    let mut bench = start(folder, &["a.txt"], cx);
    bench.write("X");
    fs::write(bench.path("a.txt"), "theirs, longer").unwrap();
    bench.keys("ctrl-s");
    assert!(bench.asks());
    assert_eq!(fs::read(bench.path("a.txt")).unwrap(), b"theirs, longer");
    // Escape changes nothing.
    bench.keys("escape");
    assert!(!bench.asks() && bench.is_modified());
    assert_eq!(fs::read(bench.path("a.txt")).unwrap(), b"theirs, longer");
    // "Keep mine" is the second choice.
    bench.keys("ctrl-s");
    bench.keys("right enter");
    assert_eq!(fs::read(bench.path("a.txt")).unwrap(), b"Xmine");
    assert!(!bench.is_modified());
}

#[gpui_kit::test]
fn a_new_name_does_not_overwrite_a_file_that_came_meanwhile(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut bench = start(folder, &["new.md"], cx);
    bench.write("mine");
    fs::write(bench.path("new.md"), "theirs").unwrap();
    bench.keys("ctrl-s");
    assert!(bench.asks());
    assert_eq!(fs::read(bench.path("new.md")).unwrap(), b"theirs");
}

#[gpui_kit::test]
fn a_character_the_encoding_lacks_stops_the_save(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("old.txt"), b"caf\xE9").unwrap();
    let mut bench = start(folder, &["old.txt"], cx);
    assert_eq!(bench.texts(), ["café"]);
    bench.write("→");
    bench.keys("ctrl-s");
    assert!(bench.asks());
    assert_eq!(fs::read(bench.path("old.txt")).unwrap(), b"caf\xE9");
    bench.keys("enter");
    assert_eq!(fs::read_to_string(bench.path("old.txt")).unwrap(), "→café");
}

#[gpui_kit::test]
fn tabs_come_back_with_the_texts_that_were_never_saved(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("a.md"), "# a").unwrap();
    let mut bench = start(folder, &["a.md"], cx);
    bench.keys("ctrl-shift-m ctrl-n");
    bench.write("draft");
    assert!(bench.closes());
    let Bench { folder, .. } = bench;
    let mut bench = start(folder, &[], cx);
    assert_eq!(bench.texts(), ["# a", "draft"]);
    assert!(bench.is_modified());
    let view = bench.workspace.read_with(bench.cx, |it, _| it.documents[0].view);
    assert_eq!(view, View::Side);
}

#[gpui_kit::test]
fn nothing_is_kept_when_the_user_does_not_want_it(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("a.md"), "a").unwrap();
    let mut bench = start(folder, &["a.md"], cx);
    bench.keys("ctrl-n");
    bench.write("secret draft");
    bench.settle();
    bench.forget(true);
    bench.write("more secret");
    bench.settle();
    assert!(bench.closes(), "a text without a file does not hold the window");
    let mut left = String::new();
    for entry in fs::read_dir(bench.path("store")).unwrap() {
        left += &fs::read_to_string(entry.unwrap().path()).unwrap_or_default();
    }
    assert!(!left.contains("secret") && !left.contains("a.md"), "{left}");
    let Bench { folder, .. } = bench;
    let mut bench = start(folder, &[], cx);
    assert_eq!(bench.texts(), [""]);
}

#[gpui_kit::test]
fn a_changed_file_holds_the_window_when_nothing_is_kept(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("a.md"), "a").unwrap();
    let mut bench = start(folder, &["a.md"], cx);
    bench.forget(true);
    bench.write("X");
    assert!(!bench.closes());
    assert!(bench.asks());
}

fn start_saving_itself<'a>(name: &str, text: &[u8], cx: &'a mut TestAppContext) -> Bench<'a> {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join(name), text).unwrap();
    let bench = start(folder, &[name], cx);
    bench
        .workspace
        .update(bench.cx, |workspace, cx| workspace.set_auto_save(true, cx));
    bench
}

#[gpui_kit::test]
fn a_file_saves_itself_after_a_pause(cx: &mut TestAppContext) {
    let mut bench = start_saving_itself("a.md", b"a", cx);
    bench.write("X");
    assert_eq!(fs::read(bench.path("a.md")).unwrap(), b"a", "not at each key");
    bench.settle();
    assert_eq!(fs::read(bench.path("a.md")).unwrap(), b"Xa");
    assert!(!bench.is_modified());
    // And again, after the task has ended.
    bench.write("Y");
    bench.settle();
    assert_eq!(fs::read(bench.path("a.md")).unwrap(), b"XYa");
    bench.keys("ctrl-z ctrl-z");
    assert_eq!(bench.texts(), ["a"], "saving does not cut the undo");
}

#[gpui_kit::test]
fn typing_without_a_pause_is_saved_too(cx: &mut TestAppContext) {
    let mut bench = start_saving_itself("a.md", b"", cx);
    for _ in 0..30 {
        bench.write("x");
        bench.cx.executor().advance_clock(std::time::Duration::from_millis(500));
        bench.cx.run_until_parked();
    }
    assert!(fs::read(bench.path("a.md")).unwrap().len() >= 10);
}

#[gpui_kit::test]
fn saving_itself_never_overwrites_another_program(cx: &mut TestAppContext) {
    let mut bench = start_saving_itself("a.md", b"a", cx);
    fs::write(bench.path("a.md"), "of somebody else").unwrap();
    bench.write("X");
    bench.settle();
    assert_eq!(fs::read(bench.path("a.md")).unwrap(), b"of somebody else");
    assert!(bench.is_modified() && !bench.asks(), "nobody is stopped while typing");
    // The choice is there for who wants it.
    bench.keys("ctrl-s");
    assert!(bench.asks());
}

#[gpui_kit::test]
fn a_character_that_cannot_be_saved_leaves_the_file_whole(cx: &mut TestAppContext) {
    let mut bench = start_saving_itself("a.txt", b"caf\xe9", cx);
    bench.write("\u{65e5}");
    bench.settle();
    assert_eq!(fs::read(bench.path("a.txt")).unwrap(), b"caf\xe9");
    assert!(bench.is_modified());
    // Then closing the tab asks, as without automatic saving.
    bench.keys("ctrl-w");
    assert!(bench.asks());
}

#[gpui_kit::test]
fn closing_saves_the_file_even_when_no_tab_is_kept(cx: &mut TestAppContext) {
    let mut bench = start_saving_itself("a.md", b"a", cx);
    bench.forget(true);
    bench.write("X");
    assert!(!bench.closes(), "it waits for the disk");
    bench.cx.run_until_parked();
    assert_eq!(fs::read(bench.path("a.md")).unwrap(), b"Xa");
    assert!(!bench.asks());
    assert!(bench.closes());
}

#[gpui_kit::test]
fn a_shutdown_saves_the_file_and_the_kept_tab_knows(cx: &mut TestAppContext) {
    let mut bench = start_saving_itself("a.md", b"a", cx);
    bench.write("X");
    let workspace = bench.workspace.clone();
    workspace.update(bench.cx, |workspace, cx| workspace.keep_all(cx));
    assert_eq!(fs::read(bench.path("a.md")).unwrap(), b"Xa");
    let Bench { folder, .. } = bench;
    let mut bench = start(folder, &[], cx);
    assert_eq!(bench.texts(), ["Xa"]);
    assert!(!bench.is_modified());
}

/// As the first start of a new user.
fn start_new(cx: &mut TestAppContext) -> Bench<'_> {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::at(folder.path().join("store"));
    store.save_preferences(&Preferences::default()).unwrap();
    start(folder, &[], cx)
}

impl Bench<'_> {
    fn drafts(&self) -> Vec<(String, String)> {
        let found = files::drafts(&self.path("store/drafts")).into_iter().map(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, fs::read_to_string(path).unwrap())
        });
        let mut found: Vec<_> = found.collect();
        found.sort();
        found
    }

    fn recent(&mut self) -> Vec<String> {
        self.workspace.read_with(self.cx, |workspace, _| {
            let names = workspace.recent.iter().filter_map(|path| path.file_name());
            names.map(|name| name.to_string_lossy().into_owned()).collect()
        })
    }
}

fn draft(name: &str, text: &str) -> (String, String) {
    (name.into(), text.into())
}

#[gpui_kit::test]
fn a_new_text_goes_to_the_drafts_and_is_found_again(cx: &mut TestAppContext) {
    let mut bench = start_new(cx);
    bench.write("shop");
    bench.settle();
    bench.write("ping");
    bench.settle();
    assert_eq!(bench.drafts(), [draft("shopping.txt", "shopping")]);
    assert_eq!(bench.recent(), ["shopping.txt"]);
    assert!(!bench.is_modified());
    assert!(bench.closes(), "nothing is left to ask");
    let Bench { folder, .. } = bench;
    let mut bench = start(folder, &[], cx);
    assert_eq!(bench.texts(), [""], "the tabs are not kept");
    assert_eq!(bench.recent(), ["shopping.txt"]);
    let workspace = bench.workspace.clone();
    bench.cx.update(|window, cx| {
        workspace.update(cx, |workspace, cx| workspace.run(Command::OpenRecent(0), window, cx));
    });
    bench.settle();
    assert_eq!(bench.texts(), ["shopping"]);
    bench.keys("end");
    bench.write("!");
    bench.settle();
    assert_eq!(bench.drafts(), [draft("shopping!.txt", "shopping!")]);
}

#[gpui_kit::test]
fn closing_at_once_keeps_a_new_text(cx: &mut TestAppContext) {
    let mut bench = start_new(cx);
    bench.write("in a hurry");
    assert!(!bench.closes(), "it waits for the disk");
    bench.cx.run_until_parked();
    assert!(bench.closes() && !bench.asks());
    assert_eq!(bench.drafts(), [draft("in a hurry.txt", "in a hurry")]);
}

#[gpui_kit::test]
fn closing_the_tab_keeps_a_new_text_without_a_question(cx: &mut TestAppContext) {
    let mut bench = start_new(cx);
    bench.write("one");
    bench.keys("ctrl-w");
    bench.settle();
    assert!(!bench.asks());
    assert_eq!(bench.texts(), [""]);
    assert_eq!(bench.drafts(), [draft("one.txt", "one")]);
}

#[gpui_kit::test]
fn a_shutdown_keeps_a_new_text(cx: &mut TestAppContext) {
    let mut bench = start_new(cx);
    bench.write("one");
    let workspace = bench.workspace.clone();
    workspace.update(bench.cx, |workspace, cx| workspace.keep_all(cx));
    assert_eq!(bench.drafts(), [draft("one.txt", "one")]);
}

#[gpui_kit::test]
fn saving_a_draft_asks_for_a_place_and_moves_it(cx: &mut TestAppContext) {
    let mut bench = start_new(cx);
    bench.write("one");
    bench.settle();
    bench.keys("ctrl-s");
    let place = bench.path("mine.txt");
    let chosen = place.clone();
    bench.cx.simulate_new_path_selection(move |_| Some(chosen));
    bench.settle();
    assert_eq!(fs::read(&place).unwrap(), b"one");
    assert!(bench.drafts().is_empty());
    assert_eq!(bench.recent(), ["mine.txt"]);
    // From now on, a file like the others.
    bench.write("!");
    bench.settle();
    assert_eq!(fs::read(&place).unwrap(), b"one!");
    assert!(bench.drafts().is_empty());
}

#[gpui_kit::test]
fn an_emptied_draft_goes_with_its_tab(cx: &mut TestAppContext) {
    let mut bench = start_new(cx);
    bench.write("one");
    bench.settle();
    bench.keys("ctrl-a backspace ctrl-w");
    bench.settle();
    assert!(!bench.asks());
    assert_eq!(fs::read_dir(bench.path("store/drafts")).unwrap().count(), 0);
    assert!(bench.recent().is_empty());
}

#[gpui_kit::test]
fn a_new_text_that_cannot_be_written_holds_the_window(cx: &mut TestAppContext) {
    let mut bench = start_new(cx);
    // A file where the folder should be.
    fs::write(bench.path("store/drafts"), "").unwrap();
    bench.write("one");
    assert!(!bench.closes());
    bench.settle();
    assert!(!bench.closes());
    assert!(bench.asks());
}

impl Bench<'_> {
    fn notice(&mut self) -> Option<Notice> {
        self.workspace.read_with(self.cx, |workspace, cx| workspace.notice(cx))
    }

    fn press(&mut self, selector: &'static str) {
        let place = self.cx.debug_bounds(selector).expect(selector).center();
        self.cx.simulate_click(place, Default::default());
        self.cx.run_until_parked();
    }

    fn look_at_files(&mut self) {
        let workspace = self.workspace.clone();
        self.cx
            .update(|window, cx| workspace.update(cx, |workspace, cx| workspace.look_at_files(window, cx)));
        self.cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn a_draft_says_that_it_has_no_place(cx: &mut TestAppContext) {
    let mut bench = start_new(cx);
    assert_eq!(bench.notice(), None, "nothing is written yet");
    bench.write("one");
    bench.settle();
    assert_eq!(bench.notice(), Some(Notice::Draft));
    // Save as, from the strip.
    bench.press("notice-0");
    let place = bench.path("mine.txt");
    bench.cx.simulate_new_path_selection(move |_| Some(place));
    bench.settle();
    assert_eq!(bench.notice(), None);
    bench.keys("ctrl-n");
    bench.write("two");
    bench.settle();
    bench.press("notice-1");
    assert_eq!(bench.notice(), None, "put away");
    bench.write(" and more");
    bench.settle();
    assert_eq!(bench.notice(), None, "and it stays away");
}

#[gpui_kit::test]
fn a_text_that_nothing_keeps_says_so(cx: &mut TestAppContext) {
    let mut bench = start(tempfile::tempdir().unwrap(), &[], cx);
    bench.write("one");
    assert_eq!(bench.notice(), Some(Notice::Kept));
    bench.forget(true);
    assert_eq!(bench.notice(), Some(Notice::Lost));
    bench.settle();
    // The button of the strip turns automatic saving on.
    bench.press("notice-1");
    bench.settle();
    assert_eq!(bench.notice(), Some(Notice::Draft));
    assert_eq!(bench.drafts(), [draft("one.txt", "one")]);
}

#[gpui_kit::test]
fn a_file_that_could_not_be_saved_says_why(cx: &mut TestAppContext) {
    let mut bench = start_saving_itself("a.md", b"a", cx);
    fs::write(bench.path("a.md"), "of somebody else").unwrap();
    bench.write("X");
    bench.settle();
    assert_eq!(bench.notice(), Some(Notice::Refused(Refusal::Changed)));
    // Keep mine.
    bench.press("notice-0");
    bench.keys("right enter");
    bench.settle();
    assert_eq!(fs::read(bench.path("a.md")).unwrap(), b"Xa");
    assert_eq!(bench.notice(), None);
}

#[gpui_kit::test]
fn a_file_that_goes_and_comes_back(cx: &mut TestAppContext) {
    let mut bench = start_saving_itself("a.md", b"a", cx);
    fs::rename(bench.path("a.md"), bench.path("away.md")).unwrap();
    bench.look_at_files();
    assert_eq!(bench.notice(), Some(Notice::Refused(Refusal::Gone)));
    bench.write("X");
    bench.settle();
    assert_eq!(bench.notice(), Some(Notice::Refused(Refusal::Gone)));
    assert!(!bench.path("a.md").exists(), "nobody asked for a new one");
    // As a drive that was away.
    fs::rename(bench.path("away.md"), bench.path("a.md")).unwrap();
    bench.look_at_files();
    bench.settle();
    assert_eq!(bench.notice(), None);
    assert_eq!(fs::read(bench.path("a.md")).unwrap(), b"Xa");
}

#[gpui_kit::test]
fn a_draft_that_cannot_be_written_is_tried_again(cx: &mut TestAppContext) {
    let mut bench = start_new(cx);
    fs::write(bench.path("store/drafts"), "").unwrap();
    bench.write("one");
    bench.settle();
    assert_eq!(bench.notice(), Some(Notice::Refused(Refusal::Disk)));
    fs::remove_file(bench.path("store/drafts")).unwrap();
    bench.cx.executor().advance_clock(std::time::Duration::from_secs(25));
    bench.settle();
    assert_eq!(bench.notice(), Some(Notice::Draft));
    assert_eq!(bench.drafts(), [draft("one.txt", "one")]);
}

#[gpui_kit::test]
fn a_shutdown_saves_nothing_when_the_button_is_off(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("a.md"), "a").unwrap();
    let mut bench = start(folder, &["a.md"], cx);
    bench.write("X");
    let workspace = bench.workspace.clone();
    workspace.update(bench.cx, |workspace, cx| workspace.keep_all(cx));
    assert_eq!(fs::read(bench.path("a.md")).unwrap(), b"a");
}

#[gpui_kit::test]
fn closing_a_changed_tab_asks_and_escape_keeps_it(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("a.md"), "a").unwrap();
    let mut bench = start(folder, &["a.md"], cx);
    bench.write("X");
    bench.keys("ctrl-w escape");
    assert_eq!(bench.texts(), ["Xa"]);
    bench.keys("ctrl-w enter");
    assert_eq!(fs::read(bench.path("a.md")).unwrap(), b"Xa");
    // Never without a tab.
    assert_eq!(bench.texts(), [""]);
}

#[test]
fn the_text_size_of_a_new_user_is_readable() {
    assert!((12.0..=18.0).contains(&Preferences::default().text_size));
}

#[gpui_kit::test]
fn a_mixed_line_ending_stays_whole(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("a.txt"), "one\r\ntwo\nthree\n").unwrap();
    let mut bench = start(folder, &["a.txt"], cx);
    bench.keys("end");
    bench.write("X");
    bench.keys("ctrl-s");
    assert_eq!(fs::read(bench.path("a.txt")).unwrap(), b"oneX\r\ntwo\nthree\n");
}

#[gpui_kit::test]
fn another_encoding_during_a_save_is_still_to_be_saved(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("a.txt"), "one\n").unwrap();
    let mut bench = start(folder, &["a.txt"], cx);
    bench.write("X");
    let workspace = bench.workspace.clone();
    bench.cx.update(|window, cx| {
        workspace.update(cx, |workspace, cx| {
            workspace.save(workspace.active, false, window, cx);
            workspace.run(Command::SaveIn(files::Encoding::Utf16Le), window, cx);
        });
    });
    bench.cx.run_until_parked();
    assert_eq!(fs::read(bench.path("a.txt")).unwrap(), b"Xone\n");
    assert!(bench.is_modified());
}

#[gpui_kit::test]
fn the_window_waits_for_a_save(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut bench = start(folder, &[], cx);
    bench.forget(true);
    bench.write("precious");
    let path = bench.path("new.txt");
    bench.keys("ctrl-s");
    let chosen = path.clone();
    bench.cx.simulate_new_path_selection(move |_| Some(chosen));
    let workspace = bench.workspace.clone();
    let is_saving =
        |cx: &VisualTestContext| workspace.read_with(cx, |workspace, _| workspace.active().unwrap().is_saving);
    while !is_saving(bench.cx) {
        assert!(bench.cx.executor().tick(), "the save never starts");
    }
    assert!(!bench.closes() && !bench.asks());
    bench.settle();
    assert_eq!(fs::read(&path).unwrap(), b"precious");
    // And then goes by itself.
    assert!(bench.cx.windows().is_empty());
}

#[gpui_kit::test]
fn a_text_written_before_the_last_tabs_are_back_is_kept(cx: &mut TestAppContext) {
    for closes in [true, false] {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("a.md"), "a").unwrap();
        let Bench { folder, .. } = start(folder, &["a.md"], cx);
        let store = Store::at(folder.path().join("store"));
        let own = store.clone();
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| {
                let arguments = Arguments {
                    measure: true,
                    ..Default::default()
                };
                let early = Early::new(Some(store.clone()), &[]);
                let mut workspace =
                    Workspace::new(arguments, store.preferences(), Some(store), None, early, window, cx);
                assert!(workspace.is_restoring);
                workspace.run(Command::New, window, cx);
                workspace.editor().unwrap().update(cx, |editor, cx| {
                    editor.replace_all_text(buffer::Rope::from_str("typed early"), cx);
                });
                // The window, then the end of the program.
                for _ in 0..if closes { 2 } else { 0 } {
                    assert!(workspace.may_close(window, cx));
                }
                workspace
            });
            gpui_kit::base::Root::new(view, window, cx)
        });
        if !closes {
            cx.run_until_parked();
            cx.executor().advance_clock(std::time::Duration::from_secs(3));
            cx.run_until_parked();
        }
        let tabs = own.session().unwrap().tabs.into_iter();
        let mut texts: Vec<_> = tabs.map(|tab| tab.text).collect();
        texts.sort();
        assert_eq!(texts, [None, Some("typed early".to_owned())]);
    }
}

#[gpui_kit::test]
fn no_name_of_a_file_comes_after_the_button(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut bench = start(folder, &[], cx);
    let path = bench.path("private.md");
    bench.workspace.update(bench.cx, |workspace, cx| {
        workspace.note_recent(vec![path], cx);
        workspace.set_forget(true, cx);
    });
    bench.settle();
    assert!(!bench.path("store/recent.json").exists());
}

#[gpui_kit::test]
fn who_writes_without_a_pause_is_kept_too(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut bench = start(folder, &[], cx);
    // Longer than the longest pause between two writes, which a slow disk brings.
    for _ in 0..60 {
        bench.write("x");
        bench.cx.executor().advance_clock(std::time::Duration::from_millis(300));
        bench.cx.run_until_parked();
    }
    let kept = fs::read_to_string(bench.path("store/session.json")).unwrap();
    assert!(kept.contains("xxxxxxxxxx"), "{kept}");
}

#[gpui_kit::test]
fn a_new_name_and_utf_8_ask_once(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("a.txt"), b"caf\xE9").unwrap();
    let mut bench = start(folder, &["a.txt"], cx);
    bench.write("→");
    bench.keys("ctrl-shift-s");
    let path = bench.path("b.txt");
    let chosen = path.clone();
    bench.cx.simulate_new_path_selection(move |_| Some(chosen));
    bench.cx.run_until_parked();
    assert!(bench.asks());
    bench.keys("enter");
    assert!(!bench.asks());
    assert_eq!(fs::read_to_string(&path).unwrap(), "→café");
}

#[gpui_kit::test]
fn another_program_goes_on_with_the_kept_tabs(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut bench = start(folder, &[], cx);
    bench.write("draft");
    bench.go_on_elsewhere();
    assert!(bench.cx.windows().is_empty());
    let kept = fs::read_to_string(bench.path("store/session.json")).unwrap();
    assert!(kept.contains("draft"), "{kept}");
}

#[gpui_kit::test]
fn another_program_does_not_lose_a_text_that_nobody_keeps(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let mut bench = start(folder, &[], cx);
    bench.forget(true);
    bench.write("draft");
    bench.go_on_elsewhere();
    assert!(bench.asks());
    // To stay is to stay: the next close is an ordinary one.
    bench.keys("enter");
    assert!(!bench.asks() && !bench.cx.windows().is_empty());
    assert_eq!(bench.texts(), ["draft"]);
    assert!(bench.closes());
}

/// A file whose preview is alone in the window.
fn previewed<'a>(text: &str, cx: &'a mut TestAppContext) -> Bench<'a> {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("a.md"), text).unwrap();
    let mut bench = start(folder, &["a.md"], cx);
    bench.keys("ctrl-shift-m ctrl-shift-m");
    bench.settle();
    bench
}

impl Bench<'_> {
    fn write_at(&mut self, line: usize, caret: preview::Caret) {
        let shown = self.workspace.read_with(self.cx, |workspace, _| {
            workspace.active().unwrap().preview.clone().expect("a preview")
        });
        shown.update(self.cx, |preview, cx| preview.write_at(line, caret, cx));
        self.settle();
    }

    fn is_written(&mut self) -> bool {
        self.workspace
            .read_with(self.cx, |workspace, _| workspace.part.is_some())
    }
}

#[gpui_kit::test]
fn a_block_is_written_in_the_preview(cx: &mut TestAppContext) {
    use preview::Caret;

    let mut bench = previewed("# Title\n\none\ntwo\n\nlast\n", cx);
    bench.write_at(2, Caret::End);
    bench.write("!");
    // In the text at once, and saved like any other letter.
    assert_eq!(bench.texts(), ["# Title\n\none\ntwo!\n\nlast\n"]);
    bench.keys("ctrl-s");
    assert_eq!(
        fs::read_to_string(bench.path("a.md")).unwrap(),
        "# Title\n\none\ntwo!\n\nlast\n"
    );
    // More lines, then down into the next block, whose number is another now.
    bench.keys("enter");
    bench.write("three");
    bench.keys("down");
    bench.settle();
    assert!(bench.is_written());
    bench.write("The ");
    assert_eq!(bench.texts(), ["# Title\n\none\ntwo!\nthree\n\nThe last\n"]);
    bench.keys("escape");
    assert!(!bench.is_written());

    // A new block at the end, which leaves nothing behind when it is emptied.
    bench.write_at(99, Caret::Start);
    bench.write("n");
    assert_eq!(bench.texts(), ["# Title\n\none\ntwo!\nthree\n\nThe last\n\nn"]);
    bench.keys("backspace");
    assert_eq!(bench.texts(), ["# Title\n\none\ntwo!\nthree\n\nThe last\n"]);
}

#[gpui_kit::test]
fn a_change_from_elsewhere_ends_the_writing_in_the_preview(cx: &mut TestAppContext) {
    let mut bench = previewed("one\n\ntwo\n", cx);
    bench.write_at(2, preview::Caret::End);
    bench.write("2");
    let editor = bench
        .workspace
        .read_with(bench.cx, |workspace, _| workspace.editor().unwrap());
    editor.update(bench.cx, |editor, cx| {
        editor.set_caret_offset(0, cx);
        editor.replace_part(0..3, "1", cx);
    });
    bench.settle();
    assert!(!bench.is_written());
    assert_eq!(bench.texts(), ["1\n\ntwo2\n"]);
}

#[gpui_kit::test]
fn the_box_of_a_task_is_checked(cx: &mut TestAppContext) {
    let mut bench = previewed("- [ ] a [x]\n- [X] b\n", cx);
    let workspace = bench.workspace.clone();
    workspace.update(bench.cx, |workspace, cx| {
        let id = workspace.active;
        workspace.check_task(id, 0, cx);
        workspace.check_task(id, 1, cx);
        workspace.check_task(id, 9, cx);
    });
    assert_eq!(bench.texts(), ["- [x] a [x]\n- [ ] b\n"]);
}

#[gpui_kit::test]
fn the_preview_goes_to_another_side(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("a.md"), "one").unwrap();
    let mut bench = start(folder, &["a.md"], cx);
    bench.keys("ctrl-shift-m");
    bench.settle();
    let side = |bench: &mut Bench| bench.workspace.read_with(bench.cx, |workspace, cx| workspace.side(cx));
    let handle = bench.cx.debug_bounds("move-preview").expect("a handle").center();
    let size = bench.cx.update(|window, _| window.viewport_size());
    let none = gpui_kit::Modifiers::none();
    let left = gpui_kit::MouseButton::Left;
    bench.cx.simulate_mouse_down(handle, left, none);
    let below = gpui_kit::point(size.width * 0.5, size.height * 0.9);
    bench.cx.simulate_mouse_move(below, left, none);
    bench.cx.simulate_mouse_move(below, left, none);
    let landing = bench.workspace.read_with(bench.cx, |workspace, _| workspace.landing);
    assert_eq!(landing, Some(files::Side::Below));
    bench.cx.simulate_mouse_up(below, left, none);
    bench.settle();
    assert_eq!(side(&mut bench), files::Side::Below);
    let moved = bench.cx.debug_bounds("move-preview").unwrap().center();
    assert!(moved.y > size.height * 0.4 && moved.x > size.width * 0.4);
}

#[gpui_kit::test]
fn many_files_open_in_their_order(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    let names: Vec<String> = (0..150).map(|index| format!("f{index}.txt")).collect();
    for name in &names {
        fs::write(folder.path().join(name), name).unwrap();
    }
    let mut given: Vec<&str> = names.iter().map(String::as_str).collect();
    // Twice the same, and one that is not there yet.
    given.extend(["f3.txt", "new.txt"]);
    let mut bench = start(folder, &given, cx);
    bench.settle();
    let mut texts = names.clone();
    // Beside the active tab, which was the fourth one by then.
    texts.insert(4, String::new());
    assert_eq!(bench.texts(), texts);
    let title = bench
        .workspace
        .read_with(bench.cx, |workspace, cx| workspace.active().unwrap().title(cx));
    assert_eq!(title, "new.txt");
}

#[gpui_kit::test]
fn a_drawio_file_opens_as_its_drawing(cx: &mut TestAppContext) {
    use crate::document::View;
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("a.drawio"), crate::demo::DIAGRAM).unwrap();
    let mut bench = start(folder, &["a.drawio"], cx);
    let state = |bench: &mut Bench| {
        bench.settle();
        bench.workspace.read_with(bench.cx, |workspace, _| {
            let document = workspace.active().unwrap();
            (document.view, document.diagram.is_some(), document.preview.is_some())
        })
    };
    assert_eq!(state(&mut bench), (View::Preview, true, false));
    // Dark as the program, until the moon is clicked. It is for this tab only.
    let is_light = |bench: &mut Bench| {
        bench.workspace.read_with(bench.cx, |workspace, _| {
            assert!(workspace.preferences.openings.is_empty());
            workspace.active().unwrap().light == Some(true)
        })
    };
    assert!(!is_light(&mut bench));
    let moon = bench.cx.debug_bounds("moon").unwrap().center();
    bench.cx.simulate_click(moon, gpui_kit::Modifiers::none());
    assert!(is_light(&mut bench));
    // Its keyboard moves the drawing, and never writes in the text.
    bench.keys("right x");
    assert_eq!(bench.texts(), [crate::demo::DIAGRAM]);
    bench.keys("ctrl-shift-m");
    assert_eq!(state(&mut bench).0, View::Text);
    bench.keys("ctrl-shift-m");
    assert_eq!(state(&mut bench), (View::Side, true, false));
}

#[gpui_kit::test]
fn a_pdf_file_opens_as_its_pages(cx: &mut TestAppContext) {
    use crate::document::View;
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("a.pdf"), crate::demo::PDF).unwrap();
    let mut bench = start(folder, &["a.pdf"], cx);
    bench.settle();
    let state = |bench: &mut Bench| {
        bench.workspace.read_with(bench.cx, |workspace, _| {
            let document = workspace.active().unwrap();
            (document.view, document.pages.is_some(), document.light)
        })
    };
    assert_eq!(state(&mut bench), (View::Preview, true, None));
    let moon = bench.cx.debug_bounds("moon").unwrap().center();
    bench.cx.simulate_click(moon, gpui_kit::Modifiers::none());
    assert_eq!(state(&mut bench), (View::Preview, true, Some(true)));
}

#[gpui_kit::test]
fn the_button_of_the_updates_turns_them_on_and_off(cx: &mut TestAppContext) {
    let mut bench = start(tempfile::tempdir().unwrap(), &[], cx);
    bench.settle();
    let is_on = |bench: &mut Bench| {
        bench
            .workspace
            .read_with(bench.cx, |workspace, _| workspace.preferences.automatic_updates)
    };
    // Off first: nothing may ask GitHub in a test.
    let was_on = is_on(&mut bench);
    if was_on {
        bench.workspace.update_in(bench.cx, |workspace, window, cx| {
            workspace.ask_about_update(window, cx);
        });
        bench.keys("down down enter");
    }
    assert!(was_on && !is_on(&mut bench));
    bench.write("a");
    assert_eq!(bench.texts(), ["a"]);
}

#[gpui_kit::test]
fn a_json_file_is_a_table(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("a.json"), "[{\"a\": 1}, {\"a\": 2}]").unwrap();
    let mut bench = start(folder, &["a.json"], cx);
    let state = |bench: &mut Bench| {
        bench.settle();
        bench.workspace.read_with(bench.cx, |workspace, _| {
            let document = workspace.active().unwrap();
            (document.view, document.table.is_some(), document.preview.is_some())
        })
    };
    use crate::document::View;
    bench.keys("ctrl-shift-m");
    assert_eq!(state(&mut bench), (View::Side, true, false));
    bench.keys("ctrl-shift-m");
    assert_eq!(state(&mut bench), (View::Preview, true, false));
    // Said to be another language, it has a page.
    let language = syntax::Language::named("Markdown").unwrap();
    bench.workspace.update_in(bench.cx, |workspace, window, cx| {
        workspace.run(Command::Speak(language), window, cx);
    });
    assert_eq!(state(&mut bench), (View::Preview, true, true));
    bench.keys("ctrl-shift-m");
    assert_eq!(state(&mut bench).0, View::Text);
    bench.write("x");
    assert_eq!(bench.texts(), ["x[{\"a\": 1}, {\"a\": 2}]"]);
}

#[gpui_kit::test]
fn beside_the_text_the_block_keeps_the_keyboard(cx: &mut TestAppContext) {
    let mut bench = previewed("one\n\ntwo\n", cx);
    bench.cx.update(|window, _| window.activate_window());
    // Back to the text, then side by side.
    bench.keys("ctrl-shift-m ctrl-shift-m");
    bench.settle();
    bench.write_at(2, preview::Caret::End);
    bench.cx.write_to_clipboard(ClipboardItem::new_string("+".into()));
    // As the menu does, which had the keyboard meanwhile.
    bench.workspace.update_in(bench.cx, |workspace, window, cx| {
        workspace.run(Command::Paste, window, cx);
    });
    bench.write("a");
    bench.keys("ctrl-v");
    assert_eq!(bench.texts(), ["one\n\ntwo+a+\n"]);
    assert!(bench.is_written());
    // The text beside it takes the keyboard: the block is done.
    let editor = bench
        .workspace
        .read_with(bench.cx, |workspace, _| workspace.editor().unwrap());
    bench.cx.update(|window, cx| window.focus(&editor.focus_handle(cx), cx));
    bench.settle();
    assert!(!bench.is_written());
    bench.keys("ctrl-home ctrl-v");
    assert_eq!(bench.texts(), ["+one\n\ntwo+a+\n"]);
}

#[gpui_kit::test]
fn a_picture_opens_as_a_picture_and_its_bytes_are_near(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("a.png"), crate::demo::PICTURE).unwrap();
    let bench = start(folder, &["a.png"], cx);
    let Bench { workspace, cx, .. } = bench;
    let state = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |workspace, _| {
            let document = workspace.active().unwrap();
            (document.view, document.pages.is_some())
        })
    };
    assert_eq!(state(cx), (View::Preview, true));
    cx.simulate_keystrokes("ctrl-shift-m");
    assert_eq!(state(cx).0, View::Text);
    cx.simulate_keystrokes("ctrl-shift-m");
    assert_eq!(state(cx).0, View::Preview);
}

#[gpui_kit::test]
fn an_svg_is_a_text_with_its_drawing_beside(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    std::fs::write(folder.path().join("a.svg"), crate::demo::SVG).unwrap();
    let bench = start(folder, &["a.svg"], cx);
    let Bench { workspace, cx, .. } = bench;
    let state = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |workspace, _| {
            let document = workspace.active().unwrap();
            (document.view, document.pages.is_some(), document.preview.is_some())
        })
    };
    assert_eq!(state(cx), (View::Text, false, false));
    cx.simulate_keystrokes("ctrl-shift-m");
    assert_eq!(state(cx), (View::Side, true, false));
}

#[gpui_kit::test]
fn a_word_document_opens_as_its_pages(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    // By what it is, whatever its name says.
    std::fs::write(folder.path().join("a.bin"), crate::demo::DOCX).unwrap();
    let bench = start(folder, &["a.bin"], cx);
    let Bench { workspace, cx, .. } = bench;
    let state = |cx: &mut VisualTestContext| {
        workspace.read_with(cx, |workspace, _| {
            let document = workspace.active().unwrap();
            (document.view, document.docx.is_some(), document.pages.is_some())
        })
    };
    assert_eq!(state(cx), (View::Preview, true, false));
    cx.simulate_keystrokes("ctrl-shift-m");
    assert_eq!(state(cx).0, View::Text);
    cx.simulate_keystrokes("ctrl-shift-m");
    assert_eq!(state(cx).0, View::Preview);
}

/// Only with the language of the system: the other tests read texts at the same time.
#[gpui_kit::test]
fn the_chosen_language_is_kept(cx: &mut TestAppContext) {
    let system = win::i18n::Language::of_system();
    let mut bench = start(tempfile::tempdir().unwrap(), &[], cx);
    let store = Store::at(bench.path("store"));
    bench.command(Command::ShowTongues);
    assert!(
        bench
            .workspace
            .read_with(bench.cx, |workspace, _| workspace.menu.is_some())
    );
    bench.command(Command::Tongue(Some(system)));
    bench.settle();
    assert_eq!(store.preferences().language.as_deref(), Some(system.code()));
    bench.command(Command::Tongue(None));
    bench.settle();
    assert_eq!(store.preferences().language, None);
    assert!(
        bench
            .workspace
            .read_with(bench.cx, |workspace, _| workspace.menu.is_none())
    );
}

#[gpui_kit::test]
fn the_chosen_theme_is_kept(cx: &mut TestAppContext) {
    use ui_kit::theme::Theme;
    let mut bench = start(tempfile::tempdir().unwrap(), &[], cx);
    let store = Store::at(bench.path("store"));
    bench.command(Command::Theme(Theme::Light));
    bench.settle();
    assert_eq!(store.preferences().theme.as_deref(), Some("light"));
    bench.command(Command::Theme(Theme::Lucid));
    bench.settle();
    assert_eq!(store.preferences().theme.as_deref(), Some("lucid-text"));
    assert!(ui_kit::theme::is_dark());
    bench.command(Command::Material(Some(ui_kit::host::Material::Glass)));
    bench.settle();
    assert_eq!(store.preferences().material.as_deref(), Some("glass"));
    bench.command(Command::Material(None));
    bench.settle();
    assert_eq!(store.preferences().material, None);
}

impl Bench<'_> {
    fn click(&mut self, selector: &'static str) {
        let at = self
            .cx
            .debug_bounds(selector)
            .unwrap_or_else(|| panic!("no {selector}"));
        self.cx.simulate_click(at.center(), gpui_kit::Modifiers::none());
        self.cx.run_until_parked();
    }

    fn has_settings(&mut self) -> bool {
        self.workspace
            .read_with(self.cx, |workspace, _| workspace.settings.is_some())
    }

    fn view(&mut self) -> View {
        self.workspace
            .read_with(self.cx, |workspace, _| workspace.active().unwrap().view)
    }

    fn open(&mut self, name: &str) {
        let (workspace, path) = (self.workspace.clone(), self.path(name));
        self.cx
            .update(|window, cx| workspace.update(cx, |workspace, cx| workspace.open_files(vec![path], window, cx)));
        self.settle();
    }
}

#[gpui_kit::test]
fn each_kind_of_file_opens_as_the_user_chose(cx: &mut TestAppContext) {
    use crate::document::Kind;
    let folder = tempfile::tempdir().unwrap();
    for (name, bytes) in [
        ("a.md", b"# one".as_slice()),
        ("b.md", b"# two"),
        ("a.json", b"[{\"a\":1}]"),
        ("a.pdf", crate::demo::PDF),
        ("a.drawio", crate::demo::DIAGRAM.as_bytes()),
    ] {
        fs::write(folder.path().join(name), bytes).unwrap();
    }
    let mut bench = start(folder, &["a.md"], cx);
    let store = Store::at(bench.path("store"));
    assert_eq!(bench.view(), View::Text);
    bench.keys("ctrl-,");
    bench.click("page-Files");
    // Side by side, and below.
    bench.click("markdown-view-1");
    bench.click("markdown-side-2");
    bench.keys("escape");
    assert!(!bench.has_settings());
    // The one that is open stays as it is.
    assert_eq!(bench.view(), View::Text);
    bench.open("b.md");
    assert_eq!(bench.view(), View::Side);
    assert_eq!(
        bench.workspace.read_with(bench.cx, |workspace, cx| workspace.side(cx)),
        files::Side::Below
    );
    bench.open("a.json");
    assert_eq!(bench.view(), View::Text);

    // A PDF on white, always. A diagram as before.
    bench.command(Command::ShowSettings);
    bench.click("page-Files");
    let workspace = bench.workspace.clone();
    workspace.update(bench.cx, |workspace, cx| {
        workspace.change_opening(Kind::Pdf, cx, |opening| opening.light = Some(true));
    });
    bench.open("a.pdf");
    assert!(!bench.has_settings());
    let is_light = |bench: &mut Bench| {
        bench
            .workspace
            .read_with(bench.cx, |workspace, cx| workspace.is_light(workspace.active, cx))
    };
    assert!(is_light(&mut bench));
    bench.click("moon");
    assert!(!is_light(&mut bench));
    bench.open("a.drawio");
    assert!(!is_light(&mut bench));
    bench.settle();
    let kept = store.preferences().openings;
    assert_eq!(kept["pdf"].light, Some(true));
    assert_eq!(kept["markdown"].view, Some(View::Side));
}

#[gpui_kit::test]
fn a_kept_tab_comes_back_as_it_was_and_not_as_new_ones_open(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("a.md"), "# one").unwrap();
    let mut bench = start(folder, &["a.md"], cx);
    let workspace = bench.workspace.clone();
    workspace.update(bench.cx, |workspace, cx| {
        workspace.change_opening(crate::document::Kind::Markdown, cx, |opening| {
            opening.view = Some(View::Preview);
        });
    });
    bench.settle();
    assert!(bench.closes());
    let folder = bench.folder;
    let mut bench = start(folder, &[], cx);
    assert_eq!(bench.view(), View::Text);
}

#[gpui_kit::test]
fn an_extension_has_its_own_wrap_and_colours(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("a.log"), "one").unwrap();
    let mut bench = start(folder, &["a.log"], cx);
    let store = Store::at(bench.path("store"));
    let language = |bench: &mut Bench| {
        bench.workspace.read_with(bench.cx, |workspace, cx| {
            let editor = workspace.editor().unwrap();
            editor.read(cx).language().name().to_owned()
        })
    };
    let before = language(&mut bench);
    bench.keys("ctrl-,");
    bench.click("page-Files");
    let workspace = bench.workspace.clone();
    let ini = syntax::Language::named("INI").unwrap();
    bench.command(Command::SpeakAlways("log".to_owned(), Some(ini)));
    assert_eq!(language(&mut bench), "INI");
    assert!(bench.has_settings());
    workspace.update(bench.cx, |workspace, cx| {
        workspace.change_rule("log", cx, |rule| rule.wrap = Some(true));
    });
    // Alt+Z changes what decides about this file.
    bench.keys("escape alt-z");
    bench.settle();
    let kept = store.preferences();
    assert_eq!((kept.extensions["log"].wrap, kept.wrap), (Some(false), false));
    bench.command(Command::SpeakAlways("log".to_owned(), None));
    assert_eq!(language(&mut bench), before);
}

#[gpui_kit::test]
fn the_page_of_the_settings_changes_them_at_once(cx: &mut TestAppContext) {
    let mut bench = start(tempfile::tempdir().unwrap(), &[], cx);
    let store = Store::at(bench.path("store"));
    bench.write("text");
    bench.click("settings-button");
    assert!(bench.has_settings());
    // What is typed goes to the search, never to the text behind.
    let was_saving = store.preferences().auto_save;
    // This word is in the French and the English name.
    bench.write("automati");
    assert!(bench.cx.debug_bounds("wrap").is_none());
    bench.click("saves");
    bench.settle();
    assert_eq!(store.preferences().auto_save, !was_saving);
    bench.click("page-Writing");
    let was_forgetting = store.preferences().forget_tabs;
    bench.click("keeps");
    bench.click("wrap");
    bench.click("page-Look");
    bench.click("ink");
    bench.click("larger");
    bench.settle();
    let kept = store.preferences();
    assert_eq!((kept.wrap, kept.ink, kept.forget_tabs), (true, false, !was_forgetting));
    assert_eq!(kept.text_size, Preferences::default().text_size + 1.);
    // Ctrl+W closes the page and not the tab behind it.
    bench.keys("ctrl-w");
    assert!(!bench.has_settings());
    assert_eq!(bench.texts(), ["text"]);
}

#[gpui_kit::test]
fn a_setting_is_found_by_any_of_its_words(cx: &mut TestAppContext) {
    let mut bench = start(tempfile::tempdir().unwrap(), &[], cx);
    bench.keys("ctrl-,");
    let has = |bench: &mut Bench, name: &'static str| bench.cx.debug_bounds(name).is_some();
    // By what can be chosen, whatever the case, on a page that is not shown.
    bench.write("LUCID");
    assert!(has(&mut bench, "theme-0") && !has(&mut bench, "ink"));
    // The keyboard goes back to the search, and what is typed takes the place of the words.
    bench.keys("tab ctrl-f");
    bench.write("docx");
    assert!(has(&mut bench, "docx-light-0") && !has(&mut bench, "pdf-light-0") && !has(&mut bench, "theme-0"));
    // All the words count.
    bench.write(" zzzz");
    assert!(has(&mut bench, "no-setting") && !has(&mut bench, "docx-light-0"));
    bench.click("empty-search");
    assert!(has(&mut bench, "theme-0") && has(&mut bench, "ink"));
    bench.write("docx");
    // Escape lets go of the words, then of the page.
    bench.keys("escape");
    assert!(bench.has_settings() && has(&mut bench, "theme-0"));
    bench.keys("escape");
    assert!(!bench.has_settings());
    bench.write("text");
    assert_eq!(bench.texts(), ["text"]);
}

impl Bench<'_> {
    /// What the card says, of whichever view shows it.
    fn outcome(&mut self) -> Option<(String, bool)> {
        self.settle();
        let told = self
            .workspace
            .read_with(self.cx, |workspace, cx| workspace.find_outcome(cx))?;
        Some(told.text())
    }
}

#[gpui_kit::test]
fn words_are_found_in_everything_that_has_some(cx: &mut TestAppContext) {
    let folder = tempfile::tempdir().unwrap();
    for (name, bytes) in [
        (
            "a.md",
            b"# A lamp\n\nTwo **la**mps.\n\n| a | b |\n|---|---|\n| lamp | 1 |\n\n```\nlamp\nx lamp\n```\n".as_slice(),
        ),
        ("a.json", br#"[{"a":"lamp","b":{"c":"a lamp"}},{"a":"x","b":1}]"#),
        ("a.pdf", crate::demo::PDF),
        ("a.docx", crate::demo::DOCX),
        ("a.drawio", crate::demo::DIAGRAM.as_bytes()),
    ] {
        fs::write(folder.path().join(name), bytes).unwrap();
    }
    let mut bench = start(folder, &["a.md"], cx);
    let count = |bench: &mut Bench, words: &str| {
        bench.command(Command::Find);
        bench.write(words);
        let (text, is_good) = bench.outcome().expect("a search");
        is_good.then(|| text.split(" / ").last().unwrap().to_owned())
    };
    // The text itself first: one word is cut by its bold letters.
    assert_eq!(count(&mut bench, "lamp").as_deref(), Some("4"));
    bench.keys("escape ctrl-shift-m ctrl-shift-m");
    bench.settle();
    assert_eq!(bench.view(), View::Preview);
    assert_eq!(count(&mut bench, "lamp").as_deref(), Some("5"));
    assert_eq!(bench.view(), View::Preview);
    assert_eq!(count(&mut bench, "nowhere"), None);
    bench.keys("escape");
    assert_eq!(bench.outcome(), None);

    bench.open("a.json");
    bench.keys("ctrl-shift-m ctrl-shift-m");
    bench.settle();
    // Also inside the value that has a table of its own.
    assert_eq!(count(&mut bench, "lamp").as_deref(), Some("2"));

    for (name, words) in [("a.docx", "lighthouse"), ("a.pdf", "lamp"), ("a.drawio", "database")] {
        bench.open(name);
        let found = count(&mut bench, words).unwrap_or_else(|| panic!("nothing in {name}"));
        assert_ne!(found, "", "{name}");
        // Capital letters count when they are told to.
        bench.click("find-case");
        let exact = bench.outcome().unwrap();
        assert_ne!(exact.0, found, "{name}");
        bench.click("find-case");
        assert_eq!(count(&mut bench, "zzzz"), None, "{name}");
        bench.keys("escape");
        assert_eq!(bench.outcome(), None, "{name}");
    }
}

#[gpui_kit::test]
fn what_is_seen_can_be_printed(cx: &mut TestAppContext) {
    use win::print::{Mark, Paper};
    let paper = Paper {
        width: 794.,
        height: 1123.,
        edge: 16.,
    };
    let folder = tempfile::tempdir().unwrap();
    for (name, bytes) in [
        ("a.md", crate::demo::MARKDOWN.as_bytes()),
        ("a.json", crate::demo::JSON.as_bytes()),
        ("a.pdf", crate::demo::PDF),
        ("a.docx", crate::demo::DOCX),
        ("a.drawio", crate::demo::DIAGRAM.as_bytes()),
        ("a.svg", crate::demo::SVG.as_bytes()),
        ("a.png", crate::demo::PICTURE),
        ("a.rs", crate::demo::CODE.as_bytes()),
    ] {
        fs::write(folder.path().join(name), bytes).unwrap();
    }
    let mut bench = start(folder, &["a.rs"], cx);
    // Whether there are letters and pictures in it.
    let mut look = |name: &str, shown: bool| {
        bench.open(name);
        if shown {
            bench.keys("ctrl-shift-m ctrl-shift-m");
        }
        bench.settle();
        bench.settle();
        let (title, pages) = bench
            .workspace
            .read_with(bench.cx, |workspace, cx| workspace.printable(cx))
            .unwrap_or_else(|| panic!("nothing of {name}"));
        assert_eq!(title, name);
        let mut pages = pages.unwrap_or_else(|why| panic!("{name}: {why}"));
        let count = pages.count(paper, &|| false);
        let marks: Vec<Mark> = (0..count)
            .flat_map(|index| pages.sheet(index).unwrap_or_else(|| panic!("{name}")).marks)
            .collect();
        let has_letters = marks.iter().any(|mark| matches!(mark, Mark::Text { .. }));
        (
            count,
            has_letters,
            marks.iter().any(|mark| matches!(mark, Mark::Picture { .. })),
        )
    };
    assert_eq!(look("a.rs", false), (1, true, false));
    let (count, letters, _) = look("a.md", true);
    assert!(count >= 1 && letters);
    // The text, also while its table is seen.
    assert!(look("a.json", true).1);
    assert_eq!(look("a.pdf", false), (3, false, true));
    let (count, letters, _) = look("a.docx", false);
    assert!(count >= 1 && letters);
    let (count, letters, _) = look("a.drawio", false);
    assert!(count >= 1 && letters);
    assert_eq!(look("a.svg", true), (1, false, true));
    assert_eq!(look("a.png", false), (1, false, true));

    let path = bench.folder.path().join("no.pdf");
    fs::write(path, include_bytes!("../../ui/preview/src/pdf/forbidden.pdf")).unwrap();
    bench.open("no.pdf");
    bench.settle();
    let printable = |workspace: &Workspace, cx: &gpui_kit::App| workspace.printable(cx);
    let (_, pages) = bench.workspace.read_with(bench.cx, printable).unwrap();
    assert!(pages.is_err());
}
