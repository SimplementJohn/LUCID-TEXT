//! Pictures, drawings and the pages of a PDF, which are drawn in as many dots as paper shows.

use std::sync::Arc;

use win::print::{Pages, Paper, Sheet};

use super::{DOTS, DOTTED, DRAWING, fitted, picture, shot};
use crate::pdf::Paper as Pdf;
use crate::pictures::Loaded;
use crate::route::Rect;

/// Dots of one side. More than a large sheet has.
const MOST_DOTS: f32 = 7_000.;

/// Draws it that wide, in dots.
type Draw = Box<dyn Fn(f32) -> Option<Loaded> + Send>;

pub(crate) struct PicturePages {
    pub width: f32,
    pub height: f32,
    pub is_drawing: bool,
    pub draw: Draw,
    pub paper: Option<Paper>,
}

impl Pages for PicturePages {
    fn count(&mut self, paper: Paper, _: &dyn Fn() -> bool) -> usize {
        self.paper = Some(paper);
        1
    }

    fn sheet(&mut self, _: usize) -> Option<Sheet> {
        let (mut sheet, place) = fitted(
            self.paper?,
            self.width,
            self.height,
            if self.is_drawing { DRAWING } else { DOTTED },
        );
        let loaded = (self.draw)((place.w * DOTS).min(MOST_DOTS))?;
        sheet.marks.push(picture(&loaded, place, place));
        Some(sheet)
    }
}

pub(crate) struct PdfPages {
    pub pdf: Arc<Pdf>,
    pub paper: Option<Paper>,
}

impl Pages for PdfPages {
    fn count(&mut self, paper: Paper, _: &dyn Fn() -> bool) -> usize {
        self.paper = Some(paper);
        self.pdf.pages.len()
    }

    fn sheet(&mut self, index: usize) -> Option<Sheet> {
        let paper = self.paper?;
        let (width, height) = (self.pdf.pages.get(index)?.w, self.pdf.pages[index].h);
        let whole = Rect {
            x: 0.,
            y: 0.,
            w: width,
            h: height,
        };
        // A poster is printed smaller, so it needs fewer dots.
        let (long, short) = (width.max(height), width.min(height));
        let fits = (paper.width.max(paper.height) / long).min(paper.width.min(paper.height) / short);
        let scale = (DOTS * fits.min(1.)).min(MOST_DOTS / long);
        let drawn = crate::pdf::draw_on_paper(&self.pdf, index, whole, scale)?;
        Some(Sheet {
            width,
            height,
            marks: vec![shot(&drawn, whole, whole)],
        })
    }
}
