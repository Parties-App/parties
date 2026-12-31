//! The list of the plugins (`docs/architecture/21-plugins.md` sections 6 and
//! 8): how large it gets, what a client makes of one that breaks a rule, and
//! what is read off it.

mod common;

use bytes::Bytes;
use common::fixtures;
use parties_proto::bulk::{self, BulkCollector, BulkError};
use parties_proto::limits::{
    MAX_BULK_FRAME_LEN, MAX_PLUGIN_CAPABILITIES, MAX_PLUGIN_CHANNELS, MAX_PLUGIN_CHOICES,
    MAX_PLUGIN_COMMAND_LEN, MAX_PLUGIN_COMMANDS, MAX_PLUGIN_ID_LEN, MAX_PLUGIN_PAGE_ENTRIES,
    MAX_PLUGIN_SETTING_LEN, MAX_PLUGIN_SETTINGS, MAX_PLUGINS,
};
use parties_proto::plugins::{
    ListedPlugin, PluginError, check_approve, listed, page, turned_all_off,
};
use parties_proto::prost::Message as _;
use parties_proto::v2::{
    ApprovePlugin, ClientFrame, ListPlugins, PluginAbility, PluginCause, PluginChoice, PluginEntry,
    PluginInfo, PluginPage, PluginReach, PluginSetting, PluginState, PluginUsage,
    client_frame::Body, response::Payload,
};

const ID: &str = "org.example.quiz";

const MIB: usize = 1024 * 1024;

/// The request of the lists here.
fn asked() -> ClientFrame {
    ClientFrame {
        request_id: 9,
        body: Some(Body::ListPlugins(ListPlugins::default())),
        ..ClientFrame::default()
    }
}

/// The approval is of the package that was listed, and of all it asks for.
#[test]
fn an_approval_is_made_of_what_was_listed() {
    let music = fixtures::plugins::listed_music();
    let approval = music.approval();
    assert_eq!(check_approve(&approval), Ok(()));
    assert_eq!(approval.plugin_id, music.info.id);
    assert_eq!(approval.version, "1.0.0");
    assert_eq!(approval.sha512, music.info.sha512);
    assert_eq!(
        approval.capabilities,
        ["voice-play", "network *.example.org"]
    );
    let without_hash = ApprovePlugin {
        sha512: Bytes::new(),
        ..approval
    };
    assert_eq!(
        check_approve(&without_hash),
        Err(PluginError::BadHash { len: 0 })
    );
}

#[test]
fn that_the_server_turned_all_off_is_seen_until_the_last_is_settled() {
    let with = |cause: PluginCause| {
        let mut plugin = fixtures::plugins::listed_music();
        plugin.info.cause = cause.into();
        plugin
    };
    let settled = [
        with(PluginCause::TurnedOff),
        with(PluginCause::EndedPreparing),
    ];
    assert!(!turned_all_off(&settled));
    assert!(turned_all_off(&[
        with(PluginCause::TurnedOff),
        with(PluginCause::EndedOften)
    ]));
}

/// A place in the network with the longest name. Only one of them has commands.
fn largest_ability(number: usize) -> PluginAbility {
    let commands = if number == 0 { MAX_PLUGIN_COMMANDS } else { 0 };
    PluginAbility {
        kind: 7,
        capability: format!("{number:0>300}"),
        approved: true,
        commands: vec!["c".repeat(MAX_PLUGIN_COMMAND_LEN); commands],
        disk: u64::MAX,
        network: Some(PluginReach {
            transport: 3,
            host: "h".repeat(253),
            below: true,
            port: 65535,
        }),
    }
}

