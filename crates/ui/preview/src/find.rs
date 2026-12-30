//! Finding words in what is only shown. Each view says what its words are, and where: the rest is here.

use std::ops::Range;

use buffer::search::{Query, Search};
use gpui_kit::*;
use ui_kit::find::{FindBox, FindEvent, Outcome, Wanted};

/// Places that are kept.
pub const MOST: usize = 100_000;

pub struct Finder<P> {
    pub card: Entity<FindBox>,
    pub is_open: bool,
    /// In the order of the document.
    pub found: Vec<P>,
    pub current: Option<usize>,
    pub work: Option<Task<()>>,
    _events: Subscription,
}

/// Reads all the words of a view, away from the interface.
pub type Look<P> = Box<dyn FnOnce(&Search) -> Vec<P> + Send>;

pub fn compile(wanted: &Wanted) -> Option<Search> {
    Query {
        text: wanted.text.clone(),
        regex: wanted.regex,
        case: wanted.case,
        word: wanted.word,
    }
    .compile()
}

impl<P> Finder<P> {
    pub fn outcome(&self, more: bool) -> Outcome {
        Outcome::Found {
            count: self.found.len(),
            current: self.current,
            more: more || self.found.len() >= MOST,
        }
    }

    /// The next one, or the one before.
    pub fn step(&mut self, forward: bool) {
        let count = self.found.len();
        self.current = match self.current {
            _ if count == 0 => None,
            Some(current) if forward => Some((current + 1) % count),
            Some(current) => Some((current + count - 1) % count),
            None => Some(0),
        };
    }

    /// Those between two places in the document, and whether it is the one that is looked at.
    pub fn within(
        &self,
        is_before: impl Fn(&P) -> bool,
        is_in: impl Fn(&P) -> bool,
    ) -> impl Iterator<Item = (&P, bool)> {
        let found = if self.is_open { self.found.as_slice() } else { &[] };
        let first = found.partition_point(is_before);
        let found = found.iter().enumerate().skip(first);
        found
            .take_while(move |(_, one)| is_in(one))
            .map(|(index, one)| (one, self.current == Some(index)))
    }
}

