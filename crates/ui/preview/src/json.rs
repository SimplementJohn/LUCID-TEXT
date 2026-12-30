//! A JSON text as rows and columns. Reading is forgiving: comments, commas too many, names without quotes, and several
//! values one after the other are all fine.

use std::collections::HashMap;
use std::ops::Range;

use ui_kit::{tr, tr_count};

/// Deeper than any real file. Reading goes down by calling itself.
const DEEPEST: usize = 128;
/// More would not be a table that somebody reads.
const MOST_COLUMNS: usize = 500;
/// Rows that decide how wide a column is.
const MEASURED: usize = 200;
/// Characters of a column.
const NARROWEST: usize = 5;
const WIDEST: usize = 42;
/// Characters of a cell. The rest is in the text.
const LONGEST: usize = 200;
/// An array of so many simple values is shown whole.
const FEW: usize = 6;

#[derive(Debug, PartialEq)]
pub struct Node {
    /// In the text.
    pub at: Range<usize>,
    value: Value,
}

#[derive(Debug, PartialEq)]
enum Value {
    Null,
    Bool,
    Number,
    Text,
    Array(Vec<Node>),
    /// The names as they are written, with their quotes.
    Object(Vec<(Range<usize>, Node)>),
}

#[derive(Debug)]
pub struct Json {
    text: String,
    root: Node,
}

/// The line, from 1, where the text stops being JSON.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Broken(pub usize);

/// From a value to one inside it.
#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Name(String),
    Item(usize),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Column {
    /// The names of an object.
    Names,
    Field(String),
    Item(usize),
    /// The whole value of the row.
    Value,
}

/// One value as a table.
#[derive(Debug, Default)]
pub struct Level {
    pub path: Vec<Step>,
    pub columns: Vec<Column>,
    /// In characters.
    pub widths: Vec<usize>,
    pub rows: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Null,
    Simple,
    /// Has a table of its own.
    Inside,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub text: String,
    pub kind: Kind,
}

impl Node {
    fn is_inside(&self) -> bool {
        matches!(self.value, Value::Array(_) | Value::Object(_))
    }
}

impl Json {
    pub fn read(text: String) -> Result<Self, Broken> {
        let mut reader = Reader { text: &text, at: 0 };
        let mut values = Vec::new();
        let read = loop {
            if let Err(broken) = reader.blank() {
                break Err(broken);
            }
            if reader.at == text.len() {
                break Ok(());
            }
            match reader.value(0) {
                Ok(value) => values.push(value),
                Err(broken) => break Err(broken),
            }
        };
        if read.is_err() {
            let before = &text.as_bytes()[..reader.at.min(text.len())];
            return Err(Broken(before.iter().filter(|byte| **byte == b'\n').count() + 1));
        }
        // One value in each line is a list too.
        let root = if values.len() == 1 {
            values.remove(0)
        } else {
            Node {
                at: 0..text.len(),
                value: Value::Array(values),
            }
        };
        Ok(Self { text, root })
    }

