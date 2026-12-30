//! From one row of the document to elements.

use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::{prelude::FluentBuilder as _, *};
use syntax::Kind;
use ui_kit::{fonts, theme, tr};

use crate::address::Address;
use crate::document::{Alert, Align, CODE_END, Code, Frame, Leaf, Marker, Picture, Piece, Table, Words};
use crate::find::light;
use crate::part::Caret;
use crate::view::{Preview, PreviewEvent, Seen};

const LINE_HEIGHT: f32 = 1.65;
/// Pixels.
const WIDEST_TEXT: f32 = 820.;
/// Above the first row, in pixels.
const MARGIN: f32 = 26.;
/// At both sides of a cell, in the size of the text.
pub const CELL_PADDING: f32 = 0.75;
/// In the size of the text. Shorter columns keep their width when the others have to give way.
pub(crate) const SHORT_COLUMN: f32 = 11.;
/// Of code, against the text.
const CODE_SIZE: f32 = 0.92;
/// Behind the last row, in pixels. A click there goes on with the text.
const BEHIND: f32 = 120.;
/// Characters of an address that is shown.
const LONGEST_ADDRESS: usize = 90;
/// Beside the description of a picture. Badges often stand in a row.
const LONGEST_IN_ROW: usize = 34;

/// How a text is drawn.
#[derive(Clone, Copy)]
struct Style {
    size: f32,
    line_height: f32,
    colour: Hsla,
    weight: FontWeight,
    align: Align,
}

impl Preview {
    pub(crate) fn row(&mut self, index: usize, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let document = self.document().clone();
        let em = self.text_size();
        let written = self.part_rows();
        self.drawn_row = index;
        if written.contains(&index) {
            return match self.part().filter(|_| index == written.start) {
                Some(part) => page_row(index)
                    .pt(px(if index == 0 { MARGIN } else { em * 0.5 }))
                    .child(
                        page_width(em).child(
                            div()
                                .w_full()
                                .px(px(em * 0.7))
                                .py(px(em * 0.4))
                                .rounded(px(5.))
                                .border_l(px(3.))
                                .border_color(theme::accent())
                                .bg(theme::code_ground())
                                .child(part.view.clone()),
                        ),
                    )
                    .into_any_element(),
                None => Empty.into_any_element(),
            };
        }
        let Some(row) = document.rows.get(index) else {
            return div()
                .id("behind")
                .w_full()
                .h(px(BEHIND))
                .cursor_text()
                .on_click(cx.listener(move |view, _, _, cx| view.write_in(index, Caret::Start, cx)))
                .into_any_element();
        };
        let quoted = row.frames.iter().any(|frame| matches!(frame, Frame::Quote(None)));
        let style = Style {
            size: em,
            line_height: LINE_HEIGHT,
            colour: if quoted {
                theme::preview_quote().into()
            } else {
                theme::text().into()
            },
            weight: FontWeight::NORMAL,
            align: row.align,
        };
        let mut element = self.leaf(&row.leaf, style, cx);
        for depth in (0..=row.frames.len()).rev() {
            if depth == row.shared && row.gap > 0. {
                element = div().w_full().pt(px(row.gap * em)).child(element).into_any_element();
            }
            if depth > 0 {
                let line = document.lines[index];
                element = Self::frame(&row.frames[depth - 1], element, style, line, cx);
            }
        }
        page_row(index)
            .when(index == 0, |row| row.pt(px(MARGIN)))
            .cursor_text()
            .capture_any_mouse_down(cx.listener(|view, _, _, _| view.pressed = None))
            .on_click(cx.listener(move |view, _, _, cx| {
                let caret = view.pressed.take().unwrap_or(Caret::End);
                view.write_in(index, caret, cx);
            }))
            .child(page_width(em).child(element))
            .into_any_element()
    }

