//! Who runs which side of a plugin (docs/architecture/02-target-architecture.md,
//! section 3). A program that does not say which has both, and with the other
//! one everything that brings: WASI and a network in a client, pages in a
//! server.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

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
            // The engine of the clients never has that of a server.
            if name == "parties-core" {
                assert!(line.contains("features = [\"client\"]"), "{name}: {line}");
                assert!(line.contains("optional = true"), "{name}: {line}");
            }
            users.push(name.clone());
        }
    }
    for user in ["parties-core", "parties-server"] {
        assert!(users.contains(&user.to_owned()), "{users:?}");
    }
}

/// Everything this program is made of, on every system.
fn made_of(folder: &str) -> String {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let manifest = manifest.join(folder).join("Cargo.toml");
    let output = Command::new(env!("CARGO"))
        .args(["tree", "--locked", "--target", "all", "--prefix", "none"])
        .args(["--edges", "normal,build", "--manifest-path"])
        .arg(&manifest)
        .output()
        .expect("cargo runs");
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{folder}: {errors}");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// No code of a plugin runs on a phone, and what would run it is not in there.
/// Android gets it after its trial, and then leaves this list; the iPhone does
/// not.
#[test]
fn only_the_client_for_computers_runs_pages() {
    let runs = |folder: &str| {
        let tree = made_of(folder);
        assert!(tree.contains("parties-core "), "{folder}: {tree}");
        tree.contains("wasmtime ") || tree.contains("parties-plugin-host ")
    };
    assert!(runs("apps/parties-desktop"));
    for phone in [
        "crates/parties-phone",
        "apps/parties-ios",
        "apps/parties-android",
    ] {
        assert!(!runs(phone), "{phone}");
    }
}