    /// Where the table starts: a file with one name for all of its rows starts with the rows.
    pub fn start(&self) -> Vec<Step> {
        match &self.root.value {
            Value::Object(fields) => match fields.as_slice() {
                [(name, node)] if node.is_inside() => vec![Step::Name(self.text[name.clone()].to_owned())],
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    fn step<'a>(&self, node: &'a Node, step: &Step) -> Option<&'a Node> {
        match (&node.value, step) {
            (Value::Array(items), Step::Item(index)) => items.get(*index),
            // The last one counts, as for every reader of JSON.
            (Value::Object(fields), Step::Name(name)) => fields
                .iter()
                .rev()
                .find(|(own, _)| self.text[own.clone()] == **name)
                .map(|(_, node)| node),
            _ => None,
        }
    }

    /// As far as the path goes in this text.
    fn follow(&self, path: &[Step]) -> (&Node, usize) {
        let mut node = &self.root;
        for (count, step) in path.iter().enumerate() {
            match self.step(node, step).filter(|next| next.is_inside()) {
                Some(next) => node = next,
                None => return (node, count),
            }
        }
        (node, path.len())
    }

    pub fn level(&self, path: &[Step]) -> Level {
        let (node, known) = self.follow(path);
        let (rows, mut columns) = match &node.value {
            Value::Array(items) => (items.len(), self.columns(items.iter())),
            Value::Object(fields) => {
                let is_table = fields.len() > 1 && fields.iter().all(|(_, node)| node.is_inside());
                let mut columns = vec![Column::Names];
                if is_table {
                    columns.extend(self.columns(fields.iter().map(|(_, node)| node)));
                } else {
                    columns.push(Column::Value);
                }
                (fields.len(), columns)
            }
            _ => (1, vec![Column::Value]),
        };
        columns.truncate(MOST_COLUMNS);
        let mut level = Level {
            path: path[..known].to_vec(),
            widths: Vec::new(),
            columns,
            rows,
        };
        level.widths = (0..level.columns.len())
            .map(|column| {
                let cells = (0..rows.min(MEASURED)).filter_map(|row| self.cell(&level, row, column));
                let widest = cells.map(|cell| {
                    // Two more for the edges of the button around it.
                    room(&cell.text) + if cell.kind == Kind::Inside { 2 } else { 0 }
                });
                let widest = widest.max().unwrap_or_default();
                let title = room(&title(&level.columns[column])) + 1;
                widest.max(title).clamp(NARROWEST, WIDEST)
            })
            .collect();
        level
    }

    /// All names that the rows have, in the order they are met.
    fn columns<'a>(&'a self, rows: impl Iterator<Item = &'a Node>) -> Vec<Column> {
        let (mut names, mut known) = (Vec::new(), HashMap::new());
        let (mut items, mut has_simple, mut is_empty) = (0, false, true);
        for row in rows {
            is_empty = false;
            match &row.value {
                Value::Object(fields) => {
                    for (name, _) in fields {
                        let name = &self.text[name.clone()];
                        if names.len() < MOST_COLUMNS && known.insert(name, ()).is_none() {
                            names.push(Column::Field(name.to_owned()));
                        }
                    }
                }
                Value::Array(inside) => items = items.max(inside.len()),
                _ => has_simple = true,
            }
        }
        // Many lists of many lengths say more as one cell each.
        names.extend((0..items.min(MOST_COLUMNS)).map(Column::Item));
        if has_simple || (names.is_empty() && !is_empty) {
            names.push(Column::Value);
        }
        names
    }

    fn row<'a>(&self, node: &'a Node, row: usize) -> Option<(Option<Range<usize>>, &'a Node)> {
        match &node.value {
            Value::Array(items) => Some((None, items.get(row)?)),
            Value::Object(fields) => fields.get(row).map(|(name, node)| (Some(name.clone()), node)),
            _ => (row == 0).then_some((None, node)),
        }
    }

    fn find(&self, level: &Level, row: usize, column: usize) -> Option<(Vec<Step>, &Node)> {
        let (table, _) = self.follow(&level.path);
        let (name, node) = self.row(table, row)?;
        let mut path = level.path.clone();
        if let Some(name) = name {
            path.push(Step::Name(self.text[name].to_owned()));
        } else if matches!(table.value, Value::Array(_)) {
            path.push(Step::Item(row));
        }
        let step = match level.columns.get(column)? {
            Column::Names => return Some((path, node)),
            Column::Value => {
                // The rows that have columns of their own are there already.
                let has_columns = node.is_inside() && level.columns.len() > 1 && level.columns[0] != Column::Names;
                return (!has_columns).then_some((path, node));
            }
            Column::Field(name) => Step::Name(name.clone()),
            Column::Item(index) => Step::Item(*index),
        };
        let node = self.step(node, &step)?;
        path.push(step);
        Some((path, node))
    }

    /// `None`: this row has no such field.
    pub fn cell(&self, level: &Level, row: usize, column: usize) -> Option<Shown> {
        if level.columns.get(column) == Some(&Column::Names) {
            let (name, _) = self.row(self.follow(&level.path).0, row)?;
            return Some(Shown {
                text: plain(&self.text[name?]),
                kind: Kind::Simple,
            });
        }
        let (_, node) = self.find(level, row, column)?;
        let (kind, text) = match &node.value {
            Value::Null => (Kind::Null, "null".into()),
            Value::Array(items) => {
                let is_short = items.len() <= FEW && items.iter().all(|item| !item.is_inside());
                let text = if is_short {
                    let items: Vec<_> = items.iter().map(|item| plain(&self.text[item.at.clone()])).collect();
                    format!("[{}]", items.join(", "))
                } else {
                    format!(
                        "{} {}",
                        items.len(),
                        tr_count(items.len(), "élément|éléments", "item|items")
                    )
                };
                (Kind::Inside, text)
            }
            Value::Object(fields) => {
                let word = tr_count(fields.len(), "champ|champs", "field|fields");
                (Kind::Inside, format!("{} {word}", fields.len()))
            }
            Value::Bool | Value::Number | Value::Text => (Kind::Simple, plain(&self.text[node.at.clone()])),
        };
        Some(Shown { text, kind })
    }

    /// The value as it is written, with all that is inside.
    pub fn written(&self, level: &Level, row: usize, column: usize) -> Option<&str> {
        let (_, node) = self.find(level, row, column)?;
        self.text.get(node.at.clone())
    }

    /// Where the value is in the text, and the way to its own table if it has one.
    pub fn target(&self, level: &Level, row: usize, column: usize) -> Option<(usize, Option<Vec<Step>>)> {
        let (path, node) = self.find(level, row, column)?;
        Some((node.at.start, node.is_inside().then_some(path)))
    }
}

