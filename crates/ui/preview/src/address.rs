//! Where a link or an image of a text leads. A text may come from anywhere, so what it names is
//! not trusted: nothing here is opened, and a path to another computer is refused, because
//! Windows would send it the user's credentials.

use std::path::{Component, Path, PathBuf, Prefix};

#[derive(Debug, PartialEq)]
pub enum Address {
    /// http or https.
    Web(String),
    /// In the same text.
    Anchor(String),
    File(PathBuf),
    Refused,
}

impl Address {
    pub fn new(address: &str, base: Option<&Path>) -> Self {
        let address = address.trim();
        if let Some(anchor) = address.strip_prefix('#') {
            return Self::Anchor(decode(anchor).unwrap_or_default());
        }
        let has_scheme = |scheme: &str| {
            address
                .get(..scheme.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(scheme))
        };
        if has_scheme("http://") || has_scheme("https://") {
            return Self::Web(address.to_owned());
        }
        let file = if has_scheme("file:") {
            let path = &address["file:".len()..];
            let Some(path) = path.strip_prefix("///") else {
                return Self::Refused;
            };
            // `/C:/folder`, but `/home`.
            if path.as_bytes().get(1) == Some(&b':') {
                path.to_owned()
            } else {
                format!("/{path}")
            }
        } else {
            address.to_owned()
        };
        local(&file, base).map_or(Self::Refused, Self::File)
    }
}

fn local(address: &str, base: Option<&Path>) -> Option<PathBuf> {
    let end = address.find(['?', '#']).unwrap_or(address.len());
    let path = decode(&address[..end])?;
    let is_separator = |byte: Option<&u8>| matches!(byte, Some(b'/' | b'\\'));
    let bytes = path.as_bytes();
    let from_the_network = is_separator(bytes.first()) && is_separator(bytes.get(1));
    // `\??\UNC\server` is one more way to name another computer.
    let odd = path.contains(|c: char| c.is_control() || "?*<>|\"".contains(c));
    if path.trim_matches(['/', '\\']).is_empty() || from_the_network || odd {
        return None;
    }
    if let Some(colon) = path.find(':') {
        let is_drive = colon == 1 && bytes[0].is_ascii_alphabetic() && is_separator(bytes.get(2));
        // Another scheme, or a hidden stream of a file.
        if !is_drive || path[2..].contains(':') {
            return None;
        }
    }
    let path = base.map_or_else(|| PathBuf::from(&path), |base| base.join(&path));
    is_on_this_computer(&path).then_some(path)
}

/// Also false when the text itself lies on another computer.
fn is_on_this_computer(path: &Path) -> bool {
    match path.components().next() {
        Some(Component::Prefix(prefix)) => {
            matches!(prefix.kind(), Prefix::Disk(_) | Prefix::VerbatimDisk(_))
        }
        _ => true,
    }
}

/// `%20` to a space. `None` when the bytes are no text.
fn decode(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((first, after)) = rest.split_first() {
        let code = (*first == b'%')
            .then(|| after.get(..2))
            .flatten()
            .filter(|digits| digits.iter().all(u8::is_ascii_hexdigit))
            .and_then(|digits| std::str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        match code {
            Some(code) => {
                bytes.push(code);
                rest = &after[2..];
            }
            None => {
                bytes.push(*first);
                rest = after;
            }
        }
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_addresses_apart() {
        let base = Some(Path::new("folder"));
        let of = |address| Address::new(address, base);
        assert_eq!(of("https://a.b/c d"), Address::Web("https://a.b/c d".into()));
        assert_eq!(of("HTTP://a.b"), Address::Web("HTTP://a.b".into()));
        assert_eq!(of("#a%20title"), Address::Anchor("a title".into()));
        assert_eq!(
            of("img/a%20b.png?raw=true#x"),
            Address::File(Path::new("folder").join("img/a b.png"))
        );
        assert_eq!(Address::new("other.md", None), Address::File("other.md".into()));
    }

    #[test]
    fn never_leaves_this_computer() {
        for address in [
            r"\\server\share\a.png",
            "//server/share/a.png",
            r"/\server\share",
            r"\/server/share",
            "%5C%5Cserver%5Cshare",
            "%2F/server/share",
            r"\\?\UNC\server\share",
            r"\??\UNC\server\share",
            "/%3F%3F/UNC/server/share",
            r"\\.\pipe\x",
            "file://server/share/a.png",
            "file:////server/share/a.png",
            "file:///%5Cserver/share/a.png",
            r"file:\\server\share",
            "FILE://server/a",
            "smb://server/share",
            "javascript:alert(1)",
            "data:text/html,x",
            "mailto:a@b.c",
            "C:relative",
            "a.txt:stream",
            "",
        ] {
            assert_eq!(Address::new(address, None), Address::Refused, "{address}");
            let base = Some(Path::new("folder"));
            assert_eq!(Address::new(address, base), Address::Refused, "{address}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn knows_drives_and_shares() {
        let file = |address: &str| Address::new(address, Some(Path::new(r"D:\texts")));
        assert_eq!(file(r"C:\a\b.png"), Address::File(r"C:\a\b.png".into()));
        assert_eq!(file("file:///C:/a.png"), Address::File("C:/a.png".into()));
        for share in [r"\\server\share", r"\\?\UNC\server\share"] {
            assert_eq!(Address::new("a.png", Some(Path::new(share))), Address::Refused);
        }
    }
}
