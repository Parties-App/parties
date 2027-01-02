//! The places of a package and what may stand there.

use parties_plugin_api::limits::{
    MAX_ASSET_FILES, MAX_CODE_LEN, MAX_FACE_LEN, MAX_ICON_LEN, MAX_LANGUAGES, MAX_LICENCES_LEN,
    MAX_MANIFEST_LEN, MAX_SERVER_CODE_LEN, MAX_SOUND_LEN, MAX_TEXTS_LEN,
};
use parties_plugin_api::{
    Face, LineError, Manifest, ManifestError, Package, PackageError, PictureError, SoundError,
    TextsError, read_sound,
};
use parties_proto::text::TextError;

use crate::made::{
    File, MANIFEST, Plugin, archive, english_without_names, long_texts, png, wav, webp,
};

const ACTIVITY: &str = "[activity]\nchannels = [\"voice\"]\nper-channel = 1\nopens = \"page\"\n";

#[test]
fn a_package_is_read_as_it_was_made() {
    let plugin = Plugin::music();
    let package = plugin.read().expect("a package");
    assert_eq!(
        package.manifest(),
        &Manifest::parse(MANIFEST).expect("the manifest")
    );
    assert_eq!(package.server(), plugin.files["server.wasm"]);
    let parts = package.parts();
    assert!(parts.assets.is_some() && parts.code.is_some());
}

#[test]
fn a_package_is_read_from_a_file() {
    let folder = tempfile::tempdir().expect("a folder");
    let file = folder.path().join("music.pplug");
    assert_eq!(
        Package::open(&file),
        Err(PackageError::Read(std::io::ErrorKind::NotFound))
    );
    std::fs::write(&file, Plugin::music().archive()).expect("written");
    assert_eq!(Package::open(&file), Plugin::music().read());
}

#[test]
fn what_a_plugin_can_do_without() {
    let plugin = Plugin::music()
        .manifest(ACTIVITY, "")
        .without("client.wasm")
        .without("assets/cover.png")
        .without("assets/buttons/skip.webp")
        .without("assets/start.wav")
        .without("l10n/pt-BR.ftl");
    let package = plugin.read().expect("a plugin of commands");
    assert_eq!(
        (&package.parts().assets, &package.parts().code),
        (&None, &None)
    );
}

#[test]
fn what_has_to_be_there_is_named() {
    for name in [
        "plugin.toml",
        "server.wasm",
        "icon.png",
        "l10n/en.ftl",
        "LICENSES.txt",
    ] {
        assert_eq!(
            Plugin::music().without(name).refused(),
            PackageError::Missing(name)
        );
    }
}

#[test]
fn a_page_and_a_client_part_come_together() {
    let plugin = Plugin::music().without("client.wasm");
    assert_eq!(plugin.refused(), PackageError::PageWithoutClient);
    let plugin = Plugin::music().manifest("\"page\"", "\"nothing\"");
    assert_eq!(plugin.refused(), PackageError::ClientWithoutPage);
    plugin.without("client.wasm").read().expect("neither");
    assert_eq!(
        Plugin::music().manifest(ACTIVITY, "").refused(),
        PackageError::ClientWithoutPage
    );
}

#[test]
fn nothing_else_has_a_place() {
    for name in [
        "README.md",
        "face.toml",
        "plugin.TOML.txt",
        "assets/font.ttf",
        "assets/picture.jpg",
        "assets/picture.PNG",
        "assets/noend",
        "assets.png",
        "l10n/en.txt",
        "l10n/de/a.ftl",
        "l10n/pt_BR.ftl",
        "l10n/EN-gb.ftl",
        "l10n/e.ftl",
        "server/server.wasm",
    ] {
        let plugin = Plugin::music().with(name, "");
        assert_eq!(plugin.refused(), PackageError::Place(name.into()));
    }
}

#[test]
fn a_file_has_no_more_than_its_place() {
    for (name, most) in [
        ("plugin.toml", MAX_MANIFEST_LEN),
        ("server.wasm", MAX_SERVER_CODE_LEN),
        ("client.wasm", MAX_CODE_LEN),
        ("icon.png", MAX_ICON_LEN),
        ("l10n/pt-BR.ftl", MAX_TEXTS_LEN),
        ("LICENSES.txt", MAX_LICENCES_LEN),
    ] {
        let error = Plugin::music().with(name, vec![b'\n'; most + 1]).refused();
        assert_eq!(
            error,
            PackageError::FileTooLarge {
                file: name.into(),
                most
            }
        );
    }
    let texts = long_texts(MAX_TEXTS_LEN);
    Plugin::music()
        .with("l10n/pt-BR.ftl", texts)
        .read()
        .expect("the longest texts");
}

