//! The colours of a page: those of the file on white, or the ones of the program, in which everything can still be read.

use super::model::Colour;
use crate::dusk;

const BLACK: Colour = 0x0000_00ff;
const WHITE: Colour = 0xffff_ffff;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shades {
    pub is_light: bool,
    /// The page itself, as it is shown.
    pub paper: Colour,
}

/// Whether it hides what is behind it.
fn is_solid(colour: Colour) -> bool {
    colour & 0xff > 0x7f
}

impl Shades {
    /// `sheet`: a page of the program. `own`: the ground that the file wants for its pages.
    pub fn new(is_light: bool, sheet: Colour, own: Option<Colour>) -> Self {
        let paper = match (is_light, own) {
            (true, own) => own.unwrap_or(WHITE),
            (false, None) => sheet,
            (false, Some(own)) => ground(own, sheet),
        };
        Self { is_light, paper }
    }

    pub fn ground(&self, of: Colour) -> Colour {
        if self.is_light { of } else { ground(of, self.paper) }
    }

    /// Of letters. `behind`: the ground that the file gives them.
    pub fn letters(&self, of: Option<Colour>, behind: Option<Colour>) -> Colour {
        let behind = behind.filter(|behind| is_solid(*behind));
        let shown = behind.map_or(self.paper, |behind| self.ground(behind));
        match of {
            Some(of) if self.is_light => of,
            // As Word chooses.
            None if self.is_light => {
                if dusk::light(shown) > 0.18 {
                    BLACK
                } else {
                    WHITE
                }
            }
            _ => {
                let letters = dusk::letters(of.unwrap_or(BLACK), shown);
                if dusk::contrast(letters, shown) >= 4.5 {
                    return letters;
                }
                // On a ground between dark and light, only one of the ends can be read.
                let far = |colour: &Colour| dusk::contrast(*colour, shown);
                if far(&WHITE) > far(&BLACK) { WHITE } else { BLACK }
            }
        }
    }

    pub fn line(&self, of: Option<Colour>, behind: Option<Colour>) -> Colour {
        let of = of.unwrap_or(BLACK);
        if self.is_light {
            return of;
        }
        let behind = behind.filter(|behind| is_solid(*behind));
        dusk::line(of, behind.map_or(self.paper, |behind| self.ground(behind)))
    }
}

fn ground(of: Colour, sheet: Colour) -> Colour {
    // White is the paper of the file.
    if of >> 8 == 0xff_ffff {
        return sheet & 0xffff_ff00 | of & 0xff;
    }
    dusk::ground(of, sheet)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHEET: Colour = 0x3a43_4dff;

    #[test]
    fn everything_can_be_read_in_the_dark() {
        let shades = Shades::new(false, SHEET, None);
        let grounds = [
            None,
            Some(WHITE),
            Some(BLACK),
            Some(0xffff_00ff),
            Some(0xdbe5_f1ff),
            Some(0x4472_c4ff),
            Some(0xd9d9_d9ff),
            Some(0xc000_00ff),
            Some(0x7f7f_7fff),
        ];
        for behind in grounds {
            let shown = behind.map_or(SHEET, |behind| shades.ground(behind));
            for of in [
                None,
                Some(BLACK),
                Some(WHITE),
                Some(0x0563_c1ff),
                Some(0xff00_00ff),
                Some(0x2f54_96ff),
            ] {
                let ratio = dusk::contrast(shades.letters(of, behind), shown);
                assert!(ratio >= 4.5, "{of:08x?} on {behind:08x?}: {ratio}");
            }
        }
        assert_eq!(shades.ground(WHITE), SHEET);
    }

    #[test]
    fn light_pages_are_what_the_file_says() {
        let shades = Shades::new(true, SHEET, None);
        assert_eq!(shades.paper, WHITE);
        assert_eq!(shades.letters(None, None), BLACK);
        assert_eq!(shades.letters(None, Some(0x1f38_64ff)), WHITE);
        assert_eq!(shades.letters(Some(0x2f54_96ff), None), 0x2f54_96ff);
        assert_eq!(shades.line(None, None), BLACK);
        assert_eq!(Shades::new(true, SHEET, Some(0xfff2_ccff)).paper, 0xfff2_ccff);
    }
}
