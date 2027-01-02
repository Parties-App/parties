//! `LICENSES.txt` of a plugin, which its package has to have: what of other
//! people is compiled into its parts (docs/architecture/21-plugins.md,
//! section 3).
//!
//! It is written for whoever makes a plugin, in this repository or outside of
//! it. So Parties is among the others here, when something of it is in there.

use std::path::Path;

use super::collect::{self, Kind, Part};
use super::graph::{self, Linked};
use super::{Toolchain, notices};
use crate::{ReleaseError, source_root};

/// A part of a plugin, as cargo built it.
#[derive(Clone, Copy, Debug)]
pub struct Built<'a> {
    /// The root of the workspace it is in.
    pub workspace: &'a Path,
    /// The name of its package.
    pub package: &'a str,
    /// What it was built for.
    pub target: &'a str,
}

/// Makes the text for the plugin that calls itself `name`.
///
/// # Errors
///
/// A [`ReleaseError`]; one that names the crate whose licence has no text.
pub fn licences(name: &str, built: &[Built<'_>]) -> Result<String, ReleaseError> {
    let Some(first) = built.first() else {
        return Err(ReleaseError::refused("the plugin has no part"));
    };
    let root = source_root()?;
    let of_parties = ["crates", "plugins"].map(|folder| root.join(folder));
    let mut everything = Linked::default();
    for part in built {
        // What its author has beside it is the author's own.
        let mut ours = of_parties.to_vec();
        ours.push(part.workspace.to_owned());
        let linked = graph::read(part.workspace, &ours, &[part.package], part.target)?;
        everything.add(linked);
    }
    let mut beside = Vec::new();
    let mut folders = everything.crates.values().map(|one| &one.folder);
    if folders.any(|folder| of_parties.iter().any(|ours| folder.starts_with(ours))) {
        beside.push(parties(&root.join("LICENSE"))?);
    }
    if built.iter().any(|part| part.target.contains("-wasi")) {
        beside.push(the_c_library());
    }
    let toolchain = Toolchain::of(first.workspace)?;
    let parts = collect::parts(&everything, &toolchain, &beside)?;
    let heading = format!(
        "WHAT OF OTHER PEOPLE IS IN THE PLUGIN {name}\n\n\
         Where a licence below offers a choice, the work is used under a\n\
         permissive one.\n"
    );
    Ok(notices::write_under(&heading, &parts))
}

fn beside(name: &str, licence: &str, url: &str, text: String) -> Part {
    Part {
        kind: Kind::Beside { purl: None },
        name: name.to_owned(),
        version: None,
        licence: licence.to_owned(),
        authors: Vec::new(),
        url: Some(url.to_owned()),
        texts: vec![text],
    }
}

fn parties(licence: &Path) -> Result<Part, ReleaseError> {
    let text = collect::read_text(licence)?;
    let url = "https://parties.app/";
    Ok(beside(
        "Parties (what plugins are written with)",
        "MIT",
        url,
        text,
    ))
}

/// The library of the target with WASI. Nothing in the toolchain names its
/// licences.
fn the_c_library() -> Part {
    beside(
        "wasi-libc",
        "MIT AND BSD-2-Clause",
        "https://github.com/WebAssembly/wasi-libc",
        include_str!("../../licences/wasi-libc.txt").replace("\r\n", "\n"),
    )
}