    fn leaf(&mut self, leaf: &Leaf, style: Style, cx: &mut Context<Self>) -> AnyElement {
        let em = style.size;
        match leaf {
            Leaf::Text(pieces) => self.pieces(pieces, style, cx),
            Leaf::Heading { level, pieces } => {
                let style = Style {
                    size: em * heading_size(*level),
                    line_height: 1.3,
                    colour: match level {
                        1..=3 => theme::tab_text_active().into(),
                        6 => theme::preview_quote().into(),
                        _ => style.colour,
                    },
                    weight: FontWeight::SEMIBOLD,
                    ..style
                };
                div()
                    .w_full()
                    .when(*level <= 2, |heading| {
                        heading
                            .pb(px(em * 0.35))
                            .border_b_1()
                            .border_color(theme::preview_line())
                    })
                    .child(self.pieces(pieces, style, cx))
                    .into_any_element()
            }
            Leaf::AlertTitle(alert) => div()
                .text_size(px(em))
                .line_height(relative(style.line_height))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(alert_colour(*alert))
                .child(alert_title(*alert))
                .into_any_element(),
            Leaf::Code { code, lines } => self.code(code, lines.clone(), em, cx),
            Leaf::Cells {
                table,
                index,
                cells,
                last,
            } => self.cells(table, *index, cells, *last, style, cx),
            Leaf::FrontMatter(text) => div()
                .w_full()
                .px(px(em * 0.9))
                .py(px(em * 0.5))
                .rounded(px(5.))
                .border_1()
                .border_color(theme::preview_line())
                .font_family(fonts::MONO)
                .text_size(px(em * 0.82))
                .line_height(relative(1.5))
                .text_color(theme::faint_text())
                .child(
                    StyledText::new(text.clone()).with_highlights(self.marks(0).into_iter().map(|(range, colour)| {
                        let mark = HighlightStyle {
                            background_color: Some(colour),
                            ..Default::default()
                        };
                        (range, mark)
                    })),
                )
                .into_any_element(),
            Leaf::Rule => div()
                .w_full()
                .h(px(2.))
                .rounded(px(1.))
                .bg(theme::preview_line())
                .into_any_element(),
            Leaf::Cut => div()
                .text_size(px(em * 0.9))
                .text_color(theme::faint_text())
                .child(tr(
                    "Le texte est très long : l’aperçu s’arrête ici.",
                    "The text is very long: the preview ends here.",
                ))
                .into_any_element(),
        }
    }

    /// `line`: of the row, for the box of a task.
    fn frame(frame: &Frame, inside: AnyElement, style: Style, line: usize, cx: &Context<Self>) -> AnyElement {
        let em = style.size;
        match frame {
            Frame::Quote(alert) => div()
                .w_full()
                .border_l(px(3.))
                .border_color(alert.map_or(theme::preview_line(), alert_colour))
                .pl(px(em * 1.1))
                .child(inside)
                .into_any_element(),
            Frame::Item { marker, room } => div()
                .w_full()
                .flex()
                .child(
                    div()
                        .id("marker")
                        .flex_none()
                        .w(px(em * room))
                        .h(px(em * style.line_height))
                        .when(matches!(marker, Some(Marker::Task(_))), |place| {
                            place.cursor_pointer().on_click(cx.listener(move |_, _, _, cx| {
                                cx.stop_propagation();
                                cx.emit(PreviewEvent::Check(line));
                            }))
                        })
                        .children(marker.as_ref().map(|marker| marker_of(marker, em))),
                )
                .child(div().flex_1().min_w_0().child(inside))
                .when(
                    matches!(marker, Some(Marker::Footnote(_))),
                    // Smaller would need another size for everything inside.
                    |item| item.opacity(0.85),
                )
                .into_any_element(),
        }
    }

