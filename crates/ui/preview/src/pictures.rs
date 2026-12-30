//! Pictures of a text, from this computer only.

use std::fs::File;
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::Arc;

use gpui_kit::{Image, ImageFormat, ParsedSvg, RenderImage, SvgRenderer};
use image::imageops::FilterType;
use image::{DynamicImage, Frame, ImageDecoder, ImageReader, Limits, RgbaImage};

/// Bytes of a file.
const LARGEST_FILE: u64 = 32 << 20;
const LARGEST_SVG: usize = 4 << 20;
/// Pixels of one side.
const LARGEST_SIDE: u32 = 20_000;
/// Bytes to decode one.
const LARGEST_DECODED: u64 = 400 << 20;
/// Pixels: enough for the width of the text on a screen at 200 %.
const SHOWN_SIDE: u32 = 1_640;
/// The same for a picture alone: what every graphics card can hold.
const WHOLE_SIDE: u32 = 8_192;
const SMALL_SIDE: u32 = 256;
const LARGER: u32 = 8;
/// Pixels. Smaller ones have no halves.
const LEAST_SIDE: usize = 32;
/// GPUI draws SVG larger than its size, for sharp lines.
const SVG_SCALE: f32 = 2.;

#[derive(Clone, Debug)]
pub struct Loaded {
    pub image: Arc<RenderImage>,
    /// Each half as wide as the one before: the graphics card alone would leave out pixels of a small one.
    pub smaller: Vec<Arc<RenderImage>>,
    /// Of a small one, with whole squares for its pixels: an icon is looked at from near.
    larger: Option<Arc<RenderImage>>,
    /// Something behind it can be seen.
    pub is_clear: bool,
    /// In pixels of the file.
    pub width: f32,
    pub height: f32,
    /// In memory.
    pub bytes: usize,
}

impl Loaded {
    pub fn new(image: Arc<RenderImage>, width: f32, height: f32) -> Self {
        let is_opaque = |pixel: &[u8; 4]| pixel[3] == 255;
        let is_clear = !image
            .as_bytes(0)
            .unwrap_or_default()
            .as_chunks::<4>()
            .0
            .iter()
            .all(is_opaque);
        let mut smaller = Vec::new();
        let size = image.size(0);
        let (mut wide, mut high) = (size.width.0 as usize, size.height.0 as usize);
        let mut pixels = Vec::new();
        let mut bytes = image.as_bytes(0).map_or(0, <[u8]>::len);
        while wide.min(high) > 1 && wide.max(high) > LEAST_SIDE {
            let from = if smaller.is_empty() {
                image.as_bytes(0).unwrap_or_default()
            } else {
                &pixels
            };
            let half = half(from, wide);
            (wide, high) = (wide / 2, high / 2);
            let Some(frame) = RgbaImage::from_raw(wide as u32, high as u32, half.clone()) else {
                break;
            };
            bytes += half.len();
            pixels = half;
            smaller.push(Arc::new(RenderImage::new(vec![Frame::new(frame)])));
        }
        Self {
            image,
            smaller,
            larger: None,
            is_clear,
            width,
            height,
            bytes,
        }
    }

    /// The one to draw this many pixels of the screen wide.
    pub fn fitting(&self, width: f32) -> &Arc<RenderImage> {
        if let Some(larger) = self.larger.as_ref().filter(|_| width >= self.width * 2.) {
            return larger;
        }
        let mut found = &self.image;
        for smaller in &self.smaller {
            if (smaller.size(0).width.0 as f32) < width {
                break;
            }
            found = smaller;
        }
        found
    }

    pub fn images(&self) -> impl Iterator<Item = &Arc<RenderImage>> {
        [&self.image].into_iter().chain(&self.smaller).chain(&self.larger)
    }
}

