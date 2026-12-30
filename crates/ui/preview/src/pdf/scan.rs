//! Reads what a page draws, without drawing it: where its pictures are, and its letters.

use std::sync::Arc;

use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, FillRule, Image, ImageData, ImageDrawProps,
    InterpreterCache, InterpreterSettings, LumaData, Paint, RasterImage, SoftMask, interpret_page,
};
use hayro::hayro_syntax::page::Page;
use hayro::kurbo::{Affine, BezPath, Point, Rect as Frame, Shape as _, Vec2};
use hayro::vello_cpu::color::palette::css::{BLACK, TRANSPARENT, WHITE};
use hayro::vello_cpu::peniko::{Extend, Fill, ImageQuality, ImageSampler};
use hayro::vello_cpu::{
    Image as Brush, ImageSource, PixelMetadata, Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit,
};

use super::file::Paper;
use crate::route::Rect;

/// Of the pictures of one page, and what is around and over them.
const MOST_STEPS: usize = 4_000;
/// Of one page.
const MOST_LETTERS: usize = 200_000;
/// Pixels of one side of what is clear in a picture.
const MOST_CLEAR: u32 = 2_048;
/// A glyph is as high as this many units.
const UNITS: f64 = 1_000.;
/// The part of a page from which a picture may be a scan of paper.
const SCAN: f64 = 0.4;

/// A page as it is drawn, but only what tells pictures from the rest. In pixels of the page.
#[derive(Default)]
pub struct Pictures {
    steps: Vec<Step>,
}

enum Step {
    Clip(BezPath, Fill),
    Unclip,
    Picture(Picture),
    /// Something that is not clear is drawn over a picture.
    Cover(BezPath, Fill),
}

struct Picture {
    /// From its pixels.
    place: Affine,
    wide: f64,
    high: f64,
    /// Where it can be seen through.
    clear: Option<Arc<Pixmap>>,
    /// It may be a scan: only a look at the page can tell.
    is_large: bool,
}

impl Picture {
    fn frame(&self) -> Frame {
        self.place.transform_rect_bbox(Frame::new(0., 0., self.wide, self.high))
    }
}

