use std::collections::BTreeMap;

use parties_identity::SigningKey;

use super::*;
use crate::Storage;
use crate::net::wall_clock;
use crate::settings::WorldConfig;

/// Somebody may wait to add what comes with the server, and nobody waits for
/// how long the files of a plugin are, which can take a disk its time.
#[tokio::test]
async fn what_comes_with_the_server_is_read_before_the_files_are_counted() {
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
    let mut is_reading = Vec::new();
    while let Some(command) = asked.recv().await {
        let Command::Host { act } = command else {
            panic!("it only tells");
        };
        act(&mut world, wall_clock());
        is_reading.push(world.is_reading_included());
    }
    reading.await.expect("it ended");
    // The packages are read, then the folder, and then comes the counting.
    assert_eq!(is_reading, [true, false, false]);
    let _ = std::fs::remove_dir_all(&root);
}