/// Four pixels become one. What is clear has no colour to give.
fn half(pixels: &[u8], wide: usize) -> Vec<u8> {
    let (pixels, _) = pixels.as_chunks::<4>();
    let mut half = Vec::with_capacity(pixels.len());
    for rows in pixels.chunks_exact(wide * 2) {
        let (above, below) = rows.split_at(wide);
        for (a, b) in above.as_chunks::<2>().0.iter().zip(below.as_chunks::<2>().0) {
            let four = [a[0], a[1], b[0], b[1]];
            let opaque: u32 = four.iter().map(|pixel| u32::from(pixel[3])).sum();
            for part in 0..3 {
                let sum: u32 = four
                    .iter()
                    .map(|pixel| u32::from(pixel[part]) * u32::from(pixel[3]))
                    .sum();
                half.push((sum + opaque / 2).checked_div(opaque).unwrap_or_default() as u8);
            }
            half.push(((opaque + 2) / 4) as u8);
        }
    }
    half
}

/// Slow: for a background thread. `None` when it is no picture, or too large.
pub fn load(path: &Path, svg: SvgRenderer) -> Option<Loaded> {
    let about = std::fs::metadata(path).ok()?;
    if !about.is_file() || about.len() > LARGEST_FILE {
        return None;
    }
    let mut bytes = Vec::new();
    File::open(path).ok()?.take(LARGEST_FILE).read_to_end(&mut bytes).ok()?;
    let is_svg = path
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("svg"));
    read(bytes, is_svg, svg)
}

/// Slow too.
pub fn read(bytes: Vec<u8>, is_svg: bool, svg: SvgRenderer) -> Option<Loaded> {
    if is_svg {
        load_svg(bytes, svg)
    } else {
        load_pixels(&bytes, SHOWN_SIDE)
    }
}

/// Slow. With all its pixels, to be looked at alone.
pub fn whole(bytes: &[u8]) -> Option<Loaded> {
    let mut loaded = load_pixels(bytes, WHOLE_SIDE)?;
    let size = loaded.image.size(0);
    let (wide, high) = (size.width.0 as u32, size.height.0 as u32);
    if wide.max(high) <= SMALL_SIDE {
        let pixels = RgbaImage::from_raw(wide, high, loaded.image.as_bytes(0)?.to_vec())?;
        let larger = image::imageops::resize(&pixels, wide * LARGER, high * LARGER, FilterType::Nearest);
        loaded.bytes += larger.len();
        loaded.larger = Some(Arc::new(RenderImage::new(vec![Frame::new(larger)])));
    }
    Some(loaded)
}

/// `side`: the most pixels it keeps.
fn load_pixels(bytes: &[u8], side: u32) -> Option<Loaded> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    reader.limits(limits());
    let mut decoder = reader.into_decoder().ok()?;
    let orientation = decoder.orientation().ok()?;
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(orientation);
    shown(image, side)
}

pub fn limits() -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(LARGEST_SIDE);
    limits.max_image_height = Some(LARGEST_SIDE);
    limits.max_alloc = Some(LARGEST_DECODED);
    limits
}

/// Slow. A picture of a film: like [`whole`], but without the large copy of a small one, which each of them would have.
pub fn one_of_many(pixels: RgbaImage) -> Option<Loaded> {
    shown(pixels.into(), WHOLE_SIDE)
}

fn shown(mut image: DynamicImage, side: u32) -> Option<Loaded> {
    let (width, height) = (image.width(), image.height());
    if width == 0 || height == 0 {
        return None;
    }
    if width.max(height) > side {
        image = image.thumbnail(side, side);
    }
    let mut pixels = image.into_rgba8();
    // GPUI wants blue first.
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let image = Arc::new(RenderImage::new(vec![Frame::new(pixels)]));
    Some(Loaded::new(image, width as f32, height as f32))
}

fn load_svg(bytes: Vec<u8>, svg: SvgRenderer) -> Option<Loaded> {
    if bytes.len() > LARGEST_SVG || !is_self_contained(std::str::from_utf8(&bytes).ok()?) {
        return None;
    }
    let image = Image::from_bytes(ImageFormat::Svg, bytes).to_image_data(svg).ok()?;
    let size = image.size(0);
    let (width, height) = (size.width.0 as f32, size.height.0 as f32);
    (width >= 1. && height >= 1.).then(|| Loaded::new(image, width / SVG_SCALE, height / SVG_SCALE))
}