#[test]
fn there_are_no_more_languages_and_assets_than_allowed() {
    let languages = |count: usize| {
        // en, pt-BR, and tags of three letters.
        (2..count).fold(Plugin::music(), |plugin, index| {
            let letter = |value: usize| char::from(b'a' + (value % 26) as u8);
            plugin.with(
                &format!("l10n/q{}{}.ftl", letter(index / 26), letter(index)),
                "",
            )
        })
    };
    languages(MAX_LANGUAGES).read().expect("the most languages");
    assert_eq!(
        languages(MAX_LANGUAGES + 1).refused(),
        PackageError::TooManyLanguages(MAX_LANGUAGES + 1)
    );
    let assets = |count: usize| {
        (3..count).fold(Plugin::music(), |plugin, index| {
            plugin.with(&format!("assets/{index}.png"), png(1, 1))
        })
    };
    assets(MAX_ASSET_FILES).read().expect("the most assets");
    assert_eq!(
        assets(MAX_ASSET_FILES + 1).refused(),
        PackageError::TooManyAssets(MAX_ASSET_FILES + 1)
    );
}

#[test]
fn assets_have_a_most_together() {
    let mut half = png(1, 1);
    half.resize(32 << 20, 0);
    let plugin = Plugin::music()
        .without("assets/start.wav")
        .without("assets/cover.png")
        .without("assets/buttons/skip.webp")
        .with("assets/a.png", half.clone())
        .with("assets/b.png", half);
    plugin.read().expect("64 MiB");
    assert_eq!(
        plugin.with("assets/c.png", png(1, 1)).refused(),
        PackageError::AssetsTooLarge
    );
}

#[test]
fn pictures_have_the_size_that_is_allowed() {
    let error = |plugin: &Plugin| match plugin.refused() {
        PackageError::Picture { file, error } => (file, error),
        other => panic!("{other}"),
    };
    for (width, height) in [(255, 256), (256, 512)] {
        let plugin = Plugin::music().with("icon.png", png(width, height));
        assert_eq!(
            error(&plugin),
            ("icon.png".into(), PictureError::IconSize { width, height })
        );
    }
    for (width, height) in [(4097, 1), (1, 4097), (0, 1)] {
        let plugin = Plugin::music().with("assets/cover.png", png(width, height));
        let expected = PictureError::Size { width, height };
        assert_eq!(error(&plugin), ("assets/cover.png".into(), expected));
    }
    let name = "assets/buttons/skip.webp";
    Plugin::music()
        .with(name, webp(4096, 4096))
        .read()
        .expect("the largest");
    let plugin = Plugin::music().with(name, webp(4097, 1));
    let expected = PictureError::Size {
        width: 4097,
        height: 1,
    };
    assert_eq!(error(&plugin), (name.into(), expected));
    // Each is of the kind its name says.
    for (name, contents) in [
        ("icon.png", webp(256, 256)),
        ("assets/cover.png", webp(1, 1)),
        ("assets/buttons/skip.webp", png(1, 1)),
        ("assets/cover.png", Vec::new()),
    ] {
        let plugin = Plugin::music().with(name, contents);
        assert_eq!(error(&plugin), (name.into(), PictureError::Kind));
    }
}

#[test]
fn a_sound_is_short_and_what_the_client_plays() {
    let error =
        |contents: Vec<u8>| match Plugin::music().with("assets/start.wav", contents).refused() {
            PackageError::Sound { file, error } => {
                assert_eq!(file, "assets/start.wav");
                error
            }
            other => panic!("{other}"),
        };
    // Three seconds are in the plugin that is right.
    assert_eq!(error(wav(3 * 48_000 + 1)), SoundError::TooLong);
    // An editor writes lists of its own into the file, but not of any length.
    let beside = |len: usize| {
        let head = [b"LIST", &(len as u32).to_le_bytes()[..]].concat();
        [wav(10), head, vec![0; len]].concat()
    };
    let most = MAX_SOUND_LEN - beside(0).len();
    let with = |contents| Plugin::music().with("assets/start.wav", contents);
    with(beside(most)).read().expect("as large as may be");
    assert_eq!(read_sound(&beside(most)), Ok(&[0; 20][..]));
    assert_eq!(read_sound(&beside(most + 1)), Err(SoundError::TooLarge));
    // It is not even unpacked.
    assert!(matches!(
        with(beside(most + 1)).refused(),
        PackageError::FileTooLarge {
            most: MAX_SOUND_LEN,
            ..
        }
    ));
    let changed = |at: usize, value: u8| {
        let mut file = wav(10);
        file[at] = value;
        file
    };
    // No PCM, two channels, another rate, eight bits.
    for (at, value) in [(20, 3), (22, 2), (25, 0xAC), (34, 8)] {
        assert_eq!(error(changed(at, value)), SoundError::Format);
    }
    let whole = wav(10);
    for broken in [
        b"".to_vec(),
        b"OggS".to_vec(),
        whole[..whole.len() - 1].to_vec(),
        whole[..36].to_vec(),
    ] {
        assert_eq!(error(broken), SoundError::Kind);
    }
    assert_eq!(
        error([&whole[..12], &whole[36..]].concat()),
        SoundError::Kind,
        "no format"
    );
    // A chunk of an odd length before the samples.
    let list = [&whole[..36], b"LIST\x03\0\0\0abc\0", &whole[36..]].concat();
    Plugin::music()
        .with("assets/start.wav", list)
        .read()
        .expect("another chunk");
}