impl Pictures {
    pub fn read(page: &Page) -> Self {
        let mut device = PictureDevice {
            size: page_size(page),
            steps: Vec::new(),
            frames: Vec::new(),
            clips: Vec::new(),
            faint: Vec::new(),
        };
        interpret(page, &mut device);
        let mut found = Self { steps: device.steps };
        if device.frames.is_empty() {
            found.steps.clear();
        }
        found
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// Large pictures that are mostly light are paper, and turn like it. `pixels`: the whole page.
    pub fn leave_out_scans(&mut self, pixels: &[u8], width: usize, height: usize, scale: f64) {
        self.steps.retain(|step| match step {
            Step::Picture(picture) if picture.is_large => {
                let frame = picture.frame();
                let within = |at: f64, most: usize| ((at * scale).max(0.) as usize).min(most);
                let (left, right) = (within(frame.x0, width), within(frame.x1, width));
                let (top, bottom) = (within(frame.y0, height), within(frame.y1, height));
                !is_light(pixels, width, left..right, top..bottom)
            }
            _ => true,
        });
        if !self.steps.iter().any(|step| matches!(step, Step::Picture(_))) {
            self.steps.clear();
        }
    }

    /// White where a picture is, one pixel for each of the `part` of the page, in pixels of the page.
    pub fn mask(&self, part: Rect, scale: f64, width: u16, height: u16) -> Pixmap {
        let view = Affine::scale(scale) * Affine::translate((-f64::from(part.x), -f64::from(part.y)));
        let mut context = RenderContext::new(width, height);
        for step in &self.steps {
            match step {
                Step::Clip(path, rule) => {
                    context.set_transform(view);
                    context.set_fill_rule(*rule);
                    context.push_clip_path(path);
                }
                Step::Unclip => context.pop_clip(),
                Step::Cover(path, rule) => {
                    context.set_transform(view);
                    context.set_fill_rule(*rule);
                    context.set_paint(BLACK);
                    context.fill_path(path);
                }
                Step::Picture(picture) => {
                    context.set_fill_rule(Fill::NonZero);
                    let (mut place, mut wide, mut high) = (picture.place, picture.wide, picture.high);
                    if let Some(clear) = &picture.clear {
                        let own = (f64::from(clear.width()), f64::from(clear.height()));
                        place *= Affine::scale_non_uniform(wide / own.0, high / own.1);
                        (wide, high) = own;
                        context.set_paint(Brush {
                            image: ImageSource::Pixmap(clear.clone()),
                            sampler: ImageSampler {
                                x_extend: Extend::Pad,
                                y_extend: Extend::Pad,
                                quality: ImageQuality::Medium,
                                alpha: 1.,
                            },
                        });
                    } else {
                        context.set_paint(WHITE);
                    }
                    context.set_transform(view * place);
                    context.fill_rect(&Frame::new(0., 0., wide, high));
                }
            }
        }
        context.flush();
        let mut mask = Pixmap::new(width, height);
        let settings = RasterizerSettings {
            target_init: TargetInit::Clear(TRANSPARENT),
            ..Default::default()
        };
        context.render_with(&mut mask, &mut Resources::default(), settings);
        mask
    }
}

/// Whether most of it is bright and has hardly any colour.
pub fn is_light(pixels: &[u8], width: usize, across: std::ops::Range<usize>, down: std::ops::Range<usize>) -> bool {
    share(pixels, width, across, down, |least, most| {
        least > 170 && most - least < 60
    }) > 0.6
}

/// Whether most of a page is dark already.
pub fn is_dark(pixels: &[u8], width: usize, height: usize) -> bool {
    share(pixels, width, 0..width, 0..height, |least, most| {
        least < 90 && most < 140
    }) > 0.6
}

fn share(
    pixels: &[u8],
    width: usize,
    across: std::ops::Range<usize>,
    down: std::ops::Range<usize>,
    counts: fn(u8, u8) -> bool,
) -> f32 {
    let pixels = pixels.as_chunks::<4>().0;
    let (mut all, mut found) = (0_u32, 0_u32);
    // About 100 × 100 of them are enough.
    for y in down.clone().step_by((down.len() / 100).max(1)) {
        for x in across.clone().step_by((across.len() / 100).max(1)) {
            let Some([r, g, b, _]) = pixels.get(y * width + x) else {
                continue;
            };
            all += 1;
            found += u32::from(counts(*r.min(g).min(b), *r.max(g).max(b)));
        }
    }
    found as f32 / all.max(1) as f32
}

fn page_size(page: &Page) -> Frame {
    let (width, height) = page.render_dimensions();
    let point = f64::from(super::file::POINT);
    Frame::new(0., 0., f64::from(width) * point, f64::from(height) * point)
}

fn interpret<'a>(page: &Page<'a>, device: &mut impl Device<'a>) {
    let mut context = Context::new(
        Paper::to_pixels(page),
        page_size(page),
        &InterpreterCache::new(),
        page.xref(),
        InterpreterSettings::default(),
    );
    interpret_page(page, &mut context, device);
}

struct PictureDevice {
    size: Frame,
    steps: Vec<Step>,
    /// Of the pictures so far.
    frames: Vec<Frame>,
    /// Whether each clip is in the steps.
    clips: Vec<bool>,
    /// Whether what is in each group can be seen through.
    faint: Vec<bool>,
}

impl PictureDevice {
    fn is_faint(&self) -> bool {
        self.faint.contains(&true)
    }

    fn is_full(&self) -> bool {
        self.steps.len() >= MOST_STEPS
    }

    fn cover(&mut self, path: impl FnOnce() -> BezPath, frame: Frame, props: &DrawProps, mode: &DrawMode) {
        let (DrawMode::Fill(rule) | DrawMode::FillAndStroke(rule, _)) = mode else {
            return;
        };
        let is_opaque = match &props.paint {
            Paint::Color(colour) => colour.to_rgba().to_rgba8()[3] == 255,
            Paint::Pattern(_) => false,
        };
        if !is_opaque || props.soft_mask.is_some() || props.blend_mode != BlendMode::Normal {
            return;
        }
        let frame = props.transform.transform_rect_bbox(frame);
        let is_over = |picture: &Frame| picture.intersect(frame).area() > 0.;
        if self.is_full() || self.is_faint() || !self.frames.iter().any(is_over) {
            return;
        }
        self.steps.push(Step::Cover(props.transform * path(), rule_of(*rule)));
    }
}

fn rule_of(rule: FillRule) -> Fill {
    match rule {
        FillRule::NonZero => Fill::NonZero,
        FillRule::EvenOdd => Fill::EvenOdd,
    }
}

