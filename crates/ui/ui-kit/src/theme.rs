//! Every colour of the program. Views name what they draw, never a colour.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

use gpui_kit::Rgba;
use win::i18n::tr;

use crate::host::Look;

const fn rgb(colour: u32) -> u32 {
    colour << 8 | 0xff
}

const fn rgba(colour: u32) -> u32 {
    colour
}

macro_rules! colours {
    ($($(#[$doc:meta])* $name:ident = $value:expr;)*) => {
        $($(#[$doc])* pub fn $name() -> Rgba { gpui_kit::rgba(now::$name.load(Relaxed)) })*

        /// Those of our own look, whatever is shown.
        #[allow(non_upper_case_globals, dead_code)]
        mod ours {
            use super::*;
            $(pub const $name: u32 = $value;)*
        }

        /// What they are now: ours, or those of the look that is followed.
        #[allow(non_upper_case_globals)]
        mod now {
            use super::*;
            $(pub static $name: AtomicU32 = AtomicU32::new(ours::$name);)*
        }

        fn take_ours() {
            $(now::$name.store(ours::$name, Relaxed);)*
        }
    };
}

colours! {
    /// Behind the text.
    ground = rgb(0x303841);
    text = rgb(0xd8dee9);
    /// Line numbers.
    faint_text = rgb(0x848b95);
    /// The number of the line with the caret.
    active_number = rgb(0xd8dee9);
    active_line = rgb(0x3a434d);
    /// Around the pages of a document.
    desk = rgb(0x303841);
    /// The gutter beside the line with the caret.
    active_gutter = rgb(0x46525e);
    selection = rgb(0x4c5863);
    caret = rgb(0xf9ae58);
    accent = rgb(0xf9ae58);
    found = rgba(0xf9ae5840);
    found_current = rgba(0xf9ae5890);
    bracket = rgba(0xf9ae5880);
    scroll_thumb = rgba(0xa7adba70);
    scroll_thumb_active = rgba(0xa7adbab0);

    /// The bar of the tabs.
    tab_bar = rgb(0x4f565e);
    /// The active tab continues the text below it.
    tab_active = rgb(0x303841);
    tab_hover = rgb(0x5a626b);
    tab_text = rgb(0xb8bec7);
    tab_text_active = rgb(0xffffff);

    menu_bar = rgb(0x2b2b2b);
    menu = rgb(0x2b2b2b);
    menu_text = rgb(0xffffff);
    menu_faint = rgb(0x9a9a9a);
    menu_hover = rgb(0x414141);
    border = rgb(0x454545);

    status = rgb(0x2f343b);
    status_text = rgb(0xc5cad1);

    /// Of a dialog or the search bar.
    panel = rgb(0x3b444e);
    /// What explains a setting, on a panel.
    panel_faint = rgb(0xabb2bc);
    field = rgb(0x262d34);
    /// Behind the one of a few that is chosen, on a field.
    chosen = rgba(0xf9ae5838);
    button = rgb(0x4f5b67);
    button_hover = rgb(0x5d6b79);
    danger = rgb(0xec5f66);
    success = rgb(0x99c794);
    /// The strip that tells about a new version.
    strip = rgb(0x3b444e);
    strip_button = rgb(0xf9ae58);
    strip_button_hover = rgb(0xfbc078);
    strip_button_text = rgb(0x22282e);
    /// Where the preview would go.
    landing = rgba(0xf9ae5830);
    /// Over the window, behind a dialog.
    veil = rgba(0x00000080);

    /// Behind a diagram in the colours of the program. Dark in every look.
    night = rgb(0x303841);
    /// Behind a diagram, whose own colours are made for it.
    paper = rgb(0xffffff);
    // What is printed.
    paper_ink = rgb(0x1b1f24);
    paper_faint = rgb(0x5c6670);
    /// Borders and rules.
    paper_line = rgb(0xc4cad1);
    /// Behind code.
    paper_ground = rgb(0xf1f3f5);
    /// Selected letters on it.
    paper_selection = rgb(0xb4d2f0);
    /// A page of a document in the colours of the program, a little lighter than the ground.
    sheet = rgb(0x3a434d);
    sheet_selection = rgb(0x5a6a7a);
    /// Behind a dark picture, on the dark ground.
    picture_paper = rgb(0xd8dee9);
    /// White paper and black ink in the dark colours of the program. The pages of a PDF have all between them.
    night_paper = rgb(0x363f49);
    night_ink = rgb(0xf0f3f7);
    /// Over the text of a page that is chosen, whatever its colours are.
    page_selection = rgba(0x6699cc70);
    /// The squares behind what is clear in a picture: light, in the hue of the ground.
    clear_light = rgb(0xc3cbd6);
    clear_dark = rgb(0xaab4c1);

    // The setup, light as the other ones of Windows.
    setup_page = rgb(0xffffff);
    setup_text = rgb(0x22282e);
    setup_faint = rgb(0x7a838d);
    setup_foot = rgb(0xf3f4f6);
    setup_line = rgb(0xdce0e5);
    setup_accent = rgb(0xb85c00);
    setup_accent_hover = rgb(0xa04f00);

    // The colours of code.
    code_comment = rgb(0xa6acb9);
    code_string = rgb(0x99c794);
    code_number = rgb(0xf9ae58);
    code_keyword = rgb(0xc695c6);
    code_function = rgb(0x5fb4b4);
    code_type = rgb(0xfac761);
    code_operator = rgb(0xf97b58);
    code_tag = rgb(0xec5f66);
    code_link = rgb(0x6699cc);
    code_ground = rgb(0x272e35);

    // The preview of a Markdown text.
    /// Borders of tables, rules, the bar of a quote.
    preview_line = rgb(0x4d5965);
    preview_table_head = rgb(0x3a444f);
    preview_quote = rgb(0xb2b9c4);
    /// Every second row of a table.
    stripe = rgba(0xffffff08);
}

/// Of the text in a column of a table. Neighbours are far apart.
pub fn column(index: usize) -> Rgba {
    const DARK: [u32; 8] = [
        0xfac761, 0x6fc3c3, 0xd3a6d3, 0x99c794, 0x7fb2e5, 0xf9a07f, 0xc9d1dc, 0xf08a90,
    ];
    const LIGHT: [u32; 8] = [
        0x8a5a00, 0x00696b, 0x8a3c94, 0x3c7033, 0x0b62a8, 0xab3f13, 0x4a525c, 0xb3313a,
    ];
    let colours = if is_dark() { DARK } else { LIGHT };
    gpui_kit::rgba(rgb(colours[index % colours.len()]))
}

/// What the user can choose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    /// Ours, and the one at first.
    Lucid,
    Light,
    Dark,
    Black,
    /// For the add-on of rustyfiles only, and the one at first there.
    Rustyfiles,
}

impl Theme {
    pub const ALL: [Self; 5] = [Self::Lucid, Self::Light, Self::Dark, Self::Black, Self::Rustyfiles];

    /// For the preferences.
    pub fn code(self) -> &'static str {
        match self {
            Self::Lucid => "lucid-text",
            Self::Light => "light",
            Self::Dark => "dark",
            Self::Black => "black",
            Self::Rustyfiles => "rustyfiles",
        }
    }

    pub fn of(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|theme| theme.code() == code)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Lucid => "LUCID-TEXT",
            Self::Light => tr("Clair", "Light"),
            Self::Dark => tr("Sombre", "Dark"),
            Self::Black => tr("Noir", "Black"),
            Self::Rustyfiles => "rustyfiles",
        }
    }

    /// `None`: our own colours, or those that rustyfiles tells.
    pub fn look(self) -> Option<Look> {
        match self {
            Self::Lucid | Self::Rustyfiles => None,
            Self::Light => Some(plain_look(false)),
            Self::Dark => Some(plain_look(true)),
            Self::Black => Some(Look {
                window: gpui_kit::rgb(0x000000),
                content: gpui_kit::rgb(0x000000),
                card: gpui_kit::rgb(0x161616),
                ..plain_look(true)
            }),
        }
    }
}

