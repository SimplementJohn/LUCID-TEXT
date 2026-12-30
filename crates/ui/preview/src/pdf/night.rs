//! White paper as a slate of the program: what is light on the page becomes dark, and dark letters become light. How far two
//! things stand apart, and their hue, stay as they are. So a text can be read wherever it could be read on the page.

use std::sync::OnceLock;

use gpui_kit::Rgba;
use ui_kit::theme;

/// How far a text must stand out from the paper to be read. Up to here nothing gets closer.
const READABLE: f32 = 4.5;
/// Black on white.
const FURTHEST: f32 = 21.;
/// Steps of each part in the table of colours.
const STEPS: usize = 32;
const SIDE: usize = STEPS + 1;

pub struct Night {
    /// Exact, because most pixels are grey.
    greys: [[u8; 3]; 256],
    /// For each red, green and blue, at every eighth value.
    cube: Vec<[u8; 3]>,
    paper: [u8; 3],
}

fn to_light(part: f32) -> f32 {
    if part <= 0.04045 {
        part / 12.92
    } else {
        ((part + 0.055) / 1.055).powf(2.4)
    }
}

fn from_light(light: f32) -> f32 {
    if light <= 0.003_130_8 {
        light * 12.92
    } else {
        1.055 * light.powf(1. / 2.4) - 0.055
    }
}

/// How bright the eye finds it.
fn bright([r, g, b]: [f32; 3]) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

struct Ends {
    paper: [f32; 3],
    ink: [f32; 3],
}

impl Ends {
    fn turn(&self, colour: [f32; 3]) -> [u8; 3] {
        let light = colour.map(to_light);
        let (paper, ink) = (bright(self.paper), bright(self.ink));
        let own = bright(light);
        let apart = 1.05 / (own + 0.05);
        // There is less room between slate and light ink than between white and black.
        let most = (ink + 0.05) / (paper + 0.05);
        let apart = if apart <= READABLE {
            apart
        } else {
            READABLE * (apart / READABLE).powf((most / READABLE).ln() / (FURTHEST / READABLE).ln())
        };
        let wanted = apart * (paper + 0.05) - 0.05;
        let along = ((wanted - paper) / (ink - paper)).clamp(0., 1.);
        let grey: [f32; 3] = std::array::from_fn(|part| self.paper[part] + (self.ink[part] - self.paper[part]) * along);
        // The same hue, as strong as there is room for.
        let change = wanted / own.max(0.001);
        let strong = if change > 1. {
            // The hue of what is nearly black is not seen, and must not become a strong one.
            let most = colour.iter().copied().fold(0., f32::max);
            let least = colour.iter().copied().fold(1., f32::min);
            1. + (change - 1.) * ((most - least) / 0.3).min(1.)
        } else {
            // That of a pale ground would get lost in the dark.
            change * (1. + 2. * (1. - change))
        };
        let hue = light.map(|part| (part - own) * strong);
        let room = |part: usize| {
            if hue[part] > 0. {
                (1. - grey[part]) / hue[part]
            } else if hue[part] < 0. {
                -grey[part] / hue[part]
            } else {
                1.
            }
        };
        let strength = (0..3).map(room).fold(1., f32::min);
        std::array::from_fn(|part| {
            let light = grey[part] + hue[part] * strength;
            (from_light(light.clamp(0., 1.)) * 255.).round() as u8
        })
    }
}

