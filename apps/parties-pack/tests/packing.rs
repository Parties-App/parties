//! `parties-pack` as whoever writes a plugin starts it.

mod outside;

use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::OnceLock;

use parties_plugin_api::{Code, Package};
use tempfile::TempDir;

/// The place for what these tests build. It stays, so that the crates a plugin
/// needs are compiled once.
fn target_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_TARGET_TMPDIR")).join(name)
}

fn repository() -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    here.ancestors()
        .nth(2)
        .expect("the root of the repository")
        .to_owned()
}

fn parties_pack(target_dir: &Path, arguments: &[&dyn AsRef<Path>]) -> Output {
    let arguments = arguments.iter().map(|argument| argument.as_ref());
    Command::new(env!("CARGO_BIN_EXE_parties-pack"))
        .args(arguments)
        .env("CARGO_TARGET_DIR", target_dir)
        .output()
        .expect("parties-pack")
}

fn said(output: &Output) -> String {
    let both = [&*output.stdout, &*output.stderr].concat();
    String::from_utf8_lossy(&both).into_owned()
}

/// Builds the plugin in this folder, and answers the file and what was said.
fn built(plugin: &Path, target_dir: &Path) -> (Vec<u8>, String) {
    let place = TempDir::new().expect("a folder");
    let file = place.path().join("plugin.pplug");
    let output = parties_pack(target_dir, &[&"build", &plugin, &file]);
    assert!(output.status.success(), "{}", said(&output));
    (fs::read(file).expect("a package"), said(&output))
}

fn bell() -> &'static (Vec<u8>, String) {
    static BELL: OnceLock<(Vec<u8>, String)> = OnceLock::new();
    BELL.get_or_init(|| built(&repository().join("plugins/bell"), &target_dir("plugins")))
}

/// The server part and the client part.
fn code(package: &[u8]) -> [Vec<u8>; 2] {
    let package = Package::read(package).expect("a package");
    let client = package.parts().code.as_ref().expect("a client part");
    let client = Code::read(client.bytes()).expect("the client part");
    [package.server().to_vec(), client.component]
}

fn has(text: &[u8], word: &str) -> bool {
    text.windows(word.len()).any(|part| part == word.as_bytes())
}

/// The licences in a package. Nobody needs them but whoever unpacks it, so they
/// are looked for where a program that unpacks it does: behind the header of
/// their file.
fn licences(package: &[u8]) -> String {
    const HEADER_LEN: usize = 30;
    let name = b"LICENSES.txt";
    let mut places = package.windows(HEADER_LEN + name.len());
    let begins = |part: &[u8]| part.starts_with(b"PK\x03\x04") && part.ends_with(name);
    let begin = places.position(begins).expect("the file is there");
    let number = |at: usize| u16::from_le_bytes([package[begin + at], package[begin + at + 1]]);
    let contents = &package[begin + HEADER_LEN + name.len() + usize::from(number(28))..];
    let mut text = String::new();
    if number(8) == 0 {
        // Too short to be compressed.
        let mut contents = contents.take(number(18).into());
        contents.read_to_string(&mut text).expect("a text");
    } else {
        let mut contents = flate2::read::DeflateDecoder::new(contents);
        contents.read_to_string(&mut text).expect("a text");
    }
    text
}

#[test]
fn a_plugin_is_compiled_and_packed_with_its_licences() {
    let (bytes, said) = bell();
    for word in [
        "app.parties.bell 1.0.0",
        "It asks for: nothing",
        "A client fetches: face ",
    ] {
        assert!(said.contains(word), "{said}");
    }
    let licences = licences(bytes);
    assert!(licences.starts_with("WHAT OF OTHER PEOPLE IS IN THE PLUGIN app.parties.bell\n"));
    // Of both parts, of the SDK itself, and of what comes with the compiler.
    for name in [
        "postcard",
        "serde",
        "wit-bindgen",
        "Parties",
        "Rust standard library",
        "wasi-libc",
    ] {
        assert!(
            licences.contains(&format!("\n{name} ")) || licences.contains(&format!("\n{name}\n")),
            "{name}"
        );
    }
    // What only makes the code, and what only a test needs.
    for name in [
        "wit-bindgen-core",
        "serde_derive",
        "syn",
        "parties-plugin-api",
        "prost",
    ] {
        assert!(!licences.contains(&format!("\n{name} ")), "{name}");
    }
}

