//! What `ListPlugins` says, in values and in the language of whoever asks.

use parties_plugin_host::Usage;
use parties_proto::plugins::ListedPlugin;
use parties_proto::v2::{
    self, ChannelKind, PluginAbilityKind, PluginCause, PluginState, StatusCode, client_frame::Body,
};
use parties_server::plugins::{FailedBecause, RunState};
use parties_testkit::TestPlugin;

use super::common::playing::NOTHING;
use super::common::plugins::{facts, runs};
use super::common::{Client, Harness, OWNER_SEED};
use super::{
    MUSIC, approve, channels, enable, kept, last_entry, listed, music, remove, set, state, text,
    unapproved,
};

const GERMAN: &str = "name = Musik\nlabel = Eine Einstellung\ndark = Dunkel\n";

fn listed_in(h: &mut Harness, by: Client, language: &str) -> ListedPlugin {
    let list = v2::ListPlugins {
        language: language.to_owned(),
    };
    let page = h.page(by, Body::ListPlugins(list));
    let v2::response::Payload::ListPlugins(page) = page else {
        panic!("a list, not {page:?}");
    };
    let mut plugins = parties_proto::plugins::listed(page)
        .expect("a list")
        .plugins;
    assert_eq!(plugins.len(), 1);
    plugins.remove(0)
}

#[test]
fn the_texts_come_in_the_language_of_whoever_asks() {
    let (mut h, owner) = Harness::open();
    let english = "name = Music\nsummary = Plays\nlabel = A setting\ndark = Dark\nlight = Light\n";
    let look = r#"
[[setting]]
key = "look"
kind = "choice"
label = "label"
choices = [{ value = "dark", label = "dark" }, { value = "light", label = "light" }]
"#;
    let plugin = TestPlugin::new(MUSIC, "1.0.0")
        .with_texts(english)
        .with_settings(look)
        .with_file("l10n/de.ftl", GERMAN.into());
    h.install(owner, &plugin);
    let words = |listed: &ListedPlugin| {
        let setting = &listed.settings[0];
        let choices = setting.choices.iter();
        let choices: Vec<_> = choices
            .map(|choice| format!("{} {}", choice.value, choice.label))
            .collect();
        [
            listed.info.name.clone(),
            listed.info.summary.clone(),
            setting.label.clone(),
            choices.join(", "),
        ]
    };
    let german = [
        "Musik",
        "Plays",
        "Eine Einstellung",
        "dark Dunkel, light Light",
    ];
    for language in ["de", "de-AT"] {
        assert_eq!(words(&listed_in(&mut h, owner, language)), german);
    }
    let english = ["Music", "Plays", "A setting", "dark Dark, light Light"];
    for language in ["", "en", "fi", "\u{0}de", "-"] {
        assert_eq!(words(&listed_in(&mut h, owner, language)), english);
    }
}

/// A person reads that it is an update, and which of what it asks for is new.
#[test]
fn an_update_is_told_from_a_plugin_nobody_has_approved_yet() {
    let (mut h, owner) = Harness::open();
    h.install(owner, &music("1.0.0"));
    // Another version before the first was approved is no update for the owner.
    let more = "voice-play = true\nchat-post = true";
    h.install(owner, &music("1.1.0").asking(more));
    let info = listed(&mut h, owner);
    assert_eq!(unapproved(&info), ["voice-play", "chat-post"]);
    assert!(!info.is_update);

    h.ok(owner, approve(&h, "1.1.0", &["voice-play", "chat-post"]));
    let most = format!("{}\n[limits]\ndisk-mb = 100", super::SETTINGS);
    let larger = music("2.0.0").asking(more).with_settings(&most);
    h.install(owner, &larger);
    let mut h = h.restart();
    let owner = h.join(OWNER_SEED, "Owner");
    let info = listed(&mut h, owner);
    assert_eq!(info.state(), PluginState::NeedsApproval);
    assert!(info.is_update);
    let abilities = info.abilities.iter();
    let abilities: Vec<_> = abilities.map(|one| (one.kind(), one.approved)).collect();
    assert_eq!(
        abilities,
        [
            (PluginAbilityKind::VoicePlay, true),
            (PluginAbilityKind::ChatPost, true),
            (PluginAbilityKind::Disk, false),
        ]
    );
    assert_eq!(info.abilities[2].disk, 100 << 20);

    // One that asks for nothing needs no word, and what comes after it is new.
    let mut h = Harness::open().0;
    let owner = h.join(OWNER_SEED, "Owner");
    h.install(owner, &TestPlugin::new(MUSIC, "1.0.0"));
    h.install(owner, &music("2.0.0"));
    assert!(listed(&mut h, owner).is_update);
}

