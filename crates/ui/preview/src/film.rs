//! The pictures of a GIF that moves, one after the other.

use std::io::Cursor;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::time::Duration;

use gpui_kit::RenderImage;
use image::codecs::gif::GifDecoder;
use image::{AnimationDecoder, Frames, ImageDecoder};

use crate::pictures::{self, Loaded};

/// Bytes of the pictures that are kept. A film with more is read again in each round.
const MOST_KEPT: usize = 128 << 20;
/// Read before they are shown.
const AHEAD: usize = 2;
/// Files that ask for less mean "as fast as you can", which browsers take as this.
const USUAL: Duration = Duration::from_millis(100);
const SHORTEST: Duration = Duration::from_millis(11);

#[derive(Clone)]
struct Step {
    loaded: Loaded,
    lasts: Duration,
}

pub enum Next {
    Show(Loaded, Duration),
    /// Not read yet.
    Wait,
    /// It was shown as often as the file asks for.
    Over,
}

pub struct Film {
    /// `None` in it: a round ends. It is gone once every picture is kept.
    told: Option<Receiver<Option<Step>>>,
    kept: Vec<Step>,
    used: usize,
    most: usize,
    /// The place in `kept` of the next one, when they are all there.
    at: usize,
    /// How often the file wants to be shown. `None`: without an end.
    rounds: Option<u32>,
    left: Option<u32>,
    gone: Vec<Loaded>,
}

impl Film {
    /// The bytes of a file that [`moves`].
    pub fn new(bytes: Arc<Vec<u8>>) -> Self {
        Self::with(bytes, MOST_KEPT)
    }

    fn with(bytes: Arc<Vec<u8>>, most: usize) -> Self {
        let rounds = rounds(&bytes);
        let (tell, told) = sync_channel(AHEAD);
        // A thread of its own: it waits until somebody wants the next picture. It ends when nobody can want one any more.
        std::thread::spawn(move || read(&bytes, &tell));
        Self {
            told: Some(told),
            kept: Vec::new(),
            used: 0,
            most,
            at: 0,
            rounds,
            left: rounds,
            gone: Vec::new(),
        }
    }

    /// Never waits.
    pub fn next(&mut self) -> Next {
        if self.left == Some(0) {
            return Next::Over;
        }
        let Some(told) = &self.told else {
            let Some(step) = self.kept.get(self.at).cloned() else {
                self.at = 0;
                self.end_round();
                return self.next();
            };
            self.at += 1;
            return Next::Show(step.loaded, step.lasts);
        };
        match told.try_recv() {
            Ok(Some(step)) => {
                if self.keeps() {
                    self.used += step.loaded.bytes;
                    self.kept.push(step.clone());
                    if !self.keeps() {
                        // The last one is shown now.
                        self.kept.pop();
                        self.gone.extend(self.kept.drain(..).map(|step| step.loaded));
                    }
                }
                Next::Show(step.loaded, step.lasts)
            }
            Ok(None) => {
                if self.keeps() {
                    self.told = None;
                }
                self.end_round();
                self.next()
            }
            Err(TryRecvError::Empty) => Next::Wait,
            Err(TryRecvError::Disconnected) => {
                self.left = Some(0);
                Next::Over
            }
        }
    }

    fn end_round(&mut self) {
        // Nothing to show would be a round without an end.
        let is_empty = self.told.is_none() && self.kept.is_empty();
        self.left = if is_empty {
            Some(0)
        } else {
            self.left.map(|left| left - 1)
        };
    }

    /// All rounds again, after the last one.
    pub fn again(&mut self) {
        if self.left == Some(0) {
            self.left = self.rounds;
        }
    }

    /// Whether a picture comes back in the next round. If not, it is of no use once another one is shown.
    pub fn keeps(&self) -> bool {
        self.used <= self.most
    }

    /// Those that were kept until there were too many.
    pub fn take_gone(&mut self) -> Vec<Loaded> {
        std::mem::take(&mut self.gone)
    }

    pub fn images(&self) -> impl Iterator<Item = &Arc<RenderImage>> {
        self.kept.iter().flat_map(|step| step.loaded.images())
    }
}

fn read(bytes: &Arc<Vec<u8>>, tell: &SyncSender<Option<Step>>) {
    loop {
        let mut is_empty = true;
        // What stands before a damaged part is shown.
        for frame in frames(bytes).into_iter().flatten().map_while(Result::ok) {
            let lasts = Duration::from(frame.delay());
            let Some(loaded) = pictures::one_of_many(frame.into_buffer()) else {
                return;
            };
            let lasts = if lasts < SHORTEST { USUAL } else { lasts };
            is_empty = false;
            if tell.send(Some(Step { loaded, lasts })).is_err() {
                return;
            }
        }
        if is_empty || tell.send(None).is_err() {
            return;
        }
    }
}

