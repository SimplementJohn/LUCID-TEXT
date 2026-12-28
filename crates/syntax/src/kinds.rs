//! From the scopes of a grammar to the few kinds a theme has colours for.

use std::collections::HashMap;
use std::ops::Range;
use std::sync::LazyLock;

use syntect::parsing::Scope;

/// What a piece of text is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Comment,
    String,
    Number,
    Constant,
    Keyword,
    Function,
    Type,
    Operator,
    Tag,
    Attribute,
    Heading,
    Strong,
    Emphasis,
    Link,
    Code,
    Quote,
}

/// A coloured piece of one line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    /// Bytes in the line.
    pub range: Range<usize>,
    pub kind: Kind,
}

#[derive(Clone, Copy)]
enum Rule {
    Is(Kind),
    /// Nothing outside of this scope counts: code inside of a string is not a string.
    Plain,
}

/// The longest prefix wins.
static RULES: LazyLock<Vec<(Scope, Rule)>> = LazyLock::new(|| {
    use Kind::*;
    let is = Rule::Is;
    [
        ("comment", is(Comment)),
        ("string", is(String)),
        ("string.other.link", is(Link)),
        ("constant", is(Constant)),
        ("constant.numeric", is(Number)),
        ("keyword", is(Keyword)),
        ("keyword.operator", is(Operator)),
        ("keyword.operator.word", is(Keyword)),
        ("storage", is(Keyword)),
        ("variable.language", is(Constant)),
        ("variable.function", is(Function)),
        ("variable.annotation", is(Attribute)),
        ("entity.name", is(Type)),
        ("entity.name.function", is(Function)),
        ("entity.name.constant", is(Constant)),
        ("entity.name.tag", is(Tag)),
        ("entity.name.section", is(Heading)),
        ("entity.name.label", is(Constant)),
        ("entity.other.inherited-class", is(Type)),
        ("entity.other.attribute-name", is(Attribute)),
        ("support.function", is(Function)),
        ("support.macro", is(Function)),
        ("support.type", is(Type)),
        ("support.type.property-name", is(Attribute)),
        ("support.class", is(Type)),
        ("support.constant", is(Constant)),
        ("punctuation.definition.list_item", is(Operator)),
        ("markup.list.numbered.bullet", is(Operator)),
        ("markup.heading", is(Heading)),
        ("markup.bold", is(Strong)),
        ("markup.italic", is(Emphasis)),
        ("markup.underline.link", is(Link)),
        ("markup.raw", is(Code)),
        ("markup.quote", is(Quote)),
        ("markup.inserted", is(String)),
        ("markup.deleted", is(Tag)),
        ("markup.changed", is(Number)),
        ("source", Rule::Plain),
        ("text", Rule::Plain),
        ("meta.interpolation", Rule::Plain),
        ("meta.template.expression", Rule::Plain),
    ]
    .into_iter()
    .filter_map(|(scope, rule)| Some((Scope::new(scope).ok()?, rule)))
    .collect()
});

static MAPPING_KEY: LazyLock<Option<Scope>> = LazyLock::new(|| Scope::new("meta.mapping.key").ok());

/// Remembers what each scope means, there are only some hundreds in a file.
#[derive(Default)]
pub(crate) struct Kinds(HashMap<Scope, Option<Rule>>);

impl Kinds {
    /// The innermost scope that means something decides.
    pub fn of(&mut self, stack: &[Scope]) -> Option<Kind> {
        for (depth, scope) in stack.iter().enumerate().rev() {
            match self.rule(*scope) {
                None => {}
                Some(Rule::Plain) => return None,
                // The keys of JSON are strings, but read better as names.
                Some(Rule::Is(Kind::String))
                    if stack[..depth]
                        .last()
                        .is_some_and(|below| MAPPING_KEY.is_some_and(|key| key.is_prefix_of(*below))) =>
                {
                    return Some(Kind::Tag);
                }
                Some(Rule::Is(kind)) => return Some(kind),
            }
        }
        None
    }

    fn rule(&mut self, scope: Scope) -> Option<Rule> {
        *self.0.entry(scope).or_insert_with(|| {
            RULES
                .iter()
                .filter(|(prefix, _)| prefix.is_prefix_of(scope))
                .max_by_key(|(prefix, _)| prefix.len())
                .map(|(_, rule)| *rule)
        })
    }
}
