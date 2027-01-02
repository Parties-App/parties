//! Plugins over the network and on the disk: a package on its way, in its
//! place, after a restart and gone
//! (`docs/architecture/21-plugins.md` section 8).

#[path = "net_plugins/activities.rs"]
mod activities;
#[path = "net_plugins/broken.rs"]
mod broken;
#[path = "net_plugins/ends.rs"]
mod ends;
#[path = "net_plugins/flood.rs"]
mod flood;
#[path = "../../parties-plugin-host/tests/common/guest.rs"]
mod guest;
#[path = "net_plugins/included.rs"]
mod included;
#[path = "net_plugins/kept.rs"]
mod kept;
#[path = "net_plugins/large.rs"]
mod large;
#[path = "net_plugins/log.rs"]
mod log;
#[path = "net_plugins/messages.rs"]
mod messages;
#[path = "net_plugins/notes.rs"]
mod notes;
#[path = "net_plugins/page.rs"]
mod page;
#[path = "net_plugins/page_bounds.rs"]
mod page_bounds;
#[path = "net_plugins/page_ends.rs"]
mod page_ends;
#[path = "net_plugins/page_hangs.rs"]
mod page_hangs;
#[path = "net_plugins/page_slow.rs"]
mod page_slow;
#[path = "net_plugins/pages.rs"]
mod pages;
#[path = "net_plugins/parts.rs"]
mod parts;
#[path = "net_plugins/rooms.rs"]
mod rooms;
#[path = "net_plugins/runs.rs"]
mod runs;
#[path = "net_plugins/voice.rs"]
mod voice;
mod wire;

use core::time::Duration;
use std::fs::ReadDir;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::Instant;

use parties_proto::bytes::{Bytes, BytesMut};
use parties_proto::frame::FrameCodec;
use parties_proto::plugins::{ListedPlugin, PluginListing, listed};
use parties_proto::stream::StreamType;
use parties_proto::transfer;
use parties_proto::v2::plugin_setting_change::Value;
use parties_proto::v2::upload_reply::Kind;
use parties_proto::v2::{self, PluginState, StatusCode, client_frame::Body, response::Payload};
use parties_testkit::TestPlugin;
use parties_transport::{FrameReader, SendStream};
use wire::{LONG, Raw, TempDir, TestServer, claim, sha512, sign_in, soon, start, test_limits};

const OWNER: u8 = 1;
const MUSIC: &str = "org.example.music";
const MIB: usize = 1024 * 1024;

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
/// from there, in order. The server may be removing some of them: a folder
/// that went since it was seen is named, without what was in it. Windows
/// denies the access to one that is about to go. A part of a plugin is named by
/// its place and not by its hash.
fn on_disk(dir: &TempDir) -> Vec<String> {
    fn walk(root: &Path, folder: ReadDir, found: &mut Vec<String>) {
        for entry in folder {
            let path = entry.expect("an entry").path();
            let name = path.strip_prefix(root).expect("below the root");
            let name = name.to_string_lossy().replace('\\', "/");
            found.push(match name.rsplit_once("/parts/") {
                Some((plugin, _)) => format!("{plugin}/parts/*"),
                None => name,
            });
            if !path.is_dir() {
                continue;
            }
            match std::fs::read_dir(&path) {
                Ok(folder) => walk(root, folder, found),
                Err(error) => assert!(
                    matches!(
                        error.kind(),
                        ErrorKind::NotFound | ErrorKind::PermissionDenied
                    ),
                    "{error}"
                ),
            }
        }
    }
    let root = dir.path().join("plugins");
    let mut found = Vec::new();
    let folder = std::fs::read_dir(&root).expect("the folder of the plugins");
    walk(&root, folder, &mut found);
    found.sort();
    found
}

