use core::time::Duration;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::channel;

use tokio::runtime::{Builder, Runtime};
use tokio::time::{sleep, timeout};

use super::*;

pub const CODE: Hash = [7; 64];
const OTHER: Hash = [8; 64];

/// A folder of its own, which goes with this.
pub struct Folder(PathBuf);

/// A disk with threads of its own.
fn disk() -> Disk {
    static RUNTIME: LazyLock<Runtime> =
        LazyLock::new(|| Runtime::new().expect("threads for the disk"));
    Disk::new(RUNTIME.handle().clone())
}

impl Folder {
    pub fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("parties-notes-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&path);
        Self(path)
    }

    pub fn notes(&self) -> PathBuf {
        self.0.join("notes")
    }

    /// One client that has the folder.
    pub fn client(&self, version: &'static str) -> Notes {
        Notes::new(self.notes(), version, disk())
    }

    pub fn files(&self) -> Vec<String> {
        let entries = fs::read_dir(self.notes());
        let entries = entries.into_iter().flatten().flatten();
        let mut names: Vec<_> = entries
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// Waits until nothing is in it.
    pub async fn empties(&self) {
        let waits = async {
            while !self.files().is_empty() {
                sleep(Duration::from_millis(1)).await;
            }
        };
        let waited = timeout(Duration::from_secs(10), waits).await;
        assert!(waited.is_ok(), "it stays: {:?}", self.files());
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Whoever works on this note waits until what is given back goes.
pub fn hangs(note: &Note) -> impl Sized + '_ {
    lock(&note.held.file)
}

/// The client ends without a word: the system takes its lock, and the file
/// stays.
pub fn ends_with(note: &Note) {
    drop(lock(&note.held.file).take().expect("it was held"));
}

#[test]
fn a_note_is_found_only_when_its_client_ended_with_it() {
    let folder = Folder::new();
    let notes = folder.client("2.0");
    assert_eq!(notes.find(&CODE), None);
    let note = notes.write(&CODE).expect("written");
    assert_eq!(folder.files().len(), 1);
    // This client has it, and another one sees that.
    assert_eq!(notes.find(&CODE), None);
    assert_eq!(folder.client("2.0").find(&CODE), None);
    ends_with(&note);
    for _ in 0..2 {
        assert_eq!(notes.find(&CODE), Some(CodeStage::GettingReady));
        assert_eq!(notes.find(&OTHER), None);
    }
    // The word of the person counts until the next time.
    notes.forget(&CODE);
    assert_eq!(notes.find(&CODE), None);
    assert_eq!(folder.files().len(), 0);
    // An ordinary end leaves none.
    notes.write(&CODE).expect("written").take_away();
    assert_eq!(folder.files().len(), 0);
}

/// It says which of the two it was, whole or not, and of two ends the one that
/// a page had seen.
#[test]
fn a_note_says_what_was_done_with_the_code() {
    let folder = Folder::new();
    let notes = folder.client("2.0");
    let [ready, open] = [(); 2].map(|()| notes.write(&CODE).expect("written"));
    ends_with(&ready);
    assert_eq!(notes.find(&CODE), Some(CodeStage::GettingReady));
    // Each of its pages says so.
    open.opens();
    open.opens();
    ends_with(&open);
    // One that is taken away says nothing more.
    open.opens();
    assert_eq!(notes.find(&CODE), Some(CodeStage::Open));
    let says = fs::read_to_string(&open.held.path).expect("it is there");
    assert_eq!(says, format!("{}{OPEN}", notes.text(&CODE)));
    notes.forget(&CODE);
    assert_eq!(folder.files().len(), 0);
}

/// Whatever became of what is behind them, the version and the code are enough
/// to ask.
#[test]
fn a_note_with_a_wrong_end_is_one_all_the_same() {
    let folder = Folder::new();
    let notes = folder.client("2.0");
    fs::create_dir_all(folder.notes()).expect("a folder");
    let zeros = "\0".repeat(5);
    let ends = [
        ("", CodeStage::GettingReady),
        (&zeros, CodeStage::GettingReady),
        ("\n", CodeStage::GettingReady),
        ("\nope", CodeStage::GettingReady),
        (&format!("\n{zeros}"), CodeStage::GettingReady),
        (&format!("\nope{zeros}"), CodeStage::GettingReady),
        (
            &format!("\n{}", "x".repeat(10_000)),
            CodeStage::GettingReady,
        ),
        ("\nopen\n", CodeStage::Open),
        ("\nopen\nopen\n", CodeStage::Open),
        (&format!("\nopen\n{zeros}"), CodeStage::Open),
    ];
    for (end, stage) in ends {
        let text = format!("{}{end}", notes.head(&CODE));
        fs::write(folder.notes().join("wrong.note"), text).expect("written");
        assert_eq!(notes.find(&CODE), Some(stage), "{end:?}");
        assert_eq!(notes.find(&OTHER), None);
        notes.forget(&CODE);
        assert_eq!(folder.files().len(), 0);
    }
}

/// Whoever has it last does not wait for the disk. It is taken away all the
/// same, also when Parties ends before that was begun.
#[test]
fn a_note_that_is_let_go_of_is_taken_away_elsewhere() {
    // A disk with one thread, which has something else to do.
    let mut runtime = Builder::new_multi_thread();
    let runtime = runtime.max_blocking_threads(1).enable_time().build();
    let runtime = runtime.expect("a runtime");
    let busy = || {
        let (done, is_done) = channel::<()>();
        let (begins, has_begun) = channel();
        runtime.spawn_blocking(move || {
            begins.send(()).expect("somebody waits");
            let _ = is_done.recv();
        });
        has_begun.recv().expect("it begins");
        done
    };
    let folder = Folder::new();
    let disk = Disk::new(runtime.handle().clone());
    let notes = Notes::new(folder.notes(), "2.0", disk);
    let note = notes.write(&CODE).expect("written");
    let disk = busy();
    drop(note);
    assert_eq!(folder.files().len(), 1);
    drop(disk);
    runtime.block_on(folder.empties());

    let note = notes.write(&CODE).expect("written");
    let _disk = busy();
    drop(note);
    assert_eq!(folder.files().len(), 1);
    for held in notes.end() {
        held.take_away();
    }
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
    assert!(one.find(&CODE).is_some());
    one.forget(&CODE);
    assert_eq!(other.find(&CODE), None);
    assert_eq!(folder.files().len(), 1);
    ends_with(&kept);
    assert!(other.find(&CODE).is_some());
}

#[test]
fn a_note_of_another_version_says_nothing_and_goes() {
    let folder = Folder::new();
    let older = folder.client("2.0");
    let note = older.write(&CODE).expect("written");
    let newer = folder.client("2.1");
    // The older one still runs.
    assert_eq!(newer.find(&CODE), None);
    assert_eq!(folder.files().len(), 1);
    ends_with(&note);
    assert_eq!(newer.find(&CODE), None);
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
    let half = &whole[..whole.len() - 2];
    let files = [
        ("begun.new", whole.as_bytes()),
        ("empty.note", b""),
        ("zeros.note", &[0; 140]),
        ("half.note", half.as_bytes()),
        ("readme.txt", whole.as_bytes()),
    ];
    for (name, says) in files {
        fs::write(dir.join(name), says).expect("written");
    }
    assert_eq!(notes.find(&CODE), None);
    // That of this version may be about any code, and is left alone.
    assert_eq!(folder.files(), ["half.note", "readme.txt"]);
}

#[test]
fn a_folder_that_cannot_be_written_or_read_keeps_nobody_out() {
    let folder = Folder::new();
    // A file is where the folder should be.
    fs::create_dir_all(&folder.0).expect("a folder");
    fs::write(folder.0.join("notes"), b"").expect("written");
    let notes = folder.client("2.0");
    assert!(notes.write(&CODE).is_none());
    assert_eq!(notes.find(&CODE), None);
    notes.forget(&CODE);
    assert!(notes.end().is_empty());
}

/// Whoever closes Parties while a page is open, or a code compiled, does not
/// hear of it at the next start.
#[test]
fn an_end_that_somebody_wants_leaves_no_note() {
    let folder = Folder::new();
    let notes = folder.client("2.0");
    let kept = [&CODE, &OTHER].map(|code| notes.write(code).expect("written"));
    notes.end().iter().for_each(|held| held.take_away());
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