#[test]
fn a_setting_a_plugin_waits_for_is_marked() {
    let (mut h, owner) = Harness::open();
    h.install(owner, &music("1.0.0"));
    let missing = |h: &mut Harness| -> Vec<String> {
        let plugin = h.plugin_list(owner).remove(0);
        let waits = plugin.settings.into_iter().filter(|one| one.is_missing);
        waits.map(|one| one.key).collect()
    };
    assert_eq!(missing(&mut h), ["token"]);
    h.ok(owner, set(&[("token", super::secret("hush"))]));
    assert!(missing(&mut h).is_empty());
}

/// Somebody goes through the whole page and saves once. The log names every
/// setting, also those one entry has no room for.
#[test]
fn all_settings_of_a_plugin_are_changed_together() {
    let (mut h, owner) = Harness::open();
    let keys: Vec<String> = (10..42).map(|n| format!("a{n}")).collect();
    let settings = keys
        .iter()
        .map(|key| format!("[[setting]]\nkey = \"{key}\"\nkind = \"text\"\nlabel = \"label\"\n"));
    let settings: String = settings.collect();
    h.install(
        owner,
        &TestPlugin::new(MUSIC, "1.0.0").with_settings(&settings),
    );
    let mut changes: Vec<_> = keys.iter().map(|key| (&key[..], text("hello"))).collect();
    let good = set(&changes);
    // The last one is no line: none of the others is taken.
    changes[31].1 = text("two\nlines");
    let status = h.refused_whole(owner, set(&changes), StatusCode::Invalid);
    assert_eq!(status.plugin_setting.expect("which").key, keys[31]);

    let before = h.world.storage().audit_len().expect("the log");
    h.ok(owner, good);
    assert_eq!(kept(&h).settings.len(), 32);
    let after = h.world.storage().audit_len().expect("the log");
    let entries = h
        .world
        .storage()
        .audit_log(usize::try_from(after - before).expect("a few"));
    let entries = entries.expect("the log").into_iter();
    let mut named: Vec<_> = entries
        .flat_map(|entry| entry.changes)
        .map(|change| change.field)
        .collect();
    named.sort_unstable();
    let fields = keys.iter().map(|key| format!("setting.{key}"));
    assert!(named.into_iter().eq(fields));
    h.check();
}

#[test]
fn a_run_that_failed_says_whose_fault_it_is() {
    let (mut h, owner) = Harness::open();
    h.install(owner, &TestPlugin::new(MUSIC, "1.0.0"));
    assert_eq!(listed(&mut h, owner).cause(), PluginCause::TurnedOff);
    h.ok(owner, enable(true));
    assert_eq!(listed(&mut h, owner).cause(), PluginCause::Unspecified);
    for (because, cause) in [
        (FailedBecause::NoRoom, PluginCause::NoRoom),
        (FailedBecause::Plugin, PluginCause::Fault),
        (FailedBecause::Memory, PluginCause::Memory),
        (FailedBecause::NoAnswer, PluginCause::NoAnswer),
        (FailedBecause::Server, PluginCause::Server),
    ] {
        let run = h.plugin_run(MUSIC);
        let failed = RunState::Failed {
            because,
            reason: "it failed".to_owned(),
            retry_at: None,
        };
        h.plugin_became(MUSIC, run, failed);
        let info = listed(&mut h, owner);
        assert_eq!((info.state(), info.cause()), (PluginState::Failed, cause));
    }
}

