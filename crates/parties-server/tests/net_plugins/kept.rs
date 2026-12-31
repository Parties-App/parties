//! What stays on the disk, what goes, and what a start makes of what it
//! finds.

use core::time::Duration;
use std::sync::Arc;
use std::time::Instant;

use parties_proto::v2::upload_reply::Kind;
use parties_proto::v2::{self, PluginState, StatusCode, client_frame::Body};
use parties_proto::version::FEATURE_PLUGINS;
use parties_testkit::TestPlugin;

use super::wire::{
    STEP, TempDir, claim, open_world, sha512, sign_in, soon, start, start_without_plugins,
    test_limits,
};
use super::{
    INSTALLED, MUSIC, NOTHING, OWNER, announce, answer, install, list, music, on_disk, open, place,
    remove, restarted, started,
};

/// Waits until the files of a removed plugin have gone.
async fn until_gone(dir: &TempDir, left: &[&str]) {
    let begin = Instant::now();
    loop {
        let there = on_disk(dir);
        if there.iter().eq(left) {
            return;
        }
        assert!(begin.elapsed() < STEP, "{there:?} and not {left:?}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_folder_of_a_plugin_goes_with_it_or_waits_for_its_next_installation() {
    let dir = TempDir::new("plugin-folder");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let package = music("1.0.0").pack();
    install(&mut owner, &package).await.expect("installed");
    let kept = place(&dir).join("files").join("songs.txt");
    std::fs::write(&kept, "one").expect("written");

    // An update leaves it as it is.
    let update = music("1.1.0").pack();
    install(&mut owner, &update).await.expect("updated");
    assert_eq!(std::fs::read(&kept).expect("its file"), b"one");

    owner.ok(remove(true)).await;
    let left = [
        "incoming",
        "notes",
        "org.example.music",
        "org.example.music/files",
        "org.example.music/files/songs.txt",
    ];
    until_gone(&dir, &left).await;
    let (server, mut owner) = restarted(server, &dir).await;
    assert!(on_disk(&dir).iter().eq(&left), "a start leaves it too");
    install(&mut owner, &package).await.expect("installed");
    assert_eq!(std::fs::read(&kept).expect("its file"), b"one");
    // They are counted for it soon after the answer, though it does not run.
    let plugin = list(&mut owner).await.remove(0);
    assert_eq!(plugin.info.folder_size, Some(3));
    let (server, mut owner) = restarted(server, &dir).await;
    let plugin = list(&mut owner).await.remove(0);
    assert_eq!(plugin.info.folder_size, Some(3));
    assert!(!plugin.settings.iter().any(|setting| setting.is_set));

    owner.ok(remove(false)).await;
    until_gone(&dir, &NOTHING).await;
    // The world was told: the id is free without a restart.
    let begin = Instant::now();
    while let Err(status) = install(&mut owner, &package).await {
        assert!(begin.elapsed() < STEP, "it is not free: {status:?}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(on_disk(&dir).iter().eq(&INSTALLED));
    soon(server.server.shutdown()).await.expect("stopped");
}

/// Another program that has a file of it open for a moment does not leave it
/// there until the next start.
#[cfg(windows)]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_goes_although_another_program_read_its_file_just_then() {
    use std::os::windows::fs::OpenOptionsExt as _;

    let dir = TempDir::new("plugin-read");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let package = music("1.0.0").pack();
    install(&mut owner, &package).await.expect("installed");
    let path = place(&dir).join("package.pplug");
    let mut reads = std::fs::OpenOptions::new();
    let reads = reads.read(true).share_mode(0).open(&path).expect("open");
    owner.ok(remove(false)).await;
    tokio::time::sleep(core::time::Duration::from_millis(300)).await;
    assert!(path.exists(), "it was held");
    drop(reads);
    until_gone(&dir, &NOTHING).await;
    soon(server.server.shutdown()).await.expect("stopped");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_starts_with_a_package_that_is_missing_or_damaged() {
    let dir = TempDir::new("plugin-damaged");
    let mut server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let package = music("1.0.0").pack();
    install(&mut owner, &package).await.expect("installed");
    let path = place(&dir).join("package.pplug");
    let mut flipped = package.clone();
    flipped[package.len() / 2] ^= 1;
    // A good package of the plugin that is not the one installed counts as
    // little.
    let other = music("6.6.6").pack();
    for damage in [
        None,
        Some(&flipped[..]),
        Some(&b""[..]),
        Some(&package[..100]),
        Some(&other[..]),
    ] {
        owner.ok(enable()).await;
        soon(server.server.shutdown()).await.expect("stopped");
        match damage {
            None => std::fs::remove_file(&path).expect("removed"),
            Some(bytes) => std::fs::write(&path, bytes).expect("written"),
        }
        (server, owner) = started(&dir).await;
        let info = list(&mut owner).await.remove(0).info;
        assert_eq!(info.state(), PluginState::InstallAgain);
        assert_eq!((info.enabled, &info.version[..]), (false, "1.0.0"));
        install(&mut owner, &package)
            .await
            .expect("installed again");
        assert_eq!(std::fs::read(&path).expect("the package"), package);
    }
    soon(server.server.shutdown()).await.expect("stopped");
}

fn enable() -> Body {
    Body::EnablePlugin(v2::EnablePlugin {
        plugin_id: MUSIC.to_owned(),
        enabled: true,
    })
}

/// A disk that fails for a moment, or a program that holds the file, costs the
/// plugin that start and no more.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_package_that_cannot_be_read_turns_nothing_off() {
    let dir = TempDir::new("plugin-unreadable");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let plugin = TestPlugin::new(MUSIC, "1.0.0").pack();
    install(&mut owner, &plugin).await.expect("installed");
    owner.ok(enable()).await;
    let before = list(&mut owner).await;
    soon(server.server.shutdown()).await.expect("stopped");

    // A folder can be opened by nobody who reads a file.
    let path = place(&dir).join("package.pplug");
    let aside = dir.path().join("aside.pplug");
    std::fs::rename(&path, &aside).expect("set aside");
    std::fs::create_dir(&path).expect("made");
    let (server, mut owner) = started(&dir).await;
    let info = list(&mut owner).await.remove(0).info;
    assert_eq!(info.state(), PluginState::Unreadable);
    assert!(info.enabled && info.reason.contains("the log"), "{info:?}");
    let refused = owner.request(enable()).await.status.expect("a refusal");
    assert_eq!(refused.code(), StatusCode::FailedPrecondition);
    soon(server.server.shutdown()).await.expect("stopped");

    std::fs::remove_dir(&path).expect("empty");
    std::fs::rename(&aside, &path).expect("back");
    let (server, mut owner) = started(&dir).await;
    assert_eq!(list(&mut owner).await, before, "as if nothing had been");
    soon(server.server.shutdown()).await.expect("stopped");
}

/// The database may forget the last it was told when the machine loses its
/// power. The package it knows is there still.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_update_the_database_forgot_leaves_the_version_before() {
    let dir = TempDir::new("plugin-power");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let older = TestPlugin::new(MUSIC, "1.0.0").pack();
    install(&mut owner, &older).await.expect("installed");
    owner.ok(enable()).await;
    let before = list(&mut owner).await;
    soon(server.server.shutdown()).await.expect("stopped");
    let database = dir.path().join("parties.db");
    let as_it_was = std::fs::read(&database).expect("the database");

    let (server, mut owner) = started(&dir).await;
    let newer = TestPlugin::new(MUSIC, "2.0.0").pack();
    install(&mut owner, &newer).await.expect("updated");
    soon(server.server.shutdown()).await.expect("stopped");
    std::fs::write(&database, as_it_was).expect("written");

    let (server, mut owner) = started(&dir).await;
    assert_eq!(list(&mut owner).await, before);
    let package = place(&dir).join("package.pplug");
    assert_eq!(std::fs::read(&package).expect("the package"), older);
    assert!(on_disk(&dir).iter().eq(&INSTALLED));
    soon(server.server.shutdown()).await.expect("stopped");
}

/// Whatever lies in the folder of the plugins, the server starts and says of
/// each plugin what it can.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_folder_of_plugins_that_cannot_be_used_keeps_no_server_from_starting() {
    let dir = TempDir::new("plugin-no-folder");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let package = music("1.0.0").pack();
    install(&mut owner, &package).await.expect("installed");
    owner.ok(enable()).await;
    soon(server.server.shutdown()).await.expect("stopped");
    let root = dir.path().join("plugins");
    let aside = dir.path().join("aside");
    std::fs::rename(&root, &aside).expect("set aside");
    std::fs::write(&root, "no folder").expect("written");

    let (server, mut owner) = started(&dir).await;
    let info = list(&mut owner).await.remove(0).info;
    assert_eq!(
        (info.state(), info.enabled),
        (PluginState::Unreadable, true)
    );
    let token = announce(&mut owner, package.len(), sha512(&package)).await;
    let (mut send, mut replies) = open(&owner, &token.expect("a token")).await;
    // The server closes the stream at once: there is no place for it.
    let _ = soon(send.write_all(&package)).await;
    let end = answer(&mut replies).await;
    assert!(!matches!(end, Some(Kind::Completed(_))), "{end:?}");
    soon(server.server.shutdown()).await.expect("stopped");

    std::fs::remove_file(&root).expect("removed");
    std::fs::rename(&aside, &root).expect("back");
    let (server, mut owner) = started(&dir).await;
    let info = list(&mut owner).await.remove(0).info;
    assert_eq!((&info.version[..], info.enabled), ("1.0.0", true));
    soon(server.server.shutdown()).await.expect("stopped");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_whose_host_turned_plugins_off_offers_none_and_reads_nothing() {
    let dir = TempDir::new("plugin-none");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let offered = |raw: &super::Raw| {
        let features = &raw.session.server.features;
        features.iter().any(|feature| feature == FEATURE_PLUGINS)
    };
    assert!(offered(&owner));
    let package = music("1.0.0").pack();
    install(&mut owner, &package).await.expect("installed");
    let key = Arc::clone(&server.key);
    soon(server.server.shutdown()).await.expect("stopped");
    let path = place(&dir).join("package.pplug");
    std::fs::write(&path, "damaged").expect("written");
    let found = on_disk(&dir);

    let world = open_world(dir.path(), &key);
    let before = world.durable().plugins.clone();
    let server = start_without_plugins(dir.path(), world, &key);
    let mut owner = sign_in(&server, OWNER, None).await.expect("a member");
    assert!(!offered(&owner));
    let status = install(&mut owner, &package).await.expect_err("refused");
    assert_eq!(status.code(), StatusCode::Unsupported);
    let answer = owner
        .bulk(Body::ListPlugins(v2::ListPlugins::default()))
        .await;
    let status = answer[0].status.clone().expect("a refusal");
    assert_eq!(status.code(), StatusCode::Unsupported);
    assert_eq!(on_disk(&dir), found, "nothing there was touched");
    soon(server.server.shutdown()).await.expect("stopped");
    let world = open_world(dir.path(), &key);
    assert_eq!(world.durable().plugins, before, "it is not forgotten");
}
