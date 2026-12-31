//! What a server finds that starts after another: opening the notes again is
//! that start.

use super::*;
use crate::ids::PluginNumber;

const MINUTE: u64 = 60_000;

struct Folder(PathBuf);

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn id(name: &str) -> PluginId {
    PluginId::parse(name).expect("an id")
}

fn music() -> PluginId {
    id("org.example.music")
}

fn poker() -> PluginId {
    id("org.example.poker")
}

const PACKAGE: [u8; CONTENT_HASH_LEN] = [1; CONTENT_HASH_LEN];
const NEWER: [u8; CONTENT_HASH_LEN] = [2; CONTENT_HASH_LEN];

fn installed(sha512: [u8; CONTENT_HASH_LEN]) -> BTreeMap<PluginId, InstalledPlugin> {
    let plugin = |id: PluginId, sha512| InstalledPlugin {
        number: PluginNumber(1),
        id,
        version: "1.0.0".to_owned(),
        sha512,
        enabled: true,
        off_because: None,
        approved: Default::default(),
        was_approved: false,
        channels: Default::default(),
        settings: BTreeMap::new(),
    };
    [(music(), sha512), (poker(), PACKAGE)]
        .map(|(id, sha512)| (id.clone(), plugin(id, sha512)))
        .into()
}

impl Folder {
    fn new(test: &str) -> Self {
        let name = format!("parties-server-notes-{}-{test}", std::process::id());
        let folder = Self(std::env::temp_dir().join(name));
        let _ = fs::remove_dir_all(&folder.0);
        fs::create_dir_all(&folder.0).expect("a folder");
        folder
    }

    /// A start, which tells the world what it found as every start does.
    fn start(&self, at: u64) -> (Notes, Found) {
        let (notes, found) = Notes::open(&self.0, &installed(PACKAGE), Timestamp(at));
        notes.found_is_settled().expect("written");
        (notes, found)
    }
}

#[test]
fn a_server_that_ended_while_it_prepared_a_plugin_finds_which_once() {
    let folder = Folder::new("preparing");
    let (notes, found) = folder.start(0);
    assert_eq!(found, Found::default());
    notes.running(true).expect("written");
    notes.preparing(&music(), &PACKAGE).expect("written");
    drop(notes);

    let (notes, found) = folder.start(1);
    assert_eq!(found.ended_preparing, [music()].into());
    assert!(!found.ended_often);
    drop(notes);
    assert_eq!(folder.start(2).1, Found::default(), "it was told already");
}

/// The world has not turned the plugin off: the next start says it again.
#[test]
fn what_was_found_stays_written_until_the_world_has_it() {
    let folder = Folder::new("unsettled");
    folder
        .start(0)
        .0
        .preparing(&music(), &PACKAGE)
        .expect("written");
    for _ in 0..2 {
        let (notes, found) = Notes::open(&folder.0, &installed(PACKAGE), Timestamp(1));
        assert_eq!(found.ended_preparing, [music()].into());
        // Also when that server was told to end before it came to it.
        notes.stopping(false).expect("written");
    }
    // Another one is no better.
    let (notes, _) = Notes::open(&folder.0, &installed(PACKAGE), Timestamp(1));
    notes.preparing(&poker(), &PACKAGE).expect("written");
    let (notes, found) = Notes::open(&folder.0, &installed(PACKAGE), Timestamp(2));
    assert_eq!(found.ended_preparing, [music(), poker()].into());
    // A server that is told to end knows whether the world has it.
    notes.stopping(true).expect("written");
    assert_eq!(folder.start(3).1, Found::default());
}

#[test]
fn that_it_ended_too_often_stays_written_until_the_world_has_it() {
    let folder = Folder::new("often-unsettled");
    folder.start(0).0.running(true).expect("written");
    for at in 1..3 {
        folder.start(at).0.running(true).expect("written");
    }
    // Long after the three as well.
    for at in [3, 60 * MINUTE] {
        let (notes, found) = Notes::open(&folder.0, &installed(PACKAGE), Timestamp(at));
        assert!(found.ended_often);
        notes.stopping(false).expect("written");
    }
    assert!(folder.start(61 * MINUTE).1.ended_often);
    assert_eq!(folder.start(62 * MINUTE).1, Found::default());
}

/// Whoever installs a plugin after that is not to find it off.
#[test]
fn a_server_without_plugins_has_none_to_turn_off() {
    let folder = Folder::new("none");
    folder.start(0).0.running(true).expect("written");
    for at in 1..3 {
        folder.start(at).0.running(true).expect("written");
    }
    let (_, found) = Notes::open(&folder.0, &BTreeMap::new(), Timestamp(3));
    assert_eq!(found, Found::default());
    assert_eq!(folder.start(4).1, Found::default());
}