/// Some colours of a look, to show it before it is chosen.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub bar: Rgba,
    pub page: Rgba,
    pub text: Rgba,
    pub accent: Rgba,
}

impl Sample {
    /// `None`: our own colours.
    pub fn of(look: Option<&Look>) -> Self {
        let Some(look) = look else {
            return Self {
                bar: gpui_kit::rgba(ours::tab_bar),
                page: gpui_kit::rgba(ours::ground),
                text: gpui_kit::rgba(ours::text),
                accent: gpui_kit::rgba(ours::accent),
            };
        };
        let bar = over(look.window, solid(look));
        let page = over(look.content, bar);
        Self {
            bar,
            page,
            text: over(look.text, page),
            accent: over(look.accent, page),
        }
    }
}

/// Behind a window that lets something through.
fn solid(look: &Look) -> Rgba {
    gpui_kit::rgb(if look.is_dark { 0x202020 } else { 0xf3f3f3 })
}

/// Grey, with the accent of the program.
pub fn plain_look(is_dark: bool) -> Look {
    let pick = |dark: u32, light: u32| gpui_kit::rgba(if is_dark { dark } else { light });
    Look {
        is_dark,
        font: String::new(),
        text_percent: 100,
        window: pick(0x2b2b2bff, 0xe9ebeeff),
        content: pick(0x1e1e1eff, 0xffffffff),
        card: pick(0x2f2f2fff, 0xf7f8f9ff),
        text: pick(0xffffffe0, 0x000000dc),
        text_secondary: pick(0xffffff9c, 0x00000099),
        accent: pick(0xf9ae58ff, 0xb85c00ff),
        accent_text: pick(0x22282eff, 0xffffffff),
        hover: pick(0xffffff0f, 0x0000000a),
        pressed: pick(0xffffff1c, 0x00000014),
        danger: pick(0xff99a4ff, 0xc42b1cff),
    }
}

