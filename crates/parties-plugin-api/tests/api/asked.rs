//! What a plugin asks for, in writing and in fields, and the texts the owner
//! reads with it.

use parties_plugin_api::NetworkRule;
use parties_plugin_api::manifest::Asked;
use parties_proto::plugins::check_approve;
use parties_proto::v2::{
    ApprovePlugin, PluginAbility, PluginAbilityKind, PluginReach, PluginTransport,
};

use crate::made::Plugin;

const EVERYTHING: &str =
    "voice-play = true\nvoice-listen = true\nchat-post = true\nchat-read = true";

fn abilities(plugin: &Plugin) -> Vec<PluginAbility> {
    plugin.read().expect("a plugin").manifest().abilities()
}

#[test]
fn a_manifest_says_what_it_asks_for() {
    let plugin = Plugin::music();
    let package = plugin.read().expect("a plugin");
    let asked = package.manifest().asked();
    let written: Vec<_> = asked.iter().map(ToString::to_string).collect();
    assert_eq!(
        written,
        [
            "voice-play",
            "commands",
            "network api.soundcloud.com",
            "network *.soundcloud.com",
            "network *.sndcdn.com",
        ]
    );
    assert_eq!(
        Asked::Network(NetworkRule::parse("*").expect("a rule")).to_string(),
        "network *"
    );
    // What is approved is this writing, and a server takes it.
    let abilities = package.manifest().abilities();
    let capabilities: Vec<_> = abilities.into_iter().map(|one| one.capability).collect();
    assert_eq!(capabilities, written);
    let approval = ApprovePlugin {
        plugin_id: "app.parties.music".to_owned(),
        version: "1.0.0".to_owned(),
        capabilities,
        sha512: vec![1; 64].into(),
    };
    assert_eq!(check_approve(&approval), Ok(()));
}

#[test]
fn each_thing_a_plugin_asks_for_has_a_kind_of_its_own() {
    let abilities = abilities(&Plugin::music().manifest("voice-play = true", EVERYTHING));
    let kinds: Vec<_> = abilities.iter().map(PluginAbility::kind).collect();
    assert_eq!(
        kinds,
        [
            PluginAbilityKind::VoicePlay,
            PluginAbilityKind::VoiceListen,
            PluginAbilityKind::ChatPost,
            PluginAbilityKind::ChatRead,
            PluginAbilityKind::Commands,
            PluginAbilityKind::Network,
            PluginAbilityKind::Network,
            PluginAbilityKind::Network,
        ]
    );
    let commands = &abilities[4];
    assert_eq!(commands.commands, ["play"]);
    assert!(abilities.iter().all(|one| !one.approved));
}

/// Only what is more than any plugin may keep is asked for.
#[test]
fn more_files_than_the_default_are_asked_for() {
    for (most, asked) in [
        ("64", None),
        ("1", None),
        ("65", Some(65)),
        ("1024", Some(1024)),
    ] {
        let plugin = Plugin::music().manifest("disk-mb = 64", &format!("disk-mb = {most}"));
        let abilities = abilities(&plugin);
        let disk = abilities
            .iter()
            .find(|one| one.kind() == PluginAbilityKind::Disk);
        let disk = disk.map(|one| (one.capability.clone(), one.disk));
        let expected = asked.map(|mib: u64| (format!("disk-mb {mib}"), mib * 1024 * 1024));
        assert_eq!(disk, expected, "{most}");
    }
}

#[test]
fn a_place_in_the_network_is_told_in_its_parts() {
    let reach = |transport: PluginTransport, host: &str, below, port| PluginReach {
        transport: transport.into(),
        host: host.to_owned(),
        below,
        port,
    };
    use PluginTransport::{Http, Tcp, Udp};
    for (entry, expected) in [
        ("*", reach(Http, "", false, 0)),
        ("API.example.org", reach(Http, "api.example.org", false, 0)),
        ("*.example.org", reach(Http, "example.org", true, 0)),
        (
            "tcp://irc.example.org:6697",
            reach(Tcp, "irc.example.org", false, 6697),
        ),
        ("tcp://*:*", reach(Tcp, "", false, 0)),
        (
            "udp://*.example.org:53",
            reach(Udp, "example.org", true, 53),
        ),
        (
            "udp://[2001:db8::1]:*",
            reach(Udp, "[2001:db8::1]", false, 0),
        ),
    ] {
        let plugin = Plugin::music().manifest("\"*.sndcdn.com\"", &format!("\"{entry}\""));
        let abilities = abilities(&plugin);
        let last = abilities.last().and_then(|one| one.network.clone());
        assert_eq!(last, Some(expected), "{entry}");
    }
}

#[test]
fn the_texts_of_the_manifest_are_told_in_the_language_of_whoever_asks() {
    let german = "plugin-name = Musik\nstart-queue = Weiter\nqueued = Nicht benannt\n";
    let plugin = Plugin::music().with("l10n/de.ftl", german);
    let package = plugin.read().expect("a plugin");
    let texts = package.texts();
    for (language, key, said) in [
        ("de", "plugin-name", "Musik"),
        ("de-AT", "plugin-name", "Musik"),
        ("de", "start-queue", "Weiter"),
        // What a language lacks is said in English.
        ("de", "start-stopped", "Wait"),
        ("pt-BR", "plugin-name", "M\u{fa}sica"),
        // It has Portuguese of Brazil, and nothing for all of Portuguese.
        ("pt", "plugin-name", "Music"),
        ("en", "plugin-name", "Music"),
    ] {
        assert_eq!(texts.say(language, key), Some(said), "{language}");
    }
    // Unknown, empty or damaged: English.
    let long = "x".repeat(100_000);
    for language in ["fi", "", "-", "../de", "de\0", "\u{1f0a1}", &long] {
        let said = texts.say(language, "setting-start");
        assert_eq!(said, Some("When somebody opens it"));
    }
    // What the manifest does not name is the plugin's own.
    assert_eq!(texts.say("de", "queued"), None);
    assert_eq!(texts.say("de", "nothing"), None);
}
