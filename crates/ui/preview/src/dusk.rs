//! The colours of a diagram on the dark ground of the program. Files are made for white paper: light grounds become
//! dark ones of the same colour, dark lines and letters become light. Strong colours stay what they are.

use crate::drawio::{Colour, Form, Shape, Sheet};
use crate::route::{P, Rect};
use crate::stencil::Colours;

/// Hue, saturation, lightness, each from 0 to 1.
pub type Hsl = (f32, f32, f32);

pub fn split(colour: Colour) -> [f32; 3] {
    [24, 16, 8].map(|shift| ((colour >> shift) & 0xff) as f32 / 255.)
}

pub fn hsl(colour: Colour) -> Hsl {
    let [r, g, b] = split(colour);
    let (most, least) = (r.max(g).max(b), r.min(g).min(b));
    let (l, range) = ((most + least) / 2., most - least);
    if range == 0. {
        return (0., 0., l);
    }
    let s = range / (1. - (2. * l - 1.).abs());
    let h = if most == r {
        ((g - b) / range).rem_euclid(6.)
    } else if most == g {
        (b - r) / range + 2.
    } else {
        (r - g) / range + 4.
    };
    (h / 6., s, l)
}

/// As opaque as `like`.
pub fn colour((h, s, l): Hsl, like: Colour) -> Colour {
    let reach = s * l.min(1. - l);
    let part = |n: f32| {
        let k = (n + h * 12.) % 12.;
        let value = l - reach * (k - 3.).min(9. - k).clamp(-1., 1.);
        (value.clamp(0., 1.) * 255.).round() as u32
    };
    (part(0.) << 24) | (part(8.) << 16) | (part(4.) << 8) | (like & 0xff)
}