/// Another server may have the folder by then.
#[test]
fn nothing_is_written_once_the_server_was_told_to_end() {
    let folder = Folder::new("stopped");
    let (notes, _) = folder.start(0);
    notes.preparing(&music(), &PACKAGE).expect("written");
    notes.stopping(false).expect("written");
    fs::remove_file(folder.0.join(FILE)).expect("removed");
    notes.prepared(&music(), &PACKAGE).expect("nothing to do");
    notes.preparing(&poker(), &PACKAGE).expect("nothing to do");
    notes.running(true).expect("nothing to do");
    notes.found_is_settled().expect("nothing to do");
    assert!(!folder.0.join(FILE).exists());
}

#[test]
fn what_could_not_be_written_stands_in_the_next_that_is() {
    let folder = Folder::new("later");
    let (notes, _) = folder.start(0);
    notes.preparing(&poker(), &PACKAGE).expect("written");
    let (notes, _) = Notes::open(&folder.0, &installed(PACKAGE), Timestamp(1));
    // No file can be made where there is a folder.
    let in_the_way = folder.0.join(FILE_NEW);
    fs::create_dir(&in_the_way).expect("a folder");
    assert!(notes.found_is_settled().is_err());
    assert!(notes.found_is_settled().is_err(), "it still is not there");
    // Nothing that needs one of these begins without it.
    assert!(notes.running(true).is_err());
    assert!(notes.preparing(&music(), &PACKAGE).is_err());
    fs::remove_dir(&in_the_way).expect("removed");
    notes.prepared(&poker(), &PACKAGE).expect("written");
    let text = fs::read(folder.0.join(FILE)).expect("the notes");
    let kept = read(&text).expect("whole");
    assert!(kept.ended_preparing.is_empty());
    assert_eq!((kept.running, kept.preparing), (false, None));
}

#[test]
fn a_plugin_that_was_prepared_leaves_no_note_and_needs_none_again() {
    let folder = Folder::new("prepared");
    let (notes, _) = folder.start(0);
    notes.preparing(&music(), &PACKAGE).expect("written");
    notes.prepared(&music(), &PACKAGE).expect("written");
    drop(notes);
    let (notes, found) = folder.start(1);
    assert_eq!(found, Found::default());
    // The same package once more: what ends the server now is not the compiler.
    notes.preparing(&music(), &PACKAGE).expect("written");
    drop(notes);
    let (notes, found) = folder.start(2);
    assert_eq!(found, Found::default());
    // Another one is compiled for the first time.
    notes.preparing(&poker(), &PACKAGE).expect("written");
    drop(notes);
    assert_eq!(folder.start(3).1.ended_preparing, [poker()].into());
}

#[test]
fn another_version_of_the_server_prepares_every_plugin_for_the_first_time() {
    let folder = Folder::new("version");
    let (notes, _) = folder.start(0);
    notes.prepared(&music(), &PACKAGE).expect("written");
    drop(notes);
    let file = folder.0.join(FILE);
    let text = fs::read_to_string(&file).expect("the notes");
    let version = env!("CARGO_PKG_VERSION");
    assert!(text.contains(version), "{text}");
    fs::write(&file, text.replace(version, "0.0.0-before")).expect("written");
    let (notes, _) = folder.start(1);
    notes.preparing(&music(), &PACKAGE).expect("written");
    drop(notes);
    assert_eq!(folder.start(2).1.ended_preparing, [music()].into());
}

/// The owner installed another package, or none, while the server was off.
#[test]
fn a_note_about_a_package_that_is_gone_turns_nothing_off() {
    let folder = Folder::new("replaced");
    for known in [installed(NEWER), BTreeMap::new()] {
        folder
            .start(0)
            .0
            .preparing(&music(), &PACKAGE)
            .expect("written");
        let (notes, found) = Notes::open(&folder.0, &known, Timestamp(1));
        assert_eq!(found, Found::default());
        notes.found_is_settled().expect("written");
    }
}

#[test]
fn the_third_end_within_ten_minutes_while_plugins_ran_is_one_too_many() {
    for (times, often) in [
        ([0, MINUTE, 2 * MINUTE], true),
        ([0, 5 * MINUTE, 10 * MINUTE], true),
        ([0, 5 * MINUTE, 10 * MINUTE + 1], false),
    ] {
        let folder = Folder::new("ends");
        folder.start(0).0.running(true).expect("written");
        for (count, at) in times.into_iter().enumerate() {
            let (notes, found) = folder.start(at);
            assert!(found.ended_preparing.is_empty());
            assert_eq!(found.ended_often, often && count == 2, "{times:?}");
            notes.running(true).expect("written");
        }
        // It counts anew once it was too many.
        let next = folder.start(times[2] + 1).1.ended_often;
        assert_eq!(next, !often, "{times:?}");
    }
}