/// The dialog that removes a plugin says how much it keeps, whether it runs or
/// not.
#[test]
fn how_long_the_files_are_is_known_while_it_runs_and_while_it_does_not() {
    let (mut h, owner) = Harness::open();
    let id = h.install(owner, &TestPlugin::new(MUSIC, "1.0.0"));
    let size = |h: &mut Harness| listed(h, owner).folder_size;
    let counted = |h: &mut Harness, number, size: u64| {
        let outcome = h.world.plugin_folder_counted(number, size, h.now);
        h.absorb(outcome);
    };
    let number = h.world.plugin_number(&id).expect("it is installed");
    assert_eq!(size(&mut h), None, "nobody has counted");
    counted(&mut h, number, 10);
    assert_eq!(size(&mut h), Some(10));
    h.ok(owner, enable(true));
    let run = h.plugin_run(MUSIC);
    let takes = |disk| runs(Usage { disk, ..NOTHING }, |_| ());
    // The run has not looked yet.
    h.plugin_became(MUSIC, run, takes(None));
    assert_eq!(size(&mut h), Some(10));
    h.plugin_became(MUSIC, run, takes(Some(20)));
    assert_eq!(size(&mut h), Some(20));
    h.ok(owner, enable(false));
    assert_eq!(size(&mut h), Some(20));
    h.ok(owner, enable(true));
    let run = h.plugin_run(MUSIC);
    h.plugin_became(MUSIC, run, takes(None));
    assert_eq!(size(&mut h), Some(20), "what the run before left");

    // What is counted too late is of nobody, also when it is there again.
    h.ok(owner, remove(false));
    assert_eq!(h.world.plugin_number(&id), None);
    counted(&mut h, number, 30);
    h.plugin_files_gone();
    h.install(owner, &TestPlugin::new(MUSIC, "1.0.0"));
    counted(&mut h, number, 30);
    assert_eq!(size(&mut h), None);
}

/// It is on in every voice channel whoever adds it sees; where it reads or
/// hears is for the owner to say, and where it cannot work it is not.
#[test]
fn a_plugin_that_was_just_added_is_on_in_the_voice_channels() {
    let (mut h, owner) = Harness::open();
    let voice = h.channel("General");
    let attic = h.create_channel(owner, ChannelKind::Voice, "attic", None);
    h.install(owner, &music("1.0.0"));
    assert!(kept(&h).channels.iter().eq([&voice, &attic]));
    let entry = last_entry(&h);
    let added = entry.changes.iter();
    let added: Vec<_> = added
        .filter(|change| change.field == "channels_added")
        .map(|change| change.after.clone())
        .collect();
    assert_eq!(added.join(", "), format!("{}, {}", voice.0, attic.0));

    // Nothing changes with an update.
    h.ok(owner, channels(&[]));
    h.install(owner, &music("1.1.0"));
    assert!(kept(&h).channels.is_empty());

    for plugin in [
        music("1.0.0").asking("voice-listen = true"),
        music("1.0.0").asking("chat-read = true"),
        // An activity for text channels alone.
        TestPlugin::new(MUSIC, "1.0.0").with_client(),
    ] {
        let (mut h, owner) = Harness::open();
        h.install(owner, &plugin);
        assert!(kept(&h).channels.is_empty());
    }
}

#[test]
fn the_channels_a_plugin_can_work_in_are_told_by_their_kind() {
    let both = vec![ChannelKind::Voice, ChannelKind::Text];
    for (plugin, expected) in [
        (music("1.0.0"), both),
        (
            TestPlugin::new(MUSIC, "1.0.0").with_client(),
            vec![ChannelKind::Text],
        ),
    ] {
        let (mut h, owner) = Harness::open();
        h.install(owner, &plugin);
        let kinds: Vec<_> = listed(&mut h, owner).channel_kinds().collect();
        assert_eq!(kinds, expected);
    }
}

/// A package that is not there leaves what is in the database, and a page that
/// offers to install it again.
#[test]
fn a_plugin_without_its_package_is_listed_with_what_is_known() {
    let (mut h, owner) = Harness::open();
    let package = music("1.0.0");
    h.install(owner, &package);
    h.plugins.packages.clear();
    let mut h = h.restart();
    let owner = h.join(OWNER_SEED, "Owner");
    let info = listed(&mut h, owner);
    assert_eq!(info.state(), PluginState::InstallAgain);
    assert_eq!(info.sha512[..], facts(&package.pack()).sha512);
    assert!(info.abilities.is_empty() && info.name.is_empty());
    h.refused_whole(owner, enable(true), StatusCode::FailedPrecondition);
    // It is off, and stays so when the package is back.
    h.install(owner, &package);
    assert_eq!(state(&mut h, owner), PluginState::NeedsApproval);
}
