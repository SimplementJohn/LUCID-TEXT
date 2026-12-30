//! The window: its tabs, and what every command does.

use std::{
    cell::Cell,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

use buffer::Rope;
use editor::{Editor, EditorEvent};
use files::{Content, Encoding, LineEnding, Loaded, Opening, Preferences, SavedTab, Side, Store};
use gpui_kit::{prelude::*, *};
use preview::{
    Caret, DiagramEvent, DiagramView, DocxEvent, DocxView, HexView, LightEvent, PagesView, Preview, PreviewEvent,
    TableEvent, TableView,
};
use tabs::{Tab, TabBar, TabEvent};
use ui_kit::{
    fonts,
    host::{self, Behind, Look, Material},
    theme::{self, Theme},
    tr,
};
use win::i18n::Language;

use crate::{
    add_on::{self, Told},
    arguments::{Arguments, Demo},
    command::{Command, Run},
    demo,
    dialog::{Choice, Closed, Dialog},
    document::{Body, Document, Kind, View, first_line, next_view, same_path, view_from},
    early::{Early, TOGETHER},
    menu::{self, Item, Menu, MenuEvent, Places},
    part::Part,
    session::Writers,
    settings::{Settings, extension_of, language_of, rule_of},
    starts::Starts,
    status::tongue_items,
    updates::Updates,
};

/// How high the menu bar and the tabs are together.
const BARS: f32 = 58.;
const TEXT_SIZES: std::ops::RangeInclusive<f32> = 8.0..=40.0;
/// How often to look whether a save has ended.
const SAVES: Duration = Duration::from_millis(50);
/// Closed files that can be opened again.
const CLOSED: usize = 30;
/// In the menu.
pub const RECENT: usize = 15;

/// Which list is open.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Opened {
    Bar(usize),
    Encodings,
    LineEndings,
    Languages,
    /// The languages of the program.
    Tongues,
    /// Of the button beside the tabs.
    Updates,
    /// The colours of the texts with an extension: its place among those of the user.
    Rule(usize),
}

pub struct Workspace {
    pub documents: Vec<Document>,
    pub active: u64,
    next_id: u64,
    pub closed: Vec<PathBuf>,
    pub preferences: Preferences,
    pub store: Option<Store>,
    pub recent: Vec<PathBuf>,
    pub tabs: Entity<TabBar>,
    pub menu: Option<(Opened, Entity<Menu>, Subscription)>,
    places: Places,
    pub dialog: Option<(Entity<Dialog>, Subscription)>,
    /// In place of the text.
    pub settings: Option<Entity<Settings>>,
    /// A short word in the status bar, and the task that takes it away.
    pub said: Option<(SharedString, bool, Task<()>)>,
    /// What is being printed, and who looks how far it is.
    pub printing: Option<(Arc<win::print::Progress>, Task<()>)>,
    /// The share of the text when the preview is beside it.
    share: f32,
    divides: bool,
    /// Of the text and the preview, in the last frame.
    page: Rc<Cell<Bounds<Pixels>>>,
    /// Where the preview would go, while it is dragged.
    pub landing: Option<Side>,
    /// A block that is written in the preview.
    pub part: Option<Part>,
    /// Nothing is remembered before the last tabs are back, or they would be lost.
    pub is_restoring: bool,
    /// Tabs are being added, and the window waits for the last one.
    is_together: bool,
    /// What Windows was told last.
    title: String,
    /// The tabs of the last time, when the window closes before they are back.
    pub not_restored: Option<files::Session>,
    pub writers: Writers,
    /// Runs while something of the session is still to be written.
    pub session_timer: Option<Task<()>>,
    pub session_is_old: bool,
    pub preferences_timer: Option<Task<()>>,
    /// Runs while changed files are still to be saved by themselves.
    pub auto_timer: Option<Task<()>>,
    /// Counts them, to see a pause.
    pub changes: u64,
    /// The window goes when this ends.
    closing: Option<Task<()>>,
    pub updates: Updates,
    /// The program that goes on when this window closes.
    next: Option<PathBuf>,
    /// Takes the files of later starts, as long as this window is there.
    starts: Option<Task<()>>,
    /// What rustyfiles looks like, when this is its add-on.
    told: Option<Told>,
    has_materials: bool,
    pub is_demo: bool,
    can_close: bool,
    focus: FocusHandle,
    _subscriptions: Vec<Subscription>,
}

