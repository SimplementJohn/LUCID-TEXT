//! The bar at the bottom: find, replace, go to a line. Searches run in the background, the newest one wins.

use std::{
    ops::Range,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use buffer::{
    Change, LF, Selection, Selections, motion,
    search::{Found, Query, Search},
};
use gpui_kit::{
    component::{
        Sizable as _,
        input::{Input, InputEvent, InputState},
    },
    prelude::FluentBuilder,
    *,
};
use ui_kit::{fonts, theme, tr, tr_count};

use crate::{
    Editor,
    keys::{self, CloseBar, FindNext, FindPrevious, ReplaceAll, ReplaceOne},
};

/// Matches that are kept and lit. Replacing has no such limit.
const MOST: usize = 1_000_000;
/// After more changes at once, the old matches are not worth moving.
const MOST_MOVED: usize = 8;
/// Characters of a selection that become the text to find.
const LONGEST: usize = 200;

#[derive(Clone, Copy, PartialEq)]
enum Open {
    Closed,
    Find,
    Replace,
    Goto,
}

/// What to do with the matches once they are there.
#[derive(Clone, Copy, PartialEq)]
enum Then {
    /// Only light them.
    Show,
    /// Select the first one from here on: the text to find is being typed.
    From(usize),
    Next,
    Previous,
}

pub struct SearchBar {
    open: Open,
    find: Entity<InputState>,
    pub with: Entity<InputState>,
    line: Entity<InputState>,
    regex: bool,
    case: bool,
    word: bool,
    /// The last text that was looked for.
    wanted: String,
    search: Option<Search>,
    found: Found,
    /// The version of the text that `found` belongs to.
    searched: Option<u64>,
    /// Where the caret was when the bar opened.
    origin: Selections,
    then: Then,
    newest: Arc<AtomicU64>,
    work: Option<Task<()>>,
    replacing: Option<Task<()>>,
    _typed: [Subscription; 3],
}

/// What the empty fields say: find, replace, line.
fn hints() -> [&'static str; 3] {
    [
        tr("Rechercher", "Find"),
        tr("Remplacer par", "Replace with"),
        tr("Ligne, ou ligne:colonne", "Line, or line:column"),
    ]
}

impl SearchBar {
    fn new(window: &mut Window, cx: &mut Context<Editor>) -> Self {
        let [find, with, line] = hints().map(|hint| cx.new(|cx| InputState::new(window, cx).placeholder(hint)));
        let typed = [
            cx.subscribe_in(&find, window, |editor, _, event, window, cx| match event {
                InputEvent::Change => editor.typed_to_find(cx),
                InputEvent::PressEnter { shift, .. } => editor.find(!shift, window, cx),
                _ => {}
            }),
            cx.subscribe_in(&with, window, |editor, _, event, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    editor.replace_one(window, cx);
                }
            }),
            cx.subscribe_in(&line, window, |editor, _, event, window, cx| match event {
                InputEvent::Change => editor.go_to_typed_line(cx),
                InputEvent::PressEnter { .. } => {
                    editor.go_to_typed_line(cx);
                    editor.hide_bar(window, cx);
                }
                _ => {}
            }),
        ];
        Self {
            open: Open::Closed,
            find,
            with,
            line,
            regex: false,
            case: false,
            word: false,
            wanted: String::new(),
            search: None,
            found: Found::default(),
            searched: None,
            origin: Selections::default(),
            then: Then::Show,
            newest: Arc::default(),
            work: None,
            replacing: None,
            _typed: typed,
        }
    }

    fn finds(&self) -> bool {
        matches!(self.open, Open::Find | Open::Replace)
    }

    /// The match that is selected, from 0.
    fn index_of(&self, range: &Range<usize>) -> Option<usize> {
        let index = self.found.matches.partition_point(|one| one.start < range.start);
        (self.found.matches.get(index) == Some(range)).then_some(index)
    }
}

impl Editor {
    /// Opens the bar with what is selected. `replace`: with the second row.
    pub fn show_find(&mut self, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        let main = self.buffer.selections().main();
        let selected = self.buffer.text().slice(main.range());
        let selected = (!main.is_empty() && selected.len() <= LONGEST).then(|| selected.to_string());
        let selected = selected.filter(|text| !text.contains('\n'));
        let origin = self.buffer.selections().clone();
        let bar = self.bar.get_or_insert_with(|| SearchBar::new(window, cx));
        bar.open = if replace { Open::Replace } else { Open::Find };
        bar.origin = origin;
        let find = bar.find.clone();
        if let Some(selected) = selected {
            // In an expression it stands for itself.
            let text = if bar.regex { escape(&selected) } else { selected };
            find.update(cx, |field, cx| field.set_value(text, window, cx));
        }
        find.update(cx, |field, cx| {
            field.focus(window, cx);
            field.select_all(window, cx);
        });
        self.search(Then::Show, cx);
        cx.notify();
    }

