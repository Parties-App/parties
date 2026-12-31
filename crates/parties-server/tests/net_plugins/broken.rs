//! Packages that are no plugins, or do not arrive: nothing of them stays,
//! and what is installed stays as it was.

use std::time::Instant;

use parties_proto::codes::StreamResetCode;
use parties_proto::plugins::ListedPlugin;
use parties_proto::v2::upload_reply::Kind;
use parties_proto::v2::{PluginPackageFault, StatusCode};
use parties_testkit::TestPlugin;

use super::wire::{Raw, STEP, TempDir, claim, sha512, sign_in, soon, start, test_limits};
use super::{
    INSTALLED, NOTHING, OWNER, announce, answer, install, list, music, on_disk, open, place,
    restarted,
};

/// What there is of plugins: on the disk, and as the server tells it.
struct Found {
    files: Vec<String>,
    package: Option<Vec<u8>>,
    plugins: Vec<ListedPlugin>,
}

async fn found(dir: &TempDir, owner: &mut Raw) -> Found {
    Found {
        files: on_disk(dir),
        package: std::fs::read(place(dir).join("package.pplug")).ok(),
        plugins: list(owner).await,
    }
}

impl Found {
    /// Checks that nothing changed. The file of an upload whose connection
    /// broke goes a moment later.
    async fn still(&self, dir: &TempDir, owner: &mut Raw, after: &str) {
        self.still_on_disk(dir, after).await;
        assert_eq!(list(owner).await, self.plugins, "{after}");
    }

    async fn still_on_disk(&self, dir: &TempDir, after: &str) {
        let begin = Instant::now();
        loop {
            let there = on_disk(dir);
            if there == self.files {
                break;
            }
            let files = &self.files;
            assert!(begin.elapsed() < STEP, "{after}: {there:?}, not {files:?}");
            tokio::time::sleep(core::time::Duration::from_millis(10)).await;
        }
        let package = std::fs::read(place(dir).join("package.pplug")).ok();
        assert_eq!(package, self.package, "{after}");
    }
}

