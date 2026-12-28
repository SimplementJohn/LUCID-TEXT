//! Colours the lines that are visible, from the nearest place where the state is known.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::{Duration, Instant};

use ropey::{LineType, Rope, RopeSlice};
use syntect::parsing::{ParseState, ScopeStack, SyntaxReference};

use crate::kinds::{Kinds, Span};
use crate::language::{GRAMMARS, Language};

/// Lines between two states that are kept.
const STEP: usize = 32;
/// Bytes. A longer line is data, not something to read, and takes a grammar very long.
const LONGEST_LINE: usize = 4096;
/// Lines whose colours are kept.
const KEPT_LINES: usize = 4096;
/// For the visible lines, when the way to them was too long.
const GUESS_TIME: Duration = Duration::from_millis(15);
/// Lines before the visible ones where a guess may begin.
const GUESS_BEFORE: usize = 60;
const BLOCK_TIME: Duration = Duration::from_millis(400);

/// The colours of some lines.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Highlighted {
    /// One entry for each line that was asked for.
    pub spans: Vec<Vec<Span>>,
    /// Whether another call would know more.
    pub complete: bool,
}

#[derive(Clone)]
struct State {
    parser: ParseState,
    scopes: ScopeStack,
}

impl State {
    fn new(grammar: &SyntaxReference) -> Self {
        Self {
            parser: ParseState::new(grammar),
            scopes: ScopeStack::new(),
        }
    }
}

/// Knows the colours of one text, and goes on from what it knows.
pub struct Highlighter {
    grammar: Option<&'static SyntaxReference>,
    /// The state before a line.
    states: BTreeMap<usize, State>,
    known: HashMap<usize, Vec<Span>>,
    kinds: Kinds,
}

impl Highlighter {
    /// The rules of the language are unpacked by the first call of [`Self::lines`].
    pub fn new(language: Language) -> Self {
        Self {
            grammar: language.grammar(),
            states: BTreeMap::new(),
            known: HashMap::new(),
            kinds: Kinds::default(),
        }
    }

    /// Forgets what depends on this line: the line and everything after it.
    pub fn changed_from(&mut self, line: usize) {
        self.states.split_off(&(line + 1));
        self.known.retain(|known, _| *known < line);
    }

    /// The colours of these lines. Out of time, `complete` is false, and the next call goes on.
    pub fn lines(&mut self, text: &Rope, lines: Range<usize>, until: Instant) -> Highlighted {
        let nothing = Highlighted {
            spans: vec![Vec::new(); lines.len()],
            complete: true,
        };
        let Some(grammar) = self.grammar else {
            return nothing;
        };
        // A pattern of a grammar that does not compile is a panic in syntect.
        catch_unwind(AssertUnwindSafe(|| self.lines_of(grammar, text, lines, until))).unwrap_or_else(|_| {
            log::warn!("no colours for {}: its grammar failed", grammar.name);
            self.grammar = None;
            self.states.clear();
            self.known.clear();
            nothing
        })
    }

    fn lines_of(&mut self, grammar: &SyntaxReference, text: &Rope, lines: Range<usize>, until: Instant) -> Highlighted {
        let mut spans = vec![Vec::new(); lines.len()];
        let end = lines.end.min(text.len_lines(LineType::LF));
        let mut first_unknown = lines.start;
        while first_unknown < end
            && let Some(known) = self.known.get(&first_unknown)
        {
            spans[first_unknown - lines.start].clone_from(known);
            first_unknown += 1;
        }
        if first_unknown >= end {
            return Highlighted { spans, complete: true };
        }
        if self.known.len() > KEPT_LINES {
            self.known.clear();
        }

        let (start, mut state) = self
            .states
            .range(..=first_unknown)
            .next_back()
            .map(|(line, state)| (*line, state.clone()))
            .unwrap_or_else(|| (0, State::new(grammar)));
        let mut buffer = String::new();
        let mut line = start;
        for slice in text.lines_at(start, LineType::LF).take(end - start) {
            // Each call gets one line further at least.
            if line > start && Instant::now() >= until {
                break;
            }
            if line.is_multiple_of(STEP) {
                self.states.entry(line).or_insert_with(|| state.clone());
            }
            let found = parse(&mut state, slice, &mut buffer, &mut self.kinds);
            if line >= first_unknown {
                spans[line - lines.start].clone_from(&found);
                self.known.insert(line, found);
            }
            line += 1;
        }
        self.states.insert(line, state);
        if line < first_unknown {
            self.guess(grammar, text, first_unknown..end, |line, found| {
                spans[line - lines.start] = found;
            });
        }
        Highlighted {
            spans,
            complete: line >= end,
        }
    }

