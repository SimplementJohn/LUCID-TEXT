//! Letters of the fonts that have pictures in place of letters, as the letters that every computer has.

/// From 0x22, those of the font Symbol.
const SYMBOL: &str = "∀#∃%&∋()∗+,−./0123456789:;<=>?≅ΑΒΧΔΕΦΓΗΙϑΚΛΜΝΟΠΘΡΣΤΥςΩΞΨΖ[∴]⊥_‾αβχδεφγηιϕκλμνοπθρστυϖωξψζ{|}∼";
/// From 0xa0.
const SYMBOL_HIGH: &str =
    "€ϒ′≤⁄∞ƒ♣♦♥♠↔←↑→↓°±″≥×∝∂•÷≠≡≈…⏐⎯↵ℵℑℜ℘⊗⊕∅∩∪⊃⊇⊄⊂⊆∈∉∠∇®©™∏√⋅¬∧∨⇔⇐⇑⇒⇓◊〈®©™∑⎛⎜⎝⎡⎢⎣⎧⎨⎩⎪•〉∫⌠⎮⌡⎞⎟⎠⎤⎥⎦⎫⎬⎭";

/// The code of the first one, and those that follow it.
const WINGDINGS: [(u8, &str); 26] = [
    (0x21, "✏✂✁"),
    (0x28, "☎✆✉"),
    (0x36, "⌛⌨"),
    (0x3f, "✍"),
    (0x41, "✌"),
    (0x45, "☜☞☝☟"),
    (0x4a, "☺"),
    (0x4c, "☹"),
    (0x4e, "☠⚐"),
    (0x51, "✈☼"),
    (0x54, "❄"),
    (0x58, "✠✡☪☯"),
    (0x6c, "●❍■□❐❑❒⬧⧫◆❖⬥⌧"),
    (0x7a, "⌘❀✿"),
    (0x80, "⓪①②③④⑤⑥⑦⑧⑨⑩⓿❶❷❸❹❺❻❼❽❾❿"),
    (0x9e, "·•▪○"),
    (0xa4, "◉◎"),
    (0xa7, "▪□"),
    (0xaa, "✦★✶✴✹"),
    (0xb5, "✪✰"),
    (0xd5, "⌫⌦"),
    (0xd8, "➢"),
    (0xdc, "➲"),
    (0xdf, "←→↑↓"),
    (0xe8, "➔"),
    (0xef, "⇦⇨⇧⇩"),
];
const WINGDINGS_LAST: (u8, &str) = (0xfb, "✗✓☒☑");
const WINGDINGS_2: [(u8, &str); 5] = [(0x4f, "✖✓☒☑☒☒⊗"), (0x95, "••●●"), (0xa0, "■"), (0xa3, "□"), (0xae, "◆")];
const WINGDINGS_3: [(u8, &str); 7] = [
    (0x21, "→↑↓↖"),
    (0x70, "▲▼"),
    (0x74, "◀▶"),
    (0x7b, "◀"),
    (0x7d, "▶"),
    (0x84, "◀"),
    (0x97, "▶"),
];

/// A font whose codes are pictures.
pub fn is_symbolic(font: &str) -> bool {
    ["Symbol", "Wingdings", "Wingdings 2", "Wingdings 3", "Webdings"]
        .iter()
        .any(|own| font.eq_ignore_ascii_case(own))
}

/// `None` for a letter that is no code.
pub fn letter(font: &str, letter: char) -> Option<char> {
    let code = match u32::from(letter) {
        code @ (0x20..=0xff) => code as u8,
        code @ (0xf020..=0xf0ff) => (code - 0xf000) as u8,
        _ => return None,
    };
    let of = |list: &[(u8, &str)]| {
        list.iter()
            .filter(|(first, _)| code >= *first)
            .find_map(|(first, letters)| letters.chars().nth(usize::from(code - first)))
    };
    let is = |name: &str| font.eq_ignore_ascii_case(name);
    let found = if is("Symbol") {
        match code {
            0x22..=0x7e => of(&[(0x22, SYMBOL)]),
            0xa0.. => of(&[(0xa0, SYMBOL_HIGH)]),
            _ => Some(char::from(code)),
        }
    } else if code == 0x20 {
        Some(' ')
    } else if is("Wingdings 2") {
        of(&WINGDINGS_2)
    } else if is("Wingdings 3") {
        of(&WINGDINGS_3)
    } else {
        of(&WINGDINGS).or_else(|| of(&[WINGDINGS_LAST]))
    };
    // Something was there, and a bullet is what these are for.
    found.or(Some('•'))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_have_their_places() {
        for (font, code, wanted) in [
            ("Symbol", '\u{f0b7}', '•'),
            ("symbol", 'a', 'α'),
            ("Symbol", '\u{f0d6}', '√'),
            ("Symbol", '\u{f057}', 'Ω'),
            ("Symbol", '\u{f0f2}', '∫'),
            ("Symbol", '\u{f07e}', '∼'),
            ("Wingdings", '\u{f0a7}', '▪'),
            ("Wingdings", 'v', '❖'),
            ("Wingdings", '\u{95}', '❿'),
            ("Wingdings", '\u{fc}', '✓'),
            ("Wingdings 2", '\u{f052}', '☑'),
        ] {
            assert_eq!(letter(font, code), Some(wanted), "{font} {code:?}");
        }
        assert_eq!(letter("Symbol", '•'), None);
    }
}
