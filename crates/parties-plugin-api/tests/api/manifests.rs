//! Every rule of the table in section 3, broken by itself.

use parties_plugin_api::manifest::{
    Activity, ChannelKind, Choice, Command, Fault, Opens, Setting, SettingKind,
};
use parties_plugin_api::{
    ApiVersion, Face, HostError, Manifest, ManifestError, NetworkRuleError, PackageError,
};

use crate::made::{File, MANIFEST, Plugin, archive, replaced};

/// Reads the manifest with one place written otherwise.
pub fn changed(from: &str, to: &str) -> Result<Manifest, ManifestError> {
    Manifest::parse(&replaced(MANIFEST, from, to))
}

/// Holds a change to break one rule, that of `key`, and gives what it says.
#[track_caller]
pub fn fault(from: &str, to: &str, key: &str) -> Fault {
    match changed(from, to).expect_err(to) {
        ManifestError::Key { key: named, fault } => {
            assert_eq!(named, key, "{fault}");
            fault
        }
        other => panic!("{to}: {other}"),
    }
}

#[track_caller]
pub fn rule(from: &str, to: &str, key: &str) {
    let fault = fault(from, to, key);
    assert!(matches!(fault, Fault::Rule(_)), "{to}: {fault}");
}

#[test]
fn a_manifest_says_what_is_written() {
    let manifest = Manifest::parse(MANIFEST).expect("the manifest");
    let plugin = &manifest.face.plugin;
    assert_eq!(plugin.id.as_str(), "app.parties.music");
    assert_eq!(plugin.version.to_string(), "1.0.0");
    assert_eq!(plugin.api, ApiVersion { major: 1, minor: 0 });
    assert_eq!(
        (plugin.name.as_str(), plugin.summary.as_str()),
        ("plugin-name", "plugin-summary")
    );
    assert_eq!(plugin.publisher, "Parties");
    assert_eq!(plugin.notice.as_deref(), Some("plugin-notice"));
    let activity = Activity {
        channels: vec![ChannelKind::Voice],
        per_channel: 1,
        opens: Opens::Page,
    };
    assert_eq!(manifest.face.activity, Some(activity));

    let capabilities = &manifest.capabilities;
    let network: Vec<String> = capabilities
        .network
        .iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(
        network,
        ["api.soundcloud.com", "*.soundcloud.com", "*.sndcdn.com"]
    );
    assert!(capabilities.voice_play && capabilities.commands);
    assert!(!capabilities.voice_listen && !capabilities.chat_post && !capabilities.chat_read);

    let limits = manifest.limits;
    assert_eq!((limits.memory_mb, limits.disk_mb), (128, 64));
    assert_eq!((limits.processor_percent, limits.connections), (100, 64));

    let choice = |value: &str, label: &str| Choice {
        value: value.into(),
        label: label.into(),
    };
    let settings = [
        Setting {
            key: "client-secret".into(),
            label: "setting-client-secret".into(),
            hint: Some("setting-client-secret-hint".into()),
            required: true,
            kind: SettingKind::Secret { most: 1024 },
        },
        Setting {
            key: "start".into(),
            label: "setting-start".into(),
            hint: None,
            required: false,
            kind: SettingKind::Choice {
                choices: vec![
                    choice("queue", "start-queue"),
                    choice("stopped", "start-stopped"),
                ],
                default: Some("queue".into()),
            },
        },
    ];
    assert_eq!(manifest.settings, settings);
    let command = Command {
        name: "play".into(),
        summary: "command-play".into(),
        arguments: Some("command-play-arguments".into()),
    };
    assert_eq!(manifest.face.commands, [command]);
    assert_eq!(manifest.text_keys().count(), 10);
}

#[test]
fn the_example_of_the_document_is_this_manifest() {
    let document =
        include_str!("../../../../docs/architecture/21-plugins.md").replace("\r\n", "\n");
    let example = document.split("```toml\n").nth(1).expect("the example");
    let example = example.split("```").next().expect("its end");
    assert_eq!(Manifest::parse(example), Manifest::parse(MANIFEST));
}

