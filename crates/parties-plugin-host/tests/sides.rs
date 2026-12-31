//! Who runs which side of a plugin (docs/architecture/02-target-architecture.md,
//! section 3). A program that does not say which has both, and with the other
//! one everything that brings: WASI and a network in a client, pages in a
//! server.

use std::fs;
use std::path::{Path, PathBuf};

/// The manifests of all crates and programs, with the name of each folder.
fn manifests() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let folders = |of: &str| -> Vec<PathBuf> {
        let entries = fs::read_dir(root.join(of)).expect("the folder");
        entries.map(|entry| entry.expect("it").path()).collect()
    };
    let all = [folders("crates"), folders("apps")].concat();
    all.into_iter()
        .filter_map(|folder| {
            let manifest = fs::read_to_string(folder.join("Cargo.toml")).ok()?;
            let name = folder.file_name()?.to_string_lossy().into_owned();
            Some((name, manifest))
        })
        .collect()
}

#[test]
fn whoever_runs_plugins_says_which_side() {
    let mut users = Vec::new();
    for (name, manifest) in manifests() {
        let lines = manifest.lines();
        for line in lines.filter(|line| line.starts_with("parties-plugin-host")) {
            assert!(line.contains("default-features = false"), "{name}: {line}");
            // Until a server runs pages for an iPhone (21-plugins.md, section
            // 13), it has none.
            if name == "parties-server" {
                assert!(!line.contains("\"client\""), "{name}: {line}");
            }
            users.push(name.clone());
        }
    }
    assert!(users.contains(&"parties-server".to_owned()), "{users:?}");
}