/// In letters of ours: those of Korean and its neighbours are twice as wide.
fn room(text: &str) -> usize {
    let wide =
        |letter: char| ('\u{1100}'..='\u{ffdc}').contains(&letter) && !('\u{11a8}'..='\u{2e7f}').contains(&letter);
    text.chars().map(|letter| if wide(letter) { 2 } else { 1 }).sum()
}

pub fn title(column: &Column) -> String {
    match column {
        Column::Names => tr("nom", "name").into(),
        Column::Field(name) => plain(name),
        Column::Item(index) => (index + 1).to_string(),
        Column::Value => tr("valeur", "value").into(),
    }
}

/// In one line, without quotes and without marks for letters.
pub fn plain(written: &str) -> String {
    let quote = written.chars().next().filter(|first| matches!(first, '"' | '\''));
    let inside = match quote {
        Some(quote) => written[1..].strip_suffix(quote).unwrap_or(&written[1..]),
        None => written,
    };
    let mut text = String::new();
    let mut letters = inside.chars();
    for _ in 0..LONGEST {
        let Some(letter) = letters.next() else { return text };
        let letter = match letter {
            '\\' if quote.is_some() => match letters.next() {
                Some('u') => unicode(&mut letters),
                Some('n' | 'r' | 't' | 'b' | 'f') | None => ' ',
                Some(other) => other,
            },
            letter => letter,
        };
        text.push(if letter.is_control() { ' ' } else { letter });
    }
    if letters.next().is_some() {
        text.push('…');
    }
    text
}

fn unicode(letters: &mut std::str::Chars) -> char {
    let four = |letters: &mut std::str::Chars| {
        let digits = letters.as_str().get(..4)?;
        let code = u32::from_str_radix(digits, 16).ok()?;
        *letters = letters.as_str()[4..].chars();
        Some(code)
    };
    let Some(first) = four(letters) else {
        return char::REPLACEMENT_CHARACTER;
    };
    // Two halves for what is beyond the first 65,536.
    if (0xd800..0xdc00).contains(&first) && letters.as_str().starts_with("\\u") {
        let mut after = letters.as_str()[2..].chars();
        if let Some(second) = four(&mut after).filter(|second| (0xdc00..0xe000).contains(second)) {
            *letters = after;
            let code = 0x10000 + ((first - 0xd800) << 10) + (second - 0xdc00);
            return char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER);
        }
    }
    char::from_u32(first).unwrap_or(char::REPLACEMENT_CHARACTER)
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

struct Stop;

