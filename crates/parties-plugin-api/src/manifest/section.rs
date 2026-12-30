//! A table of the manifest while it is read: what was asked for is taken out,
//! and what is left in the end is unknown.

use parties_proto::text::TextError;
use toml::{Table, Value};

use crate::limits::{MAX_MANIFEST_DEPTH, MAX_MANIFEST_LEN};
use crate::line::LineError;
use crate::shown::shown;
use crate::{ApiVersion, NetworkRuleError};

/// Why `plugin.toml` is refused.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum ManifestError {
    /// It is not UTF-8.
    #[error("it is not UTF-8")]
    NotText,
    /// It is longer than allowed.
    #[error("it has more than {MAX_MANIFEST_LEN} bytes")]
    TooLong,
    /// It is no TOML.
    #[error("line {line} is no TOML: {error}")]
    Syntax {
        /// The line of the mistake, counted from 1.
        line: usize,
        /// What the parser says.
        error: String,
    },
    /// Its tables and lists lie too deep in each other.
    #[error("at line {line} more than {MAX_MANIFEST_DEPTH} tables and lists lie in each other")]
    TooDeep {
        /// The line, counted from 1.
        line: usize,
    },
    /// A key breaks a rule.
    #[error("{key} {fault}")]
    Key {
        /// Where it is: `plugin.id`, or `setting[2].label` for the second of
        /// its kind.
        key: String,
        /// What is wrong with it.
        fault: Fault,
    },
}

/// What is wrong with a key of the manifest.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum Fault {
    /// The manifest has no such key.
    #[error("is not a key of the manifest")]
    Unknown,
    /// It has to be there.
    #[error("is missing")]
    Missing,
    /// Its value is of another kind.
    #[error("has to be {0}")]
    Kind(&'static str),
    /// Its number is out of its range.
    #[error("has to be from {least} to {most}")]
    Range {
        /// The least.
        least: u32,
        /// The most.
        most: u32,
    },
    /// Its text has too many characters.
    #[error("has more than {most} characters")]
    TooLong {
        /// How many it may have.
        most: usize,
    },
    /// It has too many entries.
    #[error("has more than {most} entries")]
    TooMany {
        /// How many it may have.
        most: usize,
    },
    /// It has too few entries.
    #[error("has fewer than {least} entries")]
    TooFew {
        /// How many it needs.
        least: usize,
    },
    /// Another one has the same value.
    #[error("is there twice")]
    Repeated,
    /// It breaks a rule of its own, in words.
    #[error("{0}")]
    Rule(&'static str),
    /// The plugin was built against an interface that is not known here.
    #[error("asks for version {api} of the interface, this program has {current}", current = ApiVersion::CURRENT)]
    Api {
        /// The version it asks for.
        api: ApiVersion,
    },
    /// An entry of `network` is none.
    #[error("has the entry \"{entry}\": {error}")]
    Network {
        /// The entry.
        entry: String,
        /// What is wrong with it.
        error: NetworkRuleError,
    },
    /// An entry of `network` is there twice, in one way of writing or in
    /// two.
    #[error("has the entry \"{entry}\" twice")]
    NetworkTwice {
        /// The entry, as it is kept.
        entry: String,
    },
    /// A text that is shown as it is breaks the rule for names.
    #[error("is no name: {0}")]
    Name(#[from] TextError),
    /// A text that is used as it is is more than one line of plain
    /// characters.
    #[error("is not allowed: {0}")]
    Line(#[from] LineError),
}

impl ManifestError {
    /// A mistake at the byte `at`.
    pub(super) fn syntax(source: &str, at: usize, error: &str) -> Self {
        Self::Syntax {
            line: Self::line(source, at),
            error: shown(error),
        }
    }

    /// The line of the byte `at`, counted from 1.
    pub(super) fn line(source: &str, at: usize) -> usize {
        let before = source.bytes().take(at);
        before.filter(|byte| *byte == b'\n').count() + 1
    }
}

pub(super) struct Section {
    /// The keys around it, with a dot behind them.
    path: String,
    table: Table,
    /// Unknown keys are left alone.
    lenient: bool,
}

impl Section {
    /// The whole file.
    pub(super) fn whole(table: Table) -> Self {
        Self {
            path: String::new(),
            table,
            lenient: false,
        }
    }

    pub(super) fn lenient(self) -> Self {
        Self {
            lenient: true,
            ..self
        }
    }

    pub(super) fn fault(&self, key: &str, fault: Fault) -> ManifestError {
        ManifestError::Key {
            key: format!("{}{key}", self.path),
            fault,
        }
    }

    pub(super) fn missing(&self, key: &str) -> ManifestError {
        self.fault(key, Fault::Missing)
    }

    /// The value of a key, if it is there.
    pub(super) fn get<T>(
        &mut self,
        key: &str,
        read: impl FnOnce(&Value) -> Result<T, Fault>,
    ) -> Result<Option<T>, ManifestError> {
        match self.table.remove(key) {
            Some(value) => match read(&value) {
                Ok(value) => Ok(Some(value)),
                Err(fault) => Err(self.fault(key, fault)),
            },
            None => Ok(None),
        }
    }

    /// The value of a key that has to be there.
    pub(super) fn need<T>(
        &mut self,
        key: &str,
        read: impl FnOnce(&Value) -> Result<T, Fault>,
    ) -> Result<T, ManifestError> {
        self.get(key, read)?.ok_or_else(|| self.missing(key))
    }

    /// A table inside, `[key]`.
    pub(super) fn table(&mut self, key: &str) -> Result<Option<Self>, ManifestError> {
        match self.table.remove(key) {
            Some(Value::Table(table)) => Ok(Some(self.inside(key, table))),
            Some(_) => Err(self.fault(key, Fault::Kind("a table"))),
            None => Ok(None),
        }
    }

    /// A list of tables, `[[key]]`, of at most `most`.
    pub(super) fn tables(&mut self, key: &str, most: usize) -> Result<Vec<Self>, ManifestError> {
        let values = match self.table.remove(key) {
            Some(Value::Array(values)) => values,
            Some(_) => return Err(self.fault(key, Fault::Kind("a list of tables"))),
            None => return Ok(Vec::new()),
        };
        if values.len() > most {
            return Err(self.fault(key, Fault::TooMany { most }));
        }
        let table = |(index, value)| match value {
            Value::Table(table) => Ok(self.inside(&format!("{key}[{}]", index + 1), table)),
            _ => Err(self.fault(key, Fault::Kind("a list of tables"))),
        };
        values.into_iter().enumerate().map(table).collect()
    }

    fn inside(&self, key: &str, table: Table) -> Self {
        Self {
            path: format!("{}{key}.", self.path),
            table,
            lenient: self.lenient,
        }
    }

    /// Everything known was asked for: what is left is not.
    pub(super) fn finish(self) -> Result<(), ManifestError> {
        match self.table.keys().next() {
            Some(key) if !self.lenient => Err(self.fault(&shown(key), Fault::Unknown)),
            _ => Ok(()),
        }
    }
}