impl Workspace {
    pub fn new(
        arguments: Arguments,
        preferences: Preferences,
        store: Option<Store>,
        starts: Option<Starts>,
        early: Early,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let tabs = cx.new(TabBar::new);
        tabs.update(cx, |tabs, cx| {
            tabs.set_forget(preferences.forget_tabs, cx);
            tabs.set_auto_save(preferences.auto_save, cx);
            tabs.set_updates(!add_on::is_running(), cx);
        });
        cx.observe_self(|this, cx| {
            let told = this.updates.told();
            this.tabs.update(cx, |tabs, cx| tabs.set_update(told, cx));
        })
        .detach();
        let subscriptions = vec![
            cx.subscribe_in(&tabs, window, Self::on_tabs),
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.look_at_files(window, cx);
                } else {
                    // Whoever goes to another program expects the file to be ready there.
                    this.save_quietly(cx);
                }
            }),
            cx.observe_window_bounds(window, |this, window, cx| this.remember_window(window, cx)),
            // Also when the system shuts down, which does not ask the window.
            cx.on_app_quit(|this, cx| {
                this.keep_all(cx);
                std::future::ready(())
            }),
        ];
        let weak = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |this, cx| this.may_close(window, cx)).unwrap_or(true)
        });
        let mut this = Self {
            documents: Vec::new(),
            active: 0,
            next_id: 1,
            closed: Vec::new(),
            recent: store
                .as_ref()
                .filter(|_| !preferences.forget_tabs)
                .map(Store::recent)
                .unwrap_or_default(),
            preferences,
            store,
            tabs,
            menu: None,
            places: Places::default(),
            dialog: None,
            settings: None,
            said: None,
            printing: None,
            share: 0.5,
            divides: false,
            page: Rc::default(),
            landing: None,
            part: None,
            is_restoring: false,
            is_together: false,
            title: String::new(),
            not_restored: None,
            writers: Writers::default(),
            session_timer: None,
            session_is_old: false,
            preferences_timer: None,
            auto_timer: None,
            changes: 0,
            closing: None,
            updates: Updates::new(),
            next: None,
            starts: None,
            told: add_on::told(),
            has_materials: win::window::has_backdrops(win::window::hwnd(window)),
            is_demo: arguments.demo.is_some(),
            can_close: false,
            focus: cx.focus_handle(),
            _subscriptions: subscriptions,
        };
        if let Some(theme) = arguments.theme {
            this.preferences.theme = Some(theme.code().to_owned());
        }
        if let Some(material) = arguments.material {
            this.preferences.material = Some(material.code().to_owned());
        }
        // Already in its colours when it is drawn for the first time.
        host::follow(this.look().as_ref());
        if let Some(demo) = arguments.demo {
            this.show_demo(demo, window, cx);
            if let Some(path) = arguments.print_to.clone() {
                let has_files = !arguments.files.is_empty();
                this.open_files(arguments.files, window, cx);
                this.print_into(path, has_files && demo == Demo::Side, window, cx);
            }
        } else {
            this.list_drafts(cx);
            this.restore(arguments.files, early, window, cx);
            if this.store.is_none() && !arguments.measure {
                let text = tr(
                    "Rien ne sera gardé à la fermeture",
                    "Nothing will be kept when you close",
                );
                this.say(text, false, cx);
            }
            // rustyfiles installs its add-ons and updates them.
            if !arguments.measure && !add_on::is_running() {
                this.follow_updates(cx);
            }
        }
        this.follow_rustyfiles(window, cx);
        this.starts = starts.map(|starts| this.follow_starts(starts, window, cx));
        this
    }

    fn show_demo(&mut self, demo: Demo, window: &mut Window, cx: &mut Context<Self>) {
        for (name, text) in [
            ("notes.txt", demo::NOTE),
            ("ink.rs", demo::CODE),
            ("welcome.md", demo::MARKDOWN),
        ] {
            let id = self.add_text(Some(PathBuf::from(name)), Rope::from_str(text), window, cx);
            if name == "notes.txt"
                && let Some(editor) = self.document(id).and_then(Document::editor).cloned()
            {
                editor.update(cx, |editor, cx| editor.mark_modified(cx));
            }
        }
        if demo == Demo::Json {
            self.add_text(
                Some(PathBuf::from("planets.json")),
                Rope::from_str(demo::JSON),
                window,
                cx,
            );
            self.preferences.preview_side = Side::Below;
        }
        if demo == Demo::Diagram {
            let path = Some(PathBuf::from("network.drawio"));
            self.add_text(path, Rope::from_str(demo::DIAGRAM), window, cx);
            self.set_view(View::Preview, window, cx);
        }
        if demo == Demo::Svg {
            let path = Some(PathBuf::from("lamp.svg"));
            self.add_text(path, Rope::from_str(demo::SVG), window, cx);
        }
        let bytes = match demo {
            Demo::Picture => Some((demo::PICTURE, "logo.png")),
            Demo::Pdf => Some((demo::PDF, "lamps.pdf")),
            Demo::Docx => Some((demo::DOCX, "lighthouse.docx")),
            _ => None,
        };
        if let Some((bytes, name)) = bytes {
            let view = cx.new(|cx| HexView::new(bytes.to_vec().into(), cx));
            self.add(Body::Bytes(view), Some(PathBuf::from(name)), window, cx);
            self.set_view(View::Preview, window, cx);
        }
        if demo == Demo::Write {
            self.preferences.preview_side = Side::Below;
        }
        if matches!(demo, Demo::Side | Demo::Write | Demo::Json | Demo::Svg) {
            self.set_view(View::Side, window, cx);
        }
        self.show_tabs(cx);
        cx.on_next_frame(window, move |this, window, cx| match demo {
            Demo::Menu => this.open_menu(Opened::Bar(0), None, window, cx),
            Demo::Dialog => this.close_tab(1, window, cx),
            Demo::Tabs => {
                this.tabs.update(cx, |tabs, cx| tabs.set_forget(true, cx));
                this.set_forget(true, cx);
            }
            Demo::Update => this.updates.show_demo(cx),
            Demo::Updates => this.open_menu(Opened::Updates, None, window, cx),
            Demo::Settings => this.show_settings(window, cx),
            Demo::Files => {
                this.show_settings(window, cx);
                if let Some(settings) = &this.settings {
                    settings.update(cx, |settings, cx| settings.show(crate::settings::Page::Files, cx));
                }
            }
            Demo::Language => this.open_menu(Opened::Tongues, None, window, cx),
            Demo::News => {
                this.updates.show_demo(cx);
                this.ask_about_update(window, cx);
            }
            Demo::Write => {
                if let Some(preview) = this.active().and_then(|document| document.preview.clone()) {
                    preview.update(cx, |preview, cx| preview.write_at(2, Caret::End, cx));
                }
            }
            // The setup has a window of its own.
            Demo::Text
            | Demo::Side
            | Demo::Json
            | Demo::Diagram
            | Demo::Svg
            | Demo::Picture
            | Demo::Pdf
            | Demo::Docx
            | Demo::Setup
            | Demo::Uninstall => {}
        });
    }

    fn follow_starts(&self, starts: Starts, window: &Window, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                let files = starts.next().await;
                let hwnd = this.update_in(cx, |this, window, cx| {
                    if files.is_empty() {
                        this.add_text(None, Rope::new(), window, cx);
                    } else {
                        this.open_files(files, window, cx);
                    }
                    win::window::hwnd(window)
                });
                if let Ok(hwnd) = hwnd {
                    win::window::bring_to_front(hwnd);
                }
            }
        })
    }

    // The tabs.

    pub fn document(&self, id: u64) -> Option<&Document> {
        self.documents.iter().find(|document| document.id == id)
    }

    pub fn document_mut(&mut self, id: u64) -> Option<&mut Document> {
        self.documents.iter_mut().find(|document| document.id == id)
    }

    pub fn active(&self) -> Option<&Document> {
        self.document(self.active)
    }

    pub fn editor(&self) -> Option<Entity<Editor>> {
        self.active()?.editor().cloned()
    }

    fn add(&mut self, body: Body, path: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> u64 {
        // An empty first tab makes room for a file.
        if path.is_some() && self.active().is_some_and(|active| active.is_blank(cx)) {
            let blank = self.active;
            self.documents.retain(|document| document.id != blank);
        }
        let id = self.next_id;
        self.next_id += 1;
        let after = self.documents.iter().position(|document| document.id == self.active);
        let place = after.map_or(self.documents.len(), |index| index + 1);
        let document = Document {
            id,
            is_draft: path.as_deref().is_some_and(|path| self.is_draft(path)),
            path,
            is_docx: body.is_docx(cx),
            body,
            encoding: Encoding::Utf8,
            line_ending: LineEnding::system(),
            stamp: None,
            view: View::Text,
            light: None,
            preview: None,
            table: None,
            diagram: None,
            pages: None,
            docx: None,
            previewed: None,
            is_saving: false,
            refused: None,
            hidden: None,
            subscriptions: Vec::new(),
        };
        self.documents.insert(place, document);
        self.select(id, window, cx);
        id
    }

    pub fn add_text(&mut self, path: Option<PathBuf>, text: Rope, window: &mut Window, cx: &mut Context<Self>) -> u64 {
        let language = language_of(&self.preferences.extensions, path.as_deref(), &first_line(&text));
        let Preferences { ink, text_size, .. } = self.preferences;
        let wrap = self.wraps(path.as_deref());
        let editor = cx.new(|cx| {
            let mut editor = Editor::new(text, window, cx);
            editor.set_language(language, cx);
            editor.set_wrap(wrap, cx);
            editor.set_ink(ink, cx);
            editor.set_text_size(text_size, cx);
            editor
        });
        let id = self.add(Body::Text(editor.clone()), path, window, cx);
        let subscription = cx.subscribe_in(&editor, window, move |this, _, event, _, cx| {
            this.on_editor(id, event, cx);
        });
        if let Some(document) = self.document_mut(id) {
            document.subscriptions.push(subscription);
        }
        id
    }

    pub fn add_loaded(&mut self, path: PathBuf, loaded: Loaded, window: &mut Window, cx: &mut Context<Self>) -> u64 {
        let Loaded { content, stamp } = loaded;
        let id = match content {
            Content::Text {
                text,
                encoding,
                line_ending,
            } => {
                let id = self.add_text(Some(path), text, window, cx);
                if let Some(document) = self.document_mut(id) {
                    document.encoding = encoding;
                    document.line_ending = line_ending;
                }
                id
            }
            Content::Binary(bytes) => {
                let view = cx.new(|cx| HexView::new(bytes.into(), cx));
                let id = self.add(Body::Bytes(view), Some(path), window, cx);
                if self.document(id).is_some_and(|document| document.is_picture(cx)) {
                    if let Some(document) = self.document_mut(id) {
                        document.view = View::Preview;
                    }
                    // Of many tabs that come at once, only the one that is seen is read.
                    if !self.is_together {
                        self.show_preview(window, cx);
                        self.focus_text(window, cx);
                    }
                }
                id
            }
        };
        if let Some(document) = self.document_mut(id) {
            document.stamp = Some(stamp);
        }
        self.show_tabs(cx);
        id
    }

    /// Puts back what a tab was.
    pub fn restore_tab(&mut self, tab: SavedTab, loaded: Option<Loaded>, window: &mut Window, cx: &mut Context<Self>) {
        let id = match (tab.text, loaded, tab.path) {
            (Some(text), _, path) => {
                let id = self.add_text(path, Rope::from_str(&text), window, cx);
                if let Some(document) = self.document_mut(id) {
                    document.encoding = tab.encoding;
                    document.line_ending = tab.line_ending;
                    document.stamp = tab.stamp;
                    if let Some(editor) = document.editor().cloned() {
                        editor.update(cx, |editor, cx| editor.mark_modified(cx));
                    }
                }
                id
            }
            (None, Some(loaded), Some(path)) => self.add_loaded(path, loaded, window, cx),
            _ => return,
        };
        let Some(document) = self.document_mut(id) else { return };
        if let Some(editor) = document.editor().cloned() {
            document.view = view_from(tab.preview);
            editor.update(cx, |editor, cx| {
                if let Some(language) = tab.language.as_deref().and_then(syntax::Language::named) {
                    editor.set_language(language, cx);
                }
                editor.set_caret_offset(tab.caret, cx);
                editor.set_top_line(tab.top_line, cx);
            });
        }
    }

    pub fn select(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        self.end_part(cx);
        self.active = id;
        self.settings = None;
        if self.is_together {
            return;
        }
        self.show_preview(window, cx);
        self.show_tabs(cx);
        self.focus_text(window, cx);
        self.session_changed(cx);
    }

    /// The keyboard goes to what the tab shows.
    pub fn focus_text(&self, window: &mut Window, cx: &mut App) {
        if let Some(settings) = &self.settings {
            return window.focus(&settings.focus_handle(cx), cx);
        }
        let Some(document) = self.active() else {
            return window.focus(&self.focus, cx);
        };
        if let Some(editor) = self.part_editor() {
            return window.focus(&editor.focus_handle(cx), cx);
        }
        let table = document.table.as_ref().filter(|_| document.is_json(cx));
        let diagram = document.diagram.as_ref().filter(|_| document.is_diagram(cx));
        let is_drawn = document.editor().is_none() || document.is_svg(cx);
        let pages = document.pages.as_ref().filter(|_| is_drawn);
        let handle = match (&document.body, &document.preview, document.view) {
            (_, _, View::Preview) if let Some(docx) = &document.docx => docx.focus_handle(cx),
            (_, _, View::Preview) if let Some(pages) = pages => pages.focus_handle(cx),
            (Body::Bytes(view), ..) => view.focus_handle(cx),
            (Body::Text(_), _, View::Preview) if let Some(diagram) = diagram => diagram.focus_handle(cx),
            (Body::Text(_), _, View::Preview) if let Some(table) = table => table.focus_handle(cx),
            (Body::Text(_), Some(preview), View::Preview) => preview.focus_handle(cx),
            (Body::Text(editor), ..) => editor.focus_handle(cx),
        };
        window.focus(&handle, cx);
    }

    /// Tells the bar what is open.
    pub fn show_tabs(&mut self, cx: &mut Context<Self>) {
        if self.is_together {
            return;
        }
        let shown = self.documents.iter().map(|document| Tab {
            id: document.id,
            title: document.title(cx),
            hint: match &document.path {
                Some(_) if document.is_draft => tr(
                    "Brouillon gardé. Ctrl+S pour choisir un emplacement",
                    "A kept draft. Ctrl+S to choose a place",
                )
                .into(),
                Some(path) => path.to_string_lossy().into_owned().into(),
                None => tr("Pas encore enregistré", "Not saved yet").into(),
            },
            modified: document.has_unsaved(cx),
        });
        let (shown, active) = (shown.collect(), self.active);
        self.tabs.update(cx, |tabs, cx| tabs.set_tabs(shown, active, cx));
        cx.notify();
    }

    fn on_tabs(&mut self, _: &Entity<TabBar>, event: &TabEvent, window: &mut Window, cx: &mut Context<Self>) {
        match *event {
            TabEvent::Select(id) => self.select(id, window, cx),
            TabEvent::Close(id) => self.close_tab(id, window, cx),
            TabEvent::New => _ = self.add_text(None, Rope::new(), window, cx),
            TabEvent::Move { id, to } => {
                if let Some(from) = self.documents.iter().position(|document| document.id == id) {
                    let document = self.documents.remove(from);
                    self.documents.insert(to.min(self.documents.len()), document);
                    self.show_tabs(cx);
                    self.session_changed(cx);
                }
            }
            TabEvent::Update => self.ask_about_update(window, cx),
            TabEvent::Forget(forget) => self.set_forget(forget, cx),
            TabEvent::AutoSave(on) => self.set_auto_save(on, cx),
        }
    }

    fn on_editor(&mut self, id: u64, event: &EditorEvent, cx: &mut Context<Self>) {
        match event {
            EditorEvent::Changed => {
                self.follows_part(id, cx);
                self.feed_preview(id, cx);
                self.show_tabs(cx);
                self.session_changed(cx);
                self.saves_soon(cx);
            }
            EditorEvent::Moved => {
                self.session_changed(cx);
                cx.notify();
            }
            EditorEvent::Scrolled => {
                if let Some(document) = self.document(id).filter(|_| !self.has_part(id))
                    && document.view == View::Side
                    && let (Some(editor), Some(preview)) = (document.editor(), document.preview.clone())
                {
                    let line = editor.read(cx).top_line();
                    preview.update(cx, |preview, cx| preview.scroll_to_line(line, cx));
                }
            }
            // Only of the small one in the preview.
            EditorEvent::Resized | EditorEvent::Past(_) => {}
        }
    }

    fn step_tab(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        let count = self.documents.len() as isize;
        let at = self.documents.iter().position(|document| document.id == self.active);
        if let Some(at) = at {
            let next = (at as isize + by).rem_euclid(count) as usize;
            self.select(self.documents[next].id, window, cx);
        }
    }

    pub fn close_tab(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(document) = self.document(id) else { return };
        if document.is_saving {
            // It may fail, and the text is then only here.
            cx.spawn_in(window, async move |this, cx| {
                cx.background_executor().timer(SAVES).await;
                _ = this.update_in(cx, |this, window, cx| this.close_tab(id, window, cx));
            })
            .detach();
            return;
        }
        if !document.has_unsaved(cx) {
            return self.remove(id, window, cx);
        }
        if self.preferences.auto_save && self.can_save_itself(document, cx) {
            self.save_quietly(cx);
            // Then it closes, or asks if that failed.
            if self.document(id).is_some_and(|document| document.is_saving) {
                return self.close_tab(id, window, cx);
            }
        }
        let Some(document) = self.document(id) else { return };
        let title = document.title(cx);
        self.select(id, window, cx);
        let this = cx.weak_entity();
        let (saves, drops) = (this.clone(), this);
        let choices = vec![
            Choice::new(tr("Enregistrer", "Save"), move |window, cx| {
                _ = saves.update(cx, |this, cx| this.save(id, true, window, cx));
            }),
            Choice::new(tr("Ne pas enregistrer", "Do not save"), move |window, cx| {
                _ = drops.update(cx, |this, cx| this.remove(id, window, cx));
            }),
            Choice::nothing(tr("Annuler", "Cancel")),
        ];
        let question = tr("Enregistrer les changements ?", "Save the changes?");
        self.ask(question, title, choices, window, cx);
    }

    pub fn remove(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.documents.iter().position(|document| document.id == id) else {
            return;
        };
        let document = self.documents.remove(index);
        let is_empty = document
            .editor()
            .is_some_and(|editor| editor.read(cx).text().len() == 0);
        if document.is_draft && is_empty {
            if let (Some(path), Some(stamp)) = (document.path, document.stamp) {
                self.drop_draft(path, stamp, cx);
            }
        } else if let Some(path) = document.path {
            self.closed.push(path);
            if self.closed.len() > CLOSED {
                self.closed.remove(0);
            }
        }
        if self.documents.is_empty() {
            self.add_text(None, Rope::new(), window, cx);
        } else if self.active == id {
            let next = index.min(self.documents.len() - 1);
            self.select(self.documents[next].id, window, cx);
        }
        self.show_tabs(cx);
        self.session_changed(cx);
    }

    // Opening.

    fn choose_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let chosen = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = chosen.await {
                _ = this.update_in(cx, |this, window, cx| this.open_files(paths, window, cx));
            }
        })
        .detach();
    }

    pub fn open_files(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let mut paths = paths;
            while !paths.is_empty() {
                let rest = paths.split_off(paths.len().min(TOGETHER));
                let batch = std::mem::replace(&mut paths, rest);
                let unknown = this.read_with(cx, |this, _| {
                    let is_known = |path: &PathBuf| this.documents.iter().any(|document| document.is_at(path));
                    batch.iter().filter(|path| !is_known(path)).cloned().collect::<Vec<_>>()
                });
                let Ok(unknown) = unknown else { return };
                let work = cx.background_executor().spawn(async move {
                    let loaded = files::load_all(&unknown);
                    unknown.into_iter().zip(loaded).collect::<Vec<_>>()
                });
                let loaded = work.await;
                let shown = this.update_in(cx, |this, window, cx| this.add_files(batch, loaded, window, cx));
                if shown.is_err() {
                    return;
                }
            }
        })
        .detach();
    }

    /// The tabs of `paths`. Those that were not open are in `loaded`, in the same order.
    pub fn add_files(
        &mut self,
        paths: Vec<PathBuf>,
        loaded: Vec<(PathBuf, std::io::Result<Loaded>)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (mut opened, mut failed) = (Vec::new(), Vec::new());
        let mut loaded = loaded.into_iter().peekable();
        self.together(window, cx, |this, window, cx| {
            for path in paths {
                let loaded = loaded.next_if(|(of, _)| *of == path);
                let known = this.documents.iter().find(|document| document.is_at(&path));
                if let Some(id) = known.map(|document| document.id) {
                    this.select(id, window, cx);
                    continue;
                }
                match loaded {
                    Some((_, Ok(loaded))) => {
                        let id = this.add_loaded(path.clone(), loaded, window, cx);
                        let kind = this.document(id).and_then(|document| document.kind(cx));
                        if let Some(kind) = kind.filter(|kind| kind.is_text()) {
                            let view = this.opening(kind).view.unwrap_or(kind.view());
                            if let Some(document) = this.document_mut(id) {
                                document.view = view;
                            }
                        }
                        opened.push(path);
                    }
                    // `lucid-text new.md`: the file will be made by the first save.
                    Some((_, Err(error))) if error.kind() == std::io::ErrorKind::NotFound => {
                        this.add_text(Some(path), Rope::new(), window, cx);
                        this.say(tr("Nouveau fichier", "New file"), true, cx);
                    }
                    Some((_, Err(error))) => failed.push(format!("{}\n{error}", path.display())),
                    // Closed while the others were read.
                    None => {}
                }
            }
        });
        self.note_recent(opened, cx);
        if !failed.is_empty() {
            let title = tr("Ce fichier ne s'ouvre pas", "This file does not open");
            self.ask(title, failed.join("\n\n"), vec![Choice::nothing("OK")], window, cx);
        }
    }

    /// Many tabs come at once: the window follows only the last one.
    pub fn together(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        work: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>),
    ) {
        self.is_together = true;
        work(self, window, cx);
        self.is_together = false;
        self.select(self.active, window, cx);
    }

    pub fn note_recent(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        for path in &paths {
            self.recent.retain(|known| !same_path(known, path));
            self.recent.insert(0, path.clone());
        }
        self.recent.truncate(RECENT);
        // What is open is not written down for who wants nothing remembered.
        if self.preferences.forget_tabs || paths.is_empty() {
            return;
        }
        if let Some(store) = self.store.clone() {
            let (writer, turn) = self.writers.recent.turn();
            cx.background_executor()
                .spawn(async move {
                    if let Err(error) = writer.add(turn, || store.add_all_recent(&paths)) {
                        log::warn!("the recent files are not saved: {error}");
                    }
                })
                .detach();
        }
    }

    // The preview.

    pub fn set_view(&mut self, view: View, window: &mut Window, cx: &mut Context<Self>) {
        self.end_part(cx);
        let id = self.active;
        let is_picture = self.document(id).is_some_and(|document| document.is_picture(cx));
        if let Some(document) = self.document_mut(id) {
            if document.editor().is_some() {
                document.view = view;
            } else if is_picture {
                // Its bytes beside it would tell nothing.
                document.view = if view == View::Text { View::Text } else { View::Preview };
            }
        }
        self.show_preview(window, cx);
        self.focus_text(window, cx);
        self.session_changed(cx);
        cx.notify();
    }

    /// Makes the preview of the active tab when it is shown.
    fn show_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (id, text_size) = (self.active, self.preferences.text_size);
        let Some(document) = self.document(id) else { return };
        if document.view == View::Text {
            return;
        }
        if let Body::Bytes(view) = &document.body {
            if document.is_docx {
                if document.docx.is_none() {
                    let bytes = view.read(cx).bytes();
                    self.add_docx(id, bytes, window, cx);
                }
            } else if document.pages.is_none() {
                let bytes = view.read(cx).bytes();
                self.add_pages(id, window, cx)
                    .update(cx, |pages, cx| pages.set_bytes(bytes, cx));
            }
            return;
        }
        let Some(editor) = document.editor().cloned() else {
            return;
        };
        if document.is_svg(cx) {
            if document.pages.is_none() {
                self.add_pages(id, window, cx);
            }
            return self.feed_preview(id, cx);
        }
        if document.is_diagram(cx) {
            if document.diagram.is_none() {
                self.add_diagram(id, cx);
            }
            return self.feed_preview(id, cx);
        }
        if document.is_json(cx) {
            if document.table.is_none() {
                self.add_table(id, &editor, window, cx);
            }
            return self.feed_preview(id, cx);
        }
        if document.preview.is_none() {
            let preview = cx.new(|cx| Preview::new(window, cx));
            preview.update(cx, |preview, cx| preview.set_text_size(text_size, cx));
            let subscription = cx.subscribe_in(&preview, window, move |this, _, event, window, cx| {
                this.on_preview(id, event, window, cx);
            });
            if let Some(document) = self.document_mut(id) {
                document.preview = Some(preview);
                document.previewed = None;
                document.subscriptions.push(subscription);
            }
        }
        self.feed_preview(id, cx);
        let line = editor.read(cx).top_line();
        if let Some(preview) = self.document(id).and_then(|document| document.preview.clone()) {
            preview.update(cx, |preview, cx| preview.scroll_to_line(line, cx));
        }
    }

    fn add_pages(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) -> Entity<PagesView> {
        let pages = cx.new(PagesView::new);
        pages.update(cx, |pages, cx| pages.set_light(self.is_light(id, cx), cx));
        let subscription = cx.subscribe(&pages, move |this, _, event: &LightEvent, cx| {
            this.set_light(id, event.0, cx)
        });
        let links = cx.subscribe_in(&pages, window, move |this, _, event: &PreviewEvent, window, cx| {
            this.on_preview(id, event, window, cx);
        });
        if let Some(document) = self.document_mut(id) {
            document.pages = Some(pages.clone());
            document.previewed = None;
            document.subscriptions.extend([subscription, links]);
        }
        pages
    }

    fn add_docx(&mut self, id: u64, bytes: Arc<Vec<u8>>, window: &mut Window, cx: &mut Context<Self>) {
        let docx = cx.new(DocxView::new);
        let path = self.document(id).and_then(|document| document.path.as_deref());
        let base = path.and_then(Path::parent).map(Path::to_owned);
        docx.update(cx, |docx, cx| {
            docx.set_light(self.is_light(id, cx), cx);
            docx.set_bytes(bytes, base, cx);
        });
        let light = cx.subscribe(&docx, move |this, _, event: &LightEvent, cx| {
            this.set_light(id, event.0, cx)
        });
        let links = cx.subscribe_in(&docx, window, |this, _, event: &DocxEvent, window, cx| {
            let DocxEvent::Open(link) = event;
            this.open_link(link, window, cx);
        });
        if let Some(document) = self.document_mut(id) {
            document.docx = Some(docx);
            document.subscriptions.extend([light, links]);
        }
    }

    /// The moon was pressed.
    fn set_light(&mut self, id: u64, light: bool, cx: &mut Context<Self>) {
        if let Some(document) = self.document_mut(id) {
            document.light = Some(light);
        }
        self.light_pages(cx);
    }

    /// Dark pages are for a dark program, unless the user wants something else for this tab, or for all of its kind.
    pub fn is_light(&self, id: u64, cx: &App) -> bool {
        let document = self.document(id);
        let of_kind = || self.opening(document?.kind(cx)?).light;
        document
            .and_then(|document| document.light)
            .or_else(of_kind)
            .unwrap_or(!theme::is_dark())
    }

    pub fn light_pages(&self, cx: &mut Context<Self>) {
        for document in &self.documents {
            let light = self.is_light(document.id, cx);
            if let Some(diagram) = &document.diagram {
                diagram.update(cx, |diagram, cx| diagram.set_light(light, cx));
            }
            if let Some(pages) = &document.pages {
                pages.update(cx, |pages, cx| pages.set_light(light, cx));
            }
            if let Some(docx) = &document.docx {
                docx.update(cx, |docx, cx| docx.set_light(light, cx));
            }
        }
    }

    /// What the search over the active tab says. `None`: none is open.
    #[cfg(test)]
    pub fn find_outcome(&self, cx: &App) -> Option<ui_kit::find::Outcome> {
        let document = self.active()?;
        let text = document.editor().and_then(|editor| editor.read(cx).find_outcome(cx));
        text.or_else(|| document.docx.as_ref()?.read(cx).find_outcome(cx))
            .or_else(|| document.pages.as_ref()?.read(cx).find_outcome(cx))
            .or_else(|| document.diagram.as_ref()?.read(cx).find_outcome(cx))
            .or_else(|| document.table.as_ref()?.read(cx).find_outcome(cx))
            .or_else(|| document.preview.as_ref()?.read(cx).find_outcome(cx))
    }

    /// Opens the search of what is shown without its text. `false`: the text itself is searched.
    fn find_in_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(document) = self.active().filter(|document| document.view == View::Preview) else {
            return false;
        };
        match document.kind(cx) {
            Some(Kind::Word) if let Some(docx) = document.docx.clone() => {
                docx.update(cx, |docx, cx| docx.show_find(window, cx));
            }
            Some(Kind::Pdf) if let Some(pages) = document.pages.clone() => {
                return pages.update(cx, |pages, cx| pages.show_find(window, cx));
            }
            Some(Kind::Diagram) if let Some(diagram) = document.diagram.clone() => {
                diagram.update(cx, |diagram, cx| diagram.show_find(window, cx));
            }
            Some(Kind::Json) if let Some(table) = document.table.clone() => {
                table.update(cx, |table, cx| table.show_find(window, cx));
            }
            Some(Kind::Markdown) if let Some(preview) = document.preview.clone() => {
                self.end_part(cx);
                preview.update(cx, |preview, cx| preview.show_find(window, cx));
            }
            _ => return false,
        }
        true
    }

    pub fn opening(&self, kind: Kind) -> Opening {
        self.preferences.openings.get(kind.code()).copied().unwrap_or_default()
    }

    /// Whether the long lines of this file are broken.
    fn wraps(&self, path: Option<&Path>) -> bool {
        let rule = rule_of(&self.preferences.extensions, path);
        rule.and_then(|rule| rule.wrap).unwrap_or(self.preferences.wrap)
    }

    fn add_diagram(&mut self, id: u64, cx: &mut Context<Self>) {
        let diagram = cx.new(DiagramView::new);
        diagram.update(cx, |diagram, cx| diagram.set_light(self.is_light(id, cx), cx));
        let subscription = cx.subscribe(&diagram, move |this, _, event: &DiagramEvent, cx| {
            let DiagramEvent::Light(light) = *event;
            this.set_light(id, light, cx);
        });
        if let Some(document) = self.document_mut(id) {
            document.diagram = Some(diagram);
            document.previewed = None;
            document.subscriptions.push(subscription);
        }
    }

    fn add_table(&mut self, id: u64, editor: &Entity<Editor>, window: &mut Window, cx: &mut Context<Self>) {
        let text_size = self.preferences.text_size;
        let table = cx.new(TableView::new);
        table.update(cx, |table, cx| table.set_text_size(text_size, cx));
        let editor = editor.clone();
        let subscription = cx.subscribe_in(&table, window, move |_, _, event: &TableEvent, _, cx| {
            let TableEvent::Show(offset) = *event;
            editor.update(cx, |editor, cx| editor.set_caret_offset(offset, cx));
        });
        if let Some(document) = self.document_mut(id) {
            document.table = Some(table);
            document.previewed = None;
            document.subscriptions.push(subscription);
        }
    }

    pub fn feed_preview(&mut self, id: u64, cx: &mut Context<Self>) {
        // Its lines must keep their numbers.
        if self.has_part(id) {
            return;
        }
        let Some(document) = self.document_mut(id) else { return };
        let Some(editor) = document.editor().cloned() else {
            return;
        };
        if document.is_svg(cx) {
            let version = editor.read(cx).version();
            if let Some(pages) = document.pages.clone().filter(|_| document.view != View::Text)
                && document.previewed.replace(version) != Some(version)
            {
                let text = editor.read(cx).text();
                pages.update(cx, |pages, cx| pages.set_svg(text, cx));
            }
            return;
        }
        if document.is_diagram(cx) {
            let version = editor.read(cx).version();
            if let Some(diagram) = document.diagram.clone().filter(|_| document.view != View::Text)
                && document.previewed.replace(version) != Some(version)
            {
                let text = editor.read(cx).text();
                diagram.update(cx, |diagram, cx| diagram.set_text(text, cx));
            }
            return;
        }
        if document.is_json(cx) {
            let version = editor.read(cx).version();
            if let Some(table) = document.table.clone().filter(|_| document.view != View::Text)
                && document.previewed.replace(version) != Some(version)
            {
                let text = editor.read(cx).text();
                table.update(cx, |table, cx| table.set_text(text, cx));
            }
            return;
        }
        let Some(preview) = document.preview.clone() else {
            return;
        };
        let (text, version) = (editor.read(cx).text(), editor.read(cx).version());
        if document.view == View::Text || document.previewed.replace(version) == Some(version) {
            return;
        }
        let base = document
            .path
            .as_deref()
            .and_then(std::path::Path::parent)
            .map(Into::into);
        preview.update(cx, |preview, cx| preview.set_text(text, base, cx));
    }

    fn on_preview(&mut self, id: u64, event: &PreviewEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            PreviewEvent::Scrolled(line) => {
                if let Some(editor) = self.document(id).and_then(Document::editor).cloned() {
                    editor.update(cx, |editor, cx| editor.set_top_line(*line, cx));
                }
            }
            PreviewEvent::Open(link) => self.open_link(link, window, cx),
            PreviewEvent::Write { lines, caret } => self.write_in_preview(id, lines.clone(), caret, window, cx),
            PreviewEvent::Check(line) => self.check_task(id, *line, cx),
        }
    }

    /// A page goes to the browser. Beside it, only texts open: a link must not start a program.
    fn open_link(&mut self, link: &str, window: &mut Window, cx: &mut Context<Self>) {
        if ["https://", "http://", "mailto:"]
            .iter()
            .any(|scheme| link.starts_with(scheme))
        {
            return win::window::open_url(link);
        }
        // The preview gives whole paths. A server of a link must not get the sign-in of the user.
        let path = PathBuf::from(link);
        let is_network = link.starts_with("\\\\") || link.starts_with("//");
        cx.spawn_in(window, async move |this, cx| {
            // The drive may take its time.
            let look = path.clone();
            let work = cx
                .background_executor()
                .spawn(async move { !is_network && look.is_absolute() && look.is_file() });
            let is_there = work.await;
            _ = this.update_in(cx, |this, window, cx| {
                if is_there {
                    this.open_files(vec![path], window, cx);
                } else {
                    this.say(tr("Lien introuvable", "The link leads nowhere"), false, cx);
                }
            });
        })
        .detach();
    }

    // Questions, short words, menus.

    pub fn ask(
        &mut self,
        title: impl Into<SharedString>,
        text: impl Into<SharedString>,
        choices: Vec<Choice>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dialog = cx.new(|cx| Dialog::new(title, text, choices, cx));
        self.show_dialog(dialog, window, cx);
    }

    fn show_dialog(&mut self, dialog: Entity<Dialog>, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        let subscription = cx.subscribe_in(&dialog, window, |this, _, _: &Closed, window, cx| {
            this.dialog = None;
            this.focus_text(window, cx);
            cx.notify();
        });
        window.focus(&dialog.focus_handle(cx), cx);
        self.dialog = Some((dialog, subscription));
        cx.notify();
    }

    /// For a moment, in the status bar.
    pub fn say(&mut self, text: impl Into<SharedString>, is_good: bool, cx: &mut Context<Self>) {
        let lasts = Duration::from_millis(if is_good { 2200 } else { 5000 });
        let gone = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(lasts).await;
            _ = this.update(cx, |this, cx| {
                this.said = None;
                cx.notify();
            });
        });
        self.said = Some((text.into(), is_good, gone));
        cx.notify();
    }

    pub fn open_menu(
        &mut self,
        opened: Opened,
        at: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog.is_some() {
            return;
        }
        let (items, at, anchor) = match opened {
            Opened::Bar(index) => {
                let at = self.places.borrow().get(index).copied().unwrap_or_default();
                (self.bar_items(index, cx), at, Anchor::TopLeft)
            }
            Opened::Encodings => (self.encoding_items(cx), at.unwrap_or_default(), Anchor::BottomRight),
            Opened::LineEndings => (self.line_ending_items(), at.unwrap_or_default(), Anchor::BottomRight),
            Opened::Languages => (self.language_items(cx), at.unwrap_or_default(), Anchor::BottomRight),
            Opened::Tongues => {
                let size = window.viewport_size();
                let above = point(size.width - px(8.), size.height - px(24.));
                let chosen = self.preferences.language.as_deref();
                // Under its button on the page of the settings.
                let (at, anchor) = at.map_or((above, Anchor::BottomRight), |at| (at, Anchor::TopRight));
                (tongue_items(chosen), at, anchor)
            }
            Opened::Rule(index) => (self.rule_items(index), at.unwrap_or_default(), Anchor::TopRight),
            Opened::Updates => {
                let below = point(window.viewport_size().width - px(8.), px(BARS));
                (self.update_items(), below, Anchor::TopRight)
            }
        };
        let menu = cx.new(|cx| {
            let menu = Menu::new(items, at, anchor, cx);
            if opened == Opened::Tongues {
                menu.in_two_columns()
            } else {
                menu
            }
        });
        let subscription = cx.subscribe_in(&menu, window, |this, _, event, window, cx| match event {
            MenuEvent::Chosen(command) => {
                this.close_menu(window, cx);
                this.run(command.clone(), window, cx);
            }
            MenuEvent::Closed => this.close_menu(window, cx),
            MenuEvent::Beside(by) => {
                if let Some((Opened::Bar(index), ..)) = this.menu {
                    let next = (index as isize + by).rem_euclid(titles().len() as isize) as usize;
                    this.open_menu(Opened::Bar(next), None, window, cx);
                }
            }
        });
        window.focus(&menu.focus_handle(cx), cx);
        self.menu = Some((opened, menu, subscription));
        cx.notify();
    }

    fn rule_items(&self, index: usize) -> Vec<Item> {
        let Some((extension, rule)) = self.preferences.extensions.iter().nth(index) else {
            return Vec::new();
        };
        let item = |label: String, language: Option<syntax::Language>| {
            let is_chosen = rule.language.as_deref() == language.as_ref().map(syntax::Language::name);
            Item::new(label, "", Command::SpeakAlways(extension.clone(), language)).checked(is_chosen)
        };
        let languages = syntax::Language::all().into_iter();
        [item(tr("Automatique", "Automatic").to_owned(), None), Item::Line]
            .into_iter()
            .chain(languages.map(|language| item(language.name().to_owned(), Some(language))))
            .collect()
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.take().is_some() {
            self.focus_text(window, cx);
            cx.notify();
        }
    }

    fn bar_items(&self, index: usize, cx: &App) -> Vec<Item> {
        let has_text = self.editor().is_some();
        let kind = self.active().and_then(|document| document.kind(cx));
        let has_words = has_text || matches!(kind, Some(Kind::Word | Kind::Pdf));
        let view = self.active().map(|document| document.view).unwrap_or_default();
        match index {
            0 => {
                let mut recent: Vec<_> = self
                    .recent
                    .iter()
                    .enumerate()
                    .map(|(index, path)| {
                        let name = match path.file_name().filter(|_| self.is_draft(path)) {
                            Some(name) => format!("{} ({})", name.to_string_lossy(), tr("brouillon", "draft")),
                            None => path.to_string_lossy().into_owned(),
                        };
                        Item::new(name, "", Command::OpenRecent(index))
                    })
                    .collect();
                if !recent.is_empty() {
                    recent.push(Item::Line);
                    if self.recent.iter().any(|path| self.is_draft(path)) {
                        let label = tr("Dossier des brouillons", "Folder of the drafts");
                        recent.push(Item::new(label, "", Command::ShowDrafts));
                    }
                    recent.push(Item::new(
                        tr("Effacer la liste", "Clear the list"),
                        "",
                        Command::ClearRecent,
                    ));
                }
                let mut items = vec![
                    Item::new(tr("Nouveau", "New"), "Ctrl+N", Command::New),
                    Item::new(tr("Ouvrir...", "Open..."), "Ctrl+O", Command::Open),
                    Item::More {
                        label: tr("Récents", "Open Recent").into(),
                        items: recent,
                    },
                    Item::Line,
                    Item::new(tr("Enregistrer", "Save"), "Ctrl+S", Command::Save).enabled(has_text),
                    Item::new(tr("Enregistrer sous...", "Save As..."), "Ctrl+Shift+S", Command::SaveAs)
                        .enabled(has_text),
                ];
                if win::print::can_print() {
                    let print = Item::new(tr("Imprimer...", "Print..."), "Ctrl+P", Command::Print);
                    items.push(print.enabled(self.can_print()));
                }
                items.extend([
                    Item::Line,
                    Item::new(tr("Fermer l'onglet", "Close Tab"), "Ctrl+W", Command::CloseTab),
                    Item::new(tr("Quitter", "Exit"), "Ctrl+Q", Command::Quit),
                ]);
                items
            }
            1 => vec![
                Item::new(tr("Annuler", "Undo"), "Ctrl+Z", Command::Undo).enabled(has_text),
                Item::new(tr("Rétablir", "Redo"), "Ctrl+Y", Command::Redo).enabled(has_text),
                Item::Line,
                Item::new(tr("Couper", "Cut"), "Ctrl+X", Command::Cut).enabled(has_text),
                Item::new(tr("Copier", "Copy"), "Ctrl+C", Command::Copy).enabled(has_text),
                Item::new(tr("Coller", "Paste"), "Ctrl+V", Command::Paste).enabled(has_text),
                Item::new(tr("Tout sélectionner", "Select All"), "Ctrl+A", Command::SelectAll).enabled(has_text),
                Item::Line,
                Item::new(tr("Rechercher...", "Find..."), "Ctrl+F", Command::Find).enabled(has_words),
                Item::new(tr("Remplacer...", "Replace..."), "Ctrl+H", Command::Replace).enabled(has_text),
                Item::new(tr("Aller à la ligne...", "Go to Line..."), "Ctrl+G", Command::GotoLine).enabled(has_text),
                Item::Line,
                Item::new(tr("Paramètres", "Settings"), "Ctrl+,", Command::ShowSettings),
            ],
            2 => vec![
                Item::new(
                    if self.active().is_some_and(|document| document.has_pages(cx)) {
                        tr("Document Word", "Word Document")
                    } else if self
                        .active()
                        .is_some_and(|document| document.is_svg(cx) || document.is_picture(cx))
                    {
                        tr("Image", "Picture")
                    } else if self.active().is_some_and(|document| document.is_diagram(cx)) {
                        tr("Schéma draw.io", "draw.io Diagram")
                    } else if self.active().is_some_and(|document| document.is_json(cx)) {
                        tr("Tableau JSON", "JSON Table")
                    } else {
                        tr("Aperçu Markdown", "Markdown Preview")
                    },
                    "Ctrl+Shift+M",
                    Command::NextPreview,
                )
                .enabled(has_text || self.active().is_some_and(|document| document.is_picture(cx)))
                .checked(view != View::Text),
                Item::Line,
                Item::new(tr("Retour à la ligne", "Word Wrap"), "Alt+Z", Command::Wrap)
                    .checked(self.wraps(self.active().and_then(|document| document.path.as_deref()))),
                Item::new(tr("Effet d'écriture", "Typing Effect"), "", Command::Ink).checked(self.preferences.ink),
                Item::Line,
                Item::new(tr("Agrandir", "Zoom In"), "Ctrl++", Command::LargerText),
                Item::new(tr("Réduire", "Zoom Out"), "Ctrl+-", Command::SmallerText),
                Item::new(tr("Taille normale", "Normal Size"), "Ctrl+0", Command::NormalText),
                Item::Line,
                Item::More {
                    label: tr("Thème", "Theme").into(),
                    items: self.theme_items(),
                },
                Item::new(tr("Langue...", "Language..."), "", Command::ShowTongues),
            ],
            _ => {
                let mut items = vec![Item::new("GitHub", "", Command::GitHub)];
                if !add_on::is_running() {
                    items.extend(self.update_items());
                }
                items.push(Item::Line);
                if self.can_install(cx) {
                    items.push(Item::new(
                        tr("Installer sur cet ordinateur...", "Install on This Computer..."),
                        "",
                        Command::Install,
                    ));
                }
                if self.can_be_default() {
                    items.push(Item::new(
                        tr("Application par défaut...", "Default App..."),
                        "",
                        Command::ChooseDefault,
                    ));
                }
                items.push(Item::new(tr("À propos", "About"), "", Command::About));
                items
            }
        }
    }

    /// The one that was chosen, or the first one.
    pub fn theme(&self) -> Theme {
        let chosen = self.preferences.theme.as_deref().and_then(Theme::of);
        match chosen {
            Some(Theme::Rustyfiles) | None if self.told.is_some() => Theme::Rustyfiles,
            Some(Theme::Rustyfiles) | None => Theme::Lucid,
            Some(theme) => theme,
        }
    }

    pub fn themes(&self) -> impl Iterator<Item = Theme> {
        let has_told = self.told.is_some();
        Theme::ALL
            .into_iter()
            .filter(move |theme| *theme != Theme::Rustyfiles || has_told)
    }

    fn theme_items(&self) -> Vec<Item> {
        let shown = self.theme();
        self.themes()
            .map(|theme| Item::new(theme.name(), "", Command::Theme(theme)).checked(theme == shown))
            .chain(self.material_items())
            .collect()
    }

    pub fn material(&self) -> Option<Material> {
        self.preferences.material.as_deref().and_then(Material::of)
    }

    /// Not where Windows has none, nor in the look of rustyfiles, which tells its own.
    pub fn offers_materials(&self) -> bool {
        self.has_materials && self.theme() != Theme::Rustyfiles
    }

    fn material_items(&self) -> Vec<Item> {
        if !self.offers_materials() {
            return Vec::new();
        }
        let shown = self.material();
        let solid = Item::new(tr("Uni", "Solid"), "", Command::Material(None)).checked(shown.is_none());
        let others = Material::ALL.map(|material| {
            Item::new(material.name(), "", Command::Material(Some(material))).checked(shown == Some(material))
        });
        [Item::Line, solid].into_iter().chain(others).collect()
    }

    fn update_items(&self) -> Vec<Item> {
        vec![
            Item::new(
                tr("Rechercher une mise à jour", "Check for Updates"),
                "",
                Command::CheckUpdates,
            ),
            Item::new(
                tr("Mises à jour automatiques", "Automatic Updates"),
                "",
                Command::AutomaticUpdates,
            )
            .checked(self.preferences.automatic_updates),
        ]
    }

    // What a command does.

    pub fn run(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        if self.dialog.is_some() {
            return;
        }
        self.menu = None;
        if self.settings.is_some() && !command.is_setting() {
            self.close_settings(window, cx);
            if command == Command::CloseTab {
                return;
            }
        }
        let editor = self.editor();
        let written = self.part_editor().or(editor.clone());
        macro_rules! edit {
            ($($call:tt)*) => {
                if let Some(editor) = written {
                    self.focus_text(window, cx);
                    editor.update(cx, |editor, cx| editor.$($call)*(window, cx));
                }
            };
        }
        match command {
            Command::New => _ = self.add_text(None, Rope::new(), window, cx),
            Command::Open => self.choose_files(window, cx),
            Command::OpenRecent(index) => {
                if let Some(path) = self.recent.get(index).cloned() {
                    self.open_files(vec![path], window, cx);
                }
            }
            Command::ShowDrafts => {
                if let Some(store) = &self.store {
                    cx.open_with_system(&store.drafts());
                }
            }
            Command::HideNotice => self.hide_notice(cx),
            Command::SaveByItself => {
                self.tabs.update(cx, |tabs, cx| tabs.set_auto_save(true, cx));
                self.set_auto_save(true, cx);
            }
            Command::ClearRecent => {
                self.recent.clear();
                if let Some(store) = self.store.clone() {
                    let (writer, turn) = self.writers.recent.turn();
                    cx.background_executor()
                        .spawn(async move {
                            if let Err(error) = writer.write(turn, || store.clear_recent()) {
                                log::warn!("the recent files are not cleared: {error}");
                            }
                        })
                        .detach();
                }
            }
            Command::Save => self.save(self.active, false, window, cx),
            Command::SaveAs => self.save_as(self.active, false, window, cx),
            Command::CloseTab => self.close_tab(self.active, window, cx),
            Command::ReopenTab => {
                if let Some(path) = self.closed.pop() {
                    self.open_files(vec![path], window, cx);
                }
            }
            Command::Quit => {
                if self.may_close(window, cx) {
                    self.leave(window, cx);
                }
            }
            Command::Undo => edit!(undo),
            Command::Redo => edit!(redo),
            Command::Cut => edit!(cut),
            Command::Copy => edit!(copy),
            Command::Paste => edit!(paste),
            Command::SelectAll => edit!(select_all),
            Command::Find if self.find_in_view(window, cx) => {}
            Command::Find | Command::Replace | Command::GotoLine => {
                self.end_part(cx);
                if self.active().is_some_and(|document| document.view == View::Preview) {
                    self.set_view(View::Side, window, cx);
                }
                if let Some(editor) = editor {
                    editor.update(cx, |editor, cx| match command {
                        Command::GotoLine => editor.show_goto(window, cx),
                        _ => editor.show_find(command == Command::Replace, window, cx),
                    });
                }
            }
            Command::NextTab => self.step_tab(1, window, cx),
            Command::PreviousTab => self.step_tab(-1, window, cx),
            Command::NextPreview => {
                let view = self.active().map(|document| document.view).unwrap_or_default();
                self.set_view(next_view(view), window, cx);
            }
            Command::Wrap => {
                let path = self.active().and_then(|document| document.path.clone());
                let wrap = !self.wraps(path.as_deref());
                // The file that is seen changes, whoever decides about it.
                let rule = rule_of(&self.preferences.extensions, path.as_deref());
                if rule.is_some_and(|rule| rule.wrap.is_some()) {
                    self.change_rule(&extension_of(path.as_deref()), cx, |rule| rule.wrap = Some(wrap));
                } else {
                    self.preferences.wrap = wrap;
                    self.apply_preferences(cx);
                }
            }
            Command::Ink => {
                self.preferences.ink = !self.preferences.ink;
                self.apply_preferences(cx);
            }
            Command::LargerText => self.set_text_size(self.preferences.text_size + 1., cx),
            Command::SmallerText => self.set_text_size(self.preferences.text_size - 1., cx),
            Command::NormalText => self.set_text_size(Preferences::default().text_size, cx),
            Command::GitHub => win::window::open_url(updater::REPOSITORY_URL),
            Command::CheckUpdates => self.check_for_updates(true, cx),
            Command::AutomaticUpdates => {
                self.preferences.automatic_updates = !self.preferences.automatic_updates;
                self.save_preferences(cx);
                if self.preferences.automatic_updates {
                    self.say(
                        tr("Mises à jour automatiques activées", "Automatic updates are on"),
                        true,
                        cx,
                    );
                    self.check_for_updates(false, cx);
                } else {
                    let text = tr("Mises à jour automatiques arrêtées", "Automatic updates are off");
                    self.say(text, true, cx);
                }
            }
            Command::Install => self.install(window, cx),
            Command::ChooseDefault => self.ask_to_choose_default(window, cx),
            Command::Restart => self.restart(window, cx),
            Command::OpenRelease => self.open_release(),
            Command::PostponeUpdate(later) => self.updates.postpone(later),
            Command::About => self.about(window, cx),
            Command::ReadAs(encoding) => self.read_as(encoding, window, cx),
            Command::SaveIn(encoding) => self.change_format(cx, |document| document.encoding = encoding),
            Command::EndLines(ending) => self.change_format(cx, |document| document.line_ending = ending),
            Command::Theme(theme) => {
                self.preferences.theme = Some(theme.code().to_owned());
                self.save_preferences(cx);
                self.dress(window, cx);
            }
            Command::Material(material) => {
                self.preferences.material = material.map(|material| material.code().to_owned());
                self.save_preferences(cx);
                self.dress(window, cx);
            }
            Command::ShowTongues => self.open_menu(Opened::Tongues, None, window, cx),
            Command::Tongue(language) => self.set_tongue(language, window, cx),
            Command::Print => self.print(window, cx),
            Command::StopPrinting => {
                if let Some((progress, _)) = &self.printing {
                    progress.stop();
                }
            }
            Command::ShowSettings if self.settings.is_some() => self.close_settings(window, cx),
            Command::ShowSettings => self.show_settings(window, cx),
            Command::SpeakAlways(extension, language) => {
                self.change_rule(&extension, cx, |rule| {
                    rule.language = language.map(|language| language.name().to_owned());
                });
                self.focus_text(window, cx);
            }
            Command::Speak(language) => {
                if let Some(editor) = editor {
                    editor.update(cx, |editor, cx| editor.set_language(language, cx));
                    self.end_part(cx);
                    // A table or a page now.
                    let id = self.active;
                    if let Some(document) = self.document_mut(id) {
                        document.previewed = None;
                    }
                    self.show_preview(window, cx);
                    self.focus_text(window, cx);
                    self.session_changed(cx);
                }
            }
        }
        cx.notify();
    }

    fn change_format(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Document)) {
        let id = self.active;
        let Some(document) = self.document_mut(id) else { return };
        let before = (document.encoding, document.line_ending);
        change(document);
        document.refused = None;
        if before != (document.encoding, document.line_ending)
            && let Some(editor) = document.editor().cloned()
        {
            let is_mixed = before.1 == LineEnding::Mixed && document.line_ending != LineEnding::Mixed;
            editor.update(cx, |editor, cx| {
                // A mixed text kept every `\r` as it was: they are line endings like the others now.
                if is_mixed {
                    let text = editor.text().to_string().replace("\r\n", "\n").replace('\r', "\n");
                    editor.replace_all_text(Rope::from_str(&text), cx);
                }
                editor.mark_modified(cx);
            });
            self.show_tabs(cx);
            self.session_changed(cx);
            self.saves_soon(cx);
        }
    }

    fn set_text_size(&mut self, size: f32, cx: &mut Context<Self>) {
        self.preferences.text_size = size.clamp(*TEXT_SIZES.start(), *TEXT_SIZES.end());
        self.apply_preferences(cx);
    }

    pub fn apply_preferences(&mut self, cx: &mut Context<Self>) {
        let Preferences { ink, text_size, .. } = self.preferences;
        for document in &self.documents {
            let wrap = self.wraps(document.path.as_deref());
            if let Some(editor) = document.editor() {
                editor.update(cx, |editor, cx| {
                    editor.set_wrap(wrap, cx);
                    editor.set_ink(ink, cx);
                    editor.set_text_size(text_size, cx);
                });
            }
            if let Some(preview) = &document.preview {
                preview.update(cx, |preview, cx| preview.set_text_size(text_size, cx));
            }
            if let Some(table) = &document.table {
                table.update(cx, |table, cx| table.set_text_size(text_size, cx));
            }
        }
        self.save_preferences(cx);
    }

    fn set_tongue(&mut self, language: Option<Language>, window: &mut Window, cx: &mut Context<Self>) {
        self.preferences.language = language.map(|language| language.code().to_owned());
        self.save_preferences(cx);
        self.speak(language.unwrap_or_else(win::i18n::by_default), window, cx);
        self.focus_text(window, cx);
    }

    fn speak(&mut self, language: Language, window: &mut Window, cx: &mut Context<Self>) {
        win::i18n::choose(language);
        for document in &self.documents {
            if let Some(editor) = document.editor() {
                editor.update(cx, |editor, cx| editor.change_language(window, cx));
            }
            if let Some(table) = &document.table {
                table.update(cx, |table, cx| table.change_language(cx));
            }
        }
        if let Some(settings) = &self.settings {
            settings.update(cx, |settings, cx| settings.change_language(window, cx));
        }
        self.show_tabs(cx);
        // Also what is kept from the last picture.
        window.refresh();
    }

    /// rustyfiles has another look, or another language.
    pub fn take_look(&mut self, told: Told, window: &mut Window, cx: &mut Context<Self>) {
        if self.told.as_ref() == Some(&told) {
            return;
        }
        win::i18n::follow(told.language);
        if self.preferences.language.is_none() && win::i18n::language() != told.language {
            self.speak(told.language, window, cx);
        }
        self.told = Some(told);
        if self.theme() == Theme::Rustyfiles {
            self.dress(window, cx);
        }
    }

    /// `None`: our own colours.
    pub fn look(&self) -> Option<Look> {
        match self.theme() {
            Theme::Rustyfiles => self.told_look(),
            theme => theme.look(),
        }
    }

    /// The one of rustyfiles, chosen or not.
    pub fn told_look(&self) -> Option<Look> {
        self.told.as_ref().map(|told| told.look.clone())
    }

    pub fn behind(&self) -> Behind {
        match &self.told {
            Some(told) if self.theme() == Theme::Rustyfiles => told.behind,
            _ => Behind {
                material: self.material(),
                ..Behind::SOLID
            },
        }
    }

    /// Gives the window its theme.
    pub fn dress(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (look, behind) = (self.look(), self.behind());
        host::follow(look.as_ref());
        self.light_pages(cx);
        let window = window.window_handle();
        cx.spawn(async move |_, cx| host::dress(look.as_ref(), behind, &window, cx))
            .detach();
    }

    fn about(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = format!(
            "{} {}\n{}\n{}",
            tr("Version", "Version"),
            crate::version(),
            tr(
                "Un éditeur de texte rapide, en Rust. Licence MIT.",
                "A fast text editor, in Rust. MIT license.",
            ),
            tr(
                "Non affilié à Sublime HQ ni à la Rust Foundation.",
                "Not affiliated with Sublime HQ or the Rust Foundation.",
            ),
        );
        let choices = vec![
            Choice::nothing("OK"),
            Choice::new("GitHub", |_, _| win::window::open_url(updater::REPOSITORY_URL)),
        ];
        let dialog = cx.new(|cx| Dialog::new(crate::NAME, text, choices, cx).with_logo());
        self.show_dialog(dialog, window, cx);
    }

    // The end.

    /// The same tabs in another program: the installed one, or the new version.
    pub fn go_on_with(&mut self, program: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_demo {
            return;
        }
        self.next = Some(program);
        if self.may_close(window, cx) {
            self.leave(window, cx);
        }
    }

    /// The window goes, once nothing is left to ask.
    fn leave(&mut self, window: &mut Window, _: &mut Context<Self>) {
        if let Some(program) = self.next.take() {
            // The kept tabs come back by themselves.
            let is_forgotten = self.preferences.forget_tabs || self.store.is_none();
            let paths = self.documents.iter().filter_map(|document| document.path.clone());
            let files = if is_forgotten { paths.collect() } else { Vec::new() };
            crate::go_on_with(crate::Next { program, files });
        }
        window.remove_window();
    }

    pub fn may_close(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.can_close || self.is_demo {
            return true;
        }
        if self.dialog.is_some() {
            return false;
        }
        self.save_quietly(cx);
        if self.documents.iter().any(|document| document.is_saving) || self.writers.is_saving() {
            // The end of the program would cut them off.
            self.close_after_saving(window, cx);
            return false;
        }
        self.remember_window(window, cx);
        self.save_preferences_now();
        if self.preferences.forget_tabs || self.store.is_none() {
            // Texts without a file were never meant to stay: the button says so. But who only changes program is not done.
            // With automatic saving, one that is left could not be written.
            let is_meant = self.preferences.forget_tabs && self.next.is_none() && !self.preferences.auto_save;
            let unsaved = |document: &&Document| document.has_unsaved(cx) && (document.path.is_some() || !is_meant);
            let names: Vec<String> = self
                .documents
                .iter()
                .filter(unsaved)
                .map(|document| document.title(cx).to_string())
                .collect();
            if names.is_empty() {
                return true;
            }
            self.ask_to_quit(names.join("\n"), window, cx);
            return false;
        }
        match self.keep_session_now(cx) {
            Ok(()) => true,
            Err(error) => {
                log::error!("the session is not saved: {error}");
                let any = self.documents.iter().any(|document| document.has_unsaved(cx));
                if any {
                    let text = tr(
                        "Les textes non enregistrés ne peuvent pas être gardés pour la prochaine fois.",
                        "The unsaved texts cannot be kept for the next time.",
                    );
                    self.ask_to_quit(format!("{text}\n{error}"), window, cx);
                }
                !any
            }
        }
    }

    fn close_after_saving(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.closing.is_some() {
            return;
        }
        self.say(tr("Enregistrement en cours...", "Saving..."), true, cx);
        self.closing = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(SAVES).await;
            _ = this.update_in(cx, |this, window, cx| {
                this.closing = None;
                // Asks as always if a save failed.
                if this.may_close(window, cx) {
                    this.leave(window, cx);
                }
            });
        }));
    }

    /// The program ends, whoever wants it.
    pub fn keep_all(&mut self, cx: &mut Context<Self>) {
        if self.is_demo {
            return;
        }
        self.save_preferences_now();
        if !self.preferences.forget_tabs
            && !self.can_close
            && let Err(error) = self.keep_session_now(cx)
        {
            log::error!("the session is not saved: {error}");
        }
        // Windows gives a program five seconds. The kept tabs are safe by now, and learn what was saved.
        if !self.can_close
            && self.save_before_the_end(Duration::from_secs(2), cx)
            && !self.preferences.forget_tabs
            && let Err(error) = self.keep_session_now(cx)
        {
            log::error!("the session is not saved: {error}");
        }
        self.writers.wait_for_saves(Duration::from_secs(2));
    }

    fn ask_to_quit(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        let leaves = this.clone();
        let stay = move |_: &mut Window, cx: &mut App| _ = this.update(cx, |this, _| this.next = None);
        let choices = vec![
            Choice::new(tr("Rester", "Stay"), stay.clone()),
            Choice::new(
                tr("Quitter sans enregistrer", "Exit without saving"),
                move |window, cx| {
                    _ = leaves.update(cx, |this, cx| {
                        this.can_close = true;
                        this.leave(window, cx);
                    });
                },
            ),
            Choice::new(tr("Annuler", "Cancel"), stay),
        ];
        self.ask(
            tr("Changements non enregistrés", "Unsaved changes"),
            text,
            choices,
            window,
            cx,
        );
    }

    fn divide(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.divides {
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            self.divides = false;
            return;
        }
        let (page, at) = (self.page.get(), event.position);
        let (x, y) = (
            (at.x - page.left()) / page.size.width.max(px(1.)),
            (at.y - page.top()) / page.size.height.max(px(1.)),
        );
        let share = match self.side(cx) {
            Side::Right => x,
            Side::Left => 1. - x,
            Side::Below => y,
            Side::Above => 1. - y,
        };
        self.share = share.clamp(0.2, 0.8);
        cx.notify();
    }

    fn body(&mut self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(settings) = &self.settings {
            return settings.clone().into_any_element();
        }
        let Some(document) = self.active() else {
            return div().into_any_element();
        };
        let editor = match &document.body {
            Body::Bytes(view) => {
                let docx = document.docx.clone().map(AnyView::from);
                return match docx.or(document.pages.clone().map(AnyView::from)) {
                    Some(pages) if document.view == View::Preview => {
                        pages.cached(StyleRefinement::default().size_full()).into_any_element()
                    }
                    _ => view.clone().into_any_element(),
                };
            }
            Body::Text(editor) => editor.clone(),
        };
        let shown = if document.is_svg(cx) {
            document.pages.clone().map(AnyView::from)
        } else if document.is_diagram(cx) {
            document.diagram.clone().map(AnyView::from)
        } else if document.is_json(cx) {
            document.table.clone().map(AnyView::from)
        } else {
            document.preview.clone().map(AnyView::from)
        };
        let shown = shown.map(|shown| shown.cached(StyleRefinement::default().size_full()).into_any_element());
        match (document.view, shown) {
            (View::Side, Some(shown)) => self.both(editor, shown, cx),
            (View::Preview, Some(shown)) => shown,
            _ => editor.into_any_element(),
        }
    }

    /// The text and its preview, with a bar between them that moves.
    fn both(&mut self, editor: Entity<Editor>, preview: AnyElement, cx: &mut Context<Self>) -> AnyElement {
        let side = self.side(cx);
        let is_row = matches!(side, Side::Right | Side::Left);
        let page = self.page.clone();
        let measured = canvas(move |bounds, _, _| page.set(bounds), |_, (), _, _| ())
            .absolute()
            .size_full();
        let text = div()
            .flex_none()
            .map(|text| {
                if is_row {
                    text.h_full().w(relative(self.share))
                } else {
                    text.w_full().h(relative(self.share))
                }
            })
            .child(editor)
            .into_any_element();
        let divider = div()
            .id("divider")
            .flex_none()
            .map(|divider| {
                if is_row {
                    divider.h_full().w(px(5.)).cursor_col_resize()
                } else {
                    divider.w_full().h(px(5.)).cursor_row_resize()
                }
            })
            .bg(theme::tab_bar())
            .hover(|divider| divider.bg(theme::accent()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, _| {
                    window.prevent_default();
                    this.divides = true;
                }),
            )
            .into_any_element();
        let shown = div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .child(preview)
            .child(self.handle(cx))
            .into_any_element();
        let mut parts = [text, divider, shown];
        if matches!(side, Side::Left | Side::Above) {
            parts.reverse();
        }
        div()
            .relative()
            .size_full()
            .flex()
            .when(!is_row, |both| both.flex_col())
            .on_mouse_move(cx.listener(Self::divide))
            .child(measured)
            .children(parts)
            .children(self.landing_view(cx))
            .into_any_element()
    }
}

