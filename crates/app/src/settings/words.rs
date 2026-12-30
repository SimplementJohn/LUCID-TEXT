//! What is typed to find a setting: small or capital letters, and accents, do not matter.

use std::ops::Range;

/// All of them must be there, in any order.
pub struct Words(Vec<Vec<char>>);

impl Words {
    pub fn new(typed: &str) -> Self {
        Self(
            typed
                .split_whitespace()
                .map(|word| word.chars().map(plain).collect())
                .collect(),
        )
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn are_in(&self, text: &str) -> bool {
        let text: Vec<char> = text.chars().map(plain).collect();
        self.0
            .iter()
            .all(|word| text.windows(word.len()).any(|part| part == word))
    }

    /// Where they are in this text, in bytes: in order, and none over another.
    pub fn places(&self, text: &str) -> Vec<Range<usize>> {
        let letters: Vec<(usize, char)> = text.char_indices().map(|(at, letter)| (at, plain(letter))).collect();
        let byte = |index: usize| letters.get(index).map_or(text.len(), |(at, _)| *at);
        let mut found: Vec<Range<usize>> = Vec::new();
        for word in &self.0 {
            for (index, part) in letters.windows(word.len()).enumerate() {
                if part.iter().map(|(_, letter)| letter).eq(word) {
                    found.push(byte(index)..byte(index + word.len()));
                }
            }
        }
        found.sort_by_key(|range| range.start);
        let mut places: Vec<Range<usize>> = Vec::new();
        for range in found {
            match places.last_mut() {
                Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
                _ => places.push(range),
            }
        }
        places
    }
}

/// One letter stays one letter, so that places can be told.
fn plain(letter: char) -> char {
    let small = letter.to_lowercase().next().unwrap_or(letter);
    match small {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' | 'ā' | 'ă' | 'ą' => 'a',
        'ç' | 'ć' | 'č' | 'ċ' => 'c',
        'ď' | 'đ' => 'd',
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ė' | 'ę' | 'ě' => 'e',
        'ģ' | 'ğ' | 'ġ' => 'g',
        'ħ' => 'h',
        'ì' | 'í' | 'î' | 'ï' | 'ī' | 'į' | 'ı' => 'i',
        'ķ' => 'k',
        'ĺ' | 'ļ' | 'ľ' | 'ł' => 'l',
        'ñ' | 'ń' | 'ņ' | 'ň' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' | 'ø' | 'ő' => 'o',
        'ŕ' | 'ř' => 'r',
        'ś' | 'š' | 'ş' | 'ș' => 's',
        'ť' | 'ţ' | 'ț' => 't',
        'ù' | 'ú' | 'û' | 'ü' | 'ū' | 'ů' | 'ű' | 'ų' => 'u',
        'ý' | 'ÿ' => 'y',
        'ź' | 'ż' | 'ž' => 'z',
        'ά' => 'α',
        'έ' => 'ε',
        'ή' => 'η',
        'ί' | 'ϊ' | 'ΐ' => 'ι',
        'ό' => 'ο',
        'ύ' | 'ϋ' | 'ΰ' => 'υ',
        'ώ' => 'ω',
        'ς' => 'σ',
        'ё' => 'е',
        '’' => '\'',
        // The one of French, inside a text that is not cut there.
        '\u{a0}' | '\u{202f}' => ' ',
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accents_capital_letters_and_the_order_do_not_matter() {
        let text = "Écriture Retour à la ligne";
        for typed in ["ecriture", "ÉCRI", "ligne retour", "a la", "  LIGNE  "] {
            assert!(Words::new(typed).are_in(text), "{typed}");
        }
        assert!(!Words::new("ligne theme").are_in(text));
        assert!(Words::new(" ").is_empty());
        assert!(Words::new("ΡΥΘΜΙΣΗ").are_in("ρύθμιση"));
        // Longer than the text.
        assert!(!Words::new("ligne").are_in("li"));
    }

    #[test]
    fn places_are_whole_letters_in_order() {
        let text = "Thème : été";
        let cut = |typed: &str| -> Vec<String> {
            let places = Words::new(typed).places(text);
            places.into_iter().map(|range| text[range].to_owned()).collect()
        };
        assert_eq!(cut("theme"), ["Thème"]);
        assert_eq!(cut("ete th"), ["Th", "été"]);
        // One inside the other, and side by side.
        assert_eq!(cut("theme hem"), ["Thème"]);
        assert_eq!(cut("the me"), ["Thème"]);
        assert!(cut("x").is_empty());
    }
}