static IS_LIGHT: AtomicBool = AtomicBool::new(false);
static CHANGES: AtomicU32 = AtomicU32::new(0);
static LETS_THROUGH: AtomicBool = AtomicBool::new(false);

pub fn is_dark() -> bool {
    !IS_LIGHT.load(Relaxed)
}

/// Another number after each change: what keeps drawn letters makes them again.
pub fn generation() -> u32 {
    CHANGES.load(Relaxed)
}

/// The window itself must stay clear: a material shows behind the bars.
pub fn lets_through() -> bool {
    LETS_THROUGH.load(Relaxed)
}

/// `None`: our own colours. `wash`: something shows behind the bars, and this much of their colour lies over it. The text
/// always has a solid ground: letters over a moving picture are hard to read.
pub(crate) fn follow(look: Option<&Look>, wash: Option<f32>) {
    take_ours();
    CHANGES.fetch_add(1, Relaxed);
    LETS_THROUGH.store(wash.is_some(), Relaxed);
    IS_LIGHT.store(look.is_some_and(|look| !look.is_dark), Relaxed);
    let veiled = |colour: Rgba, alpha| Rgba { a: alpha, ..colour };
    let set = |place: &AtomicU32, colour: Rgba| place.store(u32::from(colour), Relaxed);
    let Some(look) = look else {
        for place in [&now::tab_bar, &now::menu_bar, &now::status] {
            let colour = gpui_kit::rgba(place.load(Relaxed));
            set(place, veiled(colour, wash.unwrap_or(1.)));
        }
        return;
    };
    let bar = over(look.window, solid(look));
    let page = over(look.content, bar);
    let card = over(look.card, bar);
    let text_on = |ground| over(look.text, ground);
    let faint_on = |ground| readable(over(look.text_secondary, ground), text_on(ground), ground);
    let accent = readable(over(look.accent, page), text_on(page), page);
    let behind_bars = wash.map_or(bar, |wash| veiled(look.window, wash));
    set(&now::ground, page);
    set(&now::desk, if look.is_dark { page } else { bar });
    set(&now::text, text_on(page));
    set(&now::faint_text, faint_on(page));
    set(&now::active_number, text_on(page));
    set(&now::active_line, over(look.hover, page));
    set(&now::active_gutter, over(look.pressed, page));
    set(&now::selection, over(veiled(look.accent, 0.3), page));
    set(&now::caret, accent);
    set(&now::accent, accent);
    set(&now::found, veiled(accent, 0.25));
    set(&now::found_current, veiled(accent, 0.55));
    set(&now::bracket, veiled(accent, 0.5));
    set(&now::scroll_thumb, veiled(look.text, 0.35));
    set(&now::scroll_thumb_active, veiled(look.text, 0.55));

    set(&now::tab_bar, behind_bars);
    set(&now::tab_active, page);
    set(&now::tab_hover, over(look.pressed, bar));
    set(&now::tab_text, faint_on(bar));
    set(&now::tab_text_active, text_on(bar));
    set(&now::menu_bar, behind_bars);
    set(&now::menu, card);
    set(&now::menu_text, text_on(card));
    set(&now::menu_faint, faint_on(card));
    set(&now::menu_hover, look.pressed);
    set(&now::border, over(veiled(look.text, 0.16), card));
    set(&now::status, behind_bars);
    set(&now::status_text, faint_on(bar));

    set(&now::panel, card);
    set(&now::panel_faint, faint_on(card));
    set(&now::field, page);
    set(&now::chosen, veiled(accent, 0.2));
    set(&now::button, over(veiled(look.text, 0.1), card));
    set(&now::button_hover, over(veiled(look.text, 0.18), card));
    set(&now::danger, readable(over(look.danger, page), text_on(page), page));
    set(&now::strip, card);
    set(&now::strip_button, over(look.accent, card));
    set(&now::strip_button_hover, over(veiled(look.accent, 0.85), card));
    set(&now::strip_button_text, over(look.accent_text, over(look.accent, card)));
    set(&now::landing, veiled(accent, 0.19));

    set(&now::code_ground, over(look.hover, page));
    set(&now::preview_line, over(veiled(look.text, 0.18), page));
    set(&now::preview_table_head, over(look.pressed, page));
    set(&now::preview_quote, faint_on(page));
    set(&now::stripe, veiled(look.text, 0.03));
    if !look.is_dark {
        for (place, colour) in [
            (&now::success, 0x2f7a2b),
            (&now::code_comment, 0x5f6874),
            (&now::code_string, 0x3c7033),
            (&now::code_number, 0x9a5200),
            (&now::code_keyword, 0x8a3c94),
            (&now::code_function, 0x00696b),
            (&now::code_type, 0x8a5a00),
            (&now::code_operator, 0xab3f13),
            (&now::code_tag, 0xb3313a),
            (&now::code_link, 0x0b62a8),
        ] {
            place.store(rgb(colour), Relaxed);
        }
    }
}