fn titles() -> [&'static str; 4] {
    [
        tr("Fichier", "File"),
        tr("Édition", "Edit"),
        tr("Affichage", "View"),
        tr("Aide", "Help"),
    ]
}

impl Render for Workspace {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let title = match self.active() {
            Some(document) => {
                let shown = match &document.path {
                    Some(path) if !document.is_draft => path.to_string_lossy().into_owned(),
                    _ => document.title(cx).to_string(),
                };
                let mark = if document.has_unsaved(cx) { " •" } else { "" };
                format!("{shown}{mark} - {}", crate::NAME)
            }
            None => crate::NAME.to_owned(),
        };
        if self.title != title {
            window.set_window_title(&title);
            self.title = title;
        }
        let open = match self.menu {
            Some((Opened::Bar(index), ..)) => Some(index),
            _ => None,
        };
        let this = cx.weak_entity();
        let bar = menu::bar(titles(), open, &self.places, move |index, is_click, window, cx| {
            _ = this.update(cx, |this, cx| match (open, is_click) {
                (Some(shown), true) if shown == index => this.close_menu(window, cx),
                (Some(shown), false) if shown != index => this.open_menu(Opened::Bar(index), None, window, cx),
                (_, true) => this.open_menu(Opened::Bar(index), None, window, cx),
                _ => {}
            });
        });
        div()
            .key_context("Lucid")
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, run: &Run, window, cx| this.run(run.0.clone(), window, cx)))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "f10" && this.menu.is_none() {
                    this.open_menu(Opened::Bar(0), None, window, cx);
                }
                if event.keystroke.key == "escape" && this.end_part(cx).is_some() {
                    this.focus_text(window, cx);
                }
            }))
            .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                let by = event.delta.pixel_delta(px(20.)).y;
                if event.modifiers.control && by != px(0.) {
                    let command = if by > px(0.) {
                        Command::LargerText
                    } else {
                        Command::SmallerText
                    };
                    this.run(command, window, cx);
                }
            }))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.open_files(paths.paths().to_vec(), window, cx);
            }))
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .font_family(fonts::text())
            .text_size(px(fonts::size()))
            .when(!theme::lets_through(), |all| all.bg(theme::ground()))
            .child(bar)
            // Drawn again only when it changes, and not with each blink of the caret.
            .child(
                self.tabs
                    .clone()
                    .cached(StyleRefinement::default().flex_none().w_full().h(px(tabs::HEIGHT))),
            )
            .children(self.strip(cx))
            .children(self.settings.is_none().then(|| self.notice_strip(cx)).flatten())
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .bg(theme::ground())
                    .child(self.body(cx)),
            )
            .child(self.status_bar(cx))
            .children(self.menu.as_ref().map(|(_, menu, _)| menu.clone()))
            .children(self.dialog.as_ref().map(|(dialog, _)| dialog.clone()))
    }
}
