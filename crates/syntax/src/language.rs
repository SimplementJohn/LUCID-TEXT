//! Which language a text is written in.

use std::path::Path;
use std::sync::LazyLock;

use syntect::parsing::{SyntaxReference, SyntaxSet};

/// Some milliseconds to load. The rules of one language are unpacked when it is first used.
pub(crate) static GRAMMARS: LazyLock<SyntaxSet> = LazyLock::new(two_face::syntax::extra_newlines);

const PLAIN: &str = "Plain Text";

/// In the set, but nobody would choose them for a text of their own.
const NOT_OFFERED: &[&str] = &[
    "Highlight non-printables",
    "LaTeX Log",
    "R Console",
    "Unit Test Report",
    "camlp4",
    "dir",
];

/// Extensions and names of code blocks the grammars do not know, or give to a rarer language.
const ALSO: &[(&str, &str)] = &[
    ("h", "C++"),
    ("ino", "C++"),
    ("fs", "F#"),
    ("conf", "INI"),
    ("config", "XML"),
    ("dockerignore", "Git Ignore"),
    ("npmignore", "Git Ignore"),
    ("mjs", "JavaScript"),
    ("cjs", "JavaScript"),
    ("node", "JavaScript"),
    ("jsx", "TypeScriptReact"),
    ("jsonc", "JSON"),
    ("json5", "JSON"),
    ("jsonl", "JSON"),
    ("ndjson", "JSON"),
    ("webmanifest", "JSON"),
    ("mdx", "Markdown"),
    ("mkd", "Markdown"),
    ("rmd", "Markdown"),
    ("qmd", "Markdown"),
    ("csproj", "XML"),
    ("vcxproj", "XML"),
    ("fsproj", "XML"),
    ("vbproj", "XML"),
    ("props", "XML"),
    ("targets", "XML"),
    ("resx", "XML"),
    ("nuspec", "XML"),
    ("manifest", "XML"),
    ("plist", "XML"),
    ("drawio", "XML"),
    ("svg", "XML"),
    ("dio", "XML"),
    ("wxs", "XML"),
    ("cshtml", "HTML"),
    ("razor", "HTML"),
    ("shell", "Bourne Again Shell (bash)"),
    ("console", "Bourne Again Shell (bash)"),
    ("ksh", "Bourne Again Shell (bash)"),
    ("dash", "Bourne Again Shell (bash)"),
    ("csharp", "C#"),
    ("fsharp", "F#"),
    ("golang", "Go"),
    ("docker", "Dockerfile"),
    ("objc", "Objective-C"),
    ("assembly", "x86_64 Assembly"),
    ("batch", "Batch File"),
    ("svelte", "Svelte"),
    ("vue", "Vue Component"),
    ("text", PLAIN),
    ("plain", PLAIN),
    ("plaintext", PLAIN),
];

/// A language the program has colours for, or plain text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Language(Option<usize>);

/// Loads the grammars. Call it from a background thread at the start, so that the first
/// [`Language::of`] on the interface thread does not have to.
pub fn prepare() {
    LazyLock::force(&GRAMMARS);
}

impl Language {
    /// No colours.
    pub fn plain() -> Self {
        Self(None)
    }

    /// From the name of the file, else from how the text begins.
    pub fn of(path: Option<&Path>, first_line: &str) -> Self {
        let name = path.and_then(Path::file_name).and_then(|name| name.to_str());
        let extension = path.and_then(Path::extension).and_then(|extension| extension.to_str());
        if extension.is_some_and(|extension| extension.eq_ignore_ascii_case("txt"))
            && name.is_some_and(|name| !name.eq_ignore_ascii_case("CMakeLists.txt"))
        {
            return Self::plain();
        }
        name.and_then(Self::by_extension)
            // `error.log.1` is no manual page.
            .or_else(|| {
                extension
                    .filter(|extension| extension.parse::<u32>().is_err())
                    .and_then(Self::by_extension)
            })
            .or_else(|| Self::by_first_line(first_line))
            .unwrap_or(Self::plain())
    }

    /// By its name, an extension, or what is written after the fence of a code block.
    pub fn named(name: &str) -> Option<Self> {
        let name = name.trim();
        if name.is_empty() {
            return None;
        }
        if name.eq_ignore_ascii_case(PLAIN) {
            return Some(Self::plain());
        }
        Self::position(|grammar| !grammar.hidden && grammar.name.eq_ignore_ascii_case(name))
            .or_else(|| Self::by_extension(name))
    }

    /// Every language to choose from, sorted by name.
    pub fn all() -> Vec<Self> {
        let mut all: Vec<_> = GRAMMARS
            .syntaxes()
            .iter()
            .enumerate()
            .filter(|(_, grammar)| {
                !grammar.hidden && grammar.name != PLAIN && !NOT_OFFERED.contains(&grammar.name.as_str())
            })
            .map(|(index, _)| Self(Some(index)))
            .collect();
        all.push(Self::plain());
        all.sort_by_cached_key(|language| language.name().to_lowercase());
        all
    }

    /// As shown to the user.
    pub fn name(&self) -> &str {
        self.grammar().map_or(PLAIN, |grammar| &grammar.name)
    }

    /// Whether a preview makes sense.
    pub fn is_markdown(&self) -> bool {
        matches!(self.name(), "Markdown" | "MultiMarkdown")
    }

    /// Whether a table makes sense.
    pub fn is_json(&self) -> bool {
        self.name() == "JSON"
    }

    pub(crate) fn grammar(&self) -> Option<&'static SyntaxReference> {
        GRAMMARS.syntaxes().get(self.0?)
    }

    fn by_extension(extension: &str) -> Option<Self> {
        if let Some((_, name)) = ALSO.iter().find(|(also, _)| also.eq_ignore_ascii_case(extension)) {
            return if *name == PLAIN {
                Some(Self::plain())
            } else {
                Self::position(|grammar| grammar.name == *name)
            };
        }
        Self::position(|grammar| {
            !grammar.hidden
                && grammar
                    .file_extensions
                    .iter()
                    .any(|known| known.eq_ignore_ascii_case(extension))
        })
    }

    /// The grammars bring patterns for this, but to compile them all takes 20 ms.
    fn by_first_line(line: &str) -> Option<Self> {
        let line = line.trim_start_matches('\u{feff}').trim_start();
        if let Some(command) = line.strip_prefix("#!") {
            let program = command
                .split_whitespace()
                .map(|word| word.rsplit('/').next().unwrap_or(word))
                .find(|word| *word != "env" && !word.starts_with('-') && !word.contains('='))?;
            return Self::named(program.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.'));
        }
        let starts = |prefix: &str| {
            line.get(..prefix.len())
                .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
        };
        [
            ("<?xml", "XML"),
            ("<?php", "PHP"),
            ("<!doctype html", "HTML"),
            ("<html", "HTML"),
            ("diff --git ", "Diff"),
            ("%YAML", "YAML"),
        ]
        .iter()
        .find(|(prefix, _)| starts(prefix))
        .and_then(|(_, name)| Self::named(name))
    }

    fn position(matches: impl Fn(&SyntaxReference) -> bool) -> Option<Self> {
        // The last one wins, as in Sublime Text.
        let index = GRAMMARS.syntaxes().iter().rposition(matches)?;
        (GRAMMARS.syntaxes()[index].name != PLAIN).then_some(Self(Some(index)))
    }
}
