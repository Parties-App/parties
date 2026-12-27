//! Makes the functions of the module `l10n` from the Fluent files, writes the
//! version where `archive.sh` can read it, and gives a program for the
//! simulator what the keychain there asks of it.

use std::path::PathBuf;
use std::{env, fs};

/// What the simulator reads of the entitlements: without an identifier its
/// keychain keeps nothing (`docs/spikes/008-ios-connection.md`). `@ID@` is the
/// identifier of the application, without the prefix of a team, which nobody
/// asks for there.
const ENTITLEMENTS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>application-identifier</key>
    <string>@ID@</string>
    <key>keychain-access-groups</key>
    <array>
        <string>@ID@</string>
    </array>
</dict>
</plist>
"#;

const INFO: &str = "res/Info.plist";

fn main() {
    parties_l10n_build::generate("ios");
    let is = |name: &str, value: &str| env::var(name).as_deref() == Ok(value);
    if !is("CARGO_CFG_TARGET_OS", "ios") {
        return;
    }
    // The version the program says of itself, in a place of its own: among the
    // other texts of a program nothing marks where one ends.
    put_into_the_program("__version", env!("CARGO_PKG_VERSION"));
    if is("CARGO_CFG_TARGET_ABI", "sim") {
        entitle_for_the_simulator();
    }
}

/// Makes `content` a section of the program.
fn put_into_the_program(section: &str, content: &str) {
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("cargo names the directory"));
    let file = out.join(section);
    fs::write(&file, content).expect("the directory is ours to write");
    println!(
        "cargo:rustc-link-arg-bins=-Wl,-sectcreate,__TEXT,{section},{}",
        file.display()
    );
}

/// Puts the entitlements into the section of the program that the simulator
/// reads them from. A phone takes them from the signature, and from nowhere
/// else.
fn entitle_for_the_simulator() {
    println!("cargo:rerun-if-changed={INFO}");
    let info = fs::read_to_string(INFO).expect("the Info.plist is beside this script");
    let id = info
        .split_once("<key>CFBundleIdentifier</key>")
        .and_then(|(_, rest)| rest.split_once("<string>"))
        .and_then(|(_, rest)| rest.split_once("</string>"))
        .map(|(id, _)| id)
        .expect("the Info.plist names the identifier of the application");
    put_into_the_program("__entitlements", &ENTITLEMENTS.replace("@ID@", id));
}