impl<'a> Device<'a> for PictureDevice {
    fn draw_path(&mut self, path: &BezPath, props: DrawProps<'a>, mode: &DrawMode) {
        if !self.frames.is_empty() {
            self.cover(|| path.clone(), path.bounding_box(), &props, mode);
        }
    }

    fn draw_rect(&mut self, rect: &Frame, props: DrawProps<'a>, mode: &DrawMode) {
        if !self.frames.is_empty() {
            self.cover(|| rect.to_path(0.1), *rect, &props, mode);
        }
    }

    fn push_clip_path(&mut self, clip: &ClipPath) {
        // What is not closed again must not be opened.
        let is_kept = !self.is_full();
        if is_kept {
            self.steps.push(Step::Clip(clip.path.clone(), rule_of(clip.fill)));
        }
        self.clips.push(is_kept);
    }

    fn pop_clip(&mut self) {
        if self.clips.pop() == Some(true) {
            // Around nothing that counts.
            if matches!(self.steps.last(), Some(Step::Clip(..))) {
                self.steps.pop();
            } else {
                self.steps.push(Step::Unclip);
            }
        }
    }

    fn push_transparency_group(
        &mut self,
        opacity: f32,
        mask: Option<SoftMask<'a>>,
        blend: BlendMode,
        _: bool,
        _: bool,
    ) {
        self.faint
            .push(opacity < 1. || mask.is_some() || blend != BlendMode::Normal);
    }

    fn pop_transparency_group(&mut self) {
        self.faint.pop();
    }

    fn draw_glyph_run(&mut self, _: &GlyphRun<'_, 'a>, _: DrawProps<'a>, _: &DrawMode) {}

    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        // One that has only a shape is drawn in the colour of the text, as scans in black and white are.
        let Image::Raster(raster) = &image else { return };
        if self.is_full() {
            return;
        }
        let mut picture = Picture {
            place: props.transform,
            wide: f64::from(image.width()),
            high: f64::from(image.height()),
            clear: None,
            is_large: false,
        };
        let frame = picture.frame().intersect(self.size);
        if frame.width() <= 0. || frame.height() <= 0. {
            return;
        }
        picture.is_large = frame.area() > self.size.area() * SCAN;
        let dict = raster.stream().dict();
        if ["SMask", "Mask", "SMaskInData"]
            .iter()
            .any(|key| dict.contains_key(key))
        {
            match clear(raster, frame) {
                Clear::Drawing => return,
                Clear::Part(part) => picture.clear = Some(Arc::new(part)),
                Clear::Nowhere => {}
            }
        }
        self.frames.push(frame);
        self.steps.push(Step::Picture(picture));
    }
}

enum Clear {
    /// Dark and grey, on nothing: a logo or a text, made for white paper.
    Drawing,
    Part(Pixmap),
    Nowhere,
}

fn clear(raster: &RasterImage, frame: Frame) -> Clear {
    let mut found = Clear::Nowhere;
    let target = (frame.width().ceil() as u32 * 2, frame.height().ceil() as u32 * 2);
    raster.with_rgba(
        |colours, alpha| {
            let Some(alpha) = alpha.filter(|alpha| alpha.data.iter().any(|part| *part < 255)) else {
                return;
            };
            found = if is_drawing(&colours, &alpha) {
                Clear::Drawing
            } else {
                pixmap(&alpha).map_or(Clear::Nowhere, Clear::Part)
            };
        },
        Some(target),
    );
    found
}

fn is_drawing(colours: &ImageData, alpha: &LumaData) -> bool {
    let (width, height) = (colours.width() as usize, colours.height() as usize);
    let (mut all, mut seen, mut solid, mut dark) = (0_u32, 0_u32, 0_u32, 0_u32);
    let (down, across) = ((height / 150).max(1), (width / 150).max(1));
    for y in (0..height).step_by(down) {
        for x in (0..width).step_by(across) {
            all += 1;
            let (ax, ay) = (x * alpha.width as usize / width, y * alpha.height as usize / height);
            let part = alpha.data.get(ay * alpha.width as usize + ax).copied().unwrap_or(0);
            if part < 20 {
                continue;
            }
            seen += 1;
            let at = y * width + x;
            let [r, g, b] = match colours {
                ImageData::Luma(grey) => [grey.data.get(at).copied().unwrap_or(255); 3],
                ImageData::Rgb(rgb) => rgb.data.as_chunks::<3>().0.get(at).copied().unwrap_or([255; 3]),
            };
            solid += u32::from(part > 250);
            dark += u32::from(r.max(g).max(b) < 90 && r.max(g).max(b) - r.min(g).min(b) < 30);
        }
    }
    // A soft shadow is dark as well, but hardly any of it is solid.
    seen > 0 && seen * 10 < all * 9 && solid * 2 > seen && dark * 10 > seen * 9
}

