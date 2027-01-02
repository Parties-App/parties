//! The plugins that come with the server
//! (docs/architecture/21-plugins.md, sections 8 and 9).
//!
//! Each has a `LICENSES.txt` in its own package ([`super::plugin`]). Whoever
//! has the server has them too, so the notices beside it name what is in them
//! as well, and each of their two parts has a bill of materials like a program.
//! A client gets one of the parts from a server and no text with it, so the
//! notices of the clients that run plugins name what is in that one.

use std::fs;
use std::path::{Path, PathBuf};

use super::Program;
use super::graph::{self, Linked};
use super::plugin::{CLIENT_TARGET, SERVER_TARGET};
use crate::{ReleaseError, file};

/// The folder of their workspace, below the root of the source tree.
pub(super) const WORKSPACE: &str = "plugins";

/// Each lies in a folder that is called as its crate. Its package is called as
/// the plugin calls itself, with the ending `.pplug`.
pub(super) const INCLUDED: &[Program] = &[Program {
    package: "poker",
    binary: "app.parties.poker",
}];

/// What their two parts are built for.
pub(super) const TARGETS: [&str; 2] = [SERVER_TARGET, CLIENT_TARGET];

/// The crates of all of them, in the parts for these `targets`.
pub(super) fn linked(
    root: &Path,
    ours: &[PathBuf],
    targets: &[&str],
) -> Result<Linked, ReleaseError> {
    let packages: Vec<_> = INCLUDED.iter().map(|plugin| plugin.package).collect();
    let mut everything = Linked::default();
    for target in targets {
        everything.add(graph::read(&root.join(WORKSPACE), ours, &packages, target)?);
    }
    Ok(everything)
}

/// The version of a plugin. Its manifest says it, and its crate has none.
pub(super) fn version(root: &Path, plugin: &Program) -> Result<String, ReleaseError> {
    let path = root.join(WORKSPACE).join(plugin.package);
    let path = path.join("package/plugin.toml");
    let text = fs::read_to_string(&path).map_err(file(&path))?;
    version_in(&text, plugin.binary)
        .ok_or_else(|| ReleaseError::refused(format!("{}: not {}", path.display(), plugin.binary)))
}

/// The version in a manifest, when it is the one of this plugin.
fn version_in(manifest: &str, id: &str) -> Option<String> {
    let manifest: toml::Table = manifest.parse().ok()?;
    let plugin = manifest.get("plugin")?;
    let is_it = plugin.get("id")?.as_str()? == id;
    let version = plugin.get("version")?.as_str()?;
    is_it.then(|| version.to_owned())
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::sync::LazyLock;

    use serde_json::Value;

    use super::super::{Papers, Product, papers};
    use super::*;
    use crate::source_root;

    static PAPERS: LazyLock<[Papers; 2]> =
        LazyLock::new(|| TARGETS.map(|target| papers(Product::Plugins, target).expect("papers")));

    fn has(notices: &str, name: &str) -> bool {
        notices.contains(&format!("\n{name}"))
    }

    /// What stands in the list of some notices, each with its version.
    fn names(notices: &str) -> Vec<&str> {
        let (list, _) = notices.split_once("\n====").expect("a list");
        // The name of an entry begins its line, and what is said of it does not.
        let names: Vec<_> = list
            .lines()
            .skip_while(|line| !line.starts_with("then the texts"))
            .skip(1)
            .filter(|line| !line.is_empty() && !line.starts_with(' '))
            .collect();
        assert!(names.len() > 5, "{names:?}");
        names
    }

    #[test]
    fn the_notices_beside_the_server_name_what_is_in_its_plugins() {
        for target in [
            "x86_64-pc-windows-msvc",
            "x86_64-unknown-linux-gnu",
            "aarch64-unknown-linux-gnu",
        ] {
            let server = papers(Product::Server, target).expect("papers").notices;
            for papers in &*PAPERS {
                for name in names(&papers.notices) {
                    assert!(has(&server, &format!("{name}\n")), "{target}: {name}");
                }
            }
            // In no program of the server, so nothing else brings it there.
            assert!(has(&server, "wasi-libc\n"));
        }
    }

    #[test]
    fn a_client_that_runs_plugins_names_what_is_in_the_part_it_gets() {
        let [_, part] = &*PAPERS;
        for target in [
            "x86_64-pc-windows-msvc",
            "aarch64-apple-darwin",
            "x86_64-apple-darwin",
            "x86_64-unknown-linux-gnu",
        ] {
            let papers = papers(Product::Client, target).expect("papers");
            for name in names(&part.notices) {
                assert!(
                    has(&papers.notices, &format!("{name}\n")),
                    "{target}: {name}"
                );
            }
            assert!(has(&papers.notices, "wit-bindgen "), "{target}");
            // Of the other part, which stays in the server.
            assert!(!has(&papers.notices, "wasi-libc"), "{target}");
            let title = "and the plugins that come with the Parties server";
            assert!(papers.notices.contains(title), "{target}");
            // It does not come with the client, so no bill of the client names it.
            for (name, bill) in &papers.boms {
                assert!(!bill.contains("\"wit-bindgen\""), "{name}");
            }
        }
        // No code of a plugin gets to an iPhone.
        let phone = papers(Product::Ios, "aarch64-apple-ios").expect("papers");
        assert!(!has(&phone.notices, "wit-bindgen "));
    }

    #[test]
    fn only_the_part_in_the_server_has_a_c_library() {
        let [server_part, client_part] = &*PAPERS;
        assert!(has(&server_part.notices, "wasi-libc\n"));
        assert!(!has(&client_part.notices, "wasi-libc\n"));
        assert!(!has(&server_part.notices, "parties-"));
    }

    #[test]
    fn each_part_of_a_plugin_has_a_bill_with_the_version_of_its_manifest() {
        let root = source_root().expect("the sources");
        for (papers, target) in PAPERS.iter().zip(TARGETS) {
            let mut names = BTreeSet::new();
            for (plugin, (name, bill)) in INCLUDED.iter().zip(&papers.boms) {
                let version = version(&root, plugin).expect("a version");
                assert_ne!(version, "0.0.0");
                let id = plugin.binary;
                assert_eq!(*name, format!("{id}-{version}-{target}.cdx.json"));
                let bill: Value = serde_json::from_str(bill).expect("JSON");
                let program = &bill["metadata"]["component"];
                assert_eq!(
                    (&program["name"], &program["version"]),
                    (&id.into(), &version.into())
                );
                let components = bill["components"].as_array().expect("a list");
                for needed in ["parties-plugin", "postcard", "Rust standard library"] {
                    assert!(
                        components.iter().any(|one| one["name"] == needed),
                        "{needed}"
                    );
                }
                names.insert(name);
            }
            assert_eq!(
                (papers.boms.len(), names.len()),
                (INCLUDED.len(), INCLUDED.len())
            );
        }
    }

    #[test]
    fn a_manifest_of_another_plugin_gives_no_version() {
        let manifest = "[plugin]\nid = \"app.one\"\nversion = \"1.2.0\"\n";
        assert_eq!(version_in(manifest, "app.one").as_deref(), Some("1.2.0"));
        assert_eq!(version_in(manifest, "app.two"), None);
        assert_eq!(version_in("version = \"1.2.0\"", "app.one"), None);
    }
}