    /// Colours that are right most of the time: a fresh start at a line that looks like the
    /// beginning of something.
    fn guess(
        &mut self,
        grammar: &SyntaxReference,
        text: &Rope,
        lines: Range<usize>,
        mut found: impl FnMut(usize, Vec<Span>),
    ) {
        let until = Instant::now() + GUESS_TIME;
        let first_byte = |line| text.line(line, LineType::LF).bytes().next();
        let start = (lines.start.saturating_sub(GUESS_BEFORE).max(1)..=lines.start)
            .find(|line| {
                matches!(first_byte(line - 1), Some(b'\n' | b'\r'))
                    && first_byte(*line).is_some_and(|byte| !byte.is_ascii_whitespace())
            })
            .unwrap_or(lines.start);
        let mut state = State::new(grammar);
        let mut buffer = String::new();
        let slices = text.lines_at(start, LineType::LF);
        for (line, slice) in (start..lines.end).zip(slices) {
            if Instant::now() >= until {
                break;
            }
            let spans = parse(&mut state, slice, &mut buffer, &mut self.kinds);
            if line >= lines.start {
                found(line, spans);
            }
        }
    }
}

fn parse(state: &mut State, line: RopeSlice, buffer: &mut String, kinds: &mut Kinds) -> Vec<Span> {
    if line.len() > LONGEST_LINE {
        return Vec::new();
    }
    buffer.clear();
    buffer.extend(line.chunks());
    parse_line(state, buffer, kinds)
}

fn parse_line(state: &mut State, line: &mut String, kinds: &mut Kinds) -> Vec<Span> {
    // The grammars look for the end of the line, also in the last one.
    if !line.ends_with('\n') {
        line.push('\n');
    }
    let length = line.trim_end_matches(['\n', '\r']).len();
    let Ok(changes) = state.parser.parse_line(line, &GRAMMARS) else {
        return Vec::new();
    };
    let mut spans: Vec<Span> = Vec::new();
    let mut add = |range: Range<usize>, scopes: &ScopeStack| {
        let range = range.start..range.end.min(length);
        if range.start >= range.end {
            return;
        }
        let Some(kind) = kinds.of(scopes.as_slice()) else {
            return;
        };
        match spans.last_mut() {
            Some(last) if last.kind == kind && last.range.end == range.start => {
                last.range.end = range.end;
            }
            _ => spans.push(Span { range, kind }),
        }
    };
    let mut position = 0;
    for (at, change) in changes {
        add(position..at, &state.scopes);
        position = position.max(at);
        if state.scopes.apply(&change).is_err() {
            break;
        }
    }
    add(position..length, &state.scopes);
    spans
}

/// The colours of a code block, line by line. `language` is what stands after the fence. Unknown
/// languages have no colours, and neither has the end of a block that takes too long.
pub fn highlight_block(language: &str, code: &str) -> Vec<Vec<Span>> {
    let grammar = Language::named(language).and_then(|language| language.grammar());
    let mut spans = vec![Vec::new(); code.lines().count()];
    let Some(grammar) = grammar else {
        return spans;
    };
    let until = Instant::now() + BLOCK_TIME;
    let coloured = catch_unwind(AssertUnwindSafe(|| {
        let mut state = State::new(grammar);
        let mut kinds = Kinds::default();
        let mut buffer = String::new();
        for (line, spans) in code.lines().zip(&mut spans) {
            if Instant::now() >= until {
                break;
            }
            if line.len() <= LONGEST_LINE {
                buffer.clear();
                buffer.push_str(line);
                *spans = parse_line(&mut state, &mut buffer, &mut kinds);
            }
        }
    }));
    if coloured.is_err() {
        log::warn!("no colours for {}: its grammar failed", grammar.name);
    }
    spans
}
