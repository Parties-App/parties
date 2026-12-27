//! The file with the licences of what others made: how the host hands it
//! over, and what is in it.
//!
//! ```text
//! { "own": "<the licence of the application>",
//!   "parts": [ { "name": "serde", "version": "1.0.0", "part_of": null,
//!                "licence": "MIT OR Apache-2.0", "authors": ["..."],
//!                "source": "https://...", "texts": [0, 4] } ],
//!   "texts": ["<a whole text>", "..."] }
//! ```
//!
//! `version`, `part_of` and `source` may be null or missing. `texts` of a
//! part are places in the list `texts`, from 0. One past its end is left out,
//! one that is named again too, and a text without a word. Everything else that is not as above, and everything beyond a bound
//! of [`limits`](super::limits), makes the whole file one that failed.

use std::collections::HashSet;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::sync::Arc;

use serde_json::{Map, Value};

use super::limits::{
    MAX_LICENCE_AUTHORS, MAX_LICENCE_AUTHORS_BYTES, MAX_LICENCE_BLOCKS, MAX_LICENCE_FILE_BYTES,
    MAX_LICENCE_LINE_BYTES, MAX_LICENCE_PARTS, MAX_LICENCE_TEXT_BYTES, MAX_LICENCE_TEXTS,
    MAX_TEXTS_OF_A_PART,
};
use crate::model::{LicenceBook, LicencePart, LicenceText};

/// Hands over the bytes of the file. It is called on a thread that may
/// wait, once for each time the file is to be read.
pub type ReadLicences = Arc<dyn Fn() -> io::Result<Vec<u8>> + Send + Sync>;

/// Why there are no licences to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LicencesError {
    /// The host could not hand the file over.
    NotRead,
    /// It is longer than [`MAX_LICENCE_FILE_BYTES`].
    TooLong,
    /// It is no JSON, or only the beginning of some.
    NotJson,
    /// Something in it is missing or of another kind than it has to be.
    OtherShape,
    /// It has more of something than one of the bounds allows.
    TooMuch,
}

/// The bytes of the file at `path`, for a host whose package has it as a
/// file: as many as [`read_from`] takes.
///
/// # Errors
///
/// What the system says of a file that cannot be read.
pub fn read_file(path: &Path) -> io::Result<Vec<u8>> {
    read_from(File::open(path)?)
}

/// The bytes of the open file `file`: of one that is too long only as much as
/// shows that it is.
///
/// # Errors
///
/// What the system says of a file that cannot be read.
pub fn read_from(file: impl Read) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    let most = MAX_LICENCE_FILE_BYTES as u64 + 1;
    file.take(most).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// What `read` hands over. It waits for the file.
pub(super) fn read(read: &ReadLicences) -> Result<LicenceBook, LicencesError> {
    parse(&read().map_err(|_| LicencesError::NotRead)?)
}

/// What the file says that consists of `bytes`.
///
/// # Errors
///
/// [`LicencesError`], for a file that is not what the module describes.
pub fn parse(bytes: &[u8]) -> Result<LicenceBook, LicencesError> {
    if bytes.len() > MAX_LICENCE_FILE_BYTES {
        return Err(LicencesError::TooLong);
    }
    let file: Value = serde_json::from_slice(bytes).map_err(|_| LicencesError::NotJson)?;
    let Value::Object(mut file) = file else {
        return Err(LicencesError::OtherShape);
    };
    let own = whole_text(file.remove("own"))?;
    if !own.has_words() {
        return Err(LicencesError::OtherShape);
    }
    let texts = each(list(&mut file, "texts", MAX_LICENCE_TEXTS)?, |value| {
        whole_text(Some(value))
    })?;
    let parts = each(list(&mut file, "parts", MAX_LICENCE_PARTS)?, |value| {
        part(value, &texts)
    })?;
    Ok(LicenceBook { own, parts })
}

/// One entry, with those of `texts` it names.
fn part(value: Value, texts: &[Arc<LicenceText>]) -> Result<LicencePart, LicencesError> {
    let Value::Object(mut part) = value else {
        return Err(LicencesError::OtherShape);
    };
    let places = list(&mut part, "texts", MAX_TEXTS_OF_A_PART)?;
    let places = each(places, |place| {
        place.as_u64().ok_or(LicencesError::OtherShape)
    })?;
    let mut seen = HashSet::new();
    let named = places
        .into_iter()
        .filter(|place| seen.insert(*place))
        .filter_map(|place| texts.get(usize::try_from(place).ok()?))
        .filter(|text| text.has_words());
    let authors = list(&mut part, "authors", MAX_LICENCE_AUTHORS)?;
    let part = LicencePart {
        name: line(part.remove("name"))?,
        version: line_if_any(part.remove("version"))?,
        part_of: line_if_any(part.remove("part_of"))?,
        licence: line(part.remove("licence"))?,
        authors: each(authors, |author| line(Some(author)))?,
        source: line_if_any(part.remove("source"))?,
        texts: named.cloned().collect(),
    };
    let blocks: usize = part.texts.iter().map(|text| text.blocks.len()).sum();
    let is_too_much =
        blocks > MAX_LICENCE_BLOCKS || part.all_authors().len() > MAX_LICENCE_AUTHORS_BYTES;
    if is_too_much {
        return Err(LicencesError::TooMuch);
    }
    Ok(part)
}

fn each<T>(
    values: Vec<Value>,
    of: impl FnMut(Value) -> Result<T, LicencesError>,
) -> Result<Vec<T>, LicencesError> {
    values.into_iter().map(of).collect()
}

/// The list called `name`, of at most `most`.
fn list(
    object: &mut Map<String, Value>,
    name: &str,
    most: usize,
) -> Result<Vec<Value>, LicencesError> {
    match object.remove(name) {
        Some(Value::Array(values)) if values.len() <= most => Ok(values),
        Some(Value::Array(_)) => Err(LicencesError::TooMuch),
        _ => Err(LicencesError::OtherShape),
    }
}

fn text(value: Option<Value>) -> Result<String, LicencesError> {
    match value {
        Some(Value::String(text)) => Ok(text),
        _ => Err(LicencesError::OtherShape),
    }
}

/// A whole text, which is set here: that takes too long for the thread of
/// the window.
fn whole_text(value: Option<Value>) -> Result<Arc<LicenceText>, LicencesError> {
    let text = text(value)?;
    if text.len() > MAX_LICENCE_TEXT_BYTES {
        return Err(LicencesError::TooMuch);
    }
    let text = LicenceText::of(&text);
    if text.blocks.len() > MAX_LICENCE_BLOCKS {
        return Err(LicencesError::TooMuch);
    }
    Ok(Arc::new(text))
}

/// What is no whole text: a name, a version, an address.
fn line(value: Option<Value>) -> Result<String, LicencesError> {
    let line = text(value)?;
    if line.len() > MAX_LICENCE_LINE_BYTES {
        return Err(LicencesError::TooMuch);
    }
    Ok(line)
}

fn line_if_any(value: Option<Value>) -> Result<Option<String>, LicencesError> {
    match value {
        None | Some(Value::Null) => Ok(None),
        value => line(value).map(Some),
    }
}

#[cfg(test)]
#[path = "licences_tests.rs"]
mod tests;