#[test]
fn an_end_without_plugins_or_one_that_was_asked_for_does_not_count() {
    let folder = Folder::new("clean");
    let ends: [fn(&Notes) -> io::Result<()>; 3] = [
        |_| Ok(()),
        |notes| {
            notes.running(true)?;
            notes.running(false)
        },
        |notes| {
            notes.running(true)?;
            notes.preparing(&music(), &PACKAGE)?;
            notes.stopping(true)?;
            // The compiler was on its way when the server was told to end.
            notes.preparing(&poker(), &PACKAGE)
        },
    ];
    for end in ends {
        for at in 0..4 {
            let (notes, found) = folder.start(at);
            assert_eq!(found, Found::default());
            end(&notes).expect("written");
        }
    }
}

/// One that runs may have ended the server while another was compiled: each end
/// costs one of the others, and the third all of them.
#[test]
fn an_end_while_a_plugin_is_prepared_counts_for_those_that_run() {
    let folder = Folder::new("explained");
    for (runs, often) in [(true, true), (false, false)] {
        for at in 0..4 {
            let (notes, found) = folder.start(at);
            assert_eq!(found.ended_often, often && at == 3, "{runs} {at}");
            assert_eq!(found.ended_preparing.len(), usize::from(at > 0));
            notes.running(runs).expect("written");
            let other = if at % 2 == 0 { music() } else { poker() };
            notes.preparing(&other, &PACKAGE).expect("written");
        }
        let (notes, _) = folder.start(4);
        notes.stopping(true).expect("written");
        fs::remove_file(folder.0.join(FILE)).expect("removed");
    }
}

/// Nobody knows what the server has to be kept from.
#[test]
fn notes_that_cannot_be_read_let_nothing_run_and_stay_as_they_are() {
    let folder = Folder::new("unread");
    let (notes, _) = folder.start(0);
    notes.running(true).expect("written");
    notes.preparing(&music(), &PACKAGE).expect("written");
    drop(notes);
    let file = folder.0.join(FILE);
    let before = fs::read(&file).expect("the notes");
    fs::remove_file(&file).expect("removed");
    fs::create_dir(&file).expect("a folder cannot be read as a file");
    let (notes, found) = folder.start(1);
    assert!(!notes.were_read());
    assert_eq!(found, Found::default());
    fs::remove_dir(&file).expect("removed");
    fs::write(&file, &before).expect("written");

    assert!(notes.running(true).is_err());
    assert!(notes.preparing(&poker(), &PACKAGE).is_err());
    notes.prepared(&poker(), &PACKAGE).expect("nothing to do");
    notes.stopping(true).expect("nothing to do");
    assert_eq!(fs::read(&file).expect("the notes"), before);
    let (notes, found) = folder.start(2);
    assert!(notes.were_read());
    assert_eq!(found.ended_preparing, [music()].into());
}

/// As one that looks for viruses does.
#[cfg(windows)]
#[test]
fn notes_that_another_program_reads_for_a_moment_are_read_after_it() {
    use std::os::windows::fs::OpenOptionsExt as _;

    let folder = Folder::new("held");
    let (notes, _) = folder.start(0);
    notes.preparing(&music(), &PACKAGE).expect("written");
    let mut held = fs::OpenOptions::new();
    let held = held.read(true).share_mode(0);
    let held = held.open(folder.0.join(FILE)).expect("open");
    let other = thread::spawn(move || {
        thread::sleep(BETWEEN_TRIES * 2);
        drop(held);
    });
    let (notes, found) = folder.start(1);
    other.join().expect("it let go");
    assert!(notes.were_read());
    assert_eq!(found.ended_preparing, [music()].into());
}

#[test]
fn a_damaged_file_says_nothing_and_is_written_anew() {
    let folder = Folder::new("damaged");
    for bytes in [&b""[..], b"{", b"{}", b"[1]", &[0; 100]] {
        fs::write(folder.0.join(FILE), bytes).expect("written");
        let (notes, found) = folder.start(1);
        assert_eq!(found, Found::default());
        notes.preparing(&music(), &PACKAGE).expect("written");
        drop(notes);
        assert_eq!(folder.start(2).1.ended_preparing, [music()].into());
    }
}

#[test]
fn a_note_that_cannot_be_written_is_an_error() {
    let folder = Folder::new("unwritable");
    let (notes, _) = folder.start(0);
    fs::remove_dir_all(&folder.0).expect("removed");
    assert!(notes.preparing(&music(), &PACKAGE).is_err());
}
