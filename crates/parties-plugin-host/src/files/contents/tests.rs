use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;

use tempfile::TempDir;

use super::*;

const MANY: u64 = 1000;

fn folder() -> TempDir {
    TempDir::new().expect("a folder")
}

fn found(folder: &TempDir) -> Contents {
    let counted = contents(folder.path(), MANY);
    counted.expect("it can be counted").0
}

/// Folders one inside the other, and the innermost of them.
fn chain(outermost: PathBuf, names: usize) -> PathBuf {
    let mut innermost = outermost;
    for _ in 1..names {
        innermost.push("n");
    }
    std::fs::create_dir_all(&innermost).expect("the folders");
    innermost
}

#[test]
fn everything_is_counted_with_what_is_in_it() {
    let folder = folder();
    let inner = chain(folder.path().join("a"), 3);
    std::fs::write(inner.join("one"), [0; 30]).expect("a file");
    std::fs::write(folder.path().join("two"), [0; 12]).expect("a file");
    let all = Contents {
        bytes: 42,
        entries: 5,
    };
    assert_eq!(found(&folder), all);
}

/// A file with the names `a` and `b`, written through the first.
fn with_two_names() -> TempDir {
    let folder = folder();
    let (first, second) = (folder.path().join("a"), folder.path().join("b"));
    std::fs::write(&first, []).expect("a file");
    std::fs::hard_link(&first, second).expect("a second name");
    let mut file = OpenOptions::new().append(true).open(first).expect("it");
    file.write_all(&[1; 5000]).expect("room");
    folder
}

#[test]
fn a_file_with_two_names_counts_once() {
    let both = Contents {
        bytes: 5000,
        entries: 2,
    };
    assert_eq!(found(&with_two_names()), both);
}

#[test]
fn a_file_is_asked_itself_how_long_it_is() {
    let folder = with_two_names();
    // On NTFS the folder calls the name that is left 0 bytes long.
    std::fs::remove_file(folder.path().join("a")).expect("it is there");
    let one = Contents {
        bytes: 5000,
        entries: 1,
    };
    assert_eq!(found(&folder), one);
}

#[test]
fn folders_lie_in_each_other_up_to_a_depth() {
    let folder = folder();
    let deepest = chain(folder.path().join("a"), MAX_FOLDER_DEPTH);
    std::fs::write(deepest.join("last"), [0; 7]).expect("a file");
    let deep = Contents {
        bytes: 7,
        entries: MAX_FOLDER_DEPTH as u64 + 1,
    };
    assert_eq!(found(&folder), deep);
    std::fs::create_dir(deepest.join("one-more")).expect("a folder");
    let refused = contents(folder.path(), MANY).map(|_| ());
    let refused = refused.expect_err("too deep").to_string();
    assert!(refused.contains("more than 32 deep"), "{refused}");
}

#[test]
fn it_is_known_which_folder_lies_in_which() {
    let folder = folder();
    let inner = chain(folder.path().join("a"), 3);
    std::fs::create_dir(folder.path().join("b")).expect("a folder");
    let (_, tree) = contents(folder.path(), MANY).expect("it can be counted");
    let depth = |path: &Path| {
        let mut wasi = WasiCtxBuilder::new();
        wasi.allow_blocking_current_thread(true);
        let opened = wasi.preopened_dir(path, "/", FsPerms::ReadOnly);
        let mut wasi = opened.expect("a folder").build();
        let mut table = ResourceTable::new();
        let mut view = view(&mut wasi, &mut table);
        let (fd, _) = view.get_directories().expect("one").remove(0);
        tree.depth(id_of(&mut view, &fd).expect("it has one"))
    };
    assert_eq!(depth(folder.path()), Some(0));
    assert_eq!(depth(&folder.path().join("b")), Some(1));
    assert_eq!(depth(&inner), Some(3));
    let outside = self::folder();
    assert_eq!(depth(outside.path()), None);
}

#[test]
fn more_than_a_plugin_can_have_made_is_not_gone_through() {
    let folder = folder();
    for name in 0..4 {
        std::fs::write(folder.path().join(name.to_string()), []).expect("a file");
    }
    assert!(contents(folder.path(), 4).is_ok());
    let error = contents(folder.path(), 3).expect_err("one too many");
    assert!(error.to_string().contains("more than 3 files"), "{error}");
}

#[cfg(unix)]
#[test]
fn a_link_is_counted_and_not_followed() {
    let folder = folder();
    let elsewhere = tempfile::tempdir().expect("a folder");
    std::fs::write(elsewhere.path().join("large"), [0; 9000]).expect("a file");
    std::os::unix::fs::symlink(elsewhere.path(), folder.path().join("out")).expect("a link");
    let found = found(&folder);
    assert_eq!(found.entries, 1);
    assert_eq!(found.bytes, elsewhere.path().as_os_str().len() as u64);
}