#[test]
fn what_is_left_out_has_its_default() {
    let plugin = MANIFEST
        .split("[activity]")
        .next()
        .expect("the first table");
    let manifest = Manifest::parse(plugin).expect("the least there is");
    assert_eq!(manifest.face.activity, None);
    assert_eq!(manifest.capabilities, Default::default());
    let limits = manifest.limits;
    assert_eq!((limits.memory_mb, limits.disk_mb), (64, 64));
    assert_eq!((limits.processor_percent, limits.connections), (25, 32));
    let manifest = changed("per-channel = 1\n", "").expect("one at a time");
    assert_eq!(manifest.face.activity.expect("the activity").per_channel, 1);
}

#[test]
fn a_file_that_is_no_manifest_is_refused() {
    let error = Manifest::parse("[plugin]\nid = \n").expect_err("no value");
    assert!(
        matches!(error, ManifestError::Syntax { line: 2, .. }),
        "{error}"
    );
    let error = changed("[limits]", "[activity]").expect_err("a table twice");
    assert!(matches!(error, ManifestError::Syntax { .. }), "{error}");
    let long = format!("{MANIFEST}#{}", "x".repeat(64 * 1024));
    assert_eq!(Manifest::parse(&long), Err(ManifestError::TooLong));
}

/// Dots in brackets in brackets, each few enough for the parser of TOML.
fn dots_in_brackets(brackets: usize, dots: usize) -> String {
    let open = format!("{{{}b=", "b.".repeat(dots)).repeat(brackets);
    format!("a={open}1{}\n", "}".repeat(brackets))
}