/// Runs `check` on a server without a plugin and on one that has the
/// version before.
async fn with_and_without_an_older_version(
    name: &str,
    check: impl AsyncFn(&TempDir, &mut Raw, &Found),
) {
    let dir = TempDir::new(name);
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let before = found(&dir, &mut owner).await;
    assert!(before.files.iter().eq(&NOTHING));
    check(&dir, &mut owner, &before).await;
    let older = music("1.0.0").pack();
    install(&mut owner, &older).await.expect("installed");
    let before = found(&dir, &mut owner).await;
    assert!(before.files.iter().eq(&INSTALLED));
    assert_eq!(before.package.as_deref(), Some(&older[..]));
    check(&dir, &mut owner, &before).await;
    let (server, mut owner) = restarted(server, &dir).await;
    before.still(&dir, &mut owner, "a restart").await;
    soon(server.server.shutdown()).await.expect("stopped");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_package_that_breaks_a_rule_leaves_nothing_and_its_kind_of_fault_is_told() {
    with_and_without_an_older_version("plugin-rules", async |dir, owner, before| {
        let good = music("2.0.0").pack();
        let broken = [
            (
                "a program",
                music("2.0.0").with_file("setup.exe", vec![0; 9]).pack(),
                PluginPackageFault::Damaged,
            ),
            (
                "a wrong version",
                music("two").pack(),
                PluginPackageFault::Damaged,
            ),
            (
                "an unknown right",
                music("2.0.0").asking("root = true").pack(),
                PluginPackageFault::Damaged,
            ),
            (
                "half an archive",
                good[..good.len() / 2].to_vec(),
                PluginPackageFault::Damaged,
            ),
            (
                "no archive",
                b"hello".to_vec(),
                PluginPackageFault::NoPackage,
            ),
        ];
        for (what, package, fault) in broken {
            let status = install(owner, &package).await.expect_err(what);
            assert_eq!(status.code(), StatusCode::Invalid, "{what}");
            assert_eq!(status.plugin_package(), fault, "{what}");
            assert!(!status.message.is_empty(), "{what}");
            before.still(dir, owner, what).await;
        }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_package_the_database_does_not_take_leaves_nothing() {
    with_and_without_an_older_version("plugin-database", async |dir, owner, before| {
        let file = dir.path().join("parties.db");
        let blocker = rusqlite::Connection::open(file).expect("a second connection");
        let lock = blocker.execute_batch("BEGIN IMMEDIATE");
        lock.expect("nobody else writes now");
        let next = music("2.0.0").pack();
        let status = install(owner, &next).await.expect_err("not written down");
        assert_eq!(status.code(), StatusCode::Internal);
        drop(blocker);
        before.still(dir, owner, "a database that failed").await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_name_in_a_package_leads_out_of_the_folder_of_the_plugins() {
    with_and_without_an_older_version("plugin-names", async |dir, owner, before| {
        let outside = || {
            let around = std::fs::read_dir(dir.path()).expect("a folder");
            let mut names: Vec<_> = around
                .map(|entry| entry.expect("an entry").path())
                .collect();
            names.sort();
            names
        };
        let around = outside();
        // Backslashes are written twice in a manifest.
        let ids = [
            "..",
            "../music",
            "../../music",
            "org.example/music",
            "org.example\\\\music",
            "/org.example",
            "C:.example",
            "org..music",
            ".example.music",
            "org.example.",
            "org.example.music ",
            "con.example",
            "nul.example",
            "com1.example.music",
            "Org.Example.Music",
            "ORG.EXAMPLE.MUSIC",
            "org.example.music::$DATA",
            "incoming",
            "org.\\u0000.music",
            "",
        ];
        for id in ids {
            let package = TestPlugin::new(id, "2.0.0").pack();
            let status = install(owner, &package).await.expect_err(id);
            assert_eq!(status.code(), StatusCode::Invalid, "{id}");
            before.still_on_disk(dir, id).await;
        }
        for name in [
            "../outside.txt",
            "../../outside.txt",
            "assets/../../outside.png",
            "assets\\..\\..\\outside.png",
            "/outside.png",
            "C:/outside.png",
            "assets/con.png",
            "files/there.txt",
            "PLUGIN.TOML",
        ] {
            let package = music("2.0.0").with_file(name, b"x".to_vec()).pack();
            let status = install(owner, &package).await.expect_err(name);
            assert_eq!(status.code(), StatusCode::Invalid, "{name}");
            before.still_on_disk(dir, name).await;
        }
        assert_eq!(outside(), around);
        before.still(dir, owner, "no name").await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_package_that_does_not_arrive_as_announced_leaves_nothing() {
    with_and_without_an_older_version("plugin-arrival", async |dir, owner, before| {
        let package = music("2.0.0").pack();
        let other = music("3.0.0").pack();

        // Another hash than announced.
        let size = package.len();
        let token = announce(owner, size, sha512(&other))
            .await
            .expect("a token");
        let (mut send, mut replies) = open(owner, &token).await;
        soon(send.write_all(&package)).await.expect("written");
        send.finish().expect("finished");
        let Some(Kind::Refused(status)) = answer(&mut replies).await else {
            panic!("another hash is refused");
        };
        assert_eq!(status.code(), StatusCode::Invalid);
        before.still(dir, owner, "another hash").await;

        // The stream ends half way.
        let token = announce(owner, size, sha512(&package))
            .await
            .expect("a token");
        let (mut send, mut replies) = open(owner, &token).await;
        soon(send.write_all(&package[..size / 2]))
            .await
            .expect("written");
        send.finish().expect("finished");
        let end = answer(&mut replies).await;
        assert!(!matches!(end, Some(Kind::Completed(_))), "{end:?}");
        before.still(dir, owner, "half a package").await;

        // The client gives up half way.
        let token = announce(owner, size, sha512(&package))
            .await
            .expect("a token");
        let (mut send, mut replies) = open(owner, &token).await;
        soon(send.write_all(&package[..size / 2]))
            .await
            .expect("written");
        send.reset(StreamResetCode::Cancelled);
        assert_eq!(answer(&mut replies).await, None);
        before.still(dir, owner, "a package given up").await;

        // More than announced.
        let token = announce(owner, size - 1, sha512(&package))
            .await
            .expect("a token");
        let (mut send, mut replies) = open(owner, &token).await;
        // The server may have closed the stream before the last byte.
        let _ = soon(send.write_all(&package)).await;
        let end = answer(&mut replies).await;
        assert!(!matches!(end, Some(Kind::Completed(_))), "{end:?}");
        before.still(dir, owner, "more than announced").await;

        // A token that is none, and an announcement over the bound.
        let (_send, mut replies) = open(owner, &vec![7; 16].into()).await;
        let end = answer(&mut replies).await;
        assert!(matches!(end, Some(Kind::Refused(_))), "{end:?}");
        let over = announce(owner, 64 * 1024 * 1024 + 1, sha512(&package)).await;
        assert_eq!(over.expect_err("too long").code(), StatusCode::Invalid);
        before.still(dir, owner, "nothing").await;
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_connection_that_breaks_half_way_leaves_nothing_and_blocks_nobody() {
    let dir = TempDir::new("plugin-broken-off");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let older = music("1.0.0").pack();
    install(&mut owner, &older).await.expect("installed");
    let before = found(&dir, &mut owner).await;
    let package = music("2.0.0").pack();
    let size = package.len();
    let token = announce(&mut owner, size, sha512(&package))
        .await
        .expect("a token");
    let (mut send, _replies) = open(&owner, &token).await;
    soon(send.write_all(&package[..size / 2]))
        .await
        .expect("written");
    // It is on its way.
    let begin = Instant::now();
    while on_disk(&dir) == before.files {
        assert!(begin.elapsed() < STEP, "nothing of it is on the disk");
        tokio::time::sleep(core::time::Duration::from_millis(10)).await;
    }
    owner
        .session
        .connection
        .close(parties_proto::codes::CloseCode::Normal);
    drop((owner, send));
    let mut owner = sign_in(&server, OWNER, None).await.expect("a member");
    before.still(&dir, &mut owner, "a broken connection").await;
    // The world hears of it a moment after the file has gone.
    let begin = Instant::now();
    while let Err(status) = install(&mut owner, &package).await {
        assert_eq!(status.code(), StatusCode::Conflict, "{status:?}");
        assert!(begin.elapsed() < STEP, "the next may come: {status:?}");
        tokio::time::sleep(core::time::Duration::from_millis(10)).await;
    }
    soon(server.server.shutdown()).await.expect("stopped");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_package_that_comes_twice_at_once_is_installed_once() {
    let dir = TempDir::new("plugin-twice");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let package = music("1.0.0").pack();
    let (size, hash) = (package.len(), sha512(&package));
    let token = announce(&mut owner, size, hash.clone()).await;
    let token = token.expect("a token");
    let (mut send, mut first) = open(&owner, &token).await;
    soon(send.write_all(&package[..size / 2]))
        .await
        .expect("written");
    let accepted = soon(first.next()).await.expect("a reply");
    let accepted = accepted.expect("a frame").kind;
    assert!(matches!(accepted, Some(Kind::Accepted(_))));

    let (_send, mut second) = open(&owner, &token).await;
    let end = answer(&mut second).await;
    assert!(matches!(end, Some(Kind::Refused(_))), "{end:?}");
    let status = announce(&mut owner, size, hash).await;
    let status = status.expect_err("one at a time");
    assert_eq!(status.code(), StatusCode::Conflict);

    soon(send.write_all(&package[size / 2..]))
        .await
        .expect("written");
    send.finish().expect("finished");
    let end = answer(&mut first).await;
    assert!(matches!(end, Some(Kind::Completed(_))), "{end:?}");
    assert!(on_disk(&dir).iter().eq(&INSTALLED));
    assert_eq!(list(&mut owner).await.len(), 1);
    soon(server.server.shutdown()).await.expect("stopped");
}