/// A plugin with the most of everything, in letters of four bytes.
fn largest(number: usize) -> ListedPlugin {
    let words = |chars: usize| "\u{1F0A1}".repeat(chars);
    ListedPlugin {
        info: PluginInfo {
            id: format!("{number:0>64}"),
            version: "1".repeat(64),
            name: words(64),
            summary: words(200),
            publisher: words(64),
            enabled: true,
            state: 10,
            reason: words(200),
            abilities: (0..MAX_PLUGIN_CAPABILITIES).map(largest_ability).collect(),
            is_update: true,
            cause: 6,
            sha512: Bytes::from(vec![0xFF; 64]),
            folder_size: Some(u64::MAX),
            works_elsewhere: true,
            channel_kinds: vec![2, 3],
            channel_ids: vec![u64::MAX; MAX_PLUGIN_CHANNELS],
            usage: Some(PluginUsage {
                memory: u64::MAX,
                memory_limit: u64::MAX,
                disk: u64::MAX,
                disk_limit: u64::MAX,
                processor_ms: u64::MAX,
                running_ms: u64::MAX,
            }),
            retry_in_ms: u64::MAX,
            notice: words(200),
        },
        settings: (0..MAX_PLUGIN_SETTINGS)
            .map(|n| PluginSetting {
                key: format!("{n:0>32}"),
                label: words(200),
                kind: 5,
                required: true,
                is_set: true,
                value: "x".repeat(MAX_PLUGIN_SETTING_LEN),
                most_chars: u32::MAX,
                least: 1.0,
                most: 2.0,
                step: 1.0,
                choices: vec![
                    PluginChoice {
                        value: "c".repeat(32),
                        label: words(200),
                    };
                    MAX_PLUGIN_CHOICES
                ],
                hint: words(200),
                is_missing: true,
            })
            .collect(),
    }
}

#[test]
fn the_largest_list_passes_over_its_frames() {
    let all: Vec<_> = (0..MAX_PLUGINS).map(largest).collect();
    let sent = page(all.clone());
    assert_eq!(sent.entries.len(), MAX_PLUGIN_PAGE_ENTRIES);
    // What docs/architecture/21-plugins.md section 6 says: in no language more
    // than this, the entries together and the largest by itself.
    assert!((37 * MIB..38 * MIB).contains(&sent.encoded_len()));
    let largest = sent.entries.iter().map(PluginEntry::encoded_len).max();
    assert!(largest.is_some_and(|len| len <= 40 * 1024), "{largest:?}");
    let frames = bulk::split(9, Payload::ListPlugins(sent)).expect("every entry fits a frame");
    assert!(frames.len() > 1);
    let mut collector = BulkCollector::new(&asked()).expect("a bulk request");
    for frame in frames {
        assert!(frame.encoded_len() <= MAX_BULK_FRAME_LEN);
        collector.push(frame).expect("a part of the page");
    }
    let result = collector.finish().expect("frames came");
    let Some(Payload::ListPlugins(received)) = result.payload else {
        panic!("the page");
    };
    assert_eq!(listed(received), Ok(all));
}

#[test]
fn a_list_that_is_too_long_is_refused_while_it_comes() {
    let mut collector = BulkCollector::new(&asked()).expect("a bulk request");
    let entries = vec![PluginEntry::default(); MAX_PLUGIN_PAGE_ENTRIES + 1];
    let frames = bulk::split(9, Payload::ListPlugins(PluginPage { entries })).expect("splits");
    let refused = frames
        .into_iter()
        .find_map(|frame| collector.push(frame).err());
    assert_eq!(
        refused,
        Some(BulkError::TooManyEntries {
            max: MAX_PLUGIN_PAGE_ENTRIES
        })
    );
}

/// The first two fields of a setting, as a client had them that knows no hint.
#[derive(Clone, PartialEq, prost::Message)]
struct OlderSetting {
    #[prost(string, tag = "1")]
    key: String,
    #[prost(string, tag = "2")]
    label: String,
}

/// A plugin likewise, without a notice.
#[derive(Clone, PartialEq, prost::Message)]
struct OlderInfo {
    #[prost(string, tag = "1")]
    id: String,
}

