//! Plugins on the wire (`docs/architecture/21-plugins.md` sections 6 and 8):
//! the bytes of the requests, what the messages may hold, the list over its
//! frames, and that a secret is not printed.

mod common;

use bytes::{Bytes, BytesMut};
use common::{fixtures, hex};
use parties_proto::bulk::{self, BulkCollector, BulkError};
use parties_proto::frame::FrameCodec;
use parties_proto::limits::{
    MAX_BULK_FRAME_LEN, MAX_CONTROL_FRAME_LEN, MAX_PLUGIN_CAPABILITIES, MAX_PLUGIN_CAPABILITY_LEN,
    MAX_PLUGIN_CHANNELS, MAX_PLUGIN_CHOICES, MAX_PLUGIN_ID_LEN, MAX_PLUGIN_LOG_LINE_LEN,
    MAX_PLUGIN_LOG_LINES, MAX_PLUGIN_PACKAGE_LEN, MAX_PLUGIN_PAGE_ENTRIES,
    MAX_PLUGIN_SETTING_CHANGES, MAX_PLUGIN_SETTING_LEN, MAX_PLUGIN_SETTINGS, MAX_PLUGINS,
};
use parties_proto::plugins::{
    self, ListedPlugin, PluginError, check_approve, check_channels, check_configure, check_id,
    check_install, check_plugin, listed, page,
};
use parties_proto::prost::Message as _;
use parties_proto::snapshot::{ReadyAssembler, ReadyFrames};
use parties_proto::v2::{
    ApprovePlugin, ClientFrame, ConfigurePlugin, FetchPluginLogResult, InstallPlugin, ListPlugins,
    PluginEntry, PluginInfo, PluginLogLine, PluginPage, PluginSecret, PluginSetting,
    PluginSettingChange, PluginState, PluginUsage, Ready, Response, ServerFrame, ServerHandshake,
    SetPluginChannels, client_frame::Body, plugin_setting_change::Value, response::Payload,
    server_frame, server_handshake,
};

const ID: &str = "org.example.quiz";

fn request(request_id: u32, body: Body) -> ClientFrame {
    ClientFrame {
        request_id,
        reason: String::new(),
        body: Some(body),
    }
}

#[test]
fn the_requests_have_these_bytes() {
    // install_plugin = 256: key 82 10.
    let install = Body::InstallPlugin(InstallPlugin {
        size: 300,
        sha512: Bytes::from_static(&[7, 8]),
    });
    assert_eq!(
        request(1, install).encode_to_vec(),
        hex("08 01 82 10 07 08 ac 02 12 02 07 08")
    );
    // configure_plugin = 258: key 92 10. The secret lies in a message.
    let configure = Body::ConfigurePlugin(ConfigurePlugin {
        plugin_id: "a.b".to_owned(),
        changes: vec![PluginSettingChange {
            key: "k".to_owned(),
            value: Some(Value::Secret(PluginSecret {
                value: "s".to_owned(),
            })),
        }],
    });
    assert_eq!(
        request(2, configure).encode_to_vec(),
        hex("08 02 92 10 0f 0a 03 61 2e 62 12 08 0a 01 6b 1a 03 0a 01 73")
    );
    // list_plugins = 262: key b2 10.
    assert_eq!(
        request(3, Body::ListPlugins(ListPlugins {})).encode_to_vec(),
        hex("08 03 b2 10 00")
    );
}

#[test]
fn a_package_is_announced_with_its_size_and_its_hash() {
    let install = |size, hash_len| {
        check_install(&InstallPlugin {
            size,
            sha512: Bytes::from(vec![1; hash_len]),
        })
    };
    let most = MAX_PLUGIN_PACKAGE_LEN as u64;
    assert_eq!(install(1, 64), Ok(()));
    assert_eq!(install(most, 64), Ok(()));
    for size in [0, most + 1, u64::MAX] {
        assert_eq!(install(size, 64), Err(PluginError::BadSize { size }));
    }
    for len in [0, 63, 65] {
        assert_eq!(install(1, len), Err(PluginError::BadHash { len }));
    }
}

#[test]
fn an_id_is_there_and_bounded() {
    assert_eq!(check_id(ID), Ok(()));
    assert_eq!(check_id(&"x".repeat(MAX_PLUGIN_ID_LEN)), Ok(()));
    assert!(matches!(check_id(""), Err(PluginError::Missing(_))));
    assert!(matches!(
        check_id(&"x".repeat(MAX_PLUGIN_ID_LEN + 1)),
        Err(PluginError::TooLong { max: 64, .. })
    ));
}