    fn pieces(&mut self, pieces: &[Piece], style: Style, cx: &mut Context<Self>) -> AnyElement {
        if let [Piece::Words(words)] = pieces {
            return self.words(words, 0, "", style, cx);
        }
        let mut before = String::new();
        div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(style.size * 0.4))
            .map(|line| match style.align {
                Align::Left => line,
                Align::Center => line.justify_center(),
                Align::Right => line.justify_end(),
            })
            .children(pieces.iter().enumerate().map(|(index, piece)| match piece {
                Piece::Words(words) => {
                    let element = self.words(words, index, &before, style, cx);
                    before += &words.text;
                    div().max_w_full().child(element).into_any_element()
                }
                Piece::Picture(picture) => self.picture(picture, index, style, cx),
            }))
            .into_any_element()
    }

    /// `index` tells the texts of one row apart. `before`: those of them that are read first.
    fn words(&mut self, words: &Words, index: usize, before: &str, style: Style, cx: &mut Context<Self>) -> AnyElement {
        let mut runs = Vec::with_capacity(words.looks.len());
        for (length, look) in &words.looks {
            let mut run_font = font(fonts::text());
            run_font.weight = if look.strong { FontWeight::BOLD } else { style.weight };
            if look.emphasis {
                run_font.style = FontStyle::Italic;
            }
            let ground = if look.key {
                Some(theme::button())
            } else {
                look.code.then(theme::code_ground)
            };
            let run = TextRun {
                len: *length,
                font: run_font,
                color: if look.link {
                    theme::code_link().into()
                } else {
                    style.colour
                },
                background_color: ground.map(Hsla::from),
                underline: None,
                strikethrough: look.strike.then(|| StrikethroughStyle {
                    thickness: px(1.),
                    color: None,
                }),
            };
            // The narrow space at both ends of code is only narrow in the font of the text.
            let end = CODE_END.len();
            if look.code && *length > 2 * end {
                let mut code_font = run.font.clone();
                code_font.family = fonts::MONO.into();
                let code = TextRun {
                    len: length - 2 * end,
                    font: code_font,
                    ..run.clone()
                };
                let end = TextRun { len: end, ..run };
                runs.extend([end.clone(), code, end]);
            } else {
                runs.push(run);
            }
        }
        let text = StyledText::new(words.text.clone()).with_runs(light(runs, &self.marks(index)));
        let holder = pressable(&text, before.to_owned(), words.text.clone(), cx)
            .w_full()
            .text_size(px(style.size))
            .line_height(relative(style.line_height))
            .map(|holder| match style.align {
                Align::Left => holder,
                Align::Center => holder.text_center(),
                Align::Right => holder.text_right(),
            });
        if words.links.is_empty() {
            return holder.child(text).into_any_element();
        }
        let ranges = words.links.iter().map(|(range, _)| range.clone()).collect();
        let targets: Vec<_> = words.links.iter().map(|(_, link)| link.clone()).collect();
        let hints = words.links.clone();
        let base = self.base().map(PathBuf::from);
        let view = cx.entity().downgrade();
        holder
            .child(
                InteractiveText::new(("words", index), text)
                    .on_click(ranges, move |link, _, cx| {
                        // Not a click on the text.
                        cx.stop_propagation();
                        view.update(cx, |view, cx| view.follow(&targets[link], cx)).ok();
                    })
                    .tooltip(move |at, _, cx| {
                        let (_, link) = hints.iter().find(|(range, _)| range.contains(&at))?;
                        Some(hint(link, base.as_deref(), cx))
                    }),
            )
            .into_any_element()
    }

    fn code(&mut self, code: &Arc<Code>, lines: std::ops::Range<usize>, em: f32, cx: &mut Context<Self>) -> AnyElement {
        if code.needs_colours() {
            let code = code.clone();
            cx.spawn(async move |view, cx| {
                cx.background_executor().spawn(async move { code.colour() }).await;
                view.update(cx, |_, cx| cx.notify()).ok();
            })
            .detach();
        }
        let is_first = lines.start == 0;
        let is_last = lines.end == code.lines.len();
        let mut text = String::new();
        let mut runs = Vec::new();
        let plain = TextRun {
            len: 0,
            font: font(fonts::MONO),
            color: theme::text().into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let mut add = |length: usize, colour: Option<Hsla>| {
            if length > 0 {
                runs.push(TextRun {
                    len: length,
                    color: colour.unwrap_or(plain.color),
                    ..plain.clone()
                });
            }
        };
        for index in lines.clone() {
            let line = &code.lines[index];
            let mut at = 0;
            let spans = code.colours().and_then(|colours| colours.get(index));
            for span in spans.into_iter().flatten() {
                // The colours were made for this very text, but a wrong one must not panic.
                if span.range.start < at || line.get(span.range.clone()).is_none() {
                    continue;
                }
                add(span.range.start - at, None);
                add(span.range.len(), Some(colour_of(span.kind)));
                at = span.range.end;
            }
            let end = usize::from(index + 1 < lines.end);
            add(line.len() - at + end, None);
            text.push_str(line);
            if end == 1 {
                text.push('\n');
            }
        }
        let size = em * CODE_SIZE;
        let before = code.lines[..lines.start].concat();
        let shown = StyledText::new(text.clone()).with_runs(light(runs, &self.marks(0)));
        pressable(&shown, before, text, cx)
            .relative()
            .w_full()
            .px(px(em))
            .when(is_first, |block| block.rounded_t(px(6.)).pt(px(em * 0.75)))
            .when(is_last, |block| block.rounded_b(px(6.)).pb(px(em * 0.75)))
            .bg(theme::code_ground())
            .text_size(px(size))
            .line_height(relative(1.5))
            // An empty line would have no height of its own.
            .min_h(px(size * 1.5))
            .child(shown)
            .when(is_first && !code.language.is_empty(), |block| {
                block.child(
                    div()
                        .absolute()
                        .top(px(em * 0.35))
                        .right(px(em * 0.7))
                        .font_family(fonts::text())
                        .text_size(px(em * 0.75))
                        .text_color(theme::faint_text())
                        .child(SharedString::from(code.language.clone())),
                )
            })
            .into_any_element()
    }

    fn cells(
        &mut self,
        table: &Table,
        index: usize,
        cells: &[Words],
        is_last: bool,
        style: Style,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let em = style.size;
        let is_head = index == 0;
        let has_long = table.widths.iter().any(|width| *width > SHORT_COLUMN);
        let line = theme::preview_line();
        let count = cells.len();
        let mut before = String::new();
        let row = div()
            .w(px(table.widths.iter().sum::<f32>() * em))
            .max_w_full()
            .flex()
            .border_color(line)
            .border_l_1()
            .border_r_1()
            .border_b_1()
            .when(is_head, |row| {
                row.border_t_1().rounded_t(px(5.)).bg(theme::preview_table_head())
            })
            .when(is_last, |row| row.rounded_b(px(5.)))
            .children(cells.iter().enumerate().map(|(column, words)| {
                let style = Style {
                    line_height: 1.5,
                    weight: if is_head { FontWeight::SEMIBOLD } else { style.weight },
                    align: table.aligns.get(column).copied().unwrap_or_default(),
                    ..style
                };
                let width = table.widths.get(column).copied().unwrap_or(1.);
                let text = self.words(words, column, &before, style, cx);
                before += &words.text;
                let mut cell = div()
                    .flex_basis(px(width * em))
                    .flex_grow(0.)
                    .min_w_0()
                    .px(px(CELL_PADDING * em))
                    .py(px(em * 0.4))
                    .border_color(line)
                    .when(column + 1 < count, |cell| cell.border_r_1())
                    .child(text);
                let gives_way = if has_long && width <= SHORT_COLUMN { 0.05 } else { 1. };
                cell.style().flex_shrink = Some(gives_way);
                cell
            }));
        div()
            .w_full()
            .flex()
            .map(|holder| match style.align {
                Align::Left => holder,
                Align::Center => holder.justify_center(),
                Align::Right => holder.justify_end(),
            })
            .child(row)
            .into_any_element()
    }

    fn picture(&mut self, picture: &Picture, index: usize, style: Style, cx: &mut Context<Self>) -> AnyElement {
        let address = Address::new(&picture.address, self.base());
        let seen = match &address {
            Address::File(path) if self.base().is_some() || path.is_absolute() => self.see(path.clone(), cx),
            _ => Seen::Missing,
        };
        let element = match seen {
            Seen::Loaded(loaded) => {
                let width = picture.width.unwrap_or(loaded.width);
                let mut holder = div()
                    .id(("picture", index))
                    .w_full()
                    .max_w(px(width))
                    .child(img(ImageSource::Render(loaded.image)).size_full());
                holder.style().aspect_ratio = Some(loaded.width / loaded.height);
                holder
            }
            Seen::Loading | Seen::Missing => {
                let em = style.size;
                let is_loading = matches!(seen, Seen::Loading);
                div()
                    .id(("picture", index))
                    .max_w_full()
                    .flex()
                    .items_center()
                    .gap(px(em * 0.5))
                    .px(px(em * 0.6))
                    .py(px(em * 0.2))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(theme::preview_line())
                    .text_size(px(em * 0.88))
                    .line_height(relative(1.5))
                    .child(frame_icon(em))
                    .when(!picture.alt.is_empty(), |chip| {
                        chip.child(
                            div()
                                .text_color(style.colour)
                                .child(SharedString::from(picture.alt.trim().to_owned())),
                        )
                    })
                    .when(!is_loading, |chip| {
                        chip.child(
                            div()
                                .min_w_0()
                                .text_color(theme::faint_text())
                                .child(shortened(&picture.address, LONGEST_IN_ROW)),
                        )
                    })
            }
        };
        // Without a link of its own, a picture of the web can still be opened in a browser.
        let target = picture
            .link
            .clone()
            .or_else(|| matches!(address, Address::Web(_)).then(|| picture.address.as_str().into()));
        let Some(target) = target else {
            return element.into_any_element();
        };
        let base = self.base().map(PathBuf::from);
        let shown = target.clone();
        element
            .cursor_pointer()
            .on_click(cx.listener(move |view, _, _, cx| {
                cx.stop_propagation();
                view.follow(&target, cx);
            }))
            .tooltip(move |_, cx| hint(&shown, base.as_deref(), cx))
            .into_any_element()
    }
}

