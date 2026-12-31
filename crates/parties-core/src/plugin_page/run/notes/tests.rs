use std::sync::atomic::{AtomicU32, Ordering};

use super::*;

const CODE: Hash = [7; 64];
const OTHER: Hash = [8; 64];

/// A folder of its own, which goes with this.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("parties-notes-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&path);
        Self(path)
    }

    /// One client that has the folder.
    fn client(&self, version: &'static str) -> Notes {
        Notes::new(self.0.join("notes"), version)
    }

    fn files(&self) -> Vec<String> {
        let entries = fs::read_dir(self.0.join("notes"));
        let entries = entries.into_iter().flatten().flatten();
        let mut names: Vec<_> = entries
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The client ends without a word: the system takes its lock, and the file
/// stays.
fn ends_with(note: &Note) {
    drop(lock(&note.file).take().expect("it was held"));
}

#[test]
fn a_note_is_found_only_when_its_client_ended_with_it() {
    let folder = Folder::new();
    let notes = folder.client("2.0");
    assert!(!notes.is_found(&CODE));
    let note = notes.write(&CODE).expect("written");
    assert_eq!(folder.files().len(), 1);
    // This client has it, and another one sees that.
    assert!(!notes.is_found(&CODE));
    assert!(!folder.client("2.0").is_found(&CODE));
    ends_with(&note);
    for _ in 0..2 {
        assert!(notes.is_found(&CODE));
        assert!(!notes.is_found(&OTHER));
    }
    // The word of the person counts until the next time.
    notes.forget(&CODE);
    assert!(!notes.is_found(&CODE));
    assert_eq!(folder.files().len(), 0);
    // An ordinary end leaves none.
    drop(notes.write(&CODE));
    assert_eq!(folder.files().len(), 0);
}

/// Forgetting takes away what ended clients left, and not what one that runs
/// has.
#[test]
fn a_client_that_runs_keeps_its_note() {
    let folder = Folder::new();
    let [one, other] = [folder.client("2.0"), folder.client("2.0")];
    let kept = one.write(&CODE).expect("written");
    let left = other.write(&CODE).expect("written");
    ends_with(&left);
    assert!(one.is_found(&CODE));
    one.forget(&CODE);
    assert!(!other.is_found(&CODE));
    assert_eq!(folder.files().len(), 1);
    ends_with(&kept);
    assert!(other.is_found(&CODE));
}

#[test]
fn a_note_of_another_version_says_nothing_and_goes() {
    let folder = Folder::new();
    let older = folder.client("2.0");
    let note = older.write(&CODE).expect("written");
    let newer = folder.client("2.1");
    // The older one still runs.
    assert!(!newer.is_found(&CODE));
    assert_eq!(folder.files().len(), 1);
    ends_with(&note);
    assert!(!newer.is_found(&CODE));
    assert_eq!(folder.files().len(), 0);
}

/// What a client left that ended between the begin of a file and its name, and
/// what a disk made of one, is found by nobody and goes. What is no note stays.
#[test]
fn what_is_no_whole_note_says_nothing() {
    let folder = Folder::new();
    let notes = folder.client("2.0");
    let dir = folder.0.join("notes");
    fs::create_dir_all(&dir).expect("a folder");
    let whole = notes.text(&CODE);
    let long = format!("{whole}{}", "x".repeat(10_000));
    let files = [
        ("begun.new", whole.as_bytes()),
        ("empty.note", b""),
        ("zeros.note", &[0; 140]),
        ("long.note", long.as_bytes()),
        ("readme.txt", whole.as_bytes()),
    ];
    for (name, says) in files {
        fs::write(dir.join(name), says).expect("written");
    }
    assert!(!notes.is_found(&CODE));
    // It begins as a note of this version does, and is not looked at further.
    assert_eq!(folder.files(), ["long.note", "readme.txt"]);
}

#[test]
fn a_folder_that_cannot_be_written_or_read_keeps_nobody_out() {
    let folder = Folder::new();
    // A file is where the folder should be.
    fs::create_dir_all(&folder.0).expect("a folder");
    fs::write(folder.0.join("notes"), b"").expect("written");
    let notes = folder.client("2.0");
    assert!(notes.write(&CODE).is_none());
    assert!(!notes.is_found(&CODE));
    notes.forget(&CODE);
    notes.end();
}

/// Whoever closes Parties while a page is open, or a code compiled, does not
/// hear of it at the next start.
#[test]
fn an_end_that_somebody_wants_leaves_no_note() {
    let folder = Folder::new();
    let notes = folder.client("2.0");
    let kept = [&CODE, &OTHER].map(|code| notes.write(code).expect("written"));
    drop(notes.write(&CODE));
    notes.end();
    assert_eq!(folder.files().len(), 0);
    // Nor does what begins now, or ends.
    assert!(notes.write(&CODE).is_none());
    drop(kept);
    assert_eq!(folder.files().len(), 0);
}

#[test]
fn no_more_than_so_many_notes_are_looked_at() {
    let folder = Folder::new();
    let notes = folder.client("2.0");
    let dir = folder.0.join("notes");
    fs::create_dir_all(&dir).expect("a folder");
    for index in 0..=MAX_PAGE_NOTES {
        let path = dir.join(format!("{index}.note"));
        fs::write(path, notes.text(&CODE)).expect("written");
    }
    assert_eq!(notes.found(&CODE).len(), MAX_PAGE_NOTES);
    notes.forget(&CODE);
    assert_eq!(notes.found(&CODE).len(), 1);
}