#[test]
fn a_client_that_knows_neither_notice_nor_hint_goes_on() {
    let ListedPlugin { info, settings } = fixtures::plugins::listed_music();
    assert!(!info.notice.is_empty() && !settings[0].hint.is_empty());
    let older = OlderSetting::decode(&settings[0].encode_to_vec()[..]).expect("a setting");
    let expected = [settings[0].key.clone(), settings[0].label.clone()];
    assert_eq!([older.key, older.label], expected);
    let older = OlderInfo::decode(&info.encode_to_vec()[..]).expect("a plugin");
    assert_eq!(older.id, info.id);
}

#[test]
fn a_list_keeps_settings_with_their_plugin() {
    let music = fixtures::plugins::listed_music();
    let entries = page(vec![music.clone()]).entries;
    assert_eq!(entries.len(), 4);
    assert_eq!(
        listed(PluginPage {
            entries: entries.clone()
        }),
        Ok(vec![music.clone()])
    );
    // Without its plugin a setting belongs to nobody.
    let stray = PluginPage {
        entries: entries[1..].to_vec(),
    };
    assert_eq!(listed(stray), Err(PluginError::Stray));
    // What a later version adds is passed over.
    let mut later = entries;
    later.insert(1, PluginEntry { kind: None });
    assert_eq!(
        listed(PluginPage { entries: later }),
        Ok(vec![music.clone()])
    );

    let too_many = vec![music.clone(); MAX_PLUGINS + 1];
    assert!(matches!(
        listed(page(too_many)),
        Err(PluginError::TooMany { max: 32, .. })
    ));
}

/// One plugin that breaks a rule costs neither the others nor their settings.
#[test]
fn a_plugin_that_cannot_be_read_is_listed_by_its_id_beside_the_others() {
    type Break = fn(&mut ListedPlugin);
    let breaks: [(&str, Break); 12] = [
        ("not finite", |odd| odd.settings[0].step = f64::NAN),
        ("not finite", |odd| odd.settings[1].most = f64::INFINITY),
        ("the summary has 801 bytes", |odd| {
            odd.info.summary = "x".repeat(801);
        }),
        ("the notice has 801 bytes", |odd| {
            odd.info.notice = "x".repeat(801);
        }),
        ("the hint of a setting has 801 bytes", |odd| {
            odd.settings[1].hint = "x".repeat(801);
        }),
        ("the key of a setting is missing", |odd| {
            odd.settings[0].key.clear();
        }),
        ("a capability is named twice", |odd| {
            odd.info.abilities[1] = odd.info.abilities[0].clone();
        }),
        ("17 commands", |odd| {
            odd.info.abilities[0].commands = vec!["c".to_owned(); 17];
        }),
        ("a hash of 63 bytes", |odd| {
            odd.info.sha512 = Bytes::from(vec![1; 63]);
        }),
        ("the label of a choice has 801 bytes", |odd| {
            odd.settings[2].choices[0].label = "x".repeat(801);
        }),
        ("33 settings", |odd| {
            odd.settings = vec![odd.settings[0].clone(); MAX_PLUGIN_SETTINGS + 1];
        }),
        ("the id of the plugin has 101 bytes", |odd| {
            odd.info.id = format!("{ID}x{}", "\u{e9}".repeat(42));
        }),
    ];
    let music = fixtures::plugins::listed_music();
    for (why, break_a_rule) in breaks {
        let mut odd = music.clone();
        break_a_rule(&mut odd);
        let id = odd.info.id.clone();
        let read = listed(page(vec![music.clone(), odd, music.clone()])).expect("a list");
        assert_eq!(read.len(), 3, "{why}");
        assert_eq!((&read[0], &read[2]), (&music, &music), "{why}");
        let left = &read[1].info;
        assert!(!left.id.is_empty() && id.starts_with(&left.id), "{why}");
        assert!(left.id.len() <= MAX_PLUGIN_ID_LEN, "{why}");
        assert!(left.reason.contains(why), "{why}: {}", left.reason);
        assert_eq!(left.state(), PluginState::Unspecified, "{why}");
        assert_eq!(left.version, "", "{why}");
        assert!(read[1].settings.is_empty(), "{why}");
        assert_eq!(listed(page(read.clone())), Ok(read), "{why}");
    }
}