/// The whole width, so that a click beside the text counts too.
fn page_row(index: usize) -> Stateful<Div> {
    div().id(("row", index)).w_full().flex().justify_center().px(px(28.))
}

fn page_width(em: f32) -> Div {
    div().w_full().max_w(px(WIDEST_TEXT * (em / 15.).max(1.)))
}

/// Remembers between which letters the mouse is pressed.
fn pressable(shown: &StyledText, before: String, text: String, cx: &Context<Preview>) -> Div {
    let layout = shown.layout().clone();
    div().on_mouse_down(
        MouseButton::Left,
        cx.listener(move |view, event: &MouseDownEvent, _, _| {
            let at = layout
                .index_for_position(event.position)
                .unwrap_or_else(|nearest| nearest);
            let at = (0..=at.min(text.len())).rev().find(|at| text.is_char_boundary(*at));
            let (left, right) = text.split_at(at.unwrap_or_default());
            view.pressed = Some(Caret::After(format!("{before}{left}"), right.chars().next()));
        }),
    )
}

fn marker_of(marker: &Marker, em: f32) -> AnyElement {
    let holder = div()
        .size_full()
        .flex()
        .justify_end()
        .pr(px(em * 0.6))
        .text_size(px(em))
        .line_height(relative(LINE_HEIGHT))
        .text_color(theme::preview_quote());
    match marker {
        Marker::Bullet(depth) => {
            let size = px((em * 0.36).max(4.));
            let dot = div().flex_none().size(size).mr(px(em * 0.1)).mt(px(em * 0.14));
            holder.items_center().child(match depth {
                0 => dot.rounded_full().bg(theme::preview_quote()),
                1 => dot.rounded_full().border_1().border_color(theme::preview_quote()),
                _ => dot.bg(theme::preview_quote()),
            })
        }
        Marker::Number(number) => holder.child(format!("{number}.")),
        Marker::Footnote(number) => holder.child(format!("{number}.")),
        Marker::Task(done) => {
            let size = px(em * 1.05);
            let check = canvas(
                |_, _, _| (),
                |bounds, (), window, _| {
                    let at = |x: f32, y: f32| bounds.origin + point(bounds.size.width * x, bounds.size.height * y);
                    let mut check = PathBuilder::stroke(bounds.size.width * 0.14);
                    check.move_to(at(0.22, 0.52));
                    check.line_to(at(0.42, 0.72));
                    check.line_to(at(0.78, 0.3));
                    if let Ok(check) = check.build() {
                        window.paint_path(check, theme::ground());
                    }
                },
            )
            .size_full();
            let square = div().flex_none().size(size).rounded(px(3.));
            holder.items_center().child(if *done {
                square.bg(theme::success()).child(check)
            } else {
                square.border_1().border_color(theme::faint_text())
            })
        }
    }
    .into_any_element()
}

