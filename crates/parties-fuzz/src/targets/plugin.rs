//! The files of a plugin, which come from whoever made it, and to a client
//! from any server: `parties-plugin-api`.

use core::mem::discriminant;

use parties_audio::sounds::{MAX_PLUGIN_SOUND_PEAK, PluginSound};
use parties_plugin_api::fuzzing::{check_file, texts};
use parties_plugin_api::limits::{
    MAX_SOUND_SECONDS, MAX_TEXT_CHARS, MAX_TEXT_DEPTH, MAX_TEXT_SOURCE_LEN, MAX_TEXT_STEPS,
};
use parties_plugin_api::{
    Assets, Code, Face, Host, NetworkRule, Package, PackageError, TextValue, Texts, read_sound,
};

use crate::alloc::bounded;
use crate::{Reached, Shape, Target};

/// What an archive looks like, and the names that have a place in one.
const WORDS: &[&[u8]] = &[
    b"PK\x03\x04",
    b"PK\x01\x02",
    b"PK\x05\x06",
    b"plugin.toml",
    b"face.toml",
    b"server.wasm",
    b"client.wasm",
    b"icon.png",
    b"assets/a.png",
    b"assets/a.webp",
    b"assets/a.wav",
    b"l10n/en.ftl",
    b"l10n/ru.ftl",
    b"LICENSES.txt",
    b"../",
    b"\0asm\x0d\0\x01\0",
    b"{ $a ->\n *[b] ",
    b"{ -t }",
    b"{ a.b }",
    b"{ \"\" }",
    b"\n [one] ",
    b"\nb = { a }",
    b"\\u12",
    b"[[setting]]\n",
    b"tcp://*:*",
    b"*.example.org",
];

/// The harnesses of this module.
pub const TARGETS: &[Target] = &[
    Target {
        name: "plugin_package",
        run: plugin_package,
        shape: Shape::Bytes,
        max_len: 4096,
        inputs: 20_000,
        words: WORDS,
    },
    Target {
        name: "plugin_part",
        run: plugin_part,
        shape: Shape::Bytes,
        max_len: 4096,
        inputs: 20_000,
        words: WORDS,
    },
];

/// The most a reader may hold for an input of `len` bytes. A byte of deflate
/// is 1,032 bytes at most, which are there once as they come out and, of the
/// server part, a second time as they are kept. The rest is for the state of
/// the decompressor and for the tables of a manifest or of texts.
fn most_held(len: usize) -> usize {
    len * 2 * 1032 + 1024 * 1024
}

/// A package; and, as a random change of a packed file is seldom more than a
/// wrong checksum, one file of it by itself: its name, a zero byte and what
/// is in it.
fn plugin_package(data: &[u8]) -> Reached {
    let read = bounded(most_held(data.len()), || Package::read(data));
    if let Ok(package) = &read {
        let parts = package.parts();
        let face = Face::read(parts.face.bytes()).expect("the face of a package");
        assert_eq!(face.manifest, package.manifest().face);
        if let Some(assets) = &parts.assets {
            Assets::read(assets.bytes()).expect("the assets of a package");
        }
        if let Some(code) = &parts.code {
            Code::read(code.bytes()).expect("the code of a package");
        }
    }
    let file = data.iter().position(|byte| *byte == 0).and_then(|end| {
        let name = core::str::from_utf8(&data[..end]).ok()?;
        Some(one_file(name, &data[end + 1..]))
    });
    Reached::at((place(&read), file))
}

/// The length of the name and how far the check of the contents came.
fn one_file(name: &str, contents: &[u8]) -> (usize, u64) {
    let checked = bounded(most_held(contents.len()), || check_file(name, contents));
    hear(contents);
    if let Some((texts, keys)) = bounded(most_held(contents.len()), || texts(contents)) {
        for key in keys.iter().take(MOST_TOLD) {
            assert!(tell(&texts, key), "a message of the file is not found");
        }
    }
    if let Ok(entry) = core::str::from_utf8(contents) {
        if let Ok(rule) = NetworkRule::parse(entry) {
            assert_eq!(NetworkRule::parse(&rule.to_string()), Ok(rule));
        }
        if let Ok(host) = Host::parse(entry) {
            assert_eq!(Host::parse(&host.to_string()), Ok(host));
        }
    }
    (name.len(), place(&checked))
}

