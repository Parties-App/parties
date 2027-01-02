//! The package of the poker, as its author makes it and as a newer version.

use std::{fs, path::Path, sync::OnceLock};

use parties_pack::Given;
use parties_plugin_api::{Code, Package};

use crate::live_support::real::TempDir;

/// The package as its author makes it, built once for all that run here.
pub fn package() -> &'static parties_pack::Made {
    static MADE: OnceLock<parties_pack::Made> = OnceLock::new();
    MADE.get_or_init(|| {
        let target = Path::new(env!("CARGO_TARGET_TMPDIR")).join("plugins");
        let made = parties_pack::build(&source(), Some(&target));
        made.unwrap_or_else(|error| panic!("the poker is not packed: {error}"))
    })
}

fn source() -> std::path::PathBuf {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent();
    let crates = crates.expect("the folder of all crates");
    crates.with_file_name("plugins").join("poker")
}

/// The same poker as a newer version, with the code of its page by another hash.
pub fn newer(package: &Package) -> Vec<u8> {
    let folder = TempDir::new("newer-poker");
    copy(&source().join("package"), folder.path());
    let manifest = folder.file("plugin.toml");
    let old = fs::read_to_string(&manifest).expect("a manifest");
    let version = package.manifest().face.plugin.version.to_string();
    fs::write(&manifest, raised(&old, &version)).expect("written");
    // `build` writes these. They are as those of the version before.
    fs::write(folder.file("LICENSES.txt"), "As before.").expect("written");

    let code = package.parts().code.as_ref().expect("a client part");
    let mut client = Code::read(code.bytes()).expect("a component").component;
    // A section for whoever wants one: its kind, its length, a name of a letter.
    client.extend([0, 2, 1, b'b']);
    let given = Given {
        server: Some(package.server()),
        client: Some(&client),
    };
    let made = parties_pack::pack(folder.path(), given);
    made.expect("the newer poker is packed").bytes
}

/// The manifest with a higher version in the place of this one.
fn raised(manifest: &str, version: &str) -> String {
    let (major, rest) = version.split_once('.').expect("a version");
    let major = major.parse::<u64>().expect("a number") + 1;
    let line = |version: &str| format!("version = \"{version}\"");
    let new = manifest.replace(&line(version), &line(&format!("{major}.{rest}")));
    assert_ne!(manifest, new, "the version stands there otherwise");
    new
}

#[test]
fn any_version_of_the_poker_has_a_newer_one() {
    let manifest = |version: &str| format!("version = \"{version}\"\napi = \"1.0\"\n");
    for (version, newer) in [("1.0.0", "2.0.0"), ("1.1.0", "2.1.0"), ("9.4.2", "10.4.2")] {
        assert_eq!(raised(&manifest(version), version), manifest(newer));
    }
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("a folder");
    for entry in fs::read_dir(from).expect("a folder") {
        let entry = entry.expect("an entry");
        let to = to.join(entry.file_name());
        if entry.file_type().expect("a kind").is_dir() {
            copy(&entry.path(), &to);
        } else {
            fs::copy(entry.path(), to).expect("copied");
        }
    }
}
