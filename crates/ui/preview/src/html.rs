//! The little of HTML that is understood. The rest is shown as its text, never run.

/// A piece of HTML.
#[derive(Debug, PartialEq)]
pub enum Token<'a> {
    Text(String),
    Tag(Tag<'a>),
}

#[derive(Debug, PartialEq)]
pub struct Tag<'a> {
    /// In lower case.
    pub name: String,
    pub closes: bool,
    /// As it is written.
    pub source: &'a str,
}

/// Tags that are not shown. Another name in angle brackets is more likely something the writer
/// meant to be read, like `Vec<T>`.
const KNOWN: &[&str] = &[
    "a",
    "abbr",
    "address",
    "article",
    "aside",
    "audio",
    "b",
    "bdi",
    "bdo",
    "big",
    "blockquote",
    "body",
    "br",
    "button",
    "caption",
    "center",
    "cite",
    "code",
    "col",
    "colgroup",
    "dd",
    "del",
    "details",
    "dfn",
    "div",
    "dl",
    "dt",
    "em",
    "embed",
    "figcaption",
    "figure",
    "font",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hr",
    "html",
    "i",
    "iframe",
    "img",
    "input",
    "ins",
    "kbd",
    "label",
    "li",
    "link",
    "main",
    "mark",
    "meta",
    "nav",
    "noscript",
    "object",
    "ol",
    "p",
    "param",
    "picture",
    "pre",
    "q",
    "rp",
    "rt",
    "ruby",
    "s",
    "samp",
    "script",
    "section",
    "small",
    "source",
    "span",
    "strike",
    "strong",
    "style",
    "sub",
    "summary",
    "sup",
    "svg",
    "table",
    "tbody",
    "td",
    "template",
    "textarea",
    "tfoot",
    "th",
    "thead",
    "time",
    "title",
    "tr",
    "track",
    "tt",
    "u",
    "ul",
    "var",
    "video",
    "wbr",
];

/// Tags whose content is no text.
const HIDDEN: &[&str] = &["script", "style", "title", "template", "noscript"];

/// Characters. Else each `<` of a long text would be searched to its end.
const LONGEST_TAG: usize = 4_000;

/// Comments, and what is inside of a script, are left out.
pub fn tokens(source: &str) -> Vec<Token<'_>> {
    let mut tokens = Vec::new();
    let mut rest = source;
    while !rest.is_empty() {
        let (text, after) = rest.split_at(rest.find('<').unwrap_or(rest.len()));
        if !text.is_empty() {
            tokens.push(Token::Text(unescape(text)));
        }
        rest = after;
        if rest.is_empty() {
            break;
        }
        if rest.starts_with("<!--") {
            rest = rest.find("-->").map_or("", |end| &rest[end + 3..]);
            continue;
        }
        if rest.starts_with("<!") || rest.starts_with("<?") {
            rest = rest.find('>').map_or("", |end| &rest[end + 1..]);
            continue;
        }
        let Some(tag) = tag(rest) else {
            tokens.push(Token::Text("<".into()));
            rest = &rest[1..];
            continue;
        };
        rest = &rest[tag.source.len()..];
        if !KNOWN.contains(&tag.name.as_str()) {
            tokens.push(Token::Text(tag.source.to_owned()));
        } else if HIDDEN.contains(&tag.name.as_str()) {
            if !tag.closes {
                let end = format!("</{}", tag.name);
                rest = rest.to_ascii_lowercase().find(&end).map_or("", |end| &rest[end..]);
            }
        } else {
            tokens.push(Token::Tag(tag));
        }
    }
    tokens
}

/// The tag at the start of the text.
fn tag(source: &str) -> Option<Tag<'_>> {
    let inside = source.strip_prefix('<')?;
    let (closes, inside) = match inside.strip_prefix('/') {
        Some(inside) => (true, inside),
        None => (false, inside),
    };
    let length = inside
        .find(|c: char| !c.is_ascii_alphanumeric() && c != '-')
        .unwrap_or(inside.len());
    if !inside.starts_with(|c: char| c.is_ascii_alphabetic()) {
        return None;
    }
    let name = inside[..length].to_ascii_lowercase();
    let mut quote = None;
    let end = source.char_indices().take(LONGEST_TAG).find(|(_, c)| {
        match quote {
            Some(open) if *c == open => quote = None,
            Some(_) => {}
            None if matches!(c, '"' | '\'') => quote = Some(*c),
            None => return *c == '>',
        }
        false
    })?;
    Some(Tag {
        name,
        closes,
        source: &source[..end.0 + 1],
    })
}

