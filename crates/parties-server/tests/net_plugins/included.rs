//! Plugins that come with the server, from their folder to a plugin that runs.

use parties_proto::v2::{PluginConflict, PluginIncluded};
use parties_server::net::IncludedFolder;

use super::runs::{SETTINGS, approve, enable, obedient, until};
use super::wire::start_with_plugins;
use super::*;

/// A folder of packages beside the data of a server that has an owner.
struct Comes {
    dir: TempDir,
}

impl Comes {
    async fn with(files: &[(&str, &[u8])]) -> Self {
        let dir = TempDir::new("plugin-included");
        let server = start(dir.path(), test_limits());
        drop(claim(&server, OWNER).await);
        soon(server.server.shutdown()).await.expect("stopped");
        let comes = Self { dir };
        std::fs::create_dir(comes.folder()).expect("a folder");
        for (name, package) in files {
            comes.put(name, package);
        }
        comes
    }

    fn folder(&self) -> PathBuf {
        self.dir.path().join("comes-with-it")
    }

    fn put(&self, name: &str, package: &[u8]) {
        std::fs::write(self.folder().join(name), package).expect("written");
    }

    async fn start(&self) -> (TestServer, Raw) {
        let server = start_with_plugins(self.dir.path(), |plugins| {
            plugins.included = Some(IncludedFolder {
                dir: self.folder(),
                is_named: true,
            });
        });
        let owner = sign_in(&server, OWNER, None).await.expect("a member");
        (server, owner)
    }

    /// What lies in the folder, with its bytes.
    fn files(&self) -> Vec<(PathBuf, Vec<u8>)> {
        let files = std::fs::read_dir(self.folder()).expect("the folder");
        let mut files: Vec<_> = files
            .map(|file| file.expect("an entry").path())
            .map(|path| (path.clone(), std::fs::read(path).expect("a file")))
            .collect();
        files.sort();
        files
    }
}