/// Reads any bytes as a client reads the sound a page asks for.
fn hear(contents: &[u8]) {
    let Ok(pcm) = bounded(0, || read_sound(contents)) else {
        return;
    };
    assert!(pcm.len() <= MAX_SOUND_SECONDS as usize * 48_000 * 2);
    let sound = bounded(256 + 2 * pcm.len(), || PluginSound::from_pcm(pcm));
    assert_eq!(sound.samples().len(), pcm.len() / 2);
    let most = MAX_PLUGIN_SOUND_PEAK + f32::EPSILON;
    assert!(sound.samples().iter().all(|sample| sample.abs() <= most));
}

/// How many messages of a file are told for one input.
const MOST_TOLD: usize = 16;

/// Puts a message together, with a number and with a word for what it may ask,
/// and holds it to the budget of a text. `false` if there is none.
fn tell(texts: &Texts, key: &str) -> bool {
    let number = TextValue::Number(1.5);
    let word = TextValue::Text("one".into());
    [number, word].into_iter().all(|value| {
        let arguments = ["a", "count", "member"].map(|name| (name, value.clone()));
        let mut told = String::new();
        // A message is parsed again wherever it is named: the memory is that of
        // as many as may be open at once.
        let most = MAX_TEXT_SOURCE_LEN * 32 + MAX_TEXT_DEPTH * 1024;
        let spent = bounded(most, || texts.write("en", key, &arguments, &mut told));
        let Some(spent) = spent else {
            return false;
        };
        assert!(spent.steps <= MAX_TEXT_STEPS && spent.source <= MAX_TEXT_SOURCE_LEN);
        assert_eq!(told.chars().count(), spent.characters);
        assert!(spent.characters <= MAX_TEXT_CHARS);
        true
    })
}

/// What a client shows beside its own words is short.
#[cfg(feature = "client")]
fn is_shown(face: &Face, key: &str) {
    use parties_proto::limits::{MAX_ACTIVITY_STATUS_CHARS, MAX_PLUGIN_ANSWER_CHARS};
    let message = parties_proto::v2::PluginMessage {
        id: key.to_owned(),
        arguments: Vec::new(),
    };
    let shown = parties_core::fuzzing::plugin_says(face.clone(), message);
    let [line, answer] = shown.expect("a message there is");
    assert!(line.chars().count() <= MAX_ACTIVITY_STATUS_CHARS && !line.contains('\n'));
    assert!(answer.chars().count() <= MAX_PLUGIN_ANSWER_CHARS);
}

/// What a client fetched from a server.
fn plugin_part(data: &[u8]) -> Reached {
    let most = most_held(data.len());
    let face = bounded(most, || Face::read(data));
    if let Ok(face) = &face {
        let english = face.texts.source("en").expect("every face has it");
        let named = &face.manifest.plugin;
        for key in [&named.name, &named.summary] {
            assert!(tell(&face.texts, key), "what the manifest names is there");
        }
        let (_, keys) = texts(english.as_bytes()).expect("it was read");
        for key in keys.iter().take(MOST_TOLD) {
            assert!(tell(&face.texts, key), "a message of the file is not found");
            #[cfg(feature = "client")]
            is_shown(face, key);
        }
    }
    let assets = bounded(most, || Assets::read(data));
    let code = bounded(most, || Code::read(data));
    Reached::at((place(&face), place(&assets), place(&code)))
}

/// How far a reader came: which error it gave, without what is named in it.
fn place<T>(read: &Result<T, PackageError>) -> u64 {
    let reached = match read {
        Ok(_) => Reached::at("read"),
        Err(PackageError::Archive(error)) => Reached::at(discriminant(error)),
        Err(PackageError::Manifest(error)) => Reached::at(discriminant(error)),
        Err(PackageError::Texts { error, .. }) => Reached::at(discriminant(error)),
        Err(PackageError::Component { error, .. }) => Reached::at(discriminant(error)),
        Err(error) => Reached::at(discriminant(error)),
    };
    reached.0
}