impl Night {
    /// The one of the theme, made once.
    pub fn get() -> &'static Self {
        static NIGHT: OnceLock<Night> = OnceLock::new();
        NIGHT.get_or_init(|| Self::new(theme::night_paper(), theme::night_ink()))
    }

    fn new(paper: Rgba, ink: Rgba) -> Self {
        let ends = Ends {
            paper: [paper.r, paper.g, paper.b].map(to_light),
            ink: [ink.r, ink.g, ink.b].map(to_light),
        };
        let greys: [[u8; 3]; 256] = std::array::from_fn(|value| ends.turn([value as f32 / 255.; 3]));
        let step = |index: usize| index as f32 / STEPS as f32;
        let cube = (0..SIDE * SIDE * SIDE)
            .map(|index| {
                ends.turn([
                    step(index / (SIDE * SIDE)),
                    step(index / SIDE % SIDE),
                    step(index % SIDE),
                ])
            })
            .collect();
        Self {
            paper: greys[255],
            greys,
            cube,
        }
    }

    #[cfg(test)]
    pub fn paper(&self) -> [u8; 3] {
        self.paper
    }

    pub fn turn(&self, [r, g, b]: [u8; 3]) -> [u8; 3] {
        if r == g && g == b {
            return self.greys[usize::from(r)];
        }
        // Between the eight neighbours in the table, in 256ths of a step.
        let split = |part: u8| {
            let at = usize::from(part) * STEPS * 256 / 255;
            let index = (at / 256).min(STEPS - 1);
            (index, (at - index * 256) as i32)
        };
        let [(r, r_rest), (g, g_rest), (b, b_rest)] = [r, g, b].map(split);
        let at = |r: usize, g: usize, b: usize, part: usize| i32::from(self.cube[(r * SIDE + g) * SIDE + b][part]);
        let mix = |from: i32, to: i32, rest: i32| from + (((to - from) * rest) >> 8);
        std::array::from_fn(|part| {
            let row = |r, g| mix(at(r, g, b, part), at(r, g, b + 1, part), b_rest);
            let side = |r| mix(row(r, g), row(r, g + 1), g_rest);
            mix(side(r), side(r + 1), r_rest) as u8
        })
    }

    /// Red first. `mask`: how much of each pixel is a picture, which stays as it is, one byte in four.
    pub fn turn_all(&self, pixels: &mut [u8], mask: Option<&[u8]>) {
        let pixels = pixels.as_chunks_mut::<4>().0;
        // Neighbours are the same more often than not.
        let mut last = ([255; 3], self.paper);
        let mut turned = |from: [u8; 3]| {
            if from != last.0 {
                last = (from, self.turn(from));
            }
            last.1
        };
        let Some(mask) = mask else {
            for pixel in pixels {
                let [r, g, b, _] = *pixel;
                [pixel[0], pixel[1], pixel[2]] = turned([r, g, b]);
            }
            return;
        };
        for (pixel, mask) in pixels.iter_mut().zip(mask.as_chunks::<4>().0) {
            let [r, g, b, _] = *pixel;
            let new = match mask[0] {
                0 => turned([r, g, b]),
                255 => continue,
                part => self.beside([r, g, b], turned([r, g, b]), part),
            };
            [pixel[0], pixel[1], pixel[2]] = new;
        }
    }

    /// A pixel at the edge of a picture, or below a clear part of it.
    fn beside(&self, from: [u8; 3], turned: [u8; 3], part: u8) -> [u8; 3] {
        let part = f32::from(part) / 255.;
        // Most lie on white. Then the white can be taken out again, and nothing bright is left around the picture.
        let own = from.map(|value| (f32::from(value) - 255. * (1. - part)) / part);
        let is_on_white = own.iter().all(|value| (-12. ..=267.).contains(value));
        std::array::from_fn(|index| {
            let behind = if is_on_white { self.paper } else { turned };
            let own = if is_on_white {
                own[index].clamp(0., 255.)
            } else {
                f32::from(from[index])
            };
            (own * part + f32::from(behind[index]) * (1. - part)).round() as u8
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apart(a: [u8; 3], b: [u8; 3]) -> f32 {
        let [a, b] = [a, b].map(|colour| bright(colour.map(|part| to_light(f32::from(part) / 255.))) + 0.05);
        a.max(b) / a.min(b)
    }

    #[test]
    fn what_can_be_read_on_white_can_be_read_on_slate() {
        let night = Night::get();
        for text in [
            [0, 0, 0],
            [0x55, 0x55, 0x55],
            [0x76, 0x76, 0x76],
            [0xcc, 0, 0],
            [0, 0, 0xff],
            [0, 0, 0x80],
            [0, 0x80, 0],
            [0x80, 0, 0x80],
            [0xb8, 0x50, 0],
            [0, 0x66, 0xcc],
        ] {
            let before = apart(text, [255; 3]);
            let after = apart(night.turn(text), night.paper());
            assert!(before >= 4.5 && after >= 4.4, "{text:?}: {before} {after}");
        }
        // Letters on a ground of their own.
        for (text, ground) in [
            ([0, 0, 0], [255, 255, 0]),
            ([0, 0, 0], [0xda, 0xe8, 0xfc]),
            ([255, 255, 255], [0, 0x66, 0xcc]),
            ([255, 255, 255], [0x20, 0x20, 0x20]),
        ] {
            let ratio = apart(night.turn(text), night.turn(ground));
            assert!(ratio >= 4.5, "{text:?} on {ground:?}: {ratio}");
        }
    }

    #[test]
    fn colours_keep_their_hue() {
        let night = Night::get();
        for (colour, strongest) in [
            ([200, 0, 0], 0),
            ([0, 120, 0], 1),
            ([0, 0, 220], 2),
            ([255, 230, 230], 0),
        ] {
            let turned = night.turn(colour);
            assert_eq!((0..3).max_by_key(|part| turned[*part]), Some(strongest), "{turned:?}");
        }
        let [r, g, b] = night.turn([255, 255, 200]);
        assert!(r.abs_diff(g) < 12 && b < r, "{r} {g} {b}");
    }

    #[test]
    fn the_table_is_close_to_the_truth() {
        let night = Night::get();
        for value in (0..255_u8).step_by(5) {
            let (grey, near) = (night.turn([value; 3]), night.turn([value, value, value + 1]));
            assert!(
                (0..3).all(|part| grey[part].abs_diff(near[part]) < 9),
                "{value}: {grey:?} {near:?}"
            );
        }
    }

    #[test]
    fn pictures_stay_and_their_edges_fit() {
        let night = Night::get();
        // Paper, a picture, half a black picture on white, and half of one on blue.
        let mut pixels = [
            [255, 255, 255, 255],
            [10, 200, 30, 255],
            [127, 127, 127, 255],
            [0, 0, 60, 255],
        ]
        .concat();
        let mask = [0, 255, 128, 40].map(|part| [part, part, part, part]).concat();
        night.turn_all(&mut pixels, Some(&mask));
        let paper = night.paper();
        assert_eq!(pixels[..3], paper);
        assert_eq!(pixels[4..7], [10, 200, 30]);
        assert!(pixels[8].abs_diff(paper[0] / 2) < 3, "{}", pixels[8]);
        assert!(pixels[14] > 100, "{}", pixels[14]);
    }
}