/// One colour over another that nothing shows through.
fn over(front: Rgba, back: Rgba) -> Rgba {
    let mix = |front_part: f32, back_part: f32| front_part * front.a + back_part * (1. - front.a);
    Rgba {
        r: mix(front.r, back.r),
        g: mix(front.g, back.g),
        b: mix(front.b, back.b),
        a: 1.,
    }
}

fn contrast(one: Rgba, other: Rgba) -> f32 {
    let light = |colour: Rgba| {
        let [r, g, b] = [colour.r, colour.g, colour.b].map(|part| part.powf(2.2));
        0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
    };
    let (one, other) = (light(one), light(other));
    one.max(other) / one.min(other)
}

/// One of our colours for letters on white paper: as dark as it takes to read it.
pub fn on_paper(colour: Rgba) -> Rgba {
    readable(colour, paper_ink(), paper())
}

/// The user may have chosen an accent that cannot be read on this ground: it goes towards the text until it can.
fn readable(colour: Rgba, text: Rgba, ground: Rgba) -> Rgba {
    (0..=10)
        .map(|step| {
            over(
                Rgba {
                    a: step as f32 / 10.,
                    ..text
                },
                colour,
            )
        })
        .find(|colour| contrast(*colour, ground) >= 4.)
        .unwrap_or(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_can_be_read_in_each_look() {
        for is_dark in [true, false] {
            for accent in [0x29f7ff, 0xffff00, 0x101010, 0xffffff, 0x0067c0] {
                let look = Look {
                    accent: gpui_kit::rgb(accent),
                    window: gpui_kit::rgba(if is_dark { 0x20202066 } else { 0xf3f3f366 }),
                    ..plain_look(is_dark)
                };
                follow(Some(&look), Some(0.5));
                for (colour, ground, least) in [
                    (text(), ground(), 7.),
                    (faint_text(), ground(), 4.),
                    (accent_now(), ground(), 4.),
                    (danger(), ground(), 4.),
                    (menu_text(), menu(), 7.),
                    (menu_faint(), menu(), 4.),
                    (panel_faint(), panel(), 4.),
                    (menu_text(), over(chosen(), field()), 4.5),
                    (code_comment(), ground(), 4.),
                    (code_string(), ground(), 4.),
                    (code_number(), ground(), 4.),
                    (code_keyword(), ground(), 4.),
                    (code_link(), ground(), 4.),
                    (column(0), ground(), 4.),
                ] {
                    let found = contrast(colour, ground);
                    assert!(
                        found >= least,
                        "{is_dark} {accent:x}: {colour:?} on {ground:?} is {found}"
                    );
                }
                assert_eq!(ground().a, 1.);
                assert!(tab_bar().a < 1.);
            }
        }
        for theme in Theme::ALL {
            assert_eq!(Theme::of(theme.code()), Some(theme));
            follow(theme.look().as_ref(), None);
            assert!(contrast(text(), ground()) >= 7., "{theme:?}");
            assert!(contrast(panel_faint(), panel()) >= 4., "{theme:?}");
            assert!(contrast(menu_text(), over(chosen(), field())) >= 4.5, "{theme:?}");
            let sample = Sample::of(theme.look().as_ref());
            let whole = |colours: [Rgba; 2]| colours.map(u32::from);
            assert_eq!(
                whole([sample.page, sample.text]),
                whole([ground(), text()]),
                "{theme:?}"
            );
            assert_eq!(tab_bar().a, 1.);
            follow(theme.look().as_ref(), Some(0.5));
            assert!(tab_bar().a < 1. && menu_bar().a < 1. && status().a < 1., "{theme:?}");
            assert_eq!((ground().a, menu().a), (1., 1.));
        }
        follow(None, None);
        assert_eq!(u32::from(ground()), rgb(0x303841));
        assert!(is_dark());
    }

    fn accent_now() -> Rgba {
        accent()
    }
}
