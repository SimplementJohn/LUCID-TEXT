//! Reading the XML of a document. Names are compared without their namespace: the strict form of the format has others.

use roxmltree::{Document, Node, ParsingOptions};

/// Elements, texts and attributes of one part.
const MOST_NODES: u32 = 12_000_000;
/// Elements in elements. The library reads them by calling itself, and so do we.
const DEEPEST: usize = 600;

pub fn parse(text: &str) -> Option<Document<'_>> {
    if is_too_deep(text) {
        return None;
    }
    let options = ParsingOptions {
        nodes_limit: MOST_NODES,
        ..ParsingOptions::default()
    };
    Document::parse_with_options(text, options).ok()
}

fn is_too_deep(text: &str) -> bool {
    let bytes = text.as_bytes();
    let (mut depth, mut at) = (0_usize, 0);
    while let Some(found) = bytes[at..].iter().position(|byte| *byte == b'<') {
        at += found + 1;
        match bytes.get(at) {
            Some(b'/') => depth = depth.saturating_sub(1),
            Some(b'?' | b'!') | None => {}
            _ => {
                let Some(end) = bytes[at..].iter().position(|byte| *byte == b'>') else {
                    return false;
                };
                at += end;
                if bytes[at - 1] != b'/' {
                    depth += 1;
                }
                if depth > DEEPEST {
                    return true;
                }
            }
        }
    }
    false
}

pub fn name<'a>(node: Node<'a, '_>) -> &'a str {
    node.tag_name().name()
}

pub fn elements<'a, 'i>(node: Node<'a, 'i>) -> impl Iterator<Item = Node<'a, 'i>> {
    node.children().filter(Node::is_element)
}

pub fn child<'a, 'i>(node: Node<'a, 'i>, wanted: &str) -> Option<Node<'a, 'i>> {
    elements(node).find(|node| name(*node) == wanted)
}

/// The first one below, however deep.
pub fn find<'a, 'i>(node: Node<'a, 'i>, wanted: &str) -> Option<Node<'a, 'i>> {
    node.descendants()
        .find(|node| node.is_element() && name(*node) == wanted)
}

pub fn attr<'a>(node: Node<'a, '_>, wanted: &str) -> Option<&'a str> {
    node.attributes()
        .find(|attribute| attribute.name() == wanted)
        .map(|attribute| attribute.value())
}

pub fn val<'a>(node: Node<'a, '_>) -> Option<&'a str> {
    attr(node, "val")
}

pub fn child_val<'a>(node: Node<'a, '_>, wanted: &str) -> Option<&'a str> {
    child(node, wanted).and_then(val)
}

pub fn is_on(value: &str) -> bool {
    !matches!(value, "0" | "false" | "off" | "none")
}

/// `<w:b/>` is on, `<w:b w:val="0"/>` is off.
pub fn flag(node: Node) -> bool {
    val(node).is_none_or(is_on)
}

pub fn number<T: std::str::FromStr>(node: Node, wanted: &str) -> Option<T> {
    attr(node, wanted)?.trim().parse().ok()
}

/// A length, in pixels. Without a unit it has as many as `per` for one of them.
fn length(value: &str, per: f64) -> Option<f32> {
    let value = value.trim();
    let digits = value.trim_end_matches(|letter: char| letter.is_ascii_alphabetic());
    let scale = match &value[digits.len()..] {
        "" => per,
        "pt" => 96. / 72.,
        "in" => 96.,
        "cm" => 96. / 2.54,
        "mm" => 96. / 25.4,
        "pc" | "pi" => 16.,
        "px" => 1.,
        _ => return None,
    };
    let length = (digits.parse::<f64>().ok()? * scale) as f32;
    // Numbers that nobody means would stop the layout.
    length.is_finite().then(|| length.clamp(-40_000., 40_000.))
}

/// Of an attribute in twentieths of a point.
pub fn twips(node: Node, wanted: &str) -> Option<f32> {
    length(attr(node, wanted)?, 1. / 15.)
}

/// Of a style of VML.
pub fn css(value: &str) -> Option<f32> {
    length(value, 1.)
}

/// Of a drawing.
pub fn emu(value: &str) -> Option<f32> {
    length(value, 1. / 9_525.)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lengths_have_units() {
        let of = |text: &str| parse(text).and_then(|xml| twips(xml.root_element(), "w"));
        assert_eq!(of("<a w='720'/>"), Some(48.));
        assert_eq!(of("<a w='1in'/>"), Some(96.));
        assert_eq!(of("<a w='72pt'/>"), Some(96.));
        assert_eq!(of("<a w='x'/>"), None);
        assert_eq!(of("<a w='1e99'/>"), None);
    }

    #[test]
    fn what_is_too_deep_is_refused() {
        let nested = |count: usize| format!("{}{}", "<a>".repeat(count), "</a>".repeat(count));
        assert!(parse(&nested(500)).is_some());
        assert!(parse(&nested(1_000_000)).is_none());
        assert!(parse(&"<a>".repeat(1_000_000)).is_none());
        assert!(parse("<!DOCTYPE a [<!ENTITY b 'c'>]><a>&b;</a>").is_none());
    }
}