#[test]
fn the_texts_the_manifest_names_are_there_in_english() {
    let error = |plugin: Plugin| match plugin.refused() {
        PackageError::Texts { file, error } => (file, error),
        other => panic!("{other}"),
    };
    let english = |error| ("l10n/en.ftl".to_owned(), error);
    for (line, key) in [
        ("plugin-name = Music\n", "plugin-name"),
        ("plugin-summary = Plays music in a room\n", "plugin-summary"),
        (
            "plugin-notice = The service has terms of its own\n",
            "plugin-notice",
        ),
        (
            "setting-client-secret-hint = The service gives it to those who ask\n",
            "setting-client-secret-hint",
        ),
        ("setting-start = When somebody opens it\n", "setting-start"),
        ("start-stopped = Wait\n", "start-stopped"),
        ("command-play = Plays a track\n", "command-play"),
        (
            "command-play-arguments = link or words\n",
            "command-play-arguments",
        ),
    ] {
        let plugin = Plugin::music().english(line, "");
        assert_eq!(error(plugin), english(TextsError::Missing(key.into())));
    }
    // An attribute alone is no text, and an argument would never come.
    for text in [
        "plugin-name =\n    .title = Music\n",
        "plugin-name = { $name }\n",
        "plugin-name = { \"Music\" }\n",
    ] {
        let plugin = Plugin::music().english("plugin-name = Music\n", text);
        assert_eq!(
            error(plugin),
            english(TextsError::NotPlain("plugin-name".into()))
        );
    }
}

/// They stand beside words of the client, one where it says whose page this
/// is.
#[test]
fn the_texts_the_manifest_names_are_one_plain_line_in_every_language() {
    let with = |file: &str, text: &str| match file {
        "l10n/en.ftl" => Plugin::music().with(file, format!("{}{text}", english_without_names())),
        _ => Plugin::music().with(file, text),
    };
    let error = |file: &str, text: &str| match with(file, text).refused() {
        PackageError::Texts { file: named, error } => {
            assert_eq!(named, file);
            error
        }
        other => panic!("{other}"),
    };
    let text =
        |name: &str, summary: &str| format!("plugin-name = {name}\nplugin-summary = {summary}\n");
    for file in ["l10n/en.ftl", "l10n/pt-BR.ftl"] {
        let most = text(&"ü".repeat(64), &"ü".repeat(200));
        with(file, &most).read().expect("the longest");
        with(file, &most.replace('\n', "\r\n"))
            .read()
            .expect("the lines of Windows");
        assert_eq!(
            error(file, &text("a", &"ü".repeat(201))),
            TextsError::NamedTooLong("plugin-summary".into())
        );
        let too_long = TextError::TooLong { chars: 65, max: 64 };
        let (key, name) = ("plugin-name".to_owned(), "ü".repeat(65));
        assert_eq!(
            error(file, &text(&name, "a")),
            TextsError::Named {
                key,
                error: too_long.into()
            }
        );
        assert_eq!(
            error(file, &text("a", "\r\r")),
            TextsError::Named {
                key: "plugin-summary".into(),
                error: TextError::Empty.into()
            }
        );
        // The start of a direction of its own, a space that is not drawn, a
        // control character, a second line and a line of its own.
        for (broken, character) in [
            ("a\u{202E}b", '\u{202E}'),
            ("a\u{2066}b", '\u{2066}'),
            ("a\u{200B}b", '\u{200B}'),
            ("a\u{7}b", '\u{7}'),
            ("a\n    b", '\n'),
            ("a\u{2028}b", '\u{2028}'),
        ] {
            let forbidden = |key: &str| TextsError::Named {
                key: key.into(),
                error: LineError::Rule(TextError::Forbidden {
                    character,
                    index: 1,
                }),
            };
            assert_eq!(error(file, &text(broken, "a")), forbidden("plugin-name"));
            assert_eq!(error(file, &text("a", broken)), forbidden("plugin-summary"));
        }
        // Who shows a text takes it out of the file: what the rule for names
        // would cut off or compose is still in it there.
        let not_normal = |key: &str| TextsError::Named {
            key: key.into(),
            error: LineError::NotNormal,
        };
        for end in ['\u{2028}', '\u{2029}', '\u{85}', '\u{B}', '\t', '\u{A0}'] {
            for broken in [format!("{end}Music"), format!("Music{end}")] {
                assert_eq!(error(file, &text(&broken, "a")), not_normal("plugin-name"));
                assert_eq!(
                    error(file, &text("a", &broken)),
                    not_normal("plugin-summary")
                );
            }
        }
        // More than 64 characters that are fewer when they are cut and
        // composed.
        for broken in [
            format!("Music{}", "\u{2028}".repeat(500)),
            format!("{}Music", "\u{A0}".repeat(5000)),
            "u\u{308}".repeat(40),
        ] {
            assert_eq!(error(file, &text(&broken, "a")), not_normal("plugin-name"));
        }
        let decomposed = text("a", "u\u{308}");
        assert_eq!(error(file, &decomposed), not_normal("plugin-summary"));
        // Nothing but a space that is no space of Fluent.
        let empty = TextsError::Named {
            key: "plugin-name".into(),
            error: TextError::Empty.into(),
        };
        assert_eq!(error(file, &text("\u{A0}", "a")), empty);
        assert_eq!(
            error(file, &text("a", "\u{A0}")),
            not_normal("plugin-summary")
        );
    }
}

