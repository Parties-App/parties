//! What `parties-fuzz` needs of the inside of this crate, and what makes
//! plugins for tests without a compiler.

use fluent_syntax::ast::Entry;
use fluent_syntax::parser;

use crate::archive::Writer;
use crate::component;
use crate::manifest::Capabilities;
use crate::package::PackageError;
use crate::place::{self, Place};
use crate::texts::{self, Named};
use crate::{ApiVersion, Manifest, Texts};

/// Checks one file of a package by the rules of its place.
///
/// # Errors
///
/// What [`Package::read`](crate::Package::read) says of such a file.
pub fn check_file(name: &str, contents: &[u8]) -> Result<(), PackageError> {
    let place = Place::of(name).ok_or_else(|| PackageError::Place(name.to_owned()))?;
    let component = |file| move |error| PackageError::Component { file, error };
    match place {
        Place::Manifest => {
            let source = String::from_utf8_lossy(contents);
            Manifest::parse(&source)
                .map(drop)
                .map_err(PackageError::Manifest)
        }
        Place::Server => {
            let capabilities = Capabilities::default();
            component::check_server(contents, ApiVersion::CURRENT, &capabilities)
                .map_err(component(place::SERVER))
        }
        Place::Client => {
            component::check_client(contents, ApiVersion::CURRENT).map_err(component(place::CLIENT))
        }
        _ => {
            let named = Named::new("name", ["name", "summary"]);
            place::check(place, name, contents, &named)
        }
    }
}

/// Takes in a file of English texts as the reader of a face does, and names the
/// messages the parser finds in it that say something. `None`: it breaks a rule.
#[must_use]
pub fn texts(contents: &[u8]) -> Option<(Texts, Vec<String>)> {
    texts::check(contents, &Named::default(), true).ok()?;
    let source = core::str::from_utf8(contents).ok()?;
    let parsed = texts::messages(source).filter_map(|(_, piece)| parser::parse(piece).ok());
    let entries = parsed.flat_map(|parsed| parsed.body);
    let keys = entries.filter_map(|entry| match entry {
        Entry::Message(message) => message.value.is_some().then(|| message.id.name.to_owned()),
        _ => None,
    });
    let keys = keys.collect();
    let mut texts = Texts::default();
    texts.insert("en", source.to_owned());
    Some((texts, keys))
}

/// An archive of these files, whatever they are, each compressed if that
/// makes it smaller.
#[must_use]
pub fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = Writer::default();
    for (name, contents) in files {
        if writer.compress(name, contents).is_err() {
            writer.store(name, contents);
        }
    }
    writer.finish()
}

/// The least a reader of names takes for a component: an instance it imports
/// and functions it exports, without anything behind them.
///
/// # Panics
///
/// When the names are longer than 127 bytes together.
#[must_use]
pub fn component(import: &str, exports: &[&str]) -> Vec<u8> {
    let name = |name: &str| [&[0, short(name.len())], name.as_bytes()].concat();
    let section = |id: u8, contents: Vec<u8>| [vec![id, short(contents.len())], contents].concat();
    let exports = exports
        .iter()
        .map(|export| [&name(export)[..], &[1, 0, 0]].concat());
    let count = short(exports.len());
    [
        b"\0asm\x0d\0\x01\0".to_vec(),
        // A type of an instance with nothing in it, and an import of it.
        section(7, vec![1, 0x42, 0]),
        section(10, [&[1][..], &name(import), &[5, 0]].concat()),
        section(
            11,
            [vec![count], exports.collect::<Vec<_>>().concat()].concat(),
        ),
    ]
    .concat()
}

/// A length that takes one byte.
fn short(len: usize) -> u8 {
    u8::try_from(len)
        .ok()
        .filter(|len| *len < 128)
        .expect("a short name")
}
