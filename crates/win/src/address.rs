/// The address as it is given to the system, or `None` when it is not a web page: the shell would run anything else.
pub(crate) fn of_web(url: &str) -> Option<String> {
    let (scheme, rest) = url.trim().split_once("://")?;
    let scheme = ["https", "http"]
        .into_iter()
        .find(|known| scheme.eq_ignore_ascii_case(known))?;
    if !rest.starts_with(char::is_alphanumeric) {
        return None;
    }
    let mut address = format!("{scheme}://");
    for character in rest.chars() {
        if character.is_ascii_graphic() && !matches!(character, '"' | '<' | '>' | '\\') {
            address.push(character);
        } else if character.is_control() {
            return None;
        } else {
            // A browser does the same with what is typed.
            for byte in character.encode_utf8(&mut [0; 4]).bytes() {
                address.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    Some(address)
}

#[cfg(test)]
mod tests {
    use super::of_web;

    #[test]
    fn only_web_pages_open() {
        for url in [
            "",
            "https://",
            "http:///etc/passwd",
            "file:///C:/Windows/System32/calc.exe",
            "C:\\Windows\\System32\\calc.exe",
            "calc.exe",
            "javascript:alert(1)",
            "ms-settings:display",
            "https://a.example/\r\nb",
            "https://-a",
        ] {
            assert_eq!(of_web(url), None, "{url}");
        }
    }

    #[test]
    fn other_characters_are_written_as_a_browser_does() {
        let same = "https://a.example/b?c=d&e=%20#f";
        assert_eq!(of_web(same).as_deref(), Some(same));
        assert_eq!(of_web("HTTP://a.example").as_deref(), Some("http://a.example"));
        assert_eq!(
            of_web("https://a.example/é \"x\"\\").as_deref(),
            Some("https://a.example/%C3%A9%20%22x%22%5C")
        );
    }
}
