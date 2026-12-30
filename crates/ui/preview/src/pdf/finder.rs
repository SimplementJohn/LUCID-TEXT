//! Finding words in the pages, some of them at a time: a long document shows its first results at once.

use std::ops::Range;

use buffer::search::Search;
use gpui_kit::*;
use ui_kit::find::{FindBox, FindEvent, Outcome, Wanted};

use super::scan::Letters;
use super::text::fold;
use super::{PdfView, safely};
use crate::find::compile;
use crate::route::{P, Rect};

/// Places that are kept.
const MOST: usize = 10_000;
/// Pages that are searched before the first results are shown.
const AT_ONCE: usize = 16;

pub struct Finder {
    is_open: bool,
    card: Entity<FindBox>,
    /// The last one that was looked for.
    wanted: Wanted,
    /// In the order of the pages.
    found: Vec<Found>,
    current: Option<usize>,
    /// Pages are still being searched.
    work: Option<Task<()>>,
    _events: Subscription,
}

/// What a page is compared with.
#[derive(Clone)]
enum Way {
    /// Also over the end of a line, and with letters that are drawn as one.
    Folded(String),
    /// As the page is written.
    Exact(Search),
}

impl Way {
    /// `None`: there is nothing to look for, or it makes no sense.
    fn new(wanted: &Wanted) -> Option<Self> {
        if wanted.regex || wanted.case || wanted.word {
            return compile(wanted).map(Self::Exact);
        }
        let folded = fold(&wanted.text);
        (!folded.trim().is_empty()).then_some(Self::Folded(folded))
    }

    fn find(&self, letters: &Letters) -> Vec<Range<usize>> {
        match self {
            Self::Folded(wanted) => letters.find(wanted),
            Self::Exact(search) => search.within(&letters.text).collect(),
        }
    }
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

    pub fn open_finder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.chosen_words();
        let finder = self.finder.get_or_insert_with(|| {
            let card = cx.new(|cx| FindBox::new(window, cx));
            let events = cx.subscribe_in(&card, window, |view, _, event, window, cx| match *event {
                FindEvent::Changed => view.search(cx),
                FindEvent::Go(forward) => view.find(forward, window, cx),
                FindEvent::Closed => view.close_finder(window, cx),
            });
            Finder {
                is_open: true,
                card,
                wanted: Wanted::default(),
                found: Vec::new(),
                current: None,
                work: None,
                _events: events,
            }
        });
        finder.is_open = true;
        finder
            .card
            .clone()
            .update(cx, |card, cx| card.open(selected, window, cx));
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
        let wanted = finder.card.read(cx).wanted().clone();
        if wanted == finder.wanted {
            return;
        }
        finder.wanted = wanted;
        finder.found.clear();
        (finder.current, finder.work) = (None, None);
        cx.notify();
        let Some(way) = Way::new(&finder.wanted) else {
            return self.tell(cx);
        };
        let shelf = self.shelf.clone();
        finder.work = Some(cx.spawn(async move |view, cx| {
            let pages: Vec<usize> = (page..count).chain(0..page).collect();
            for pages in pages.chunks(AT_ONCE) {
                let (pages, paper, shelf, way) = (pages.to_vec(), paper.clone(), shelf.clone(), way.clone());
                let look = move || {
                    let on = |page: usize| {
                        let letters = shelf.letters(&paper, page);
                        let found = way.find(&letters).into_iter().filter_map(|range| {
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
                view.tell(cx);
                cx.notify();
            })
            .ok();
        }));
        self.tell(cx);
    }

    /// Writes into the card what became of the search.
    fn tell(&self, cx: &mut Context<Self>) {
        let Some(finder) = &self.finder else { return };
        let is_blank = finder.wanted.text.trim().is_empty();
        let outcome = if is_blank {
            Outcome::Nothing
        } else if Way::new(&finder.wanted).is_none() {
            Outcome::Invalid
        } else {
            Outcome::Found {
                count: finder.found.len(),
                current: finder.current,
                more: finder.work.is_some() || finder.found.len() >= MOST,
            }
        };
        finder.card.update(cx, |card, cx| card.show(outcome, cx));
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
        self.tell(cx);
        cx.notify();
        self.finder.as_ref().is_some_and(|finder| finder.found.len() < MOST)
    }

    /// F3 and Enter.
    pub(super) fn find(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(finder) = self.finder.as_mut().filter(|finder| !finder.wanted.text.is_empty()) else {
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
            self.tell(cx);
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

    /// What the search says. `None`: it is not open.
    pub fn find_outcome(&self, cx: &App) -> Option<ui_kit::find::Outcome> {
        Some(self.find_card()?.read(cx).outcome())
    }

    pub(super) fn find_card(&self) -> Option<Entity<FindBox>> {
        let finder = self.finder.as_ref().filter(|finder| finder.is_open)?;
        Some(finder.card.clone())
    }
}
