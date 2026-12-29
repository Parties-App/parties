//! How deep the tables and lists of a TOML file lie in each other, found
//! before anything is built of it.
//!
//! What `toml` builds is a tree, and building, reading and dropping it call
//! themselves for every level. `toml` limits the brackets in each other and
//! the parts of one dotted key to 80 each, and not both together:
//! `a={b.b.b={b.b.b=...` has a level for every dot of every bracket. A few
//! hundred bytes in a package could end the program that way.
//!
//! This goes through the events `toml` builds from, made by the same lexer
//! and the same rules, and keeps nothing but where it is.

use toml_parser::parser::{EventReceiver, parse_document};
use toml_parser::{ErrorSink, ParseError, Source, Span};

use super::section::ManifestError;
use crate::limits::MAX_MANIFEST_DEPTH;

/// Levels a part of a header adds: `[a.b]` may be a table in the last of a
/// list of tables, `[[a]]`.
const LEVELS_OF_A_HEADER: usize = 2;

/// Refuses a file whose brackets do not match, or whose tables and lists lie
/// deeper in each other than [`MAX_MANIFEST_DEPTH`].
pub(super) fn check(source: &str) -> Result<(), ManifestError> {
    let tokens = Source::new(source).lex().into_vec();
    let mut depth = Depth::default();
    let mut mistake: Option<ParseError> = None;
    parse_document(&tokens, &mut depth, &mut mistake);
    if let Some(at) = depth.too_deep {
        let line = ManifestError::line(source, at);
        return Err(ManifestError::TooDeep { line });
    }
    // With a mistake in it, what is built could differ from what was
    // measured.
    match mistake {
        Some(mistake) => {
            let at = mistake.unexpected().map_or(0, |span| span.start());
            Err(ManifestError::syntax(source, at, mistake.description()))
        }
        None => Ok(()),
    }
}

#[derive(Default)]
struct Depth {
    /// The level of the table the last header opened.
    table: usize,
    in_header: bool,
    /// The levels of the open brackets.
    brackets: Vec<usize>,
    /// The level of what is read now.
    here: usize,
    /// Where it was too deep first.
    too_deep: Option<usize>,
}

impl Depth {
    fn deeper(&mut self, levels: usize, span: Span) {
        self.here += levels;
        if self.here > MAX_MANIFEST_DEPTH {
            self.too_deep.get_or_insert(span.start());
        }
    }

    fn header(&mut self, span: Span) {
        self.in_header = true;
        self.here = 0;
        self.deeper(LEVELS_OF_A_HEADER, span);
    }

    fn header_end(&mut self) {
        self.in_header = false;
        self.table = self.here;
    }

    fn open(&mut self, span: Span) -> bool {
        self.deeper(1, span);
        self.brackets.push(self.here);
        // Nothing below is of interest, and the parser need not go there.
        self.too_deep.is_none()
    }

    fn close(&mut self) {
        self.brackets.pop();
        self.back();
    }

    /// Back to the level a key or a value starts at.
    fn back(&mut self) {
        self.here = self.brackets.last().copied().unwrap_or(self.table);
    }
}

impl EventReceiver for Depth {
    fn std_table_open(&mut self, span: Span, _: &mut dyn ErrorSink) {
        self.header(span);
    }

    fn std_table_close(&mut self, _: Span, _: &mut dyn ErrorSink) {
        self.header_end();
    }

    fn array_table_open(&mut self, span: Span, _: &mut dyn ErrorSink) {
        self.header(span);
    }

    fn array_table_close(&mut self, _: Span, _: &mut dyn ErrorSink) {
        self.header_end();
    }

    fn inline_table_open(&mut self, span: Span, _: &mut dyn ErrorSink) -> bool {
        self.open(span)
    }

    fn inline_table_close(&mut self, _: Span, _: &mut dyn ErrorSink) {
        self.close();
    }

    fn array_open(&mut self, span: Span, _: &mut dyn ErrorSink) -> bool {
        self.open(span)
    }

    fn array_close(&mut self, _: Span, _: &mut dyn ErrorSink) {
        self.close();
    }

    fn key_sep(&mut self, span: Span, _: &mut dyn ErrorSink) {
        let levels = if self.in_header {
            LEVELS_OF_A_HEADER
        } else {
            1
        };
        self.deeper(levels, span);
    }

    fn value_sep(&mut self, _: Span, _: &mut dyn ErrorSink) {
        self.back();
    }

    fn newline(&mut self, _: Span, _: &mut dyn ErrorSink) {
        // In brackets a line may end anywhere, also behind a dotted key.
        if self.brackets.is_empty() {
            self.back();
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::collection::vec;
    use proptest::prelude::*;
    use proptest::sample::select;
    use toml::{Table, Value};

    use super::*;

    /// How many tables and lists lie in each other, as `toml` built them.
    fn built(value: &Value) -> usize {
        match value {
            Value::Table(table) => 1 + table.values().map(built).max().unwrap_or(0),
            Value::Array(values) => 1 + values.iter().map(built).max().unwrap_or(0),
            _ => 0,
        }
    }

    fn key() -> impl Strategy<Value = String> {
        let part = select(&["a", "b", "\"c.d\"", "'{['"][..]);
        vec(part, 1..5).prop_map(|parts| parts.join(" . "))
    }

    fn value() -> impl Strategy<Value = String> {
        let leaf = select(&["1", "1.5", "\"a.b.{[\"", "[]", "{}", "'''\n[a.b]\n'''"][..]);
        leaf.prop_map(str::to_owned)
            .prop_recursive(6, 24, 3, |inner| {
                let list = vec(inner.clone(), 1..3)
                    .prop_map(|values| format!("[{} , ]", values.join("\n,")));
                let pair = (key(), inner).prop_map(|(key, value)| format!("{key} = {value}"));
                let table = vec(pair, 1..3).prop_map(|pairs| format!("{{{}}}", pairs.join(" , ")));
                prop_oneof![list, table]
            })
    }

    fn line() -> impl Strategy<Value = String> {
        prop_oneof![
            key().prop_map(|key| format!("[{key}] # a.b.c")),
            key().prop_map(|key| format!("[[ {key} ]]")),
            (key(), value()).prop_map(|(key, value)| format!("{key} = {value}")),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2000))]

        /// What is let through is never deeper than it was measured to be.
        #[test]
        fn nothing_is_built_deeper_than_measured(lines in vec(line(), 1..6)) {
            let source = lines.join("\n");
            if check(&source).is_ok()
                && let Ok(table) = source.parse::<Table>()
            {
                // The file itself is a table around all others.
                let levels = built(&Value::Table(table)) - 1;
                prop_assert!(levels <= MAX_MANIFEST_DEPTH, "{} levels", levels);
            }
        }
    }
}
