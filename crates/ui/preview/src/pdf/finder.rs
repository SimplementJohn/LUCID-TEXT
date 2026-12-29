//! The bar that finds words in the pages.

use std::ops::Range;

use gpui_kit::component::Sizable as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{prelude::*, *};
use ui_kit::{hint_view, theme, tr};

use super::text::fold;
use super::{PdfView, safely};
use crate::route::{P, Rect};
use crate::stage::button;

/// Places that are kept.
const MOST: usize = 10_000;
/// Pages that are searched before the first results are shown.
const AT_ONCE: usize = 16;

pub struct Finder {
    is_open: bool,
    field: Entity<InputState>,
    /// The last text that was looked for.
    wanted: String,
    /// In the order of the pages.
    found: Vec<Found>,
    current: Option<usize>,
    /// Pages are still being searched.
    work: Option<Task<()>>,
    _typed: Subscription,
}

#[derive(Clone, Debug)]
struct Found {
    page: usize,
    /// In the text of the page.
    range: Range<usize>,
    /// Its first line, on the page.
    place: Rect,
}

impl PdfView {
    pub(super) fn is_finding(&self) -> bool {
        self.finder.as_ref().is_some_and(|finder| finder.is_open)
    }

    pub(super) fn open_finder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let finder = self.finder.get_or_insert_with(|| {
            let field = cx.new(|cx| InputState::new(window, cx).placeholder(tr("Rechercher", "Find")));
            let typed = cx.subscribe_in(&field, window, |view, _, event, window, cx| match event {
                InputEvent::Change => view.search(cx),
                InputEvent::PressEnter { shift, .. } => view.find(!shift, window, cx),
                _ => {}
            });
            Finder {
                is_open: true,
                field,
                wanted: String::new(),
                found: Vec::new(),
                current: None,
                work: None,
                _typed: typed,
            }
        });
        finder.is_open = true;
        finder.field.clone().update(cx, |field, cx| {
            field.focus(window, cx);
            field.select_all(window, cx);
        });
        cx.notify();
    }

    pub(super) fn close_finder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(finder) = &mut self.finder {
            finder.is_open = false;
        }
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// Looks through all pages, first those from here on.
    fn search(&mut self, cx: &mut Context<Self>) {
        let (page, count) = (self.page(), self.count());
        let (Some(finder), Some(paper)) = (&mut self.finder, self.paper.clone()) else {
            return;
        };
        let wanted = fold(&finder.field.read(cx).value());
        // The field also says so for Enter, which changes nothing.
        if wanted == finder.wanted {
            return;
        }
        finder.wanted = wanted.clone();
        finder.found.clear();
        (finder.current, finder.work) = (None, None);
        cx.notify();
        if wanted.trim().is_empty() {
            return;
        }
        let shelf = self.shelf.clone();
        finder.work = Some(cx.spawn(async move |view, cx| {
            let pages: Vec<usize> = (page..count).chain(0..page).collect();
            for pages in pages.chunks(AT_ONCE) {
                let (pages, paper, shelf, wanted) = (pages.to_vec(), paper.clone(), shelf.clone(), wanted.clone());
                let look = move || {
                    let on = |page: usize| {
                        let letters = shelf.letters(&paper, page);
                        let found = letters.find(&wanted).into_iter().filter_map(|range| {
                            let place = *letters.rows(range.clone()).first()?;
                            Some(Found { page, range, place })
                        });
                        found.take(MOST).collect::<Vec<_>>()
                    };
                    pages
                        .into_iter()
                        .flat_map(|page| safely(|| on(page)).unwrap_or_default())
                        .collect::<Vec<_>>()
                };
                let found = cx.background_executor().spawn(async move { look() }).await;
                let goes_on = view.update(cx, |view, cx| view.add_found(found, cx));
                if !goes_on.unwrap_or(false) {
                    break;
                }
            }
            view.update(cx, |view, cx| {
                if let Some(finder) = &mut view.finder {
                    finder.work = None;
                }
                cx.notify();
            })
            .ok();
        }));
    }

    /// `false`: there are enough.
    fn add_found(&mut self, found: Vec<Found>, cx: &mut Context<Self>) -> bool {
        let Some(finder) = &mut self.finder else { return false };
        let (is_first, first) = (finder.current.is_none(), found.first().cloned());
        let current = finder.current.map(|index| finder.found[index].clone());
        let room = MOST.saturating_sub(finder.found.len());
        finder.found.extend(found.into_iter().take(room));
        finder.found.sort_by_key(|one| (one.page, one.range.start));
        if let Some(current) = current.or(first) {
            let is_current = |one: &Found| one.page == current.page && one.range == current.range;
            finder.current = finder.found.iter().position(is_current);
            if is_first {
                self.show_found();
            }
        }
        cx.notify();
        self.finder.as_ref().is_some_and(|finder| finder.found.len() < MOST)
    }

    /// F3 and Enter.
    pub(super) fn find(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(finder) = self.finder.as_mut().filter(|finder| !finder.wanted.is_empty()) else {
            return self.open_finder(window, cx);
        };
        let count = finder.found.len();
        if count > 0 {
            let next = match finder.current {
                Some(current) if forward => (current + 1) % count,
                Some(current) => (current + count - 1) % count,
                None => 0,
            };
            finder.current = Some(next);
            finder.is_open = true;
            self.show_found();
        }
        cx.notify();
    }

    fn show_found(&mut self) {
        let current = self
            .finder
            .as_ref()
            .and_then(|finder| finder.found.get(finder.current?));
        let (Some(found), Some(paper)) = (current, &self.paper) else {
            return;
        };
        let own = paper.pages[found.page];
        let (x, y) = (own.x + found.place.x, own.y + found.place.y);
        let (seen, high) = (self.stage.seen(), found.place.h);
        let is_there = y > seen.y + high && y + 2. * high < seen.bottom();
        let is_across = x > seen.x && x + found.place.w < seen.right();
        if !is_there || !is_across {
            let left = if is_across { seen.x } else { x - seen.w * 0.3 };
            let top = if is_there { seen.y } else { y - seen.h * 0.3 };
            self.stage.move_to(P::new(left, top));
        }
    }

    /// And whether it is the one that is looked at.
    pub(super) fn found_on(&self, page: usize) -> Vec<(Range<usize>, bool)> {
        let Some(finder) = self.finder.as_ref().filter(|finder| finder.is_open) else {
            return Vec::new();
        };
        let first = finder.found.partition_point(|one| one.page < page);
        let found = finder.found.iter().enumerate().skip(first);
        found
            .take_while(|(_, one)| one.page == page)
            .map(|(index, one)| (one.range.clone(), finder.current == Some(index)))
            .collect()
    }

    fn count_text(finder: &Finder) -> (String, bool) {
        let count = finder.found.len();
        if finder.wanted.trim().is_empty() {
            return (String::new(), true);
        }
        if count == 0 {
            let is_done = finder.work.is_none();
            let text = if is_done {
                tr("Aucun résultat", "No match")
            } else {
                tr("Recherche…", "Searching…")
            };
            return (text.into(), !is_done);
        }
        let more = if finder.work.is_some() || count >= MOST {
            "+"
        } else {
            ""
        };
        (
            format!("{} / {count}{more}", finder.current.map_or(0, |index| index + 1)),
            true,
        )
    }

    pub(super) fn finder_bar(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let finder = self.finder.as_ref().filter(|finder| finder.is_open)?;
        let (count, is_right) = Self::count_text(finder);
        let (border, colour) = if is_right {
            (theme::field(), theme::faint_text())
        } else {
            (theme::danger(), theme::danger())
        };
        let press = |id: &'static str, sign: &'static str, hint: &'static str| {
            button(id, sign)
                .h(px(26.))
                .bg(theme::button())
                .tooltip(move |_, cx| hint_view(hint.into(), None, cx))
        };
        Some(
            div()
                .flex_none()
                .w_full()
                .px(px(8.))
                .py(px(6.))
                .flex()
                .items_center()
                .gap(px(6.))
                .bg(theme::panel())
                .child(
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
                        .child(
                            Input::new(&finder.field)
                                .appearance(false)
                                .small()
                                .text_color(theme::text()),
                        ),
                )
                .child(
                    div()
                        .flex_none()
                        .min_w(px(96.))
                        .text_right()
                        .text_color(colour)
                        .child(count),
                )
                .child(
                    press("found-before", "↑", tr("Précédent (Maj+F3)", "Previous (Shift+F3)"))
                        .on_click(cx.listener(|view, _, window, cx| view.find(false, window, cx))),
                )
                .child(
                    press("found-next", "↓", tr("Suivant (F3)", "Next (F3)"))
                        .on_click(cx.listener(|view, _, window, cx| view.find(true, window, cx))),
                )
                .child(
                    press("found-close", "×", tr("Fermer (Échap)", "Close (Esc)"))
                        .on_click(cx.listener(|view, _, window, cx| view.close_finder(window, cx))),
                ),
        )
    }
}