impl Reader<'_> {
    fn next(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    /// Spaces and comments.
    fn blank(&mut self) -> Result<(), Stop> {
        loop {
            let rest = &self.text[self.at..];
            let after = rest.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
            self.at += rest.len() - after.len();
            if after.starts_with("//") {
                self.at += after.find('\n').unwrap_or(after.len());
            } else if after.starts_with("/*") {
                self.at += after.find("*/").ok_or(Stop)? + 2;
            } else {
                return Ok(());
            }
        }
    }

    fn quoted(&mut self, quote: u8) -> Result<Range<usize>, Stop> {
        let start = self.at;
        let bytes = self.text.as_bytes();
        let mut at = start + 1;
        loop {
            match bytes.get(at) {
                Some(b'\\') => at += 2,
                Some(byte) if *byte == quote => break,
                // A quote that is missing would take the rest of the file.
                Some(b'\n') | None => return Err(Stop),
                Some(_) => at += 1,
            }
        }
        self.at = at + 1;
        Ok(start..self.at)
    }

    fn word(&mut self) -> Range<usize> {
        let rest = &self.text[self.at..];
        let ends = |c: char| c.is_whitespace() || matches!(c, ',' | ':' | '[' | ']' | '{' | '}' | '"' | '\'' | '/');
        let start = self.at;
        self.at += rest.find(ends).unwrap_or(rest.len());
        start..self.at
    }

    fn value(&mut self, depth: usize) -> Result<Node, Stop> {
        if depth > DEEPEST {
            return Err(Stop);
        }
        let start = self.at;
        let value = match self.next().ok_or(Stop)? {
            quote @ (b'"' | b'\'') => {
                self.quoted(quote)?;
                Value::Text
            }
            b'[' => {
                let mut items = Vec::new();
                self.list(b']', |reader| {
                    items.push(reader.value(depth + 1)?);
                    Ok(())
                })?;
                items.shrink_to_fit();
                Value::Array(items)
            }
            b'{' => {
                let mut fields = Vec::new();
                self.list(b'}', |reader| {
                    let name = match reader.next() {
                        Some(quote @ (b'"' | b'\'')) => reader.quoted(quote)?,
                        _ => reader.word(),
                    };
                    reader.blank()?;
                    if name.is_empty() || reader.next() != Some(b':') {
                        return Err(Stop);
                    }
                    reader.at += 1;
                    reader.blank()?;
                    fields.push((name, reader.value(depth + 1)?));
                    Ok(())
                })?;
                fields.shrink_to_fit();
                Value::Object(fields)
            }
            _ => {
                let word = self.word();
                match &self.text[word] {
                    "null" => Value::Null,
                    "true" | "false" => Value::Bool,
                    word if is_number(word) => Value::Number,
                    _ => {
                        self.at = start;
                        return Err(Stop);
                    }
                }
            }
        };
        Ok(Node {
            at: start..self.at,
            value,
        })
    }

    /// From the bracket that opens to the one that closes.
    fn list(&mut self, close: u8, mut one: impl FnMut(&mut Self) -> Result<(), Stop>) -> Result<(), Stop> {
        self.at += 1;
        loop {
            self.blank()?;
            if self.next() == Some(close) {
                break;
            }
            one(self)?;
            self.blank()?;
            match self.next() {
                Some(b',') => self.at += 1,
                Some(byte) if byte == close => break,
                _ => return Err(Stop),
            }
        }
        self.at += 1;
        Ok(())
    }
}

