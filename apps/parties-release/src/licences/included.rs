//! The plugins that come with the server
//! (docs/architecture/21-plugins.md, sections 8 and 9).
//!
//! Each has a `LICENSES.txt` in its own package ([`super::plugin`]). Whoever
//! has the server has them too, so the notices beside it name what is in them
//! as well, and each of their two parts has a bill of materials like a program.

use std::fs;
use std::path::{Path, PathBuf};

use super::collect::Part;
use super::graph::{self, Linked};
use super::{Program, plugin};
use crate::{ReleaseError, file};

/// The folder of their workspace, below the root of the source tree.
pub(super) const WORKSPACE: &str = "plugins";

/// Each lies in a folder that is called as its crate. Its package is called as
/// the plugin calls itself, with the ending `.pplug`.
pub(super) const INCLUDED: &[Program] = &[Program {
    package: "poker",
    binary: "app.parties.poker",
}];

/// What the two parts of a plugin are built for: the one that runs in the
/// server, and the one the clients get from it.
pub(super) const TARGETS: [&str; 2] = ["wasm32-wasip2", "wasm32-unknown-unknown"];

/// The crates of all of them, both parts of each.
pub(super) fn linked(root: &Path, ours: &[PathBuf]) -> Result<Linked, ReleaseError> {
    let packages: Vec<_> = INCLUDED.iter().map(|plugin| plugin.package).collect();
    let mut everything = Linked::default();
    for target in TARGETS {
        everything.add(graph::read(&root.join(WORKSPACE), ours, &packages, target)?);
    }
    Ok(everything)
}

/// What is in a part for `target` and is no crate.
pub(super) fn beside(target: &str) -> Vec<Part> {
    let has_a_c_library = target.contains("-wasi");
    has_a_c_library
        .then(plugin::the_c_library)
        .into_iter()
        .collect()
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

    #[test]
    fn the_notices_beside_the_server_name_what_is_in_its_plugins() {
        for target in [
            "x86_64-pc-windows-msvc",
            "x86_64-unknown-linux-gnu",
            "aarch64-unknown-linux-gnu",
        ] {
            let server = papers(Product::Server, target).expect("papers").notices;
            for papers in &*PAPERS {
                let (list, _) = papers.notices.split_once("\n====").expect("a list");
                // The name of an entry begins its line, and what is said of it does not.
                let of_plugins = list
                    .lines()
                    .skip_while(|line| !line.starts_with("then the texts"));
                let names: Vec<_> = of_plugins
                    .skip(1)
                    .filter(|line| !line.is_empty() && !line.starts_with(' '))
                    .collect();
                assert!(names.len() > 5, "{names:?}");
                for name in names {
                    assert!(has(&server, &format!("{name}\n")), "{target}: {name}");
                }
            }
            // In no program of the server, so nothing else brings it there.
            assert!(has(&server, "wasi-libc\n"));
        }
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
