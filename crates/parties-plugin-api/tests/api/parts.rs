//! The parts for the clients: what is in them, that they are the same bytes
//! every time, and that they are read as strictly as a package.

use parties_plugin_api::limits::{
    MAX_ASSET_FILES, MAX_ASSETS_LEN, MAX_CODE_LEN, MAX_FACE_LEN, MAX_LANGUAGES,
};
use parties_plugin_api::{
    ArchiveError, Assets, Code, ComponentError, Face, ManifestError, Package, PackageError,
    PictureError, TextsError,
};
use sha2::{Digest as _, Sha512};

use crate::made::{File, Plugin, archive, component, long_texts, png, wasi};

/// Bytes no compressor makes smaller.
fn noise(len: usize) -> Vec<u8> {
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 32) as u8
    };
    (0..len).map(|_| next()).collect()
}

/// The files of an archive that is right, to be changed.
fn files(plugin: &Plugin, belongs: impl Fn(&str) -> bool) -> Vec<File> {
    let files = plugin.files.iter().filter(|(name, _)| belongs(name));
    files
        .map(|(name, contents)| File::deflated(name, contents))
        .collect()
}

fn face_manifest() -> &'static str {
    "[plugin]\nid = \"app.parties.music\"\nversion = \"1.0.0\"\napi = \"1.0\"\nname = \"plugin-name\"\n\
     summary = \"plugin-summary\"\npublisher = \"Parties\"\nnotice = \"plugin-notice\"\n\
     [activity]\nchannels = [\"voice\"]\nper-channel = 1\nopens = \"page\"\n\
     [[command]]\nname = \"play\"\nsummary = \"command-play\"\narguments = \"command-play-arguments\"\n"
}

fn face_files(manifest: &str) -> Vec<File> {
    let plugin = Plugin::music().with("face.toml", manifest);
    files(&plugin, |name| {
        name.starts_with("l10n/") || matches!(name, "face.toml" | "icon.png")
    })
}

/// A face with these languages as well.
pub fn face_with(languages: &[(&str, &str)]) -> Result<Face, PackageError> {
    let mut files = face_files(face_manifest());
    let more = languages.iter().map(|(language, text)| {
        let name = format!("l10n/{language}.ftl");
        File::deflated(&name, text.as_bytes())
    });
    files.extend(more);
    Face::read(&archive(&files))
}

#[test]
fn a_part_holds_what_a_client_needs() {
    let plugin = Plugin::music();
    let package = plugin.read().expect("a package");
    let parts = package.parts();

    let face = Face::read(parts.face.bytes()).expect("the face");
    assert_eq!(face.manifest, package.manifest().face);
    assert_eq!(face.icon, plugin.files["icon.png"]);
    assert_eq!(face.texts.languages().collect::<Vec<_>>(), ["en", "pt-BR"]);
    let english = face.texts.source("en").expect("it is there");
    assert_eq!(english.as_bytes(), plugin.files["l10n/en.ftl"]);

    let assets = parts.assets.as_ref().expect("the assets");
    let assets = Assets::read(assets.bytes()).expect("the assets").files;
    assert_eq!(
        assets.keys().collect::<Vec<_>>(),
        ["buttons/skip.webp", "cover.png", "start.wav"]
    );
    for (name, contents) in &assets {
        assert_eq!(contents, &plugin.files[&format!("assets/{name}")]);
    }

    let code = parts.code.as_ref().expect("the code");
    assert_eq!(
        Code::read(code.bytes()).expect("the code").component,
        plugin.files["client.wasm"]
    );
}

/// The server part and the settings never leave the server. (The label of a
/// setting does: it is one of the texts.)
#[test]
fn a_part_holds_nothing_of_the_server() {
    let package = Plugin::music().read().expect("a package");
    let face = package.parts().face.bytes();
    let has = |word: &str| {
        face.windows(word.len())
            .any(|bytes| bytes == word.as_bytes())
    };
    assert!(has(face_manifest()), "the manifest as it is written here");
    for word in [
        "server.wasm",
        "plugin.toml",
        "client-secret\"",
        "soundcloud",
        "memory-mb",
    ] {
        assert!(!has(word), "{word}");
    }
}

#[test]
fn a_part_is_named_by_its_hash() {
    let package = Plugin::music().read().expect("a package");
    let face = &package.parts().face;
    assert_eq!(face.sha512()[..], Sha512::digest(face.bytes())[..]);
}