/// In its own pixels.
pub fn svg_size(renderer: &SvgRenderer, svg: &ParsedSvg) -> Option<(f32, f32)> {
    // It is told only by drawing it.
    let image = renderer.render_parsed(svg, 1.).ok()?;
    let size = image.size(0);
    let (width, height) = (size.width.0 as f32 / SVG_SCALE, size.height.0 as f32 / SVG_SCALE);
    (width > 0. && height > 0.).then_some((width, height))
}

/// The library that draws SVG opens the files it names, also on other computers. Pictures inside of the text, and links to
/// click, name none.
pub fn is_self_contained(source: &str) -> bool {
    let source = source.trim_start_matches('\u{feff}').trim_start();
    if !source.starts_with('<') || source.contains("<!ENTITY") {
        return false;
    }
    source.match_indices("href").all(|(at, _)| {
        let value = source[at + 4..].trim_start();
        match value.strip_prefix('=') {
            Some(value) => {
                let value = value.trim_start().trim_start_matches(['"', '\'']).trim_start();
                let inside = [
                    "#",
                    "data:image/png",
                    "data:image/jpeg",
                    "data:image/jpg",
                    "data:image/gif",
                ];
                let tag = source[..at].rsplit_once('<').map_or("", |(_, tag)| tag);
                let is_link = tag.starts_with("a ") || tag.starts_with("a\n");
                is_link || inside.iter().any(|inside| value.starts_with(inside))
            }
            None => true,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_svg_that_names_other_files_is_not_drawn() {
        let svg = |inside: &str| format!("<?xml version=\"1.0\"?><svg>{inside}</svg>");
        assert!(is_self_contained(&svg("<use href=\"#a\"/>")));
        assert!(is_self_contained(&svg("<rect/>")));
        assert!(is_self_contained(&svg(
            "<a target='b' href=\"https://example.org\"><rect/></a>"
        )));
        assert!(is_self_contained(&svg("<image href=\"data:image/png;base64,AA\"/>")));
        for inside in [
            r#"<image href="\\server\a.png"/>"#,
            r#"<image xlink:href = 'file://server/a.png'/>"#,
            r#"<x:image x:href="a.png"/>"#,
            r#"<image href="&#92;&#92;server\a"/>"#,
            r#"<a><image href="b.png"/></a>"#,
            r#"<image href="data:image/svg+xml,a"/>"#,
        ] {
            assert!(!is_self_contained(&svg(inside)), "{inside}");
        }
        assert!(!is_self_contained("<!DOCTYPE svg [<!ENTITY a \"b\">]><svg/>"));
        assert!(!is_self_contained("\u{1f}\u{8b}"));
    }

    #[test]
    fn reads_pictures_and_refuses_the_rest() {
        let folder = tempfile::tempdir().unwrap();
        let svg = SvgRenderer::new(Arc::new(()));
        let path = folder.path().join("a.png");
        image::RgbaImage::from_pixel(3_000, 10, image::Rgba([1, 2, 3, 255]))
            .save(&path)
            .unwrap();
        let loaded = load(&path, svg.clone()).unwrap();
        assert_eq!((loaded.width, loaded.height), (3_000., 10.));
        assert_eq!(loaded.image.size(0).width.0, 1_640);
        assert_eq!(loaded.image.as_bytes(0).unwrap()[..4], [3, 2, 1, 255]);

        let drawing = folder.path().join("a.svg");
        std::fs::write(
            &drawing,
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"40\" height=\"20\"><rect width=\"9\" height=\"9\"/></svg>",
        )
        .unwrap();
        let loaded = load(&drawing, svg.clone()).unwrap();
        assert_eq!((loaded.width, loaded.height), (40., 20.));

        std::fs::write(&path, "no picture").unwrap();
        assert!(load(&path, svg.clone()).is_none());
        assert!(load(folder.path(), svg.clone()).is_none());
        assert!(load(&folder.path().join("none.png"), svg).is_none());
    }
}