/// A landscape, for a picture that is not shown.
fn frame_icon(em: f32) -> impl IntoElement {
    let size = px(em * 1.05);
    canvas(
        |_, _, _| (),
        |bounds, (), window, _| {
            let colour = theme::faint_text();
            window.paint_quad(outline(bounds, colour, BorderStyle::Solid).corner_radii(px(2.)));
            let at = |x: f32, y: f32| bounds.origin + point(bounds.size.width * x, bounds.size.height * y);
            let mut hill = PathBuilder::fill();
            hill.move_to(at(0.15, 0.82));
            hill.line_to(at(0.45, 0.4));
            hill.line_to(at(0.62, 0.62));
            hill.line_to(at(0.7, 0.52));
            hill.line_to(at(0.87, 0.82));
            hill.close();
            if let Ok(hill) = hill.build() {
                window.paint_path(hill, colour);
            }
        },
    )
    .flex_none()
    .size(size)
}

/// In the size of the text.
pub(crate) fn heading_size(level: u8) -> f32 {
    match level {
        1 => 2.,
        2 => 1.55,
        3 => 1.28,
        4 => 1.1,
        5 => 1.,
        _ => 0.92,
    }
}

pub(crate) fn alert_title(alert: Alert) -> &'static str {
    match alert {
        Alert::Note => tr("Note", "Note"),
        Alert::Tip => tr("Astuce", "Tip"),
        Alert::Important => tr("Important", "Important"),
        Alert::Warning => tr("Avertissement", "Warning"),
        Alert::Caution => tr("Attention", "Caution"),
    }
}

