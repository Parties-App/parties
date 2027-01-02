//! Plugins on the wire (`docs/architecture/21-plugins.md` sections 6 and 8):
//! the bytes of the requests, what the messages may hold, and that a secret is
//! not printed. The list is in `plugin_list.rs`.

mod common;

use bytes::{Bytes, BytesMut};
use common::{fixtures, hex};
use parties_proto::frame::FrameCodec;
use parties_proto::limits::{
    MAX_CONTROL_FRAME_LEN, MAX_PLUGIN_CAPABILITIES, MAX_PLUGIN_CAPABILITY_LEN, MAX_PLUGIN_CHANNELS,
    MAX_PLUGIN_ID_LEN, MAX_PLUGIN_LOG_LINE_LEN, MAX_PLUGIN_LOG_LINES, MAX_PLUGIN_PACKAGE_LEN,
    MAX_PLUGIN_SETTING_CHANGES, MAX_PLUGIN_SETTING_LEN,
};
use parties_proto::plugins::{
    self, PluginError, check_approve, check_channels, check_configure, check_id, check_install,
    check_install_included, check_plugin, fits_a_request,
};
use parties_proto::prost::Message as _;
use parties_proto::snapshot::{ReadyAssembler, ReadyFrames};
use parties_proto::v2::{
    ApprovePlugin, ClientFrame, ConfigurePlugin, FetchPluginLogResult, InstallIncludedPlugin,
    InstallPlugin, ListPlugins, PluginConflict, PluginLogLine, PluginPackageFault, PluginSecret,
    PluginSettingChange, PluginSettingFault, PluginSettingRefusal, Ready, Response, ServerFrame,
    ServerHandshake, SetPluginChannels, Status, client_frame::Body, plugin_setting_change::Value,
    response::Payload, server_frame, server_handshake,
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
    let list = |language: &str| {
        let language = language.to_owned();
        request(3, Body::ListPlugins(ListPlugins { language })).encode_to_vec()
    };
    assert_eq!(list(""), hex("08 03 b2 10 00"));
    assert_eq!(list("de"), hex("08 03 b2 10 04 0a 02 64 65"));
    // install_included_plugin = 267: key da 10.
    let included = Body::InstallIncludedPlugin(InstallIncludedPlugin {
        plugin_id: "a.b".to_owned(),
        sha512: Bytes::from_static(&[7]),
        installed_sha512: Bytes::from_static(&[8]),
    });
    assert_eq!(
        request(4, included).encode_to_vec(),
        hex("08 04 da 10 0b 0a 03 61 2e 62 12 01 07 1a 01 08")
    );
}

/// What a refusal says about plugins stands behind what older clients read.
#[test]
fn a_refusal_names_the_setting_and_what_is_wrong_with_a_package() {
    let status = Status {
        code: 4,
        plugin_setting: Some(PluginSettingRefusal {
            key: "k".to_owned(),
            fault: PluginSettingFault::NotANumber.into(),
        }),
        plugin_package: PluginPackageFault::Newer.into(),
        ..Status::default()
    };
    let bytes = status.encode_to_vec();
    assert_eq!(bytes, hex("08 04 32 05 0a 01 6b 10 05 38 04"));
    let older = OlderStatus::decode(&bytes[..]).expect("a status");
    assert_eq!((older.code, older.message), (4, String::new()));
}

#[test]
fn a_conflict_says_what_is_in_the_way_of_a_plugin() {
    let status = Status {
        code: 5,
        plugin_conflict: PluginConflict::PackageChanged.into(),
        ..Status::default()
    };
    let bytes = status.encode_to_vec();
    assert_eq!(bytes, hex("08 05 40 02"));
    let older = OlderStatus::decode(&bytes[..]).expect("a status");
    assert_eq!(older.code, 5);
}

/// A status as a client had it before there were plugins.
#[derive(Clone, PartialEq, prost::Message)]
struct OlderStatus {
    #[prost(int32, tag = "1")]
    code: i32,
    #[prost(string, tag = "2")]
    message: String,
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

/// Both packages are named by their hash, and the one that goes is the only one
/// that may not be there.
#[test]
fn one_that_comes_with_the_server_is_named_by_its_id_and_its_hash() {
    let install = |plugin_id: &str, sha512: usize, installed: usize| {
        check_install_included(&InstallIncludedPlugin {
            plugin_id: plugin_id.to_owned(),
            sha512: Bytes::from(vec![1; sha512]),
            installed_sha512: Bytes::from(vec![2; installed]),
        })
    };
    assert_eq!(install(ID, 64, 0), Ok(()));
    assert_eq!(install(ID, 64, 64), Ok(()));
    assert!(matches!(install("", 64, 0), Err(PluginError::Missing(_))));
    for (sha512, installed, len) in [(0, 0, 0), (63, 64, 63), (64, 65, 65)] {
        let refused = Err(PluginError::BadHash { len });
        assert_eq!(install(ID, sha512, installed), refused);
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
            sha512: Bytes::from(vec![1; 64]),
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
        Err(PluginError::TooMany { max: 38, .. })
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
        Err(PluginError::TooMany { max: 32, .. })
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
            Err(PluginError::SettingTooLong { key }) if key == "a"
        ));
    }
}

#[test]
fn a_request_has_room_for_as_many_settings_as_a_frame_carries() {
    let changes = |last: usize| {
        let of = |place: usize, len: usize| {
            let value = Value::Secret(PluginSecret {
                value: "x".repeat(len),
            });
            change(&format!("key-{place}"), Some(value))
        };
        let full = (0..7).map(|place| of(place, MAX_PLUGIN_SETTING_LEN));
        ConfigurePlugin {
            plugin_id: ID.to_owned(),
            changes: full.chain([of(7, last)]).collect(),
        }
    };
    let travels = |last: usize| {
        let frame = request(u32::MAX, Body::ConfigurePlugin(changes(last)));
        let mut to = BytesMut::new();
        FrameCodec::CONTROL.encode(&frame, &mut to).is_ok()
    };
    let most = (0..MAX_PLUGIN_SETTING_LEN).rev().find(|len| travels(*len));
    let most = most.expect("seven of them and a little more travel");
    assert!(most > 0 && !travels(most + 1));
    assert!(fits_a_request(changes(most)));
    assert!(!fits_a_request(changes(most + 1)));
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
    let mut everywhere = music.clone();
    everywhere.channel_ids = (1..=MAX_PLUGIN_CHANNELS as u64).collect();
    assert_eq!(check_plugin(&everywhere), Ok(()));
    everywhere.channel_ids.push(9);
    assert!(matches!(
        check_plugin(&everywhere),
        Err(PluginError::TooMany { max: 1000, .. })
    ));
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
