//! Pictures of a text, from this computer only.

use std::fs::File;
use std::io::{Cursor, Read};
use std::path::Path;
use std::sync::Arc;

use gpui_kit::{Image, ImageFormat, RenderImage, SvgRenderer};
use image::{DynamicImage, Frame, ImageDecoder, ImageReader, Limits};

/// Bytes of a file.
const LARGEST_FILE: u64 = 32 << 20;
const LARGEST_SVG: usize = 4 << 20;
/// Pixels of one side.
const LARGEST_SIDE: u32 = 20_000;
/// Bytes to decode one.
const LARGEST_DECODED: u64 = 400 << 20;
/// Pixels: enough for the width of the text on a screen at 200 %.
const SHOWN_SIDE: u32 = 1_640;
/// GPUI draws SVG larger than its size, for sharp lines.
const SVG_SCALE: f32 = 2.;

#[derive(Clone, Debug)]
pub struct Loaded {
    pub image: Arc<RenderImage>,
    /// In pixels of the file.
    pub width: f32,
    pub height: f32,
    /// In memory.
    pub bytes: usize,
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
        load_pixels(bytes)
    }
}

fn load_pixels(bytes: Vec<u8>) -> Option<Loaded> {
    let mut reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(LARGEST_SIDE);
    limits.max_image_height = Some(LARGEST_SIDE);
    limits.max_alloc = Some(LARGEST_DECODED);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let orientation = decoder.orientation().ok()?;
    let mut image = DynamicImage::from_decoder(decoder).ok()?;
    image.apply_orientation(orientation);
    let (width, height) = (image.width(), image.height());
    if width == 0 || height == 0 {
        return None;
    }
    if width.max(height) > SHOWN_SIDE {
        image = image.thumbnail(SHOWN_SIDE, SHOWN_SIDE);
    }
    let mut pixels = image.into_rgba8();
    // GPUI wants blue first.
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let bytes = pixels.len();
    Some(Loaded {
        image: Arc::new(RenderImage::new(vec![Frame::new(pixels)])),
        width: width as f32,
        height: height as f32,
        bytes,
    })
}

fn load_svg(bytes: Vec<u8>, svg: SvgRenderer) -> Option<Loaded> {
    if bytes.len() > LARGEST_SVG || !is_self_contained(std::str::from_utf8(&bytes).ok()?) {
        return None;
    }
    let image = Image::from_bytes(ImageFormat::Svg, bytes).to_image_data(svg).ok()?;
    let size = image.size(0);
    let (width, height) = (size.width.0 as f32, size.height.0 as f32);
    (width >= 1. && height >= 1.).then(|| Loaded {
        width: width / SVG_SCALE,
        height: height / SVG_SCALE,
        bytes: image.as_bytes(0).map_or(0, <[u8]>::len),
        image,
    })
}

/// The library that draws SVG opens the files it names, also on other computers.
fn is_self_contained(source: &str) -> bool {
    let source = source.trim_start_matches('\u{feff}').trim_start();
    if !source.starts_with('<') || source.contains("<!ENTITY") {
        return false;
    }
    source.match_indices("href").all(|(at, _)| {
        let value = source[at + 4..].trim_start();
        match value.strip_prefix('=') {
            Some(value) => value.trim_start().trim_start_matches(['"', '\'']).starts_with('#'),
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
        for inside in [
            r#"<image href="\\server\a.png"/>"#,
            r#"<image xlink:href = 'file://server/a.png'/>"#,
            r#"<x:image x:href="a.png"/>"#,
            r#"<image href="&#92;&#92;server\a"/>"#,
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