/// Without the limit this ends the program: its stack is full.
#[test]
fn tables_and_lists_do_not_lie_too_deep() {
    let header = format!("[{}a]\n", "a.".repeat(70));
    let dotted = format!("{}b = ", "b.".repeat(70));
    let lists = format!("{}{}\n", "[".repeat(70), "]".repeat(70));
    let headers: String = (1..40)
        .map(|parts| format!("[[{}]]\n", vec!["a"; parts].join(".")))
        .collect();
    for deep in [
        dots_in_brackets(78, 78),
        dots_in_brackets(78, 20),
        [header.as_str(), &dotted, &lists].concat(),
        header.clone(),
        headers,
        format!("{dotted}1\n"),
        format!("a = {lists}"),
    ] {
        let too_deep = |error| matches!(error, ManifestError::TooDeep { .. });
        assert!(too_deep(Manifest::parse(&deep).expect_err("too deep")));
        // The same in a package and in what a client fetches of it.
        match Plugin::music().with("plugin.toml", deep.as_str()).refused() {
            PackageError::Manifest(error) => assert!(too_deep(error)),
            other => panic!("{other}"),
        }
        let face = Plugin::music().with("face.toml", deep).files;
        let belongs =
            |name: &str| name.starts_with("l10n/") || matches!(name, "face.toml" | "icon.png");
        let face: Vec<File> = face
            .iter()
            .filter(|(name, _)| belongs(name))
            .map(|(name, contents)| File::deflated(name, contents))
            .collect();
        match Face::read(&archive(&face)) {
            Err(PackageError::Manifest(error)) => assert!(too_deep(error)),
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn eight_levels_are_allowed_and_dots_in_a_text_are_none() {
    let unknown = |text: String| match Manifest::parse(&format!("{MANIFEST}{text}")) {
        Err(ManifestError::Key { fault, .. }) => assert_eq!(fault, Fault::Unknown, "{text}"),
        other => panic!("{text}: {other:?}"),
    };
    let too_deep = |text: String| {
        let error = Manifest::parse(&format!("{MANIFEST}{text}")).expect_err("too deep");
        let line = MANIFEST.lines().count() + text.lines().count();
        assert_eq!(error, ManifestError::TooDeep { line }, "{text}");
    };
    unknown(format!("[x]\ny = {}1{}\n", "[".repeat(6), "]".repeat(6)));
    too_deep(format!("[x]\ny = {}1{}\n", "[".repeat(7), "]".repeat(7)));
    unknown("[x]\na.b.c.d.e.f.g = 1\n".to_owned());
    too_deep("[x]\na.b.c.d.e.f.g.h = 1\n".to_owned());
    unknown("[x.y.z.u]\n".to_owned());
    too_deep("[x.y.z.u.v]\n".to_owned());
    unknown("[x]\n# a.b.c.d.e.f.g.h.i.{[{[\n'a.b.c.d.e.f.g.h.i' = \"{[{[{[{[{[\"\n".to_owned());
    unknown("[x]\ny = [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0]\n".to_owned());
}

#[test]
fn an_unknown_key_is_named() {
    for (from, to, key) in [
        ("[plugin]\n", "[plugin]\nicon = \"x\"\n", "plugin.icon"),
        (
            "[activity]\n",
            "[activity]\nper_channel = 1\n",
            "activity.per_channel",
        ),
        (
            "[capabilities]\n",
            "[capabilities]\nfiles = true\n",
            "capabilities.files",
        ),
        ("[limits]\n", "[limits]\nthreads = 1\n", "limits.threads"),
        (
            "required = true\n",
            "required = true\nstep = 1\n",
            "setting[1].step",
        ),
        (
            "name = \"play\"\n",
            "name = \"play\"\nalias = \"p\"\n",
            "command[1].alias",
        ),
        (
            "label = \"start-queue\" }",
            "label = \"start-queue\", icon = 1 }",
            "setting[2].choices[1].icon",
        ),
        ("[limits]\n", "[server]\n[limits]\n", "server"),
        ("[limits]\n", "[\"a\\u001B[2J\"]\n[limits]\n", "a\\u{1b}[2J"),
    ] {
        assert_eq!(fault(from, to, key), Fault::Unknown);
    }
}

#[test]
fn a_key_that_has_to_be_there_is_named() {
    for (line, key) in [
        ("id = \"app.parties.music\"\n", "plugin.id"),
        ("version = \"1.0.0\"\n", "plugin.version"),
        ("api = \"1.0\"\n", "plugin.api"),
        ("name = \"plugin-name\"\n", "plugin.name"),
        ("summary = \"plugin-summary\"\n", "plugin.summary"),
        ("publisher = \"Parties\"\n", "plugin.publisher"),
        ("channels = [\"voice\"]\n", "activity.channels"),
        ("opens = \"page\"\n", "activity.opens"),
        ("key = \"client-secret\"\n", "setting[1].key"),
        ("kind = \"secret\"\n", "setting[1].kind"),
        ("label = \"setting-client-secret\"\n", "setting[1].label"),
        ("value = \"stopped\", ", "setting[2].choices[2].value"),
        (", label = \"start-stopped\"", "setting[2].choices[2].label"),
        ("name = \"play\"\n", "command[1].name"),
        ("summary = \"command-play\"\n", "command[1].summary"),
    ] {
        assert_eq!(fault(line, "", key), Fault::Missing);
    }
    assert_eq!(
        Manifest::parse(""),
        Err(ManifestError::Key {
            key: "plugin".into(),
            fault: Fault::Missing
        })
    );
}

#[test]
fn a_value_of_another_kind_is_named() {
    for (from, to, key) in [
        ("\"app.parties.music\"", "1", "plugin.id"),
        (
            "channels = [\"voice\"]",
            "channels = \"voice\"",
            "activity.channels",
        ),
        (
            "per-channel = 1",
            "per-channel = \"1\"",
            "activity.per-channel",
        ),
        (
            "voice-play = true",
            "voice-play = 1",
            "capabilities.voice-play",
        ),
        ("memory-mb = 128", "memory-mb = 1.5", "limits.memory-mb"),
        (
            "required = true",
            "required = \"yes\"",
            "setting[1].required",
        ),
        ("[limits]", "[[limits]]", "limits"),
        ("[[command]]", "[command]", "command"),
    ] {
        let fault = fault(from, to, key);
        assert!(matches!(fault, Fault::Kind(_)), "{to}: {fault}");
    }
}

#[test]
fn an_id_is_a_reversed_domain_name() {
    let id = "\"app.parties.music\"";
    let longest = format!("a.{}", "b".repeat(62));
    for right in [
        "a.b",
        "a.b.c.d.e.f.g.h",
        "0-9.x",
        "common.x",
        "com10.x",
        &longest,
    ] {
        changed(id, &format!("{right:?}")).expect(right);
    }
    let long = format!("{longest}b");
    for wrong in [
        "",
        "music",
        "a..b",
        ".a.b",
        "a.b.",
        "a.b.c.d.e.f.g.h.i",
        "App.parties",
        "a.b_c",
        "a.b/c",
        "a.ü",
        &long,
        "con.x",
        "nul.x",
        "com1.x",
        "lpt9.x",
    ] {
        rule(id, &format!("{wrong:?}"), "plugin.id");
    }
}

#[test]
fn versions_are_read_and_known() {
    changed("\"1.0.0\"", "\"2.1.0-beta.1\"").expect("a preview");
    rule("\"1.0.0\"", "\"1.0\"", "plugin.version");
    let long = format!("\"1.0.0-{}\"", "a".repeat(60));
    assert_eq!(
        fault("\"1.0.0\"", &long, "plugin.version"),
        Fault::TooLong { most: 64 }
    );
    rule("\"1.0\"", "\"1\"", "plugin.api");
    for (text, major, minor) in [("\"1.1\"", 1, 1), ("\"2.0\"", 2, 0), ("\"0.9\"", 0, 9)] {
        let api = ApiVersion { major, minor };
        assert_eq!(fault("\"1.0\"", text, "plugin.api"), Fault::Api { api });
    }
}

#[test]
fn a_text_is_the_key_of_a_message() {
    let long = format!("\"{}\"", "k".repeat(65));
    for (from, key) in [
        ("\"plugin-name\"", "plugin.name"),
        ("\"plugin-summary\"", "plugin.summary"),
        ("\"plugin-notice\"", "plugin.notice"),
        ("\"setting-start\"", "setting[2].label"),
        ("\"setting-client-secret-hint\"", "setting[1].hint"),
        ("\"start-queue\"", "setting[2].choices[1].label"),
        ("\"command-play\"", "command[1].summary"),
        ("\"command-play-arguments\"", "command[1].arguments"),
    ] {
        rule(from, "\"Plays music\"", key);
        rule(from, "\"\"", key);
        rule(from, "\"1st\"", key);
        assert_eq!(fault(from, &long, key), Fault::TooLong { most: 64 });
    }
    changed("\"plugin-name\"", "\"Plugin_name-2\"").expect("every letter there is");
}

#[test]
fn a_publisher_is_a_name() {
    for wrong in [
        "\"\"",
        "\"  \"",
        "\"a\\nb\"",
        "\"\\u202Eseitrap\"",
        &format!("{:?}", "p".repeat(65)),
    ] {
        let fault = fault("\"Parties\"", wrong, "plugin.publisher");
        assert!(matches!(fault, Fault::Name(_)), "{wrong}: {fault}");
    }
}

#[test]
fn an_activity_runs_in_channels_there_are() {
    let voice = "[\"voice\"]";
    let manifest = changed(voice, "[\"text\", \"voice\"]").expect("both");
    let channels = manifest.face.activity.expect("the activity").channels;
    assert_eq!(channels, [ChannelKind::Text, ChannelKind::Voice]);
    rule(voice, "[]", "activity.channels");
    rule(voice, "[\"video\"]", "activity.channels");
    assert_eq!(
        fault(voice, "[\"voice\", \"voice\"]", "activity.channels"),
        Fault::Repeated
    );
    rule("\"page\"", "\"window\"", "activity.opens");
    changed("per-channel = 1", "per-channel = 64").expect("as many as a server has");
    for wrong in ["per-channel = 0", "per-channel = 65", "per-channel = -1"] {
        let range = Fault::Range { least: 1, most: 64 };
        assert_eq!(
            fault("per-channel = 1", wrong, "activity.per-channel"),
            range
        );
    }
}

#[test]
fn a_capability_is_true_or_missing() {
    for name in ["voice-play", "voice-listen", "chat-post", "chat-read"] {
        let key = format!("capabilities.{name}");
        rule("voice-play = true", &format!("{name} = false"), &key);
        changed("voice-play = true", &format!("{name} = true")).expect(name);
    }
}

#[test]
fn an_entry_of_the_network_is_a_rule() {
    let network = "[\"api.soundcloud.com\", \"*.soundcloud.com\", \"*.sndcdn.com\"]";
    let entries = |count: usize| {
        let entries: Vec<_> = (0..count)
            .map(|n| format!("\"h{n}.example.org\""))
            .collect();
        format!("[{}]", entries.join(", "))
    };
    assert_eq!(
        changed(network, &entries(32))
            .expect("the most")
            .capabilities
            .network
            .len(),
        32
    );
    assert_eq!(
        fault(network, &entries(33), "capabilities.network"),
        Fault::TooMany { most: 32 }
    );
    for (entry, error) in [
        ("https://example.org", NetworkRuleError::Scheme),
        (
            "bücher.example",
            NetworkRuleError::Host(HostError::NotAscii),
        ),
    ] {
        let expected = Fault::Network {
            entry: entry.to_owned(),
            error,
        };
        assert_eq!(
            fault(
                network,
                &format!("[\"*\", {entry:?}]"),
                "capabilities.network"
            ),
            expected
        );
    }
}

/// The owner approves an entry once: two that are kept as one are one.
#[test]
fn an_entry_of_the_network_is_there_once() {
    let network = "[\"api.soundcloud.com\", \"*.soundcloud.com\", \"*.sndcdn.com\"]";
    for (one, again, kept) in [
        ("example.org", "example.org", "example.org"),
        ("example.org", "Example.ORG.", "example.org"),
        ("*", "*", "*"),
        (
            "tcp://Example.org:1",
            "tcp://example.org:01",
            "tcp://example.org:1",
        ),
        (
            "udp://[2001:DB8::0:1]:53",
            "udp://[2001:db8::1]:53",
            "udp://[2001:db8::1]:53",
        ),
        (
            "tcp://[::ffff:192.0.2.1]:80",
            "tcp://192.0.2.1:80",
            "tcp://192.0.2.1:80",
        ),
    ] {
        let both = format!("[{one:?}, \"other.example\", {again:?}]");
        let entry = kept.to_owned();
        assert_eq!(
            fault(network, &both, "capabilities.network"),
            Fault::NetworkTwice { entry }
        );
    }
    let different = "[\"example.org\", \"*.example.org\", \"tcp://example.org:1\", \"udp://example.org:1\", \"tcp://example.org:*\"]";
    let manifest = changed(network, different).expect("five places");
    assert_eq!(manifest.capabilities.network.len(), 5);
}

#[test]
fn a_limit_asks_for_no_more_than_there_is() {
    for (name, now, most) in [
        ("memory-mb", 128, 256),
        ("disk-mb", 64, 1024),
        ("processor-percent", 100, 100),
        ("connections", 64, 128),
    ] {
        let from = format!("{name} = {now}");
        changed(&from, &format!("{name} = {most}")).expect(name);
        for wrong in [0, most + 1] {
            let key = format!("limits.{name}");
            let range = Fault::Range { least: 1, most };
            assert_eq!(fault(&from, &format!("{name} = {wrong}"), &key), range);
        }
    }
}