/// Waits until this many are offered.
async fn until_offered(by: &mut Raw, count: usize) -> Vec<PluginIncluded> {
    let begin = Instant::now();
    loop {
        let included = listing_now(by).await.included;
        if included.len() == count {
            return included;
        }
        assert!(begin.elapsed() < LONG, "{count} never came: {included:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn add(included: &PluginIncluded, installed_sha512: Bytes) -> Body {
    Body::InstallIncludedPlugin(v2::InstallIncludedPlugin {
        plugin_id: included.id.clone(),
        sha512: included.sha512.clone(),
        installed_sha512,
    })
}

/// Adds one, once the files of the one that was removed are gone.
async fn added(by: &mut Raw, included: &PluginIncluded) {
    let begin = Instant::now();
    loop {
        let response = by.request(add(included, Bytes::new())).await;
        let Some(status) = response.status else {
            return;
        };
        let waits = status.plugin_conflict() == PluginConflict::StillRemoving;
        assert!(waits && begin.elapsed() < LONG, "{status:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// All of it: nobody sends a file, nothing is on by itself, and what was
/// removed can be added once more.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_that_comes_with_the_server_is_added_runs_goes_and_is_offered_again() {
    let first = obedient("1.0.0");
    let comes = Comes::with(&[("quiz.pplug", &first), ("read-me.txt", b"Hello")]).await;
    let files = comes.files();
    let (server, mut owner) = comes.start().await;
    let offered = until_offered(&mut owner, 1).await;
    assert_eq!(offered[0].sha512, sha512(&first));
    assert_eq!(
        (&offered[0].id[..], offered[0].replaces_installed),
        (MUSIC, false)
    );
    assert!(list(&mut owner).await.is_empty());
    assert!(on_disk(&comes.dir).iter().eq(&NOTHING));

    added(&mut owner, &offered[0]).await;
    let info = until(&mut owner, MUSIC, PluginState::NeedsApproval).await;
    assert!(!info.enabled);
    assert!(until_offered(&mut owner, 0).await.is_empty());
    approve(&mut owner, MUSIC).await;
    let secret = Value::Secret(v2::PluginSecret {
        value: "hush".to_owned(),
    });
    owner.ok(setting("token", secret)).await;
    owner.ok(enable(MUSIC, true)).await;
    until(&mut owner, MUSIC, PluginState::Running).await;

    // A server that comes with a newer one offers it, and takes nothing.
    soon(server.server.shutdown()).await.expect("stopped");
    let second = obedient("1.1.0");
    comes.put("quiz.pplug", &second);
    let (server, mut owner) = comes.start().await;
    let offered = until_offered(&mut owner, 1).await;
    assert_eq!(
        (&offered[0].version[..], offered[0].replaces_installed),
        ("1.1.0", true)
    );
    let info = until(&mut owner, MUSIC, PluginState::Running).await;
    assert_eq!(info.version, "1.0.0");
    owner.ok(add(&offered[0], info.sha512)).await;
    let info = until(&mut owner, MUSIC, PluginState::Running).await;
    assert_eq!(info.version, "1.1.0");
    until_offered(&mut owner, 0).await;

    owner.ok(remove(false)).await;
    let offered = until_offered(&mut owner, 1).await;
    assert!(!offered[0].replaces_installed);
    added(&mut owner, &offered[0]).await;
    until(&mut owner, MUSIC, PluginState::NeedsApproval).await;
    soon(server.server.shutdown()).await.expect("stopped");

    let (mut before, after) = (files, comes.files());
    before[0].1 = second;
    assert_eq!(after, before, "the server writes nothing there");
}

/// The file is another than was offered, or gone: nothing is installed, and it
/// is not offered any more.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_that_changes_after_it_was_read_is_not_installed() {
    let package = music("1.0.0").pack();
    for becomes in [Some(music("6.6.6").pack()), None] {
        let comes = Comes::with(&[("music.pplug", &package)]).await;
        let (server, mut owner) = comes.start().await;
        let offered = until_offered(&mut owner, 1).await;
        match &becomes {
            Some(other) => comes.put("music.pplug", other),
            None => std::fs::remove_file(comes.folder().join("music.pplug")).expect("gone"),
        }
        let refused = owner.request(add(&offered[0], Bytes::new())).await;
        let status = refused.status.expect("a refusal");
        assert_eq!(status.code(), StatusCode::Conflict);
        assert_eq!(status.plugin_conflict(), PluginConflict::PackageChanged);
        let listing = listing_now(&mut owner).await;
        assert!(listing.plugins.is_empty() && listing.included.is_empty());
        // Nothing of it is left, and the next package has its turn.
        assert!(on_disk(&comes.dir).iter().eq(&NOTHING));
        install(&mut owner, &package).await.expect("installed");
        soon(server.server.shutdown()).await.expect("stopped");
    }
}

/// Whatever lies in the folder: the server runs, and offers what is a package.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_folder_full_of_other_things_does_not_keep_the_server_from_its_work() {
    let good = TestPlugin::new("org.example.good", "1.0.0")
        .with_settings(SETTINGS)
        .pack();
    let comes = Comes::with(&[("b.pplug", b"no package"), ("good.pplug", &good)]).await;
    std::fs::create_dir(comes.folder().join("a.pplug")).expect("a folder");
    let (server, mut owner) = comes.start().await;
    let offered = until_offered(&mut owner, 1).await;
    assert_eq!(offered[0].id, "org.example.good");
    soon(server.server.shutdown()).await.expect("stopped");

    std::fs::remove_dir_all(comes.folder()).expect("the folder goes");
    let (server, mut owner) = comes.start().await;
    install(&mut owner, &good).await.expect("installed");
    assert!(listing_now(&mut owner).await.included.is_empty());
    soon(server.server.shutdown()).await.expect("stopped");
}
