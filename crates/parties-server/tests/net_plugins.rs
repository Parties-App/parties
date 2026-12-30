//! Plugins over the network and on the disk: a package on its way, in its
//! place, after a restart and gone
//! (`docs/architecture/21-plugins.md` section 8).

#[path = "net_plugins/broken.rs"]
mod broken;
#[path = "net_plugins/kept.rs"]
mod kept;
#[path = "net_plugins/large.rs"]
mod large;
#[path = "net_plugins/log.rs"]
mod log;
mod wire;

use std::path::{Path, PathBuf};

use parties_proto::bytes::{Bytes, BytesMut};
use parties_proto::frame::FrameCodec;
use parties_proto::plugins::{ListedPlugin, listed};
use parties_proto::stream::StreamType;
use parties_proto::transfer;
use parties_proto::v2::plugin_setting_change::Value;
use parties_proto::v2::upload_reply::Kind;
use parties_proto::v2::{self, PluginState, StatusCode, client_frame::Body, response::Payload};
use parties_server::plugins::NOTHING_RUNS_YET;
use parties_testkit::TestPlugin;
use parties_transport::{FrameReader, SendStream};
use wire::{Raw, TempDir, TestServer, claim, sha512, sign_in, soon, start, test_limits};

const OWNER: u8 = 1;
const MUSIC: &str = "org.example.music";

fn music(version: &str) -> TestPlugin {
    TestPlugin::new(MUSIC, version)
        .asking("voice-play = true")
        .with_settings(
            "[[setting]]\nkey = \"greeting\"\nkind = \"text\"\nlabel = \"label\"\n\
             [[setting]]\nkey = \"token\"\nkind = \"secret\"\nlabel = \"label\"\n",
        )
}

fn place(dir: &TempDir) -> PathBuf {
    dir.path().join("plugins").join(MUSIC)
}

/// All files and folders under the folder of the plugins, by their names
/// from there, in order.
fn on_disk(dir: &TempDir) -> Vec<String> {
    fn walk(root: &Path, folder: &Path, found: &mut Vec<String>) {
        for entry in std::fs::read_dir(folder).expect("a folder") {
            let path = entry.expect("an entry").path();
            let name = path.strip_prefix(root).expect("below the root");
            found.push(name.to_string_lossy().replace('\\', "/"));
            if path.is_dir() {
                walk(root, &path, found);
            }
        }
    }
    let root = dir.path().join("plugins");
    let mut found = Vec::new();
    walk(&root, &root, &mut found);
    found.sort();
    found
}

const NOTHING: [&str; 1] = ["incoming"];
const INSTALLED: [&str; 4] = [
    "incoming",
    "org.example.music",
    "org.example.music/files",
    "org.example.music/package.pplug",
];

/// Stops the server and starts it again over the same data. It has read the
/// packages of its plugins when this returns.
async fn restarted(server: TestServer, dir: &TempDir) -> (TestServer, Raw) {
    soon(server.server.shutdown()).await.expect("stopped");
    started(dir).await
}

async fn started(dir: &TempDir) -> (TestServer, Raw) {
    let server = start(dir.path(), test_limits());
    let mut owner = sign_in(&server, OWNER, None).await.expect("a member");
    list(&mut owner).await;
    (server, owner)
}

/// Announces what `sha512` and `size` say; the token. A test asks faster
/// than the server lets an owner ask, and waits when it is told to.
async fn announce(by: &mut Raw, size: usize, sha512: Bytes) -> Result<Bytes, v2::Status> {
    let body = Body::InstallPlugin(v2::InstallPlugin {
        size: size as u64,
        sha512,
    });
    loop {
        let response = by.request(body.clone()).await;
        if let Some(Payload::InstallPlugin(accepted)) = response.payload {
            return Ok(accepted.upload_token);
        }
        let status = response.status.expect("a refusal has a status");
        if status.code() != StatusCode::RateLimited {
            return Err(status);
        }
        let wait = u64::from(status.retry_after_ms);
        tokio::time::sleep(core::time::Duration::from_millis(wait)).await;
    }
}

/// An upload stream that named its token.
async fn open(by: &Raw, token: &Bytes) -> (SendStream, FrameReader<v2::UploadReply>) {
    let opened = soon(by.session.connection.open_stream(StreamType::Upload)).await;
    let (mut send, recv) = opened.expect("an upload stream");
    let header = v2::UploadHeader {
        token: token.clone(),
        resume: false,
    };
    let mut bytes = BytesMut::new();
    transfer::open(&header, &mut bytes).expect("a header");
    // `open` writes the stream type too; the stream has it already.
    let header = bytes.split_off(1);
    soon(send.write_all(&header)).await.expect("written");
    (send, FrameReader::new(recv, FrameCodec::TRANSFER))
}

/// The last word of the server about an upload; `None` when it only closed
/// the stream.
async fn answer(replies: &mut FrameReader<v2::UploadReply>) -> Option<Kind> {
    loop {
        match soon(replies.next()).await {
            Ok(Some(reply)) => match reply.kind {
                Some(Kind::Accepted(_)) => {}
                other => return other,
            },
            Ok(None) | Err(_) => return None,
        }
    }
}