const NOTHING: [&str; 2] = ["incoming", "notes"];
const INSTALLED: [&str; 7] = [
    "incoming",
    "notes",
    "org.example.music",
    "org.example.music/files",
    "org.example.music/package.pplug",
    "org.example.music/parts",
    "org.example.music/parts/*",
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

/// Waits as the server says that was asked too often. A test asks faster than
/// the server lets an owner ask.
async fn wait_as_told(status: &v2::Status, begin: Instant) {
    assert!(begin.elapsed() < LONG, "never allowed: {status:?}");
    tokio::time::sleep(Duration::from_millis(status.retry_after_ms.into())).await;
}

/// Announces what `sha512` and `size` say; the token.
async fn announce(by: &mut Raw, size: usize, sha512: Bytes) -> Result<Bytes, v2::Status> {
    let body = Body::InstallPlugin(v2::InstallPlugin {
        size: size as u64,
        sha512,
    });
    let begin = Instant::now();
    loop {
        let response = by.request(body.clone()).await;
        if let Some(Payload::InstallPlugin(accepted)) = response.payload {
            return Ok(accepted.upload_token);
        }
        let status = response.status.expect("a refusal has a status");
        if status.code() != StatusCode::RateLimited {
            return Err(status);
        }
        wait_as_told(&status, begin).await;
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

/// Sends a package. However large it is and however slow the machine, it does
/// not stand still for longer than a step may take.
async fn send_all(send: &mut SendStream, package: &[u8]) {
    for piece in package.chunks(MIB) {
        soon(send.write_all(piece)).await.expect("written");
    }
    send.finish().expect("finished");
}

/// How long the answer to a package of this size may take: the server goes
/// over all of it for its hash, in a build for tests without optimisation.
/// Half a second for each MiB is six times what that took on one PC.
fn time_to_check(size: usize) -> Duration {
    wire::STEP + Duration::from_millis(500) * u32::try_from(size / MIB).expect("a package")
}

/// The last word of the server about a package of this size; `None` when it
/// only closed the stream.
async fn answer_to(size: usize, replies: &mut FrameReader<v2::UploadReply>) -> Option<Kind> {
    let answer = tokio::time::timeout(time_to_check(size), last_word(replies)).await;
    answer.expect("the server checks a package in time")
}

/// The same for a small one.
async fn answer(replies: &mut FrameReader<v2::UploadReply>) -> Option<Kind> {
    answer_to(0, replies).await
}

async fn last_word(replies: &mut FrameReader<v2::UploadReply>) -> Option<Kind> {
    loop {
        match replies.next().await {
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
    send_all(&mut send, package).await;
    match answer_to(package.len(), &mut replies).await {
        Some(Kind::Completed(done)) => {
            assert_eq!(done.attachment, None);
            Ok(done.plugin_id)
        }
        Some(Kind::Refused(status)) => Err(status),
        other => panic!("an answer to the package, not {other:?}"),
    }
}

/// The list, once the server has read the packages and prepared what is on.
async fn list(by: &mut Raw) -> Vec<ListedPlugin> {
    let begin = Instant::now();
    loop {
        let plugins = list_now(by).await;
        let on_its_way = [PluginState::Checking, PluginState::Preparing];
        // The files are counted when the packages are read, if there is a
        // folder to read from.
        let is_on_its_way = |plugin: &ListedPlugin| {
            let state = plugin.info.state();
            let is_counted = plugin.info.folder_size.is_some();
            on_its_way.contains(&state) || !(is_counted || state == PluginState::Unreadable)
        };
        if !plugins.iter().any(is_on_its_way) {
            return plugins;
        }
        assert!(
            begin.elapsed() < LONG,
            "one is still on its way: {plugins:?}"
        );
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
}

async fn list_now(by: &mut Raw) -> Vec<ListedPlugin> {
    listing_now(by).await.plugins
}

async fn listing_now(by: &mut Raw) -> PluginListing {
    let begin = Instant::now();
    loop {
        let mut frames = by.bulk(Body::ListPlugins(v2::ListPlugins::default())).await;
        assert_eq!(frames.len(), 1);
        let answer = frames.remove(0);
        if let Some(Payload::ListPlugins(page)) = answer.payload {
            return listed(page).expect("within the limits");
        }
        let status = answer.status.expect("a refusal has a status");
        assert_eq!(status.code(), StatusCode::RateLimited, "{status:?}");
        wait_as_told(&status, begin).await;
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
                sha512: sha512(&first).to_vec().into(),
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
            PluginState::Failed,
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
    assert!(
        info.reason.contains("cannot be compiled"),
        "{}",
        info.reason
    );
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