impl Tag<'_> {
    pub fn attribute(&self, wanted: &str) -> Option<String> {
        let mut rest = self.source.trim_start_matches(['<', '/']).trim_end_matches('>');
        rest = &rest[self.name.len().min(rest.len())..];
        loop {
            rest = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '/');
            if rest.is_empty() {
                return None;
            }
            let end = rest.find(|c: char| c.is_whitespace() || c == '=').unwrap_or(rest.len());
            // A `=` without a name.
            let (name, after) = rest.split_at(end.max(1));
            let after = after.trim_start();
            let value;
            (value, rest) = match after.strip_prefix('=').map(str::trim_start) {
                None => ("", after),
                Some(after) => match after.chars().next().filter(|c| matches!(c, '"' | '\'')) {
                    Some(quote) => after[1..].split_once(quote).unwrap_or((&after[1..], "")),
                    None => after.split_at(after.find(char::is_whitespace).unwrap_or(after.len())),
                },
            };
            if name.eq_ignore_ascii_case(wanted) {
                return Some(unescape(value));
            }
        }
    }
}

fn unescape(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        result.push_str(&rest[..start]);
        rest = &rest[start..];
        let entity = rest
            .bytes()
            .take(11)
            .position(|byte| byte == b';')
            .and_then(|end| Some((end, character(&rest[1..end])?)));
        match entity {
            Some((end, character)) => {
                result.push(character);
                rest = &rest[end + 1..];
            }
            None => {
                result.push('&');
                rest = &rest[1..];
            }
        }
    }
    result.push_str(rest);
    result
}

fn character(entity: &str) -> Option<char> {
    Some(match entity {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" => '\u{a0}',
        "copy" => '©',
        "reg" => '®',
        "trade" => '™',
        "middot" => '·',
        "bull" => '•',
        "hellip" => '…',
        "ndash" => '–',
        "mdash" => '—',
        "larr" => '←',
        "rarr" => '→',
        "times" => '×',
        _ => {
            let number = entity.strip_prefix('#')?;
            let number = match number.strip_prefix(['x', 'X']) {
                Some(digits) => u32::from_str_radix(digits, 16),
                None => number.parse(),
            };
            char::from_u32(number.ok()?).filter(|c| !c.is_control())?
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(source: &str) -> String {
        tokens(source)
            .into_iter()
            .map(|token| match token {
                Token::Text(text) => text,
                Token::Tag(tag) => format!("[{}{}]", if tag.closes { "/" } else { "" }, tag.name),
            })
            .collect()
    }

    #[test]
    fn takes_html_apart() {
        assert_eq!(texts("<P Align='a>b'>x &amp; y</p>"), "[p]x & y[/p]");
        assert_eq!(texts("a<!-- no -->b<br/>c"), "ab[br]c");
        assert_eq!(texts("<script>let a = '<b>';</script>x"), "x");
        assert_eq!(texts("Vec<T> < 3 & &nope; &#233;"), "Vec<T> < 3 & &nope; é");
        assert_eq!(texts("<a href='x"), "<a href='x");
        assert_eq!(texts("<style>never closed é"), "");
    }

    #[test]
    fn reads_attributes() {
        let source = "<img src=\"a b.png\" alt='it&quot;s' width = 40 hidden =>";
        let tokens = tokens(source);
        let Token::Tag(tag) = &tokens[0] else { panic!("no tag") };
        assert_eq!(tag.attribute("SRC").unwrap(), "a b.png");
        assert_eq!(tag.attribute("alt").unwrap(), "it\"s");
        assert_eq!(tag.attribute("width").unwrap(), "40");
        assert_eq!(tag.attribute("hidden").unwrap(), "");
        assert_eq!(tag.attribute("height"), None);
    }
}