/// A client does not trust the server to have looked.
#[test]
fn a_client_holds_the_texts_of_a_face_to_the_same_rule() {
    let face = |name: &str| {
        let of_a_face = |file: &str| file == "icon.png" || file.starts_with("l10n/");
        let plugin =
            Plugin::music().english("plugin-name = Music\n", &format!("plugin-name = {name}\n"));
        let mut files = vec![File::deflated("face.toml", MANIFEST.as_bytes())];
        let own = plugin.files.iter().filter(|(file, _)| of_a_face(file));
        files.extend(own.map(|(file, contents)| File::deflated(file, contents)));
        Face::read(&archive(&files))
    };
    face("Music").expect("a face");
    for name in ["\u{2028}Music", "Music\u{85}", "Mu\u{308}sic"] {
        match face(name) {
            Err(PackageError::Texts {
                error: TextsError::Named { error, .. },
                ..
            }) => assert_eq!(error, LineError::NotNormal, "{name:?}"),
            other => panic!("{name:?}: {other:?}"),
        }
    }
}

/// The sizes they state are enough to refuse them.
#[test]
fn texts_that_are_too_large_together_are_not_unpacked() {
    // Their contents are not what their checksums say: whoever unpacked one
    // would see that first.
    let mut files = Plugin::music().packed();
    for language in ["aa", "ab", "ae", "af"] {
        let texts = File::deflated(&format!("l10n/{language}.ftl"), &vec![b'\n'; 250 << 10]);
        files.push(texts.both(|header| header.checksum ^= 1));
    }
    let too_large = |bytes: &[u8]| {
        let error = Package::read(bytes).expect_err("too large a face");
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
    };
    // The icon counts, too.
    let mut icon = png(256, 256);
    icon.resize(100 << 10, 0);
    files.retain(|file| file.local.name != b"icon.png");
    files.push(File::deflated("icon.png", &icon));
    too_large(&archive(&files));
}

#[test]
fn texts_are_fluent() {
    let error = |contents: &[u8]| match Plugin::music().with("l10n/pt-BR.ftl", contents).refused() {
        PackageError::Texts { error, .. } => error,
        other => panic!("{other}"),
    };
    assert_eq!(error(b"\xFF"), TextsError::NotText);
    let broken = error(b"one = 1\ntwo = { $a\n");
    assert!(
        matches!(broken, TextsError::Syntax { line: 2, .. }),
        "{broken}"
    );
    let long = format!("one = 1\ntwo = {}\n", "a".repeat(16 << 10));
    assert_eq!(error(long.as_bytes()), TextsError::TooLong { line: 2 });
    let deep = format!("one = {}", "{".repeat(65));
    assert_eq!(
        error(deep.as_bytes()),
        TextsError::TooManyBrackets { line: 1 }
    );
    // Who made it is told where it is.
    let plugin = Plugin::music().with("l10n/pt-BR.ftl", b"one = 1\ntwo = { NUMBER($a) }\n");
    let said = plugin.refused().to_string();
    let named = "the message two at line 2 uses a function";
    assert!(
        said.contains("l10n/pt-BR.ftl") && said.contains(named),
        "{said}"
    );
}

#[test]
fn files_for_people_are_text() {
    let plugin = Plugin::music().with("LICENSES.txt", b"\xFF".to_vec());
    assert_eq!(
        plugin.refused(),
        PackageError::NotText("LICENSES.txt".into())
    );
    let plugin = Plugin::music().with("plugin.toml", b"\xFF".to_vec());
    assert_eq!(
        plugin.refused(),
        PackageError::Manifest(ManifestError::NotText)
    );
}