pub(crate) fn alert_colour(alert: Alert) -> Rgba {
    match alert {
        Alert::Note => theme::code_link(),
        Alert::Tip => theme::success(),
        Alert::Important => theme::code_keyword(),
        Alert::Warning => theme::accent(),
        Alert::Caution => theme::danger(),
    }
}

pub(crate) fn colour_of(kind: Kind) -> Hsla {
    match kind {
        Kind::Comment | Kind::Quote => theme::code_comment(),
        Kind::String | Kind::Code => theme::code_string(),
        Kind::Number | Kind::Constant => theme::code_number(),
        Kind::Keyword => theme::code_keyword(),
        Kind::Function => theme::code_function(),
        Kind::Type | Kind::Attribute => theme::code_type(),
        Kind::Operator => theme::code_operator(),
        Kind::Tag => theme::code_tag(),
        Kind::Heading | Kind::Link => theme::code_link(),
        Kind::Strong | Kind::Emphasis => theme::text(),
    }
    .into()
}

fn shortened(address: &str, longest: usize) -> SharedString {
    match address.char_indices().nth(longest) {
        Some((end, _)) => format!("{}…", &address[..end]).into(),
        None => address.to_owned().into(),
    }
}

/// Where a link leads, before it is clicked.
struct Hint(SharedString);

fn hint(link: &str, base: Option<&std::path::Path>, cx: &mut App) -> AnyView {
    let text = match Address::new(link, base) {
        Address::Web(address) => shortened(&address, LONGEST_ADDRESS),
        Address::Anchor(_) => tr("Plus loin dans ce texte", "In this text").into(),
        Address::File(path) => shortened(&path.to_string_lossy(), LONGEST_ADDRESS),
        Address::Refused => tr("Ce lien ne sera pas ouvert", "This link will not be opened").into(),
    };
    cx.new(|_| Hint(text)).into()
}

impl Render for Hint {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().pl(px(8.)).pt(px(12.)).child(
            div()
                .px(px(8.))
                .py(px(4.))
                .rounded(px(4.))
                .border_1()
                .border_color(theme::border())
                .bg(theme::menu())
                .font_family(fonts::text())
                .text_size(px(fonts::size()))
                .text_color(theme::menu_text())
                .child(self.0.clone()),
        )
    }
}
