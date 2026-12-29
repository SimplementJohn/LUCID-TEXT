//! What the layout gives to the view: pages with things at their places, in pixels from the corner of the page.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::{Font, SharedString};

use super::model::{Break, Colour, Dash, Drawing, Insets, LinkId, LookId, Outline};
use crate::route::{P, Rect};

/// What comes between a piece of text and the one before it, for who copies them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Lead {
    #[default]
    Nothing,
    Tab,
    Line,
}

#[derive(Clone, Debug)]
pub struct Text {
    pub x: f32,
    /// The line that the letters stand on.
    pub base: f32,
    /// With the space that fills the line.
    pub width: f32,
    pub text: SharedString,
    pub look: LookId,
    pub link: Option<LinkId>,
    /// What is behind it, besides the page.
    pub ground: Option<Colour>,
    /// Of its line.
    pub top: f32,
    pub bottom: f32,
    pub lead: Lead,
    /// Not a text of the file: the dots before a tab.
    pub is_filling: bool,
}

#[derive(Clone, Debug)]
pub enum Item {
    Text(Text),
    Ground(Rect, Colour),
    /// Across or down.
    Rule {
        from: P,
        to: P,
        width: f32,
        dash: Dash,
        /// `None`: whatever is seen on the page.
        colour: Option<Colour>,
    },
    Shape {
        place: Rect,
        outline: Arc<Outline>,
        fill: Option<Colour>,
        line: Option<(Colour, f32, Dash)>,
        arrows: (bool, bool),
    },
    Picture {
        place: Rect,
        id: usize,
        cut: Insets,
        turns: u8,
    },
    /// As large as their place.
    Letters {
        place: Rect,
        text: SharedString,
        look: LookId,
        colour: Colour,
    },
    Unknown(Rect, String),
    /// Somebody may click here.
    Link(Rect, LinkId),
}

impl Item {
    pub fn move_by(&mut self, by: P) {
        let moved = |place: &mut Rect| {
            place.x += by.x;
            place.y += by.y;
        };
        match self {
            Self::Text(text) => {
                text.x += by.x;
                text.base += by.y;
                text.top += by.y;
                text.bottom += by.y;
            }
            Self::Rule { from, to, .. } => {
                *from = *from + by;
                *to = *to + by;
            }
            Self::Ground(place, _)
            | Self::Unknown(place, _)
            | Self::Link(place, _)
            | Self::Shape { place, .. }
            | Self::Picture { place, .. }
            | Self::Letters { place, .. } => moved(place),
        }
    }

    /// Where something of it may be seen, from above to below.
    pub fn reach(&self) -> (f32, f32) {
        match self {
            // Letters may be higher than their line.
            Self::Text(text) => (
                text.top.min(text.base - 40.) - 4.,
                text.bottom.max(text.base + 20.) + 4.,
            ),
            Self::Rule { from, to, width, .. } => (from.y - width, to.y + width),
            Self::Ground(place, _)
            | Self::Unknown(place, _)
            | Self::Link(place, _)
            | Self::Picture { place, .. }
            | Self::Letters { place, .. } => (place.y, place.bottom()),
            // A tail or a turn may leave its place.
            Self::Shape { place, .. } => {
                let more = place.w.max(place.h);
                (place.y - more, place.bottom() + more)
            }
        }
    }
}

/// Something beside the text, with the point it belongs to.
#[derive(Clone, Debug)]
pub struct Beside {
    pub drawing: Arc<Drawing>,
    pub link: Option<LinkId>,
    pub at: P,
}

/// A line, or something else that stays in one piece. Its things have their places from its own corner.
#[derive(Clone, Debug, Default)]
pub struct Strip {
    pub top: f32,
    pub height: f32,
    pub items: Vec<Item>,
    pub beside: Vec<Beside>,
    pub notes: Vec<usize>,
    pub marks: Vec<Arc<str>>,
    pub after: Option<Break>,
}

impl Strip {
    pub fn bottom(&self) -> f32 {
        self.top + self.height
    }
}

#[derive(Clone, Debug, Default)]
pub struct Page {
    pub width: f32,
    pub height: f32,
    /// Pictures and shapes behind the text.
    pub behind: Vec<Item>,
    pub items: Vec<Item>,
    /// Those over it.
    pub front: Vec<Item>,
}

/// The pages of a document, or the first ones.
#[derive(Default)]
pub struct Pages {
    pub pages: Vec<Page>,
    /// The page and the height of each mark.
    pub marks: HashMap<Arc<str>, (usize, f32)>,
    /// Of each heading. `None`: it is on a page that is not there yet.
    pub headings: Vec<Option<(usize, f32)>>,
    /// Of each look.
    pub fonts: Vec<Font>,
    pub is_whole: bool,
}