/// Announces a package and sends it; what the server says of it.
async fn install(by: &mut Raw, package: &[u8]) -> Result<String, v2::Status> {
    let token = announce(by, package.len(), sha512(package)).await?;
    let (mut send, mut replies) = open(by, &token).await;
    soon(send.write_all(package)).await.expect("written");
    send.finish().expect("finished");
    match answer(&mut replies).await {
        Some(Kind::Completed(done)) => {
            assert_eq!(done.attachment, None);
            Ok(done.plugin_id)
        }
        Some(Kind::Refused(status)) => Err(status),
        other => panic!("an answer to the package, not {other:?}"),
    }
}

/// The list, once the server has read the packages.
async fn list(by: &mut Raw) -> Vec<ListedPlugin> {
    loop {
        let plugins = list_now(by).await;
        let mut states = plugins.iter().map(|plugin| plugin.info.state());
        if !states.any(|state| state == PluginState::Checking) {
            return plugins;
        }
        // Pages are answered ten times a second.
        tokio::time::sleep(core::time::Duration::from_millis(150)).await;
    }
}

async fn list_now(by: &mut Raw) -> Vec<ListedPlugin> {
    let mut frames = by.bulk(Body::ListPlugins(v2::ListPlugins {})).await;
    assert_eq!(frames.len(), 1);
    match frames.remove(0).payload {
        Some(Payload::ListPlugins(page)) => listed(page).expect("within the limits"),
        other => panic!("ListPlugins answers with a list, not {other:?}"),
    }
}

fn setting(key: &str, value: Value) -> Body {
    Body::ConfigurePlugin(v2::ConfigurePlugin {
        plugin_id: MUSIC.to_owned(),
        changes: vec![v2::PluginSettingChange {
            key: key.to_owned(),
            value: Some(value),
        }],
    })
}

fn remove(keep_files: bool) -> Body {
    Body::RemovePlugin(v2::RemovePlugin {
        plugin_id: MUSIC.to_owned(),
        keep_files,
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_from_its_installation_to_its_removal_with_a_restart_after_each_step() {
    let dir = TempDir::new("plugin-life");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    assert!(on_disk(&dir).iter().eq(&NOTHING));
    let general = owner.channel("general");
    let first = music("1.0.0").pack();
    assert_eq!(install(&mut owner, &first).await.expect("installed"), MUSIC);
    let (mut server, mut owner) = restarted(server, &dir).await;
    assert_eq!(list(&mut owner).await[0].info.version, "1.0.0");

    let plugin_id = MUSIC.to_owned();
    let steps = [
        (
            Body::ApprovePlugin(v2::ApprovePlugin {
                plugin_id: plugin_id.clone(),
                version: "1.0.0".to_owned(),
                capabilities: vec!["voice-play".to_owned()],
            }),
            PluginState::Off,
        ),
        (
            setting("greeting", Value::Text("hello".to_owned())),
            PluginState::Off,
        ),
        (
            setting(
                "token",
                Value::Secret(v2::PluginSecret {
                    value: "hush".to_owned(),
                }),
            ),
            PluginState::Off,
        ),
        (
            Body::SetPluginChannels(v2::SetPluginChannels {
                plugin_id: plugin_id.clone(),
                channel_ids: vec![general],
            }),
            PluginState::Off,
        ),
        (
            Body::EnablePlugin(v2::EnablePlugin {
                plugin_id: plugin_id.clone(),
                enabled: true,
            }),
            PluginState::Waiting,
        ),
    ];
    for (step, state) in steps {
        owner.ok(step).await;
        let before = list(&mut owner).await;
        assert_eq!(before[0].info.state(), state);
        (server, owner) = restarted(server, &dir).await;
        assert_eq!(list(&mut owner).await, before, "a restart finds the same");
    }

    let second = music("1.1.0").pack();
    install(&mut owner, &second).await.expect("updated");
    let updated = list(&mut owner).await;
    let info = &updated[0].info;
    assert_eq!((&info.version[..], info.enabled), ("1.1.0", true));
    assert_eq!(info.reason, NOTHING_RUNS_YET);
    assert_eq!(info.channel_ids, [general]);
    let settings = &updated[0].settings;
    assert_eq!(
        (&settings[0].value[..], settings[1].is_set),
        ("hello", true)
    );
    let package = place(&dir).join("package.pplug");
    assert_eq!(std::fs::read(&package).expect("the package"), second);
    let (server, mut owner) = restarted(server, &dir).await;
    assert_eq!(list(&mut owner).await, updated);
    assert!(on_disk(&dir).iter().eq(&INSTALLED));

    owner
        .ok(Body::EnablePlugin(v2::EnablePlugin {
            plugin_id,
            enabled: false,
        }))
        .await;
    let (server, mut owner) = restarted(server, &dir).await;
    assert_eq!(list(&mut owner).await[0].info.state(), PluginState::Off);

    owner.ok(remove(false)).await;
    assert!(list(&mut owner).await.is_empty());
    // The world is gone when this returns, and with it the last of the work
    // on files.
    let (server, mut owner) = restarted(server, &dir).await;
    assert!(list(&mut owner).await.is_empty());
    assert!(on_disk(&dir).iter().eq(&NOTHING));
    soon(server.server.shutdown()).await.expect("stopped");
}
