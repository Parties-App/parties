//! `LICENSES.txt` of a plugin, which its package has to have: what of other
//! people is compiled into its parts (docs/architecture/21-plugins.md,
//! section 3).
//!
//! It is written for whoever makes a plugin, in this repository or outside of
//! it. So Parties is among the others here, when something of it is in there.
//!
//! A crate beside the plugin may be its author's own or a copy of somebody
//! else's. Where a crate lies does not say it, so one that names other authors
//! or another licence than the plugin is somebody else's, and so is one in
//! doubt: one that names nobody and has the text of a licence. What was taken for the author's own is said ([`Licences::own`]).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use super::collect::{self, Kind, Part};
use super::graph::{self, Crate, Id, Linked};
use super::{Toolchain, notices};
use crate::{ReleaseError, file, source_root};

/// What the part is built for that runs in the server.
pub const SERVER_TARGET: &str = "wasm32-wasip2";
/// What the part is built for that the clients get from it.
pub const CLIENT_TARGET: &str = "wasm32-unknown-unknown";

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

/// What [`licences`] makes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Licences {
    /// The text.
    pub text: String,
    /// The crates that were taken for the author's own, and are not in the
    /// text: each with its version.
    pub own: Vec<String>,
}

/// Makes the text for the plugin that calls itself `name` and lies in
/// `folder`.
///
/// # Errors
///
/// A [`ReleaseError`]; one that names the crate whose licence has no text.
pub fn licences(name: &str, folder: &Path, built: &[Built<'_>]) -> Result<Licences, ReleaseError> {
    let Some(first) = built.first() else {
        return Err(ReleaseError::refused("the plugin has no part"));
    };
    let root = source_root()?;
    let mut everything = Linked::default();
    for part in built {
        // Whose a crate is, is said below.
        let linked = graph::read(part.workspace, &[], &[part.package], part.target)?;
        everything.add(linked);
    }

    let parties = Owner {
        folders: in_full(&["crates", "plugins"].map(|folder| root.join(folder)))?,
        licences: BTreeSet::from(["MIT".to_owned()]),
        authors: BTreeSet::new(),
    };
    let parts: BTreeSet<&str> = built.iter().map(|part| part.package).collect();
    let is_part = |one: &Crate| one.source.is_none() && parts.contains(one.name.as_str());
    let workspaces = built.iter().map(|part| part.workspace.to_owned());
    let author = Owner::of(
        in_full(&workspaces.chain([folder.to_owned()]).collect::<Vec<_>>())?,
        everything.crates.values().filter(|one| is_part(one)),
    );
    let (mut own, mut others) = (Vec::new(), Vec::new());
    let mut has_parties = false;
    for (id, one) in &mut everything.crates {
        let is_of_parties = parties.has(one)?;
        has_parties |= is_of_parties;
        if is_part(one) || (!is_of_parties && author.has(one)?) {
            one.ours = true;
            own.push(shown(id));
        } else if is_of_parties {
            one.ours = true;
        } else if author.has_beside(one)? {
            others.push(shown(id));
        }
    }

    let mut beside = Vec::new();
    if has_parties {
        beside.push(the_sdk(&root.join("LICENSE"))?);
    }
    let targets: BTreeSet<_> = built.iter().map(|part| part.target).collect();
    beside.extend(targets.into_iter().filter_map(the_c_library));
    let toolchain = Toolchain::of(first.workspace)?;
    let parts = collect::parts(&everything, &toolchain, &beside);
    let parts = parts.map_err(|error| with_advice(error, &others))?;
    let heading = format!(
        "WHAT OF OTHER PEOPLE IS IN THE PLUGIN {name}\n\n\
         Where a licence below offers a choice, the work is used under a\n\
         permissive one.\n"
    );
    let text = notices::write_under(&heading, &parts);
    Ok(Licences { text, own })
}

fn shown((name, version): &Id) -> String {
    format!("{name} {version}")
}

/// The error is written for who makes Parties. This says what the author of a
/// plugin can do. What is missing may also be missing from a crate they wrote.
fn with_advice(error: ReleaseError, others: &[String]) -> ReleaseError {
    let ReleaseError::Refused(what) = error else {
        return error;
    };
    let mut said = format!(
        "{what}\nFor a plugin of your own, leave the source of Parties as it is and write \
         `package/LICENSES.txt` yourself, with the licences of everything that is compiled in. It is \
         then taken in place of this one"
    );
    if !others.is_empty() {
        let others = others.join(", ");
        said += &format!(
            "\nIn the folder of the plugin and taken for somebody else's, because the authors or \
             the licence are not those of the plugin: {others}. If you wrote it, give it the same \
             `authors` and `license` as the plugin"
        );
    }
    ReleaseError::refused(said)
}

/// Whose a crate is.
struct Owner {
    /// Where theirs lie.
    folders: Vec<PathBuf>,
    /// What they put them under.
    licences: BTreeSet<String>,
    /// What they call themselves.
    authors: BTreeSet<String>,
}

impl Owner {
    /// Whoever wrote these, which lie in `folders`.
    fn of<'a>(folders: Vec<PathBuf>, theirs: impl Iterator<Item = &'a Crate>) -> Self {
        let mut owner = Self {
            folders,
            licences: BTreeSet::new(),
            authors: BTreeSet::new(),
        };
        for one in theirs {
            owner.licences.extend(one.licence.clone());
            owner.authors.extend(one.authors.iter().cloned());
        }
        owner
    }

    /// Whether this crate lies where theirs do.
    fn has_beside(&self, one: &Crate) -> Result<bool, ReleaseError> {
        if one.source.is_some() {
            return Ok(false);
        }
        let folder = one.folder.canonicalize().map_err(file(&one.folder))?;
        Ok(self.folders.iter().any(|theirs| folder.starts_with(theirs)))
    }

    /// Whether it does, and nothing speaks against it that it is theirs.
    fn has(&self, one: &Crate) -> Result<bool, ReleaseError> {
        if !self.has_beside(one)? {
            return Ok(false);
        }
        let mut authors = one.authors.iter();
        let is_by_them = authors.all(|author| self.authors.contains(author));
        let licence = one.licence.as_ref();
        let is_under_theirs = licence.is_none_or(|licence| self.licences.contains(licence));
        if !is_by_them || !is_under_theirs {
            return Ok(false);
        }
        // Somebody else's may say whose it is in the text of its licence alone.
        let has_text =
            || Ok(one.has_licence_file || !collect::licence_files(&one.folder, "")?.is_empty());
        Ok(!one.authors.is_empty() || !has_text()?)
    }
}