#[test]
fn an_approval_names_a_version_and_each_capability_once() {
    let approve = |version: &str, capabilities: Vec<String>| {
        check_approve(&ApprovePlugin {
            plugin_id: ID.to_owned(),
            version: version.to_owned(),
            capabilities,
        })
    };
    let many = |count: usize| (0..count).map(|n| format!("network h{n}")).collect();
    assert_eq!(approve("1.0.0", vec![]), Ok(()));
    assert_eq!(approve("1.0.0", many(MAX_PLUGIN_CAPABILITIES)), Ok(()));
    assert!(matches!(
        approve("", vec![]),
        Err(PluginError::Missing("the version"))
    ));
    assert!(matches!(
        approve("1.0.0", many(MAX_PLUGIN_CAPABILITIES + 1)),
        Err(PluginError::TooMany { max: 37, .. })
    ));
    assert!(matches!(
        approve("1.0.0", vec!["x".repeat(MAX_PLUGIN_CAPABILITY_LEN + 1)]),
        Err(PluginError::TooLong { .. })
    ));
    let twice = vec!["chat-post".to_owned(), "chat-post".to_owned()];
    assert!(matches!(
        approve("1.0.0", twice),
        Err(PluginError::Repeated(_))
    ));
}

fn change(key: &str, value: Option<Value>) -> PluginSettingChange {
    PluginSettingChange {
        key: key.to_owned(),
        value,
    }
}

fn configure(changes: Vec<PluginSettingChange>) -> Result<(), PluginError> {
    check_configure(&ConfigurePlugin {
        plugin_id: ID.to_owned(),
        changes,
    })
}

#[test]
fn a_configuration_changes_each_setting_once_and_some_at_a_time() {
    let some = |count: usize| {
        (0..count)
            .map(|n| change(&format!("key-{n}"), None))
            .collect::<Vec<_>>()
    };
    assert_eq!(configure(some(MAX_PLUGIN_SETTING_CHANGES)), Ok(()));
    assert!(matches!(configure(vec![]), Err(PluginError::Missing(_))));
    assert!(matches!(
        configure(some(MAX_PLUGIN_SETTING_CHANGES + 1)),
        Err(PluginError::TooMany { max: 16, .. })
    ));
    assert!(matches!(
        configure(vec![change("a", None), change("a", None)]),
        Err(PluginError::Repeated(_))
    ));
    assert!(matches!(
        configure(vec![change("", None)]),
        Err(PluginError::Missing(_))
    ));
    let long = "x".repeat(MAX_PLUGIN_SETTING_LEN + 1);
    for value in [
        Value::Text(long.clone()),
        Value::Secret(PluginSecret { value: long }),
    ] {
        assert!(matches!(
            configure(vec![change("a", Some(value))]),
            Err(PluginError::TooLong { .. })
        ));
    }
}

#[test]
fn channels_are_named_once() {
    let channels = |channel_ids| {
        check_channels(&SetPluginChannels {
            plugin_id: ID.to_owned(),
            channel_ids,
        })
    };
    assert_eq!(channels(vec![]), Ok(()));
    assert_eq!(channels(vec![1, 2]), Ok(()));
    assert!(matches!(
        channels(vec![1, 1]),
        Err(PluginError::Repeated(_))
    ));
    let too_many = (0..=MAX_PLUGIN_CHANNELS as u64).collect();
    assert!(matches!(
        channels(too_many),
        Err(PluginError::TooMany { .. })
    ));
}

#[test]
fn a_secret_is_not_printed() {
    let secret = "correct horse battery staple";
    let body = Body::ConfigurePlugin(ConfigurePlugin {
        plugin_id: ID.to_owned(),
        changes: vec![change(
            "client-secret",
            Some(Value::Secret(PluginSecret {
                value: secret.to_owned(),
            })),
        )],
    });
    let printed = format!("{:?}", request(1, body));
    assert!(printed.contains("client-secret"), "{printed}");
    assert!(!printed.contains(secret), "{printed}");
    // Nor does an error quote what it refuses.
    let long = secret.repeat(1000);
    let refused = configure(vec![change("k", Some(Value::Text(long)))]).expect_err("too long");
    assert!(!format!("{refused} {refused:?}").contains("horse"));
}