pub trait Finds: Focusable + Sized + 'static {
    type Place: Clone + PartialEq + Send + 'static;

    fn finder(&self) -> Option<&Finder<Self::Place>>;
    fn finder_mut(&mut self) -> &mut Option<Finder<Self::Place>>;
    /// `None`: there is nothing to read yet.
    fn look(&self) -> Option<Look<Self::Place>>;
    /// The first one from what is in view on.
    fn nearest(&self, found: &[Self::Place]) -> usize;
    fn go_to_found(&mut self, place: &Self::Place, cx: &mut Context<Self>);

    /// Words that somebody selected.
    fn selected_words(&self) -> Option<String> {
        None
    }

    /// Looks again, for other words or in another text. `goes`: to the first one that is found.
    fn search(&mut self, goes: bool, cx: &mut Context<Self>) {
        let look = self.look();
        let Some(finder) = self.finder_mut().as_mut().filter(|finder| finder.is_open) else {
            return;
        };
        let card = finder.card.clone();
        let wanted = card.read(cx).wanted().clone();
        let show = |outcome, cx: &mut Context<Self>| card.update(cx, |card, cx| card.show(outcome, cx));
        let (Some(search), Some(look)) = (compile(&wanted), look) else {
            finder.found.clear();
            (finder.current, finder.work) = (None, None);
            let is_empty = wanted.text.is_empty();
            show(if is_empty { Outcome::Nothing } else { Outcome::Invalid }, cx);
            return cx.notify();
        };
        if finder.found.is_empty() {
            show(Outcome::Searching, cx);
        }
        finder.work = Some(cx.spawn(async move |view, cx| {
            let found = cx.background_executor().spawn(async move { look(&search) }).await;
            view.update(cx, |view, cx| view.show_found(found, goes, cx)).ok();
        }));
    }

    fn show_found(&mut self, found: Vec<Self::Place>, goes: bool, cx: &mut Context<Self>) {
        let nearest = (!found.is_empty()).then(|| self.nearest(&found).min(found.len() - 1));
        let Some(finder) = self.finder_mut() else { return };
        let old = finder.current.and_then(|index| finder.found.get(index));
        finder.current = if goes {
            nearest
        } else {
            old.and_then(|old| found.iter().position(|one| one == old))
        };
        finder.found = found;
        finder.work = None;
        self.show_current(goes, cx);
    }

    fn show_current(&mut self, goes: bool, cx: &mut Context<Self>) {
        let Some(finder) = self.finder() else { return };
        let (card, outcome) = (finder.card.clone(), finder.outcome(false));
        let place = finder.current.and_then(|index| finder.found.get(index)).cloned();
        card.update(cx, |card, cx| card.show(outcome, cx));
        if let Some(place) = place.filter(|_| goes) {
            self.go_to_found(&place, cx);
        }
        cx.notify();
    }

    /// Ctrl+F.
    fn open_finder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self.selected_words();
        if self.finder_mut().is_none() {
            let card = cx.new(|cx| FindBox::new(window, cx));
            let events = cx.subscribe_in(&card, window, |view, _, event, window, cx| match *event {
                FindEvent::Changed => view.search(true, cx),
                FindEvent::Go(forward) => view.find(forward, window, cx),
                FindEvent::Closed => view.close_finder(window, cx),
            });
            *self.finder_mut() = Some(Finder {
                card,
                is_open: true,
                found: Vec::new(),
                current: None,
                work: None,
                _events: events,
            });
        }
        let Some(finder) = self.finder_mut() else { return };
        finder.is_open = true;
        finder
            .card
            .clone()
            .update(cx, |card, cx| card.open(selected, window, cx));
        // The document may be another one since the last time.
        self.search(false, cx);
        cx.notify();
    }

    fn close_finder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(finder) = self.finder_mut() {
            finder.is_open = false;
        }
        window.focus(&self.focus_handle(cx), cx);
        cx.notify();
    }

    /// F3 and Enter.
    fn find(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let has_words = |finder: &Finder<_>| finder.is_open && !finder.card.read(cx).wanted().text.is_empty();
        if !self.finder().is_some_and(has_words) {
            return self.open_finder(window, cx);
        }
        if let Some(finder) = self.finder_mut() {
            finder.step(forward);
        }
        self.show_current(true, cx);
    }

    /// Whether the key was one of the search.
    fn find_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let key = &event.keystroke;
        let (control, alt) = (key.modifiers.control, key.modifiers.alt);
        match key.key.as_str() {
            "f" if control && !alt && !key.modifiers.shift => self.open_finder(window, cx),
            "f3" if !control && !alt => self.find(!key.modifiers.shift, window, cx),
            "escape" if self.finder().is_some_and(|finder| finder.is_open) => self.close_finder(window, cx),
            _ => return false,
        }
        cx.stop_propagation();
        true
    }

    fn find_card(&self) -> Option<Entity<FindBox>> {
        let finder = self.finder().filter(|finder| finder.is_open)?;
        Some(finder.card.clone())
    }
}

/// Lights these places in a text that is drawn with these runs. They are in order, and none is over another.
pub fn light(runs: Vec<TextRun>, marks: &[(Range<usize>, Hsla)]) -> Vec<TextRun> {
    if marks.is_empty() {
        return runs;
    }
    let mut lit = Vec::with_capacity(runs.len() + 2 * marks.len());
    let mut marks = marks.iter().peekable();
    let mut start = 0;
    for run in runs {
        let end = start + run.len;
        while start < end {
            while marks.next_if(|(range, _)| range.end <= start).is_some() {}
            let (until, colour) = match marks.peek() {
                Some((range, colour)) if range.start <= start => (range.end.min(end), Some(*colour)),
                Some((range, _)) => (range.start.min(end), None),
                None => (end, None),
            };
            lit.push(TextRun {
                len: until - start,
                background_color: colour.or(run.background_color),
                ..run.clone()
            });
            start = until;
        }
    }
    lit
}

#[cfg(test)]
mod tests {
    // Not the one of GPUI.
    use core::prelude::v1::test;

    use super::*;

    #[test]
    fn marks_are_lit_over_several_runs() {
        let run = |len| TextRun {
            len,
            font: font("x"),
            color: black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let lit = light(vec![run(3), run(4)], &[(1..5, red()), (6..7, green())]);
        let shown: Vec<_> = lit.iter().map(|run| (run.len, run.background_color)).collect();
        assert_eq!(
            shown,
            [
                (1, None),
                (2, Some(red())),
                (2, Some(red())),
                (1, None),
                (1, Some(green()))
            ]
        );
        assert_eq!(light(vec![run(3)], &[]).len(), 1);
    }
}
