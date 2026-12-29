//! Nothing panics on any input, and what is written is read back.

use std::sync::LazyLock;

use parties_plugin_api::{Assets, Code, Face, Host, Manifest, NetworkRule, Package};
use proptest::collection::vec;
use proptest::prelude::*;
use proptest::sample::{Index, select};

use crate::made::{MANIFEST, Plugin, replaced};

static WHOLE: LazyLock<Vec<u8>> = LazyLock::new(|| Plugin::music().archive());

/// The four things that can be read of foreign bytes.
fn read_all(bytes: &[u8]) {
    let _ = Package::read(bytes);
    let _ = Face::read(bytes);
    let _ = Assets::read(bytes);
    let _ = Code::read(bytes);
}

/// Pieces that mean something in one of the formats.
const PIECES: &[&str] = &[
    "{",
    "}",
    "(",
    ")",
    "[",
    "]",
    "\"",
    "\\",
    "\\u12",
    "\\U",
    "é",
    "->",
    "*[",
    " = ",
    "\n",
    "\r\n",
    "    ",
    "#",
    "-a",
    "$a",
    ".a",
    "A(",
    "a: 1",
    "=",
    "'",
    "[[setting]]",
    "[plugin]",
    "0x1",
    "1e9",
    "tcp://",
    "udp://",
    "*.",
    ":",
    "::1",
    "xn--",
    "255",
    "@",
];

/// Text of such pieces and of any characters.
fn pieces() -> impl Strategy<Value = String> {
    vec(
        prop_oneof![
            select(PIECES).prop_map(str::to_owned),
            any::<char>().prop_map(String::from)
        ],
        0..40,
    )
    .prop_map(|pieces| pieces.concat())
}

proptest! {
    #[test]
    fn any_bytes_are_read_or_refused(bytes in vec(any::<u8>(), 0..600)) {
        read_all(&bytes);
    }

    #[test]
    fn a_changed_package_is_read_or_refused(changes in vec((any::<Index>(), any::<u8>()), 1..4), cut in any::<Option<Index>>(),
        near_the_end in 0_usize..800,
        value: u8,
    ) {
        let mut bytes = WHOLE.clone();
        for (at, value) in changes {
            let at = at.index(bytes.len());
            bytes[at] = value;
        }
        if let Some(cut) = cut {
            bytes.truncate(cut.index(bytes.len()));
        }
        read_all(&bytes);
        // The directory and the end are a small part of it.
        let mut bytes = WHOLE.clone();
        let at = bytes.len() - 1 - near_the_end;
        bytes[at] = value;
        read_all(&bytes);
    }

    #[test]
    fn any_contents_are_read_or_refused(
        name in select(Plugin::music().files.into_keys().collect::<Vec<_>>()),
        contents in vec(any::<u8>(), 0..300),
        keep in 0_usize..64,
    ) {
        let plugin = Plugin::music();
        // Behind the start of what is right.
        let start = &plugin.files[&name];
        let contents = [&start[..keep.min(start.len())], &contents].concat();
        let _ = plugin.with(&name, contents).read();
    }

    #[test]
    fn any_text_is_a_manifest_or_not(text in pieces()) {
        let _ = Manifest::parse(&text);
        let _ = Manifest::parse(&format!("{MANIFEST}{text}"));
        let _ = Plugin::music().with("l10n/en.ftl", format!("one = {text}")).read();
    }

    #[test]
    fn an_entry_of_the_network_is_shown_as_it_is_read(text in pieces()) {
        for entry in [text.clone(), format!("tcp://{text}:*")] {
            if let Ok(rule) = NetworkRule::parse(&entry) {
                prop_assert_eq!(NetworkRule::parse(&rule.to_string()), Ok(rule));
            }
        }
        if let Ok(host) = Host::parse(&text) {
            prop_assert_eq!(Host::parse(&host.to_string()), Ok(host));
        }
    }

    #[test]
    fn a_publisher_comes_through_the_face(name in "\\PC{1,64}") {
        let line = format!("publisher = {}", quoted(&name));
        let plugin = Plugin::music().with("plugin.toml", replaced(MANIFEST, "publisher = \"Parties\"", &line));
        if let Ok(package) = plugin.read() {
            let face = Face::read(package.parts().face.bytes()).expect("the face of a good package");
            prop_assert_eq!(&face.manifest, &package.manifest().face);
        }
    }
}

/// A string of TOML with every character written as its number.
fn quoted(text: &str) -> String {
    let characters: String = text
        .chars()
        .map(|c| format!("\\U{:08X}", u32::from(c)))
        .collect();
    format!("\"{characters}\"")
}
