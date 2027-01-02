use std::collections::BTreeMap;

use parties_identity::SigningKey;

use super::*;
use crate::Storage;
use crate::net::wall_clock;
use crate::settings::WorldConfig;

/// What the network part asks of the world next.
async fn next(asked: &mut mpsc::Receiver<Command>) -> HostAction {
    let command = tokio::time::timeout(Duration::from_secs(20), asked.recv()).await;
    match command.expect("nothing waits for the other") {
        Some(Command::Host { act }) => act,
        _ => panic!("it only tells"),
    }
}

/// The folder may be on a disk that does not answer, and so may the files of a
/// plugin.
#[test]
fn what_comes_with_the_server_and_the_counting_do_not_wait_for_each_other() {
    // One thread for files: whoever holds it makes the disk hang.
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .max_blocking_threads(1)
        .build()
        .expect("a runtime");
    runtime.block_on(async {
        let root = std::env::temp_dir().join(format!("parties-reading-{}", std::process::id()));
        let store = PluginStore::open(&root, &BTreeMap::new(), &BTreeMap::new()).0;
        let config = WorldConfig::new(SigningKey::from_seed(&[9; 32]).public_key());
        let storage = Storage::open_in_memory().expect("a database");
        let mut world = World::open(storage, config, wall_clock()).expect("a world");
        world.read_plugins();
        world.read_included_plugins();
        let music = PluginId::parse("org.example.music").expect("an id");
        let to_read = ToRead {
            installed: vec![(music, [1; CONTENT_HASH_LEN])],
            gone: Vec::new(),
            found: Found::default(),
        };
        let folder = IncludedFolder {
            dir: root.join("nowhere"),
            is_named: false,
        };
        let (commands, mut asked) = mpsc::channel(1);
        let pause = Duration::from_secs(60);
        let reading = read_all(commands, store, Some(to_read), Some(folder), pause);
        let reading = tokio::spawn(reading);
        // It waits for the package now, and behind that the disk hangs.
        tokio::task::yield_now().await;
        let (answers, hangs) = std::sync::mpsc::channel::<()>();
        let disk = tokio::task::spawn_blocking(move || hangs.recv());

        let packages = next(&mut asked).await;
        packages(&mut world, wall_clock());
        let counted = next(&mut asked).await;
        assert!(world.is_reading_included(), "its folder is not read");
        drop(answers);
        disk.await.expect("no panic").expect_err("it only hung");
        let included = next(&mut asked).await;
        included(&mut world, wall_clock());
        assert!(!world.is_reading_included(), "and nothing is counted yet");
        counted(&mut world, wall_clock());
        reading.await.expect("it ended");
        let _ = std::fs::remove_dir_all(&root);
    });
}
