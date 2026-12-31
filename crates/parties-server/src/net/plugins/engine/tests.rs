//! What the engine does when a file is in the way of another program.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use parties_perm::Timestamp;
use parties_testkit::TestPlugin;
use sha2::{Digest, Sha512};

use super::super::{BETWEEN_TRIES, TRIES};
use super::*;

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Folder {
    fn new(test: &str) -> Self {
        let name = format!("parties-server-engine-{}-{test}", std::process::id());
        let folder = Self(std::env::temp_dir().join(name));
        let _ = fs::remove_dir_all(&folder.0);
        folder
    }

    /// An engine over this folder, whose world has ended.
    fn engine(&self) -> Engine {
        let none = BTreeMap::new();
        let (store, _) = PluginStore::open(&self.0, &none, &BTreeMap::new());
        let (notes, _) = Notes::open(&self.0, &none, Timestamp(0));
        Engine {
            options: HostOptions::default(),
            patience: Patience::default(),
            store,
            notes: Arc::new(notes),
            world: mpsc::channel(1).0,
            clock: PartyClock::start(Timestamp(0)),
            host: OnceCell::new(),
            turn: Arc::default(),
        }
    }

    fn says_running(&self) -> bool {
        let notes = fs::read(self.0.join("notes")).expect("the notes");
        let notes: serde_json::Value = serde_json::from_slice(&notes).expect("whole");
        notes["running"] == true
    }

    /// No file can be made where there is a folder: that holds up every note
    /// for so many tries.
    fn in_the_way(&self, tries: usize) -> impl Future<Output = ()> + use<> {
        let new = self.0.join("notes-new");
        fs::create_dir(&new).expect("a folder");
        let tries = u32::try_from(tries).expect("a few");
        async move {
            tokio::time::sleep(BETWEEN_TRIES * tries - BETWEEN_TRIES / 2).await;
            fs::remove_dir(&new).expect("removed");
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_note_is_tried_again_while_something_is_in_the_way() {
    let folder = Folder::new("again");
    let engine = folder.engine();
    let (noted, ()) = tokio::join!(engine.note_running(true), folder.in_the_way(TRIES - 1));
    assert!(noted.is_ok() && folder.says_running());
    let (noted, ()) = tokio::join!(engine.note_running(false), folder.in_the_way(TRIES + 1));
    assert_eq!(noted, Err(Fault::not_noted()), "it does not try for ever");
    assert!(folder.says_running());
    let ((), ()) = tokio::join!(engine.note_stopping(true), folder.in_the_way(TRIES - 1));
    assert!(!folder.says_running());
}

#[tokio::test]
async fn the_notes_let_go_of_a_plugin_with_its_removal() {
    let folder = Folder::new("let-go");
    let engine = folder.engine();
    let [removed, kept] =
        ["org.example.music", "org.example.poker"].map(|id| PluginId::parse(id).expect("an id"));
    for plugin in [&removed, &kept] {
        engine.notes.prepared(plugin, &[1; 64]).expect("written");
    }
    assert!(engine.remove(&removed, false).await);
    engine.note_running(true).await.expect("written");
    let notes = fs::read_to_string(folder.0.join("notes")).expect("the notes");
    assert!(!notes.contains(removed.as_str()), "{notes}");
    assert!(notes.contains(kept.as_str()), "{notes}");
}

/// Only a world that wrote it down lets the plugin be installed again.
#[tokio::test]
async fn a_removal_nobody_heard_of_is_not_settled() {
    let folder = Folder::new("unheard");
    let engine = folder.engine();
    let plugin = PluginId::parse("org.example.music").expect("an id");
    assert!(engine.remove(&plugin, false).await, "there was nothing");
    assert!(!engine.removed(&plugin).await);
}

/// If the compiler ended the server then, the next one would not know why. Its
/// package is found and has no code to compile: that is said of it when it was.
#[tokio::test(start_paused = true)]
async fn nothing_is_compiled_when_only_the_note_before_it_fails() {
    let folder = Folder::new("before");
    let engine = folder.engine();
    let plugin = PluginId::parse("org.example.music").expect("an id");
    let package = TestPlugin::new(plugin.as_str(), "1.0.0").pack();
    let place = folder.0.join(plugin.as_str());
    fs::create_dir_all(&place).expect("a folder");
    fs::write(place.join("package.pplug"), &package).expect("written");
    let wanted = WantedRun {
        id: RunId(1),
        sha512: Sha512::digest(&package).into(),
        configuration: 0,
        log: Arc::default(),
        deeds: Arc::default(),
    };

    // It can be written again before the note that comes after the compiler.
    let prepared = engine.prepare(&plugin, &wanted);
    let (prepared, ()) = tokio::join!(prepared, folder.in_the_way(TRIES));
    assert_eq!(prepared.err(), Some(Fault::not_noted()));
    let notes = fs::read_to_string(folder.0.join("notes")).expect("the notes");
    assert!(!notes.contains(plugin.as_str()), "{notes}");

    let prepared = engine.prepare(&plugin, &wanted).await;
    let fault = prepared.err().expect("it has no code");
    assert!(fault.reason.contains("cannot be compiled"), "{fault:?}");
}