fn frames(bytes: &[u8]) -> Option<Frames<'_>> {
    let mut decoder = GifDecoder::new(Cursor::new(bytes)).ok()?;
    decoder.set_limits(pictures::limits()).ok()?;
    Some(decoder.into_frames())
}

/// Slow. It has more than one picture.
pub fn moves(bytes: &[u8]) -> bool {
    frames(bytes).is_some_and(|frames| frames.take(2).filter(Result::is_ok).count() == 2)
}

/// As browsers do: the file says how often it is shown again, and one that says nothing is shown once.
fn rounds(bytes: &[u8]) -> Option<u32> {
    let told = [b"NETSCAPE2.0\x03\x01", b"ANIMEXTS1.0\x03\x01"]
        .iter()
        .find_map(|name| {
            let at = bytes.windows(name.len()).position(|part| part == *name)? + name.len();
            let again = bytes.get(at..at + 2)?;
            Some(u32::from(u16::from_le_bytes([again[0], again[1]])))
        });
    match told {
        Some(0) => None,
        Some(again) => Some(again + 1),
        None => Some(1),
    }
}

#[cfg(test)]
pub mod tests {
    use image::codecs::gif::{GifEncoder, Repeat};
    use image::{Delay, Frame, Rgba, RgbaImage};

    use super::*;

    /// One picture for each red, and how long it lasts.
    pub fn gif(reds: &[(u8, u32)], repeat: Option<Repeat>) -> Arc<Vec<u8>> {
        let mut bytes = Vec::new();
        let mut encoder = GifEncoder::new(&mut bytes);
        if let Some(repeat) = repeat {
            encoder.set_repeat(repeat).unwrap();
        }
        for (red, lasts) in reds {
            let pixels = RgbaImage::from_pixel(40, 20, Rgba([*red, 0, 0, 255]));
            let delay = Delay::from_numer_denom_ms(*lasts, 1);
            encoder.encode_frame(Frame::from_parts(pixels, 0, 0, delay)).unwrap();
        }
        drop(encoder);
        Arc::new(bytes)
    }

    /// Its reds and times until it is over, or this many.
    fn shown(film: &mut Film, most: usize) -> Vec<(u8, u64)> {
        let mut shown = Vec::new();
        while shown.len() < most {
            match film.next() {
                Next::Show(loaded, lasts) => {
                    // Blue first.
                    shown.push((loaded.image.as_bytes(0).unwrap()[2], lasts.as_millis() as u64));
                }
                Next::Wait => std::thread::sleep(Duration::from_millis(1)),
                Next::Over => break,
            }
        }
        shown
    }

    const THREE: [(u8, u32); 3] = [(200, 50), (100, 0), (0, 200)];
    const ROUND: [(u8, u64); 3] = [(200, 50), (100, 100), (0, 200)];

    #[test]
    fn every_picture_comes_in_its_time_and_round_after_round() {
        let bytes = gif(&THREE, Some(Repeat::Infinite));
        assert!(moves(&bytes));
        // Kept, then with room for one picture only.
        for most in [usize::MAX, 5_000] {
            let mut film = Film::with(bytes.clone(), most);
            assert_eq!(shown(&mut film, 7), [&ROUND[..], &ROUND, &ROUND[..1]].concat());
            assert_eq!(film.keeps(), most == usize::MAX);
            assert_eq!(film.kept.len(), if film.keeps() { 3 } else { 0 });
        }
    }

    #[test]
    fn it_ends_when_the_file_says_so() {
        let mut film = Film::new(gif(&THREE, None));
        assert_eq!(shown(&mut film, 9), ROUND);
        film.again();
        assert_eq!(shown(&mut film, 9), ROUND);
        let mut film = Film::new(gif(&THREE, Some(Repeat::Finite(2))));
        assert_eq!(shown(&mut film, 12), [ROUND; 3].concat());
    }

    #[test]
    fn one_picture_or_a_damaged_file_does_not_move() {
        assert!(!moves(&gif(&THREE[..1], None)));
        assert!(!moves(b"GIF89a"));
        let whole = gif(&THREE, None);
        let mut film = Film::new(Arc::new(whole[..whole.len() - 30].to_vec()));
        assert!(shown(&mut film, 9).len() < 3);
        let mut film = Film::new(Arc::new(b"GIF89a".to_vec()));
        assert_eq!(shown(&mut film, 9), []);
    }
}