/// Made on 2026-12-31. When this fails, every client fetches every face again:
/// that is allowed with a change of the format and not by accident.
#[test]
fn a_part_has_the_same_bytes_on_every_system() {
    // Stored, so that no compressor of the test has a say.
    let store = |(name, contents): (&String, &Vec<u8>)| File::stored(name, contents);
    let files: Vec<File> = Plugin::music().files.iter().map(store).collect();
    let package = Package::read(&archive(&files)).expect("a package");
    let hex: String = package.parts().face.sha512()[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    assert_eq!(hex, "335a2980536dfa2c");
}

#[test]
fn the_same_package_makes_the_same_parts() {
    let plugin = Plugin::music();
    let first = plugin.read().expect("a package");
    assert_eq!(plugin.read().expect("again").parts(), first.parts());
    // In another order, and with the attributes and marks of another system.
    let mut files = plugin.packed();
    files.reverse();
    files.swap(1, 4);
    for file in &mut files {
        file.attributes = 0o100_600 << 16;
        *file = file.clone().both(|header| header.flags = 1 << 11);
    }
    let bytes = archive(&files);
    assert_ne!(bytes, plugin.archive());
    let second = Package::read(&bytes).expect("the package in another order");
    assert_eq!(second.parts(), first.parts());
}

#[test]
fn a_part_changes_only_with_what_is_in_it() {
    let first = Plugin::music().read().expect("a package");
    let plugin = Plugin::music().english("start-stopped = Wait\n", "start-stopped = Stop\n");
    let second = plugin.read().expect("another text");
    assert_ne!(second.parts().face, first.parts().face);
    assert_eq!(second.parts().assets, first.parts().assets);
    assert_eq!(second.parts().code, first.parts().code);
}

#[test]
fn a_package_whose_parts_are_too_large_is_refused() {
    // Each file of texts is within its own limit.
    let texts = long_texts(250 << 10);
    let plugin = ["de", "fr", "it", "pl", "ru"]
        .iter()
        .fold(Plugin::music(), |plugin, language| {
            plugin.with(&format!("l10n/{language}.ftl"), texts.as_bytes())
        });
    let error = plugin.refused();
    assert!(
        matches!(
            error,
            PackageError::PartTooLarge {
                most: MAX_FACE_LEN,
                ..
            }
        ),
        "{error}"
    );
    let mut picture = png(1, 1);
    picture.extend_from_slice(&noise(MAX_ASSETS_LEN));
    let error = Plugin::music().with("assets/cover.png", picture).refused();
    assert_eq!(
        error,
        PackageError::PartTooLarge {
            part: "assets/",
            most: MAX_ASSETS_LEN
        }
    );
    // A custom section of noise, up to the limit of the file unpacked: what
    // stands around it in the archive is too much.
    let mut client = component(crate::made::UPDATE_AND_PAGE, &[]);
    let len = MAX_CODE_LEN - client.len() - 5;
    let size = [
        len as u8 | 0x80,
        (len >> 7) as u8 | 0x80,
        (len >> 14) as u8 | 0x80,
        (len >> 21) as u8,
    ];
    client.extend_from_slice(&[&[0][..], &size, &[0], &noise(len - 1)].concat());
    assert_eq!(client.len(), MAX_CODE_LEN);
    let error = Plugin::music().with("client.wasm", client).refused();
    assert_eq!(
        error,
        PackageError::PartTooLarge {
            part: "client.wasm",
            most: MAX_CODE_LEN
        }
    );
}

#[test]
fn a_face_is_checked_again() {
    let read = |files: &[File]| Face::read(&archive(files));
    read(&face_files(face_manifest())).expect("a face");
    for missing in ["face.toml", "icon.png", "l10n/en.ftl"] {
        let mut files = face_files(face_manifest());
        files.retain(|file| file.local.name != missing.as_bytes());
        assert_eq!(read(&files), Err(PackageError::Missing(missing)));
    }
    let with = |name: &str, contents: &[u8]| {
        let mut files = face_files(face_manifest());
        files.retain(|file| file.local.name != name.as_bytes());
        files.push(File::deflated(name, contents));
        read(&files).expect_err("a face that breaks a rule")
    };
    for name in ["server.wasm", "plugin.toml", "LICENSES.txt", "assets/a.png"] {
        assert_eq!(with(name, b""), PackageError::Place(name.into()));
    }
    let error = PictureError::IconSize {
        width: 1,
        height: 1,
    };
    assert_eq!(
        with("icon.png", &png(1, 1)),
        PackageError::Picture {
            file: "icon.png".into(),
            error
        }
    );
    let error = TextsError::Missing("plugin-name".into());
    assert_eq!(
        with("l10n/en.ftl", b""),
        PackageError::Texts {
            file: "l10n/en.ftl".into(),
            error
        }
    );
    let error = with("face.toml", b"[plugin]\n");
    assert!(
        matches!(error, PackageError::Manifest(ManifestError::Key { .. })),
        "{error}"
    );
}

/// A newer server may write more into it.
#[test]
fn an_older_client_passes_over_what_it_does_not_know() {
    let newer = face_manifest().replace("[activity]\n", "color = 1\n[activity]\nplayers = 4\n");
    let newer = format!("{newer}aliases = [\"p\"]\n[page]\nwide = true\n");
    let face = Face::read(&archive(&face_files(&newer))).expect("a newer face");
    assert_eq!(
        face.manifest,
        Plugin::music().read().expect("a package").manifest().face
    );
}

#[test]
fn parts_are_held_to_their_limits_when_read() {
    let too_large = |most| PackageError::TooLarge { most };
    assert_eq!(
        Face::read(&vec![0; MAX_FACE_LEN + 1]),
        Err(too_large(MAX_FACE_LEN))
    );
    assert_eq!(
        Assets::read(&vec![0; MAX_ASSETS_LEN + 1]),
        Err(too_large(MAX_ASSETS_LEN))
    );
    assert_eq!(
        Code::read(&vec![0; MAX_CODE_LEN + 1]),
        Err(too_large(MAX_CODE_LEN))
    );

    // Small as it is sent, and too large unpacked.
    let mut files = face_files(face_manifest());
    for language in ["de", "fr", "it", "pl", "ru"] {
        files.push(File::deflated(
            &format!("l10n/{language}.ftl"),
            long_texts(250 << 10).as_bytes(),
        ));
    }
    let error = Face::read(&archive(&files)).expect_err("too large");
    assert!(
        matches!(
            error,
            PackageError::PartTooLarge {
                most: MAX_FACE_LEN,
                ..
            }
        ),
        "{error}"
    );
    let zeros = File::deflated("assets/a.png", &vec![0; 40 << 20]);
    let second = File::deflated("assets/b.png", &vec![0; 40 << 20]);
    assert_eq!(
        Assets::read(&archive(&[zeros, second])),
        Err(PackageError::AssetsTooLarge)
    );
    let zeros = File::deflated("client.wasm", &vec![0; MAX_CODE_LEN + 1]);
    let error = PackageError::FileTooLarge {
        file: "client.wasm".into(),
        most: MAX_CODE_LEN,
    };
    assert_eq!(Code::read(&archive(&[zeros])), Err(error));

    let pictures = |count: usize| {
        let file = |index| File::stored(&format!("assets/{index}.png"), &png(1, 1));
        archive(&(0..count).map(file).collect::<Vec<_>>())
    };
    let (files, most) = (MAX_ASSET_FILES + 1, MAX_ASSET_FILES);
    assert_eq!(
        Assets::read(&pictures(most)).expect("the most").files.len(),
        most
    );
    let error = ArchiveError::TooManyFiles { files, most };
    assert_eq!(Assets::read(&pictures(files)), Err(error.into()));
    let most = MAX_LANGUAGES + 2;
    let error = ArchiveError::TooManyFiles {
        files: most + 1,
        most,
    };
    assert_eq!(Face::read(&pictures(most + 1)), Err(error.into()));
}

#[test]
fn a_client_refuses_code_that_wants_more() {
    let environment = wasi("cli@0.2.6", "environment");
    let world = format!(
        "import wasi:cli/environment@0.2.6; {}",
        crate::made::UPDATE_AND_PAGE
    );
    let hostile = File::deflated("client.wasm", &component(&world, &[&environment]));
    let error = ComponentError::Import("wasi:cli/environment@0.2.6".into());
    let error = PackageError::Component {
        file: "client.wasm",
        error,
    };
    assert_eq!(Code::read(&archive(&[hostile])), Err(error));
    assert_eq!(
        Code::read(&archive(&[])),
        Err(PackageError::Missing("client.wasm"))
    );
    let error = PackageError::Place("icon.png".into());
    assert_eq!(
        Code::read(&archive(&[File::stored("icon.png", b"")])),
        Err(error)
    );
    let error = PackageError::Place("client.wasm".into());
    assert_eq!(
        Assets::read(&archive(&[File::stored("client.wasm", b"")])),
        Err(error)
    );
}

/// A face whose English file has more to say.
/// A face whose English says this as well.
pub fn face_that_says(more: &str) -> Result<Face, PackageError> {
    let mut english = Plugin::music().files["l10n/en.ftl"].clone();
    english.extend_from_slice(more.as_bytes());
    let mut files = face_files(face_manifest());
    files.retain(|file| file.local.name != b"l10n/en.ftl");
    files.push(File::deflated("l10n/en.ftl", &english));
    Face::read(&archive(&files))
}
