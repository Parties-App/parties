//! A folder becomes a package, or its author reads why not.

use std::path::Path;

use parties_plugin_api::limits::{MAX_ASSETS_UNPACKED_LEN, MAX_UNPACKED_LEN};
use parties_plugin_api::pack::{PackError, pack, pack_with};
use parties_plugin_api::{Package, PackageError};

use crate::made::{Plugin, long_texts, png};

fn write(plugin: &Plugin, folder: &Path) {
    for (name, contents) in &plugin.files {
        let path = folder.join(name);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("a folder");
        std::fs::write(path, contents).expect("a file");
    }
}

fn folder(plugin: &Plugin) -> tempfile::TempDir {
    let folder = tempfile::tempdir().expect("a folder");
    write(plugin, folder.path());
    folder
}

#[test]
fn a_folder_becomes_a_package() {
    let folder = folder(&Plugin::music());
    let (bytes, package) = pack(folder.path()).expect("a package");
    let direct = Plugin::music().read().expect("the same plugin");
    assert_eq!(package.manifest(), direct.manifest());
    assert_eq!(package.server(), direct.server());
    assert_eq!(Package::read(&bytes).as_ref(), Ok(&package));
    assert_eq!(pack(folder.path()).expect("again").0, bytes);
}

#[test]
fn files_given_beside_the_folder_are_as_if_they_were_in_it() {
    let (whole, _) = pack(folder(&Plugin::music()).path()).expect("a package");
    let server = &Plugin::music().files["server.wasm"];
    let without = folder(&Plugin::music().without("server.wasm"));
    let (bytes, _) = pack_with(without.path(), &[("server.wasm", server)]).expect("a package");
    assert_eq!(bytes, whole);

    let both = folder(&Plugin::music());
    let error = pack_with(both.path(), &[("server.wasm", server)]).expect_err("there twice");
    assert!(matches!(error, PackError::Twice(name) if name == "server.wasm"));
    let long = vec![0; MAX_UNPACKED_LEN];
    let error = pack_with(without.path(), &[("server.wasm", &long)]).expect_err("too long");
    assert!(matches!(error, PackError::TooLarge));
}

/// What a package may not pass is its size as it is packed.
#[test]
fn a_folder_with_more_bytes_than_a_package_has_is_packed() {
    let mut picture = png(1, 1);
    picture.resize(MAX_ASSETS_UNPACKED_LEN, 0);
    let plugin = Plugin::music()
        .without("assets/start.wav")
        .without("assets/cover.png")
        .without("assets/buttons/skip.webp")
        .with("assets/a.png", picture)
        .with("l10n/de.ftl", long_texts(250 << 10));
    let (bytes, _) = pack(folder(&plugin).path()).expect("a package");
    assert!(bytes.len() < 1 << 20);
}

#[test]
fn what_is_wrong_with_a_folder_is_said() {
    let found = |plugin: &Plugin| pack(folder(plugin).path()).expect_err("no package");
    let error = found(&Plugin::music().with("notes.txt", ""));
    assert!(matches!(&error, PackError::Package(PackageError::Place(name)) if name == "notes.txt"));
    for name in [".DS_Store", "assets/big picture.png"] {
        let error = found(&Plugin::music().with(name, ""));
        assert!(
            matches!(&error, PackError::Name(path) if path == Path::new(name)),
            "{error}"
        );
    }
    let error = pack(Path::new("no such folder")).expect_err("no folder");
    assert!(matches!(error, PackError::Read { .. }), "{error}");

    let many = (0..600).fold(Plugin::music(), |plugin, index| {
        plugin.with(&format!("assets/{index}.png"), "")
    });
    assert!(matches!(found(&many), PackError::TooManyFiles));

    // A file of that length, without writing it.
    let folder = folder(&Plugin::music());
    let large = std::fs::File::create(folder.path().join("LICENSES.txt")).expect("a file");
    large
        .set_len(MAX_UNPACKED_LEN as u64 + 1)
        .expect("its length");
    assert!(matches!(pack(folder.path()), Err(PackError::TooLarge)));
}

#[cfg(unix)]
#[test]
fn a_link_is_not_followed() {
    let folder = folder(&Plugin::music().without("LICENSES.txt"));
    let link = folder.path().join("LICENSES.txt");
    std::os::unix::fs::symlink("/etc/hostname", &link).expect("a link");
    assert!(matches!(pack(folder.path()), Err(PackError::Link(path)) if path == link));
}
