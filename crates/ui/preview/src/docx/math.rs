//! Equations, as one line that can be read: `x = (a + b)/(2c)`, with real raised and lowered letters.

use roxmltree::Node;

use super::model::{LinkId, Look, Vertical};
use super::read::{DEEPEST, Letters, Reader};
use super::xml::{attr, child, child_val, elements, name, val};

/// Where a part of an equation goes.
struct Line<'a> {
    link: Option<LinkId>,
    letters: &'a mut Letters,
}

impl Reader<'_, '_, '_> {
    /// `m:oMath` or `m:oMathPara`.
    pub fn math(&mut self, node: Node, base: &Look, link: Option<LinkId>, letters: &mut Letters) {
        let mut look = base.clone();
        // The one with the name of mathematics has lines that are several times as high.
        look.font = "Cambria".into();
        look.east = look.font.clone();
        look.italic = false;
        self.terms(node, &look, &mut Line { link, letters });
    }

    fn sign(&mut self, text: &str, look: &Look, line: &mut Line) {
        self.add_text(text, look, line.link, line.letters);
    }

    /// What is in one part, in brackets when it is more than one word.
    fn math_part(&mut self, node: Option<Node>, look: &Look, line: &mut Line, brackets: bool) {
        let Some(node) = node else { return };
        let text: String = node
            .descendants()
            .filter(|one| one.is_element() && name(*one) == "t")
            .filter_map(|one| one.text())
            .collect();
        let brackets = brackets && text.chars().any(|letter| !letter.is_alphanumeric() && letter != '.');
        if brackets {
            self.sign("(", look, line);
        }
        self.terms(node, look, line);
        if brackets {
            self.sign(")", look, line);
        }
    }

    fn raised(&mut self, node: Option<Node>, look: &Look, vertical: Vertical, line: &mut Line) {
        let mut own = look.clone();
        if look.vertical == Vertical::Base {
            own.vertical = vertical;
            self.math_part(node, &own, line, false);
        } else if node.is_some() {
            // Raised twice would be too small to be read.
            self.sign(if vertical == Vertical::Super { "^" } else { "_" }, look, line);
            self.math_part(node, look, line, true);
        }
    }

    fn terms(&mut self, parent: Node, look: &Look, line: &mut Line) {
        if self.depth >= DEEPEST {
            return;
        }
        self.depth += 1;
        for node in elements(parent) {
            let of = |name| child(node, name);
            let about = |outer: &str, inner: &str| child(child(node, outer)?, inner).and_then(val);
            match name(node) {
                "r" => self.math_run(node, look, line),
                "f" => {
                    let is_bare = about("fPr", "type") == Some("noBar");
                    if is_bare {
                        self.sign("(", look, line);
                    }
                    self.math_part(of("num"), look, line, true);
                    self.sign(if is_bare { " ¦ " } else { "/" }, look, line);
                    self.math_part(of("den"), look, line, true);
                    if is_bare {
                        self.sign(")", look, line);
                    }
                }
                "sSup" | "sSub" | "sSubSup" => {
                    self.math_part(of("e"), look, line, false);
                    self.raised(of("sub"), look, Vertical::Sub, line);
                    self.raised(of("sup"), look, Vertical::Super, line);
                }
                "sPre" => {
                    self.raised(of("sub"), look, Vertical::Sub, line);
                    self.raised(of("sup"), look, Vertical::Super, line);
                    self.math_part(of("e"), look, line, false);
                }
                "rad" => {
                    self.raised(of("deg"), look, Vertical::Super, line);
                    self.sign("√", look, line);
                    self.math_part(of("e"), look, line, true);
                }
                "nary" => {
                    self.sign(about("naryPr", "chr").unwrap_or("∫"), look, line);
                    self.raised(of("sub"), look, Vertical::Sub, line);
                    self.raised(of("sup"), look, Vertical::Super, line);
                    self.sign(" ", look, line);
                    self.math_part(of("e"), look, line, false);
                }
                "d" => {
                    self.sign(about("dPr", "begChr").unwrap_or("("), look, line);
                    self.many(node, "e", about("dPr", "sepChr").unwrap_or("|"), look, line);
                    self.sign(about("dPr", "endChr").unwrap_or(")"), look, line);
                }
                "func" => {
                    self.math_part(of("fName"), look, line, false);
                    self.sign("\u{2009}", look, line);
                    self.math_part(of("e"), look, line, false);
                }
                "limLow" | "limUpp" => {
                    let vertical = if name(node) == "limLow" {
                        Vertical::Sub
                    } else {
                        Vertical::Super
                    };
                    self.math_part(of("e"), look, line, false);
                    self.raised(of("lim"), look, vertical, line);
                }
                "acc" | "bar" => {
                    self.math_part(of("e"), look, line, false);
                    // Marks that stand over the letter before them.
                    let usual = if name(node) == "bar" { "\u{305}" } else { "\u{302}" };
                    self.sign(about("accPr", "chr").unwrap_or(usual), look, line);
                }
                "m" => {
                    self.sign("[", look, line);
                    for (index, row) in elements(node).filter(|one| name(*one) == "mr").enumerate() {
                        if index > 0 {
                            self.sign("; ", look, line);
                        }
                        self.many(row, "e", ", ", look, line);
                    }
                    self.sign("]", look, line);
                }
                "eqArr" => self.many(node, "e", "; ", look, line),
                "del" => {}
                own if own.ends_with("Pr") => {}
                // Boxes, groups, and whatever else has letters in it.
                _ => self.terms(node, look, line),
            }
        }
        self.depth -= 1;
    }

    /// All parts of one name, with something between them.
    fn many(&mut self, parent: Node, wanted: &str, between: &str, look: &Look, line: &mut Line) {
        let parts = elements(parent).filter(|one| name(*one) == wanted);
        for (index, one) in parts.enumerate() {
            if index > 0 {
                self.sign(between, look, line);
            }
            self.terms(one, look, line);
        }
    }

    fn math_run(&mut self, node: Node, look: &Look, line: &mut Line) {
        let mut look = look.clone();
        let mut is_plain = false;
        for own in elements(node).filter(|one| name(*one) == "rPr") {
            // The one of mathematics comes first, then the one of the text, whose font is not taken.
            is_plain |= child(own, "nor").is_some() || child_val(own, "sty") == Some("p");
            look.bold |= child(own, "b").is_some() || child_val(own, "sty").is_some_and(|style| style.contains('b'));
            if let Some(colour) = child(own, "color").and_then(|one| self.styles.theme.text_colour(one)) {
                look.colour = colour;
            }
        }
        for text in elements(node).filter(|one| name(*one) == "t") {
            let is_kept = attr(text, "space").is_some();
            let text = text.text().unwrap_or_default();
            let mut rest = if is_kept { text } else { text.trim() };
            // Names of things lean, numbers and signs do not.
            while let Some(first) = rest.chars().next() {
                let leans = first.is_alphabetic() && !is_plain;
                let end = rest
                    .find(|letter: char| (letter.is_alphabetic() && !is_plain) != leans)
                    .unwrap_or(rest.len());
                look.italic = leans;
                let (word, after) = rest.split_at(end);
                rest = after;
                // Word leaves space around the signs between two terms.
                let is_sign = !leans && word.chars().all(|letter| "=+−-<>≤≥≠≈±→×⋅∈".contains(letter));
                if is_sign && look.vertical == Vertical::Base {
                    self.sign(&format!(" {word} "), &look, line);
                } else {
                    self.sign(word, &look, line);
                }
            }
        }
    }
}
