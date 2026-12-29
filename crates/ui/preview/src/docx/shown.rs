//! The pictures of a document that are seen now, or were a moment ago.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::{App, RenderImage, SvgRenderer};
use image::{Frame, RgbaImage};

use super::model::Picture;
use super::zip::Zip;
use crate::pictures::{self, Loaded};

/// Bytes of one file.
const LARGEST: usize = 32 << 20;
/// Bytes of all that are kept.
const MOST_KEPT: usize = 256 << 20;

pub struct Ready {
    pub loaded: Loaded,
    /// Dark lines on nothing, which a dark page would hide.
    pub needs_paper: bool,
}

/// The number of a picture, and how it is turned.
pub type Key = (usize, u8);

#[derive(Default)]
pub struct Shown {
    /// With the frame that showed it last. `None`: it cannot be drawn.
    known: HashMap<Key, (Option<Ready>, u64)>,
    frame: u64,
}

impl Shown {
    /// `None`: it is not there yet.
    pub fn get(&self, id: usize, turns: u8) -> Option<Option<&Ready>> {
        self.known.get(&(id, turns)).map(|(ready, _)| ready.as_ref())
    }

    /// Those of the keys that are not there yet.
    pub fn missing(&mut self, keys: Vec<Key>) -> Vec<Key> {
        self.frame += 1;
        let mut missing = Vec::new();
        for key in keys {
            match self.known.get_mut(&key) {
                Some((_, frame)) => *frame = self.frame,
                None if !missing.contains(&key) => missing.push(key),
                None => {}
            }
        }
        missing
    }

    pub fn add(&mut self, key: Key, ready: Option<Ready>, cx: &mut App) {
        if let Some((Some(old), _)) = self.known.insert(key, (ready, self.frame)) {
            forget(&old, cx);
        }
        let bytes = |(ready, _): &(Option<Ready>, u64)| ready.as_ref().map_or(0, |ready| ready.loaded.bytes);
        let mut used: usize = self.known.values().map(bytes).sum();
        while used > MOST_KEPT {
            let old = self
                .known
                .iter()
                .filter(|(_, one)| one.1 != self.frame && one.0.is_some());
            let Some(oldest) = old.min_by_key(|(_, one)| one.1).map(|(key, _)| *key) else {
                return;
            };
            if let Some(one) = self.known.remove(&oldest) {
                used -= bytes(&one);
                one.0.iter().for_each(|ready| forget(ready, cx));
            }
        }
    }

    pub fn clear(&mut self, cx: &mut App) {
        for (_, (ready, _)) in self.known.drain() {
            ready.iter().for_each(|ready| forget(ready, cx));
        }
    }
}

fn forget(ready: &Ready, cx: &mut App) {
    for image in ready.loaded.images() {
        cx.drop_image(image.clone(), None);
    }
}

/// Slow. `None`: it is none that we can draw.
pub fn load(zip: &Zip, picture: &Picture, turns: u8, svg: &SvgRenderer) -> Option<Ready> {
    let read = |name: &String| {
        let bytes = zip.read(name, LARGEST)?;
        let is_svg = name.to_ascii_lowercase().ends_with(".svg");
        pictures::read(bytes, is_svg, svg.clone())
    };
    let mut loaded = picture.other.as_ref().and_then(read).or_else(|| read(&picture.name))?;
    if !turns.is_multiple_of(4) {
        loaded = turned(&loaded, turns)?;
    }
    Some(Ready {
        needs_paper: loaded.is_clear && is_dark(&loaded),
        loaded,
    })
}

fn turned(loaded: &Loaded, turns: u8) -> Option<Loaded> {
    let size = loaded.image.size(0);
    let pixels = loaded.image.as_bytes(0)?.to_vec();
    let mut pixels = RgbaImage::from_raw(size.width.0 as u32, size.height.0 as u32, pixels)?;
    for _ in 0..turns % 4 {
        pixels = image::imageops::rotate90(&pixels);
    }
    let (mut width, mut height) = (loaded.width, loaded.height);
    if !turns.is_multiple_of(2) {
        (width, height) = (height, width);
    }
    let image = Arc::new(RenderImage::new(vec![Frame::new(pixels)]));
    Some(Loaded::new(image, width, height))
}

/// What can be seen of it is dark.
fn is_dark(loaded: &Loaded) -> bool {
    let image = loaded.images().last().unwrap_or(&loaded.image);
    let (mut sum, mut weight) = (0_u64, 0_u64);
    for pixel in image.as_bytes(0).unwrap_or_default().as_chunks::<4>().0 {
        let [blue, green, red, alpha] = pixel.map(u64::from);
        sum += (blue + 6 * green + 3 * red) * alpha;
        weight += 10 * alpha;
    }
    weight > 0 && sum / weight < 110
}
