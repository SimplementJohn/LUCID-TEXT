//! Draws a page, or the part of it that is looked at from near, as it is on paper or as a slate.

use std::sync::{Arc, Mutex, PoisonError};

use gpui_kit::RenderImage;
use hayro::hayro_interpret::InterpreterSettings;
use hayro::kurbo::Affine;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit};
use hayro::{RenderCache, RenderSettings};
use image::{Frame, RgbaImage};

use super::file::Paper;
use super::night::Night;
use super::scan::{Pictures, is_dark};
use crate::route::Rect;

/// Pixels of one side: what every graphics card can hold.
pub const LARGEST_SIDE: f32 = 8_192.;

/// What was learned about each page when it was drawn whole, for its parts.
#[derive(Default)]
pub struct Looks(Mutex<std::collections::HashMap<usize, Arc<Look>>>);

struct Look {
    /// It is dark on paper already, as many slides are.
    is_dark: bool,
    pictures: Pictures,
}

impl Looks {
    fn get(&self, page: usize) -> Option<Arc<Look>> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&page)
            .cloned()
    }

    fn put(&self, page: usize, look: &Arc<Look>) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(page, look.clone());
    }
}

/// Slow. `part` is in pixels of the page, and `scale` says how many the picture has for each of them.
pub fn draw(
    paper: &Paper,
    looks: &Looks,
    index: usize,
    part: Rect,
    scale: f32,
    is_light: bool,
) -> Option<Arc<RenderImage>> {
    let page = paper.pdf.pages().get(index)?;
    let side = |length: f32| (length * scale).round().clamp(1., LARGEST_SIDE) as u16;
    let (width, height) = (side(part.w), side(part.h));
    let known = looks.get(index).filter(|_| !is_light);
    let paint = |scale: f64, corner: (f32, f32), width: u16, height: u16| {
        let view = Affine::scale(scale) * Affine::translate((-f64::from(corner.0), -f64::from(corner.1)));
        let mut context = RenderContext::new(width, height);
        hayro::render_into(
            page,
            &RenderCache::new(),
            &InterpreterSettings::default(),
            &RenderSettings::default(),
            &mut context,
            view * Paper::to_pixels(page),
        );
        context.flush();
        let mut pixmap = Pixmap::new(width, height);
        let settings = RasterizerSettings {
            target_init: TargetInit::Clear(WHITE),
            ..Default::default()
        };
        context.render_with(&mut pixmap, &mut Resources::default(), settings);
        pixmap
    };
    let mut pixmap = paint(f64::from(scale), (part.x, part.y), width, height);
    if !is_light {
        let look = known.unwrap_or_else(|| {
            let own = paper.pages[index];
            let is_whole = part.w >= own.w && part.h >= own.h;
            let mut pictures = Pictures::read(page);
            // A part says nothing about the page.
            let small = (!is_whole).then(|| {
                let scale = (400. / own.w.max(own.h)).min(1.);
                let side = |length: f32| (length * scale).round().max(1.) as u16;
                (paint(f64::from(scale), (0., 0.), side(own.w), side(own.h)), scale)
            });
            let (seen, scale) = small
                .as_ref()
                .map_or((&pixmap, scale), |(small, scale)| (small, *scale));
            let (wide, high) = (usize::from(seen.width()), usize::from(seen.height()));
            let is_dark = is_dark(seen.data_as_u8_slice(), wide, high);
            pictures.leave_out_scans(seen.data_as_u8_slice(), wide, high, f64::from(scale));
            let look = Arc::new(Look { is_dark, pictures });
            looks.put(index, &look);
            look
        });
        if !look.is_dark {
            let mask = (!look.pictures.is_empty()).then(|| look.pictures.mask(part, f64::from(scale), width, height));
            let mask = mask.as_ref().map(Pixmap::data_as_u8_slice);
            Night::get().turn_all(pixmap.data_as_u8_slice_mut(), mask);
        }
    }
    let mut pixels = pixmap.data_as_u8_slice().to_vec();
    // GPUI wants blue first.
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let pixels = RgbaImage::from_raw(width.into(), height.into(), pixels)?;
    Some(Arc::new(RenderImage::new(vec![Frame::new(pixels)])))
}
