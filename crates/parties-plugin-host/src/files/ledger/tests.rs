use std::path::Path;

use tempfile::TempDir;

use super::*;
use crate::files::AllFiles;

struct Room;

impl Disk for Room {
    fn free(&self, _folder: &Path) -> io::Result<u64> {
        Ok(u64::MAX)
    }
}

fn ledger(folder: &TempDir) -> Ledger {
    let quota = Quota {
        bytes: 100,
        entries: 3,
    };
    let all = Arc::new(AllFiles::new(1000)).part();
    let ledger = Ledger::count(folder.path().to_path_buf(), quota, all, Arc::new(Room));
    ledger.expect("the folder is there")
}

#[test]
fn a_removed_file_counts_for_as_long_as_it_is_open() {
    let folder = TempDir::new().expect("a folder");
    let mut ledger = ledger(&folder);
    let path = folder.path().join("a");
    let file = Arc::new(File::create(path).expect("a file"));
    let id = (1, 1);
    ledger.entry_made(0);
    ledger.opened(id, &file);
    ledger.resized(&file, 0, 60);
    ledger.entry_gone(Some((id, 60)));
    assert_eq!(ledger.used(), 60);
    assert!(ledger.promise(41, 41, 0).is_err());
    // It grows on, without a name.
    ledger.resized(&file, 60, 90);
    assert!(ledger.promise(11, 11, 0).is_err());
    assert!(ledger.promise(10, 10, 0).is_ok());
    drop(file);
    assert!(ledger.promise(100, 100, 0).is_ok());
    assert_eq!(ledger.used(), 0);
}

#[test]
fn files_folders_and_links_are_counted_together() {
    let folder = TempDir::new().expect("a folder");
    std::fs::create_dir(folder.path().join("inner")).expect("a folder");
    std::fs::write(folder.path().join("inner/a"), [0; 30]).expect("a file");
    let mut ledger = ledger(&folder);
    assert_eq!(ledger.used(), 30);
    assert!(ledger.promise(0, 0, 1).is_ok());
    ledger.entry_made(0);
    let full = ledger.promise(0, 0, 1).expect_err("no room");
    assert_eq!(full.kind(), io::ErrorKind::StorageFull);
    // Bytes still fit, and the other way round.
    assert!(ledger.promise(70, 70, 0).is_ok());
    assert!(ledger.promise(71, 71, 0).is_err());
    assert!(ledger.promise(u64::MAX, u64::MAX, 0).is_err());
    ledger.entry_gone(None);
    assert!(ledger.promise(0, 0, 1).is_ok());
}