    /// The fields keep their words: the language is another one now.
    pub fn change_language(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(bar) = &self.bar {
            for (field, hint) in [&bar.find, &bar.with, &bar.line].into_iter().zip(hints()) {
                field.update(cx, |field, cx| field.set_placeholder(hint, window, cx));
            }
        }
    }

    pub fn show_goto(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let origin = self.buffer.selections().clone();
        let bar = self.bar.get_or_insert_with(|| SearchBar::new(window, cx));
        bar.open = Open::Goto;
        bar.origin = origin;
        bar.line.clone().update(cx, |field, cx| {
            field.set_value("", window, cx);
            field.focus(window, cx);
        });
        cx.notify();
    }

    pub(crate) fn has_open_bar(&self) -> bool {
        self.bar.as_ref().is_some_and(|bar| bar.open != Open::Closed)
    }

    /// Escape: a line that was only looked at is left again.
    pub(crate) fn close_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(bar) = self.bar.as_ref().filter(|bar| bar.open == Open::Goto) {
            let origin = bar.origin.clone();
            self.set_selections(origin, true, cx);
        }
        self.hide_bar(window, cx);
    }

    fn hide_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(bar) = &mut self.bar {
            bar.open = Open::Closed;
        }
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// For the drawing.
    pub(crate) fn found_within(&self, range: Range<usize>) -> &[Range<usize>] {
        let Some(bar) = self.bar.as_ref().filter(|bar| bar.finds()) else {
            return &[];
        };
        let matches = &bar.found.matches;
        let from = matches.partition_point(|one| one.end <= range.start);
        let to = matches.partition_point(|one| one.start < range.end);
        &matches[from..to.max(from)]
    }

    /// The old matches move with the text until the new ones are there.
    pub(crate) fn text_changed(&mut self, changes: &[Change], cx: &mut Context<Self>) {
        let Some(bar) = self.bar.as_mut() else { return };
        bar.searched = None;
        if !bar.finds() {
            return;
        }
        if changes.len() > MOST_MOVED {
            bar.found = Found::default();
        }
        for change in changes {
            bar.found
                .matches
                .retain(|one| one.end <= change.start || one.start >= change.old_end);
            let first = bar.found.matches.partition_point(|one| one.end <= change.start);
            for one in &mut bar.found.matches[first..] {
                *one = change.map(one.start)..change.map(one.end).max(change.map(one.start));
            }
        }
        self.search(Then::Show, cx);
    }

    fn typed_to_find(&mut self, cx: &mut Context<Self>) {
        // The field also says so for Enter, which changes nothing.
        let is_new = |bar: &SearchBar| bar.find.read(cx).value() != bar.wanted;
        if self.bar.as_ref().is_some_and(is_new) {
            self.search_from_origin(cx);
        }
    }

    fn search_from_origin(&mut self, cx: &mut Context<Self>) {
        let Some(bar) = &self.bar else { return };
        let origin = bar.origin.main().start();
        self.search(Then::From(origin), cx);
    }

    /// Looks for all matches in the background.
    fn search(&mut self, then: Then, cx: &mut Context<Self>) {
        let (text, version) = (self.buffer.text().clone(), self.buffer.version());
        let Some(bar) = &mut self.bar else { return };
        let query = Query {
            text: bar.find.read(cx).value().to_string(),
            regex: bar.regex,
            case: bar.case,
            word: bar.word,
        };
        let id = bar.newest.fetch_add(1, Ordering::Relaxed) + 1;
        bar.search = query.compile();
        bar.wanted = query.text;
        bar.then = then;
        let Some(search) = bar.search.clone() else {
            bar.found = Found::default();
            bar.searched = Some(version);
            bar.work = None;
            return cx.notify();
        };
        let newest = bar.newest.clone();
        let found =
            cx.background_spawn(async move { search.all(&text, MOST, || newest.load(Ordering::Relaxed) == id) });
        bar.work = Some(cx.spawn(async move |editor, cx| {
            let Some(found) = found.await else { return };
            _ = editor.update(cx, |editor, cx| {
                let is_current = editor.buffer.version() == version;
                let Some(bar) = editor.bar.as_mut().filter(|_| is_current) else {
                    return;
                };
                bar.found = found;
                bar.searched = Some(version);
                let then = std::mem::replace(&mut bar.then, Then::Show);
                editor.go_to_match(then, cx);
                cx.notify();
            });
        }));
    }

    fn go_to_match(&mut self, then: Then, cx: &mut Context<Self>) {
        let main = self.buffer.selections().main();
        let Some(bar) = &self.bar else { return };
        let matches = &bar.found.matches;
        let next = match then {
            Then::Show => return,
            Then::From(offset) => {
                let index = matches.partition_point(|one| one.start < offset);
                matches.get(index).or(matches.first())
            }
            Then::Next => {
                let index = matches.partition_point(|one| one.start < main.end());
                // A match without any text is found where the caret is already.
                let mut rest = matches[index..].iter().filter(|one| **one != main.range());
                rest.next().or(matches.first())
            }
            Then::Previous => {
                let index = matches.partition_point(|one| one.start < main.start());
                index.checked_sub(1).map_or(matches.last(), |index| matches.get(index))
            }
        };
        let to = match (next, then) {
            (Some(next), _) => Selections::one(Selection::new(next.start, next.end)),
            // What is typed is nowhere: back to where the search began.
            (None, Then::From(_)) => bar.origin.clone(),
            (None, _) => return,
        };
        self.ink.at_once();
        self.set_selections(to, true, cx);
    }

    /// F3 and Enter.
    pub(crate) fn find(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let version = self.buffer.version();
        let then = if forward { Then::Next } else { Then::Previous };
        match &self.bar {
            Some(bar) if !bar.find.read(cx).value().is_empty() => {
                if bar.searched == Some(version) {
                    self.go_to_match(then, cx);
                } else {
                    self.search(then, cx);
                }
            }
            _ => self.show_find(false, window, cx),
        }
    }

    /// Replaces the match that is selected, then goes to the next one.
    pub(crate) fn replace_one(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let main = self.buffer.selections().main();
        let Some(bar) = self.bar.as_ref().filter(|bar| bar.open == Open::Replace) else {
            return self.show_find(true, window, cx);
        };
        let with = bar.with.read(cx).value();
        let new = bar
            .search
            .as_ref()
            .and_then(|search| search.replacement(self.buffer.text(), main.range(), &with));
        if let Some(new) = new {
            self.edit(false, cx, |buffer| {
                buffer.select(Selections::one(Selection::new(main.start(), main.end())));
                buffer.insert(&new, false);
            });
        }
        self.find(true, window, cx);
    }

    /// One step of undo, worked out in the background. Nothing happens when the text changed meanwhile.
    pub(crate) fn replace_all(&mut self, cx: &mut Context<Self>) {
        let (text, version) = (self.buffer.text().clone(), self.buffer.version());
        let Some(bar) = self.bar.as_mut().filter(|bar| bar.open == Open::Replace) else {
            return;
        };
        let Some(search) = bar.search.clone() else { return };
        let with = bar.with.read(cx).value();
        let new = cx.background_spawn(async move { search.replace_all(&text, &with, || true) });
        bar.replacing = Some(cx.spawn(async move |editor, cx| {
            let Some((new, count)) = new.await else { return };
            _ = editor.update(cx, |editor, cx| {
                if count > 0 && editor.buffer.version() == version {
                    editor.edit(false, cx, |buffer| buffer.replace_text(new));
                }
            });
        }));
    }

    /// `12` or `12:5`, from 1.
    fn go_to_typed_line(&mut self, cx: &mut Context<Self>) {
        let Some(bar) = self.bar.as_ref().filter(|bar| bar.open == Open::Goto) else {
            return;
        };
        let typed = bar.line.read(cx).value();
        let (line, column) = typed.split_once(':').unwrap_or((&typed, "1"));
        let Ok(line) = line.trim().parse::<usize>() else { return };
        let column = column.trim().parse::<usize>().unwrap_or(1).max(1) - 1;
        let text = self.buffer.text();
        let line = line.clamp(1, text.len_lines(LF)) - 1;
        let start = text.line_to_byte_idx(line, LF);
        let end = motion::end_of_line(text, line);
        let before = text.slice(start..end);
        let offset = before.char_indices().nth(column).map_or(end, |(at, _)| start + at);
        self.set_caret_offset(offset, cx);
    }

    fn toggle(&mut self, option: fn(&mut SearchBar) -> &mut bool, cx: &mut Context<Self>) {
        if let Some(bar) = &mut self.bar {
            let option = option(bar);
            *option = !*option;
            self.search_from_origin(cx);
        }
    }

    /// How many matches there are, or why there is none.
    fn count(&self, bar: &SearchBar, cx: &App) -> (String, bool) {
        let count = bar.found.matches.len();
        if bar.find.read(cx).value().is_empty() {
            return (String::new(), true);
        }
        if bar.search.is_none() {
            return (tr("Expression invalide", "Not a valid expression").into(), false);
        }
        if count == 0 {
            let is_done = bar.searched.is_some();
            let text = if is_done { tr("Aucun résultat", "No match") } else { "" };
            return (text.into(), !is_done);
        }
        let more = if bar.found.more { "+" } else { "" };
        let text = match bar.index_of(&self.buffer.selections().main().range()) {
            Some(index) => format!("{} / {count}{more}", index + 1),
            None => format!(
                "{count}{more} {}",
                tr_count(count, "résultat|résultats", "match|matches")
            ),
        };
        (text, true)
    }

    pub(crate) fn bar(&self, _: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let bar = self.bar.as_ref().filter(|bar| bar.open != Open::Closed)?;
        let row = || div().flex().items_center().gap(px(6.)).w_full();
        let field = |state: &Entity<InputState>, is_wrong: bool| {
            let border = if is_wrong { theme::danger() } else { theme::field() };
            div()
                .flex_1()
                .min_w(px(80.))
                .h(px(26.))
                .flex()
                .items_center()
                .rounded(px(3.))
                .border_1()
                .border_color(border)
                .bg(theme::field())
                .child(Input::new(state).appearance(false).small().text_color(theme::text()))
        };
        let close = button("close", "×", tr("Fermer (Échap)", "Close (Esc)"), false)
            .on_click(cx.listener(|editor, _, window, cx| editor.close_bar(window, cx)));

        let content = if bar.open == Open::Goto {
            let lines = self.buffer.text().len_lines(LF);
            let hint = format!("1 - {lines}");
            let caption = div().flex_none().child(tr("Aller à la ligne", "Go to line"));
            div().child(
                row()
                    .child(caption)
                    .child(field(&bar.line, false))
                    .child(div().flex_none().text_color(theme::faint_text()).child(hint))
                    .child(close),
            )
        } else {
            let (count, is_right) = self.count(bar, cx);
            let regex = button(
                "regex",
                ".*",
                tr("Expression régulière", "Regular expression"),
                bar.regex,
            )
            .on_click(cx.listener(|editor, _, _, cx| editor.toggle(|bar| &mut bar.regex, cx)));
            let case = button("case", "Aa", tr("Respecter la casse", "Match case"), bar.case)
                .on_click(cx.listener(|editor, _, _, cx| editor.toggle(|bar| &mut bar.case, cx)));
            let word = button("word", "“”", tr("Mot entier", "Whole word"), bar.word)
                .on_click(cx.listener(|editor, _, _, cx| editor.toggle(|bar| &mut bar.word, cx)));
            let previous = button("previous", "↑", tr("Précédent (Maj+F3)", "Previous (Shift+F3)"), false)
                .on_click(|_, window, cx| window.dispatch_action(Box::new(FindPrevious), cx));
            let next = button("next", "↓", tr("Suivant (F3)", "Next (F3)"), false)
                .on_click(|_, window, cx| window.dispatch_action(Box::new(FindNext), cx));
            let color = if is_right { theme::faint_text() } else { theme::danger() };
            let count = div()
                .flex_none()
                .min_w(px(96.))
                .text_right()
                .text_color(color)
                .child(count);
            let find = row()
                .children([regex, case, word])
                .child(field(&bar.find, !is_right))
                .child(count)
                .children([previous, next])
                .child(close);
            let replace = (bar.open == Open::Replace).then(|| {
                let one = button("one", tr("Remplacer", "Replace"), tr("Entrée", "Enter"), false)
                    .on_click(|_, window, cx| window.dispatch_action(Box::new(ReplaceOne), cx));
                let all = button(
                    "all",
                    tr("Tout remplacer", "Replace all"),
                    tr("Ctrl+Alt+Entrée", "Ctrl+Alt+Enter"),
                    false,
                )
                .on_click(|_, window, cx| window.dispatch_action(Box::new(ReplaceAll), cx));
                // Under the field above.
                row()
                    .pl(px(3. * (28. + 6.)))
                    .child(field(&bar.with, false))
                    .children([one, all])
            });
            div().flex().flex_col().gap(px(6.)).child(find).children(replace)
        };
        Some(
            content
                .key_context(keys::BAR)
                .flex_none()
                .w_full()
                .px(px(8.))
                .py(px(6.))
                .bg(theme::panel())
                .font_family(fonts::text())
                .text_size(px(fonts::size()))
                .text_color(theme::text())
                .on_action(cx.listener(|editor, _: &CloseBar, window, cx| editor.close_bar(window, cx))),
        )
    }
}

fn button(id: &'static str, caption: &'static str, hint: &'static str, is_on: bool) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .h(px(26.))
        .min_w(px(28.))
        .px(px(6.))
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(3.))
        .bg(theme::button())
        .hover(|style| style.bg(theme::button_hover()))
        .when(is_on, |button| {
            button
                .border_1()
                .border_color(theme::accent())
                .text_color(theme::accent())
        })
        .child(caption)
        .tooltip(move |window, cx| gpui_kit::component::tooltip::Tooltip::new(hint).build(window, cx))
}

/// The characters that mean something in an expression.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if r"\.+*?()|[]{}^$#&-~".contains(c) {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}