/// How bright the eye finds it, from 0 to 1.
pub fn light(colour: Colour) -> f32 {
    let [r, g, b] = split(colour).map(|part| part.powf(2.2));
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

pub const BRIGHT: f32 = 0.3;
/// Of letters and what is behind them.
const READABLE: f32 = 4.5;
/// Of a line.
const SEEN: f32 = 2.6;
/// Pixels of a shape that others are likely to be in, and how many of these are remembered.
const LARGE: f32 = 30_000.;
const MOST: usize = 300;

fn is_grey((_, s, l): Hsl) -> bool {
    s < 0.12 || l > 0.97 || l < 0.04
}

pub fn ground(of: Colour, paper: Colour) -> Colour {
    let (h, s, l) = hsl(of);
    if l < 0.55 {
        return of;
    }
    let l_new = 0.28 + (1. - l) * 0.45;
    if is_grey((h, s, l)) {
        let (h, s, _) = hsl(paper);
        return colour((h, s, l_new), of);
    }
    // A pale ground is a large one more often than not: it stays quiet.
    let most = 0.42 * (0.35 + (1. - l) * 4.).min(1.);
    colour((h, s.min(most), l_new), of)
}

pub fn line(of: Colour, behind: Colour) -> Colour {
    if light(behind) > BRIGHT {
        return of;
    }
    let (h, s, l) = hsl(of);
    let least = if is_grey((h, s, l)) { 0.72 } else { 0.6 };
    until((h, s.min(0.75), l.max(least)), of, behind, 0.05, SEEN)
}

/// As accessibility rules measure it.
pub fn contrast(a: Colour, b: Colour) -> f32 {
    let (a, b) = (light(a), light(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub fn letters(of: Colour, behind: Colour) -> Colour {
    let (h, s, l) = hsl(of);
    let is_bright = light(behind) > BRIGHT;
    let l = if is_bright {
        l.min(1. - l).min(0.25)
    } else {
        l.max(1. - l).max(if is_grey((h, s, l)) { 0.88 } else { 0.7 })
    };
    until((h, s, l), of, behind, if is_bright { -0.05 } else { 0.05 }, READABLE)
}

/// Lighter or darker by steps, until it stands out enough.
fn until((h, s, mut l): Hsl, of: Colour, behind: Colour, step: f32, enough: f32) -> Colour {
    loop {
        let shown = colour((h, s, l), of);
        if contrast(shown, behind) >= enough || l <= 0. || l >= 1. {
            return shown;
        }
        l = (l + step).clamp(0., 1.);
    }
}

fn contains(place: Rect, point: P) -> bool {
    (place.x..=place.right()).contains(&point.x) && (place.y..=place.bottom()).contains(&point.y)
}

/// Of a shape of the library. One without lines is a drawing, not a ground.
pub fn stencil(of: Colours, paper: Colour) -> Colours {
    let Some(stroke) = of.stroke else {
        return Colours {
            fill: of.fill.map(|fill| line(fill, paper)),
            stroke: None,
        };
    };
    let fill = of.fill.map(|fill| ground(fill, paper));
    Colours {
        fill,
        stroke: Some(line(stroke, fill.unwrap_or(paper))),
    }
}

/// `paper`: the ground of the program.
pub fn sheet(of: &Sheet, paper: Colour) -> Sheet {
    let mut sheet = Sheet {
        name: of.name.clone(),
        items: of.items.clone(),
        place: of.place,
    };
    // The grounds that a text without one of its own may be over: frames, and those that stayed bright.
    let mut below: Vec<(Rect, Colour)> = Vec::new();
    for item in &mut sheet.items {
        item.fill = item.fill.map(|fill| ground(fill, paper));
        let own = item.fill.filter(|fill| fill & 0xff > 0x7f);
        item.stroke = item.stroke.map(|stroke| line(stroke, own.unwrap_or(paper)));
        if let Some(label) = &mut item.label {
            let center = label.reach.center();
            let under = || {
                let found = below.iter().rev().find(|(place, _)| contains(*place, center));
                found.map_or(paper, |(_, colour)| *colour)
            };
            // White is the paper of the file: it only hides the line.
            label.ground = label.ground.map(|colour| {
                if hsl(colour).2 > 0.97 {
                    under()
                } else {
                    ground(colour, paper)
                }
            });
            let is_inside = matches!(item.shape, Shape::Form { .. } | Shape::Area(_)) && contains(item.place, center);
            let behind = label.ground.or(own.filter(|_| is_inside)).unwrap_or_else(under);
            for run in label.lines.iter_mut().flat_map(|line| &mut line.runs) {
                run.ground = run
                    .ground
                    .map(|own| if hsl(own).2 > 0.97 { behind } else { ground(own, paper) });
                run.colour = letters(run.colour, run.ground.unwrap_or(behind));
            }
        }
        // Only the head of a lane has the colour.
        let is_lane = matches!(
            item.shape,
            Shape::Form {
                form: Form::Lane(_),
                ..
            }
        );
        let is_kept = |fill: &Colour| light(*fill) > BRIGHT || item.place.w * item.place.h > LARGE;
        if let Some(fill) = own.filter(is_kept).filter(|_| !is_lane && below.len() < MOST) {
            below.push((item.place, fill));
        }
    }
    sheet
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAPER: Colour = 0x3038_41ff;

    #[test]
    fn colours_come_back_from_their_parts() {
        for one in [
            0xdae8_fcff,
            0x0000_00ff,
            0xffff_ffff,
            0x0368_97ff,
            0xff00_1080,
            0x1234_5600,
        ] {
            assert_eq!(colour(hsl(one), one), one, "{one:08x}");
        }
    }

    #[test]
    fn everything_can_be_read_on_the_dark_ground() {
        // The palette of draw.io, and strong colours.
        for fill in [
            0xffff_ffff,
            0xf5f5_f5ff,
            0xdae8_fcff,
            0xd5e8_d4ff,
            0xffe6_ccff,
            0xfff2_ccff,
            0xf8ce_ccff,
            0xe1d5_e7ff,
            0xb1dd_f0ff,
            0xffff_00ff,
            0xff80_00ff,
            0x0368_97ff,
            0x0000_00ff,
            0x9900_00ff,
            0x6478_7dff,
        ] {
            let shown = ground(fill, PAPER);
            for text in [0x0000_00ff, 0x3333_33ff, 0xffff_ffff, 0x0066_ccff, 0x9900_00ff] {
                let ratio = contrast(letters(text, shown), shown);
                assert!(ratio >= 4., "{fill:08x} {text:08x}: {ratio}");
            }
        }
        for stroke in [
            0x0000_00ff,
            0x6c8e_bfff,
            0x82b3_66ff,
            0xb854_50ff,
            0x6666_66ff,
            0x0000_80ff,
        ] {
            assert!(contrast(line(stroke, PAPER), PAPER) >= 2.5, "{stroke:08x}");
        }
    }
}