#[test]
fn the_same_source_gives_the_same_package_and_says_nothing_of_the_computer() {
    let (bytes, _) = bell();
    let elsewhere = target_dir("elsewhere");
    let _ = fs::remove_dir_all(&elsewhere);
    let (again, _) = built(&repository().join("plugins/bell"), &elsewhere);
    assert!(
        again == *bytes,
        "another folder to build in gives another package"
    );

    let home = std::env::home_dir().expect("a home");
    for part in code(bytes) {
        for folder in [repository(), home.clone(), target_dir("plugins")] {
            let folder = folder.display().to_string();
            for folder in [folder.replace('\\', "/"), folder.replace('/', "\\")] {
                assert!(!has(&part, &folder), "{folder} is in the code");
            }
        }
    }
}

/// What a build of somebody's own made, without `build`.
#[test]
fn parts_that_are_compiled_already_give_the_same_package() {
    let (bytes, _) = bell();
    let place = TempDir::new().expect("a folder");
    let folder = place.path().join("package");
    outside::copy(&repository().join("plugins/bell/package"), &folder);
    fs::write(folder.join("LICENSES.txt"), licences(bytes)).expect("a file");
    let compiled = |target: &str| target_dir("plugins").join(target).join("release/bell.wasm");
    let (server, client) = (
        compiled("wasm32-wasip2"),
        compiled("wasm32-unknown-unknown"),
    );
    let file = place.path().join("bell.pplug");
    let output = parties_pack(
        place.path(),
        &[&folder, &file, &"--server", &server, &"--client", &client],
    );
    assert!(output.status.success(), "{}", said(&output));
    assert!(fs::read(&file).expect("a package") == *bytes);

    fs::remove_file(&file).expect("it was written");
    let module = place.path().join("module.wasm");
    for (code, why) in [
        (
            &b"\0asm\x01\0\0\0"[..],
            "client.wasm: it has no function \"update\" to call",
        ),
        (b"no module", "the client part is none: "),
    ] {
        fs::write(&module, code).expect("a file");
        let output = parties_pack(
            place.path(),
            &[&folder, &file, &"--server", &server, &"--client", &module],
        );
        assert_eq!(output.status.code(), Some(1));
        assert!(said(&output).contains(why), "{}", said(&output));
        assert!(!file.exists());
    }
}

#[test]
fn a_plugin_outside_the_repository_can_be_two_crates_and_have_its_own_licences() {
    let place = TempDir::new().expect("a folder");
    outside::write(place.path(), &repository());
    let (bytes, _) = built(place.path(), &target_dir("outside"));
    let [server, client] = code(&bytes);
    assert!(has(&server, "I am the server part") && !has(&client, "I am the server part"));
    assert!(has(&client, "I am the page") && !has(&server, "I am the page"));
    assert!(licences(&bytes).contains("\npostcard "));
    // A page with a text and nothing else. What the SDK brings along is less
    // than a twentieth of what a client part may have.
    assert!(
        client.len() < 4 * 1024 * 1024 / 20,
        "{} bytes",
        client.len()
    );

    fs::write(place.path().join("package/LICENSES.txt"), "Mine.").expect("a file");
    let (bytes, _) = built(place.path(), &target_dir("outside"));
    assert_eq!(licences(&bytes), "Mine.");
}

#[test]
fn what_is_wrong_is_said_and_nothing_is_written() {
    let place = TempDir::new().expect("a folder");
    let file = place.path().join("plugin.pplug");
    let plugin = place.path().join("plugin");
    let refused = |arguments: &[&dyn AsRef<Path>], code: i32, why: &str| {
        let output = parties_pack(place.path(), arguments);
        assert_eq!(output.status.code(), Some(code), "{}", said(&output));
        assert!(said(&output).contains(why), "{why}: {}", said(&output));
        assert!(output.stdout.is_empty() && !file.exists());
    };
    refused(
        &[&"build", &plugin],
        2,
        "parties-pack build <plugin> <file.pplug>",
    );
    refused(&[&"build", &plugin, &file], 1, "plugin.toml");

    let package = plugin.join("package");
    outside::copy(&repository().join("plugins/bell/package"), &package);
    refused(&[&"build", &plugin, &file], 1, "is the folder of no crate");
    refused(&[&package, &file], 1, "server.wasm");

    let manifest = fs::read_to_string(package.join("plugin.toml")).expect("the manifest");
    let manifest = manifest.replace("api = \"1.0\"", "api = \"9.0\"");
    fs::write(package.join("plugin.toml"), manifest).expect("a file");
    refused(
        &[&"build", &plugin, &file],
        1,
        "No package was made: plugin.toml: ",
    );
}