/// These folders without links and steps back in their paths.
fn in_full(folders: &[PathBuf]) -> Result<Vec<PathBuf>, ReleaseError> {
    let folders = folders.iter();
    folders
        .map(|folder| folder.canonicalize().map_err(file(folder)))
        .collect()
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

fn the_sdk(licence: &Path) -> Result<Part, ReleaseError> {
    let text = collect::read_text(licence)?;
    let url = "https://parties.app/";
    Ok(beside(
        "Parties (what plugins are written with)",
        "MIT",
        url,
        text,
    ))
}

/// The C library in a part for `target`: one with WASI has it. Nothing in the
/// toolchain names its licences.
pub(super) fn the_c_library(target: &str) -> Option<Part> {
    target.contains("-wasi").then(|| {
        beside(
            "wasi-libc",
            "MIT AND BSD-2-Clause",
            "https://github.com/WebAssembly/wasi-libc",
            include_str!("../../licences/wasi-libc.txt").replace("\r\n", "\n"),
        )
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::TempDir;

    use super::*;

    #[test]
    fn who_writes_a_plugin_is_told_what_they_can_do() {
        let error = || ReleaseError::refused("one 1.0.0: no text of its licence");
        for (others, is_beside) in [(&[][..], false), (&["cards 0.1.0".to_owned()], true)] {
            let said = with_advice(error(), others).to_string();
            assert!(said.starts_with("one 1.0.0: no text of its licence\n"));
            assert!(
                said.contains("write `package/LICENSES.txt` yourself"),
                "{said}"
            );
            assert_eq!(said.contains("If you wrote it"), is_beside, "{said}");
        }
    }

    #[test]
    fn what_lies_with_the_plugin_is_the_authors_when_nothing_speaks_against_it() {
        let place = TempDir::new().expect("a folder");
        let plugin = place.path().join("plugin");
        let folder = |path: &str| {
            let folder = place.path().join(path);
            fs::create_dir_all(&folder).expect("a folder");
            folder
        };
        let (plain, beside) = (folder("plugin/rules"), folder("rules"));
        let with_text = folder("plugin/cards");
        fs::write(with_text.join("LICENSE"), "Mine.").expect("a file");
        let one = |folder: &Path, authors: &[&str], licence: Option<&str>| Crate {
            authors: authors.iter().map(|author| (*author).to_owned()).collect(),
            licence: licence.map(str::to_owned),
            folder: folder.to_owned(),
            ..Crate::default()
        };
        let part = one(&plugin, &["Olena"], Some("MIT"));
        let author = Owner::of(
            in_full(&[plugin]).expect("it is there"),
            [&part].into_iter(),
        );
        let is_own = |one: &Crate| author.has(one).expect("its folder is there");

        assert!(is_own(&part));
        assert!(is_own(&one(&plain, &["Olena"], None)));
        assert!(is_own(&one(&plain, &[], Some("MIT"))));
        assert!(is_own(&one(&with_text, &["Olena"], Some("MIT"))));

        assert!(!is_own(&one(&beside, &["Olena"], Some("MIT"))));
        assert!(!is_own(&one(&plain, &["Olena", "Taras"], Some("MIT"))));
        assert!(!is_own(&one(&plain, &["Olena"], Some("GPL-3.0-only"))));
        assert!(!is_own(&one(&with_text, &[], Some("MIT"))));
        assert!(!is_own(&one(&with_text, &[], None)));
        let elsewhere = Crate {
            has_licence_file: true,
            ..one(&plain, &[], None)
        };
        assert!(!is_own(&elsewhere));
        let fetched = Crate {
            source: Some("registry+https://example.org".to_owned()),
            ..one(&plain, &["Olena"], Some("MIT"))
        };
        assert!(!is_own(&fetched));
    }
}