fn pixmap(alpha: &LumaData) -> Option<Pixmap> {
    let (width, height) = (alpha.width, alpha.height);
    if width == 0 || height == 0 {
        return None;
    }
    let step = width.max(height).div_ceil(MOST_CLEAR);
    let (wide, high) = (width.div_ceil(step), height.div_ceil(step));
    let mut data = Vec::with_capacity((wide * high * 4) as usize);
    for y in 0..high {
        for x in 0..wide {
            let part = *alpha.data.get((y * step * width + x * step) as usize)?;
            data.extend([part; 4]);
        }
    }
    let metadata = PixelMetadata {
        may_have_transparency: true,
        ..Default::default()
    };
    Some(Pixmap::from_parts(data, wide as u16, high as u16, metadata))
}

/// Of one page, as one text.
#[derive(Default)]
pub struct Letters {
    pub text: String,
    /// In the order of the text. Spaces between words may have none.
    pub places: Vec<Letter>,
}

#[derive(Clone, Copy, Debug)]
pub struct Letter {
    /// In the text.
    pub start: u32,
    pub end: u32,
    /// In pixels of the page.
    pub place: Rect,
}

impl Letters {
    pub fn read(page: &Page) -> Self {
        let mut device = LetterDevice {
            size: page_size(page),
            letters: Self::default(),
            last: None,
        };
        interpret(page, &mut device);
        device.letters
    }
}

struct LetterDevice {
    size: Frame,
    letters: Letters,
    last: Option<Last>,
}

/// The glyph before.
struct Last {
    start: Point,
    end: Point,
    text: String,
}

impl LetterDevice {
    fn add(&mut self, glyph: &Glyph, place: Affine) {
        let text = match glyph.as_unicode() {
            Some(BfString::Char(letter)) => String::from(letter),
            Some(BfString::String(text)) => text,
            None => return,
        };
        let text: String = text
            .chars()
            .map(|letter| if letter.is_whitespace() { ' ' } else { letter })
            .filter(|letter| !letter.is_control())
            .collect();
        let advance = match glyph {
            Glyph::Outline(glyph) => glyph.advance_width(),
            Glyph::Type3(glyph) => glyph.advance_width(),
        };
        let advance = f64::from(advance.unwrap_or(500.)).clamp(0., 4. * UNITS);
        let (start, end) = (place * Point::ZERO, place * Point::new(advance, 0.));
        let high = (place * Point::new(0., UNITS) - start).hypot();
        if text.is_empty() || !(start.is_finite() && end.is_finite() && high > 0.) {
            return;
        }
        let along = (place * Point::new(UNITS, 0.) - start).normalize();
        if let Some(last) = &self.last {
            // The same letter again, a little beside: that is how some make it bold.
            if last.text == text && (start - last.start).hypot() < high * 0.08 {
                return;
            }
            let gap: Vec2 = start - last.end;
            let (ahead, aside) = (gap.dot(along), gap.cross(along).abs());
            let written = &mut self.letters.text;
            let is_apart = written.ends_with([' ', '\n']) || text == " ";
            if aside > high * 0.5 || ahead < -high {
                while written.ends_with(' ') {
                    written.pop();
                }
                written.push('\n');
            } else if ahead > high * 0.18 && !is_apart {
                written.push(' ');
            }
        }
        let frame = place.transform_rect_bbox(Frame::new(0., -0.22 * UNITS, advance, 0.85 * UNITS));
        if frame.intersect(self.size).area() > 0. && self.letters.places.len() < MOST_LETTERS {
            let from = self.letters.text.len() as u32;
            self.letters.text.push_str(&text);
            self.letters.places.push(Letter {
                start: from,
                end: self.letters.text.len() as u32,
                place: Rect {
                    x: frame.x0 as f32,
                    y: frame.y0 as f32,
                    w: frame.width() as f32,
                    h: frame.height() as f32,
                },
            });
            self.last = Some(Last { start, end, text });
        }
    }
}

impl<'a> Device<'a> for LetterDevice {
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for glyph in run.glyphs() {
            self.add(glyph, props.transform * glyph.transform());
        }
    }

    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode, _: bool, _: bool) {}
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}