fn is_number(word: &str) -> bool {
    let digits = word.trim_start_matches(['-', '+']);
    matches!(digits, "NaN" | "Infinity")
        || digits.starts_with("0x")
        || (digits.starts_with(|c: char| c.is_ascii_digit() || c == '.') && digits.parse::<f64>().is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cells(text: &str, path: &[Step]) -> Vec<Vec<String>> {
        let json = Json::read(text.into()).unwrap();
        let level = json.level(path);
        let titles = level.columns.iter().map(title).collect();
        let rows = (0..level.rows).map(|row| {
            let cells = (0..level.columns.len()).map(|column| json.cell(&level, row, column));
            cells.map(|cell| cell.map_or("-".into(), |cell| cell.text)).collect()
        });
        std::iter::once(titles).chain(rows).collect()
    }

    #[test]
    fn rows_have_the_names_of_all() {
        let text = r#"[{"id": 1, "name": "Ada"}, {"id": 2.5e3, "ok": true, "no": null}]"#;
        let wanted = [
            ["id", "name", "ok", "no"],
            ["1", "Ada", "-", "-"],
            ["2.5e3", "-", "true", "null"],
        ];
        assert_eq!(cells(text, &[]), wanted);
    }

    #[test]
    fn an_object_has_a_row_for_each_name() {
        assert_eq!(
            cells(r#"{"a": 1, "b": [1, 2]}"#, &[])[1..],
            [["a", "1"], ["b", "[1, 2]"]]
        );
        // Objects that look alike are a table.
        let wanted = [["x", "1", "-"], ["y", "2", "3"]];
        let text = r#"{"x": {"n": 1}, "y": {"n": 2, "m": 3}}"#;
        assert_eq!(cells(text, &[])[1..], wanted);
    }

    #[test]
    fn a_table_is_inside_another() {
        let text = r#"{"users": [{"n": "a", "tags": [{"k": 1}]}, {"n": "b"}]}"#;
        let json = Json::read(text.into()).unwrap();
        let level = json.level(&json.start());
        assert_eq!(level.rows, 2);
        assert_eq!(json.cell(&level, 0, 1).unwrap().kind, Kind::Inside);
        let (at, path) = json.target(&level, 0, 1).unwrap();
        assert!(text[at..].starts_with("[{\"k\""));
        let inside = json.level(&path.unwrap());
        assert_eq!(json.cell(&inside, 0, 0).unwrap().text, "1");
        assert_eq!(json.target(&level, 1, 1), None);
        // What is not there any more: the table around it.
        let gone = json.level(&[Step::Name("\"users\"".into()), Step::Item(9)]);
        assert_eq!((gone.path.len(), gone.rows), (1, 2));
    }

    #[test]
    fn lists_and_simple_values_have_columns_too() {
        assert_eq!(cells("[[1, 2], [3]]", &[])[1..], [["1", "2"], ["3", "-"]]);
        assert_eq!(cells("[1, \"b\"]", &[])[1..], [["1"], ["b"]]);
        assert_eq!(cells("[{\"a\": 1}, 5]", &[])[1..], [["1", "-"], ["-", "5"]]);
        assert_eq!(cells("7", &[])[1..], [["7"]]);
        assert_eq!(cells("[]", &[]), [Vec::<String>::new()]);
        assert_eq!(cells("", &[]), [Vec::<String>::new()]);
        assert_eq!(cells("[{}, {}]", &[]).len(), 3);
    }

    #[test]
    fn reads_what_people_write() {
        let text = "\u{feff}// one\n{a: 'x', /* two */ \"b\": .5,}\n";
        assert_eq!(cells(text, &[])[1..], [["a", "x"], ["b", ".5"]]);
        assert_eq!(cells("{\"a\":1}\n{\"a\":2}\n", &[])[1..], [["1"], ["2"]]);
    }

    #[test]
    fn says_where_it_breaks() {
        let line = |text: &str| Json::read(text.into()).unwrap_err();
        assert_eq!(line("[\n1,\nhello\n]"), Broken(3));
        assert_eq!(line("{\"a\" 1}"), Broken(1));
        assert_eq!(line("[1, 2"), Broken(1));
        assert_eq!(line("{\"a\": \"no end\n}"), Broken(1));
        assert_eq!(line("[1]]"), Broken(1));
        assert_eq!(line("\"a\\"), Broken(1));
        // Too deep, and no crash.
        line(&"[".repeat(1_000_000));
    }

    #[test]
    fn letters_are_read() {
        assert_eq!(plain(r#""a\"b\\c\nd""#), "a\"b\\c d");
        assert_eq!(plain(r#""\u00e9 \ud83d\ude00 \ud83d x""#), "é 😀 \u{fffd} x");
        assert_eq!(plain(r#""\u00é""#).chars().next(), Some('\u{fffd}'));
        assert_eq!(plain(&"é".repeat(300)).chars().count(), LONGEST + 1);
    }
}