#[test]
fn what_a_client_is_told_of_a_plugin_is_checked() {
    let music = fixtures::plugins::music();
    assert_eq!(check_plugin(&music), Ok(()));
    let mut faceless = music.clone();
    faceless.face = None;
    assert!(matches!(
        check_plugin(&faceless),
        Err(PluginError::Missing(_))
    ));
    let mut short = music.clone();
    short.code.as_mut().expect("has a page").sha512 = Bytes::from_static(&[1; 32]);
    assert_eq!(check_plugin(&short), Err(PluginError::BadHash { len: 32 }));
    let mut busy = music;
    busy.commands = vec!["c".to_owned(); 17];
    assert!(matches!(
        check_plugin(&busy),
        Err(PluginError::TooMany { max: 16, .. })
    ));
}

#[test]
fn of_a_log_the_last_lines_fit_a_frame() {
    let lines = |count: usize, len: usize| -> Vec<_> {
        (0..count)
            .map(|n| PluginLogLine {
                at_ms: u64::MAX,
                source: 3,
                text: format!("{n:x>len$}"),
            })
            .collect()
    };
    let short = plugins::log(lines(MAX_PLUGIN_LOG_LINES + 5, 4));
    assert_eq!(short.lines.len(), MAX_PLUGIN_LOG_LINES);
    assert_eq!(short.lines[0].text, "xxx5");
    let long = plugins::log(lines(MAX_PLUGIN_LOG_LINES, MAX_PLUGIN_LOG_LINE_LEN));
    assert!(long.lines[long.lines.len() - 1].text.ends_with("199"));
    for log in [short, long] {
        assert_eq!(plugins::check_log(&log), Ok(()));
        let response = Response {
            request_id: u32::MAX,
            payload: Some(Payload::FetchPluginLog(log)),
            ..Response::default()
        };
        let frame = ServerFrame {
            kind: Some(server_frame::Kind::Response(response)),
        };
        assert!(frame.encoded_len() <= MAX_CONTROL_FRAME_LEN);
    }
    for lines in [
        lines(1, MAX_PLUGIN_LOG_LINE_LEN + 1),
        lines(MAX_PLUGIN_LOG_LINES + 1, 4),
    ] {
        let log = FetchPluginLogResult { lines };
        plugins::check_log(&log).expect_err("more than a server gives");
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
            capabilities: (0..MAX_PLUGIN_CAPABILITIES)
                .map(|n| format!("{n:0>300}"))
                .collect(),
            unapproved: (0..MAX_PLUGIN_CAPABILITIES)
                .map(|n| format!("{n:0>300}"))
                .collect(),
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
                choices: vec!["c".repeat(32); MAX_PLUGIN_CHOICES],
                hint: words(200),
            })
            .collect(),
    }
}

#[test]
fn the_largest_list_passes_over_its_frames() {
    let all: Vec<_> = (0..MAX_PLUGINS).map(largest).collect();
    let sent = page(all.clone());
    assert_eq!(sent.entries.len(), MAX_PLUGIN_PAGE_ENTRIES);
    let frames = bulk::split(9, Payload::ListPlugins(sent)).expect("every entry fits a frame");
    assert!(frames.len() > 1);
    let mut collector =
        BulkCollector::new(&request(9, Body::ListPlugins(ListPlugins {}))).expect("a bulk request");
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
    let mut collector =
        BulkCollector::new(&request(9, Body::ListPlugins(ListPlugins {}))).expect("a bulk request");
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
    assert_eq!(entries.len(), 3);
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
    let breaks: [(&str, Break); 9] = [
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
            odd.info.capabilities = vec!["chat-read".to_owned(); 2];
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

#[test]
fn the_plugins_of_a_snapshot_survive_many_frames() {
    let ready = Ready {
        plugins: vec![fixtures::plugins::music(); 8],
        members: fixtures::member_directory(100),
        ..fixtures::ready()
    };
    let frames = ReadyFrames::split_with(ready.clone(), 1024).expect("splits");
    let mut assembler = ReadyAssembler::new();
    let mut parts_with_plugins = 0;
    let mut whole = None;
    for frame in frames.frames() {
        let handshake: ServerHandshake = FrameCodec::CONTROL
            .decode_message(&mut BytesMut::from(&**frame))
            .expect("well-formed")
            .expect("complete");
        let Some(server_handshake::Kind::Ready(part)) = handshake.kind else {
            panic!("a part of the snapshot");
        };
        parts_with_plugins += usize::from(!part.plugins.is_empty());
        whole = assembler.push(part).expect("fits");
    }
    assert!(parts_with_plugins > 1, "they are spread");
    assert_eq!(whole, Some(ready));
}
