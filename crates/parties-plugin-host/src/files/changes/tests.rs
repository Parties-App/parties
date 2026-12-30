use std::path::Path;

use tempfile::TempDir;
use wasmtime::component::ResourceTable;
use wasmtime_wasi::filesystem::WasiFilesystemCtxView;
use wasmtime_wasi::p2::bindings::filesystem::preopens::Host;
use wasmtime_wasi::{FsPerms, WasiCtx, WasiCtxBuilder};

use super::*;
use crate::files::{AllFiles, Listings, Quota, SystemDisk};
use crate::open::AllOpen;

/// A plugin that only has its folder.
struct Plugin {
    wasi: WasiCtx,
    table: ResourceTable,
    folder: Folder,
    listings: Listings,
}

impl Plugin {
    fn new(path: &Path) -> Self {
        let quota = Quota {
            bytes: 1000,
            entries: 100,
        };
        let all = Arc::new(AllFiles::new(1000)).part();
        let places = Arc::new(AllOpen::new(64)).places(0).expect("a place");
        let disk = Arc::new(SystemDisk);
        let folder = Folder::open(path.to_path_buf(), quota, all, Arc::new(places), disk);
        let wasi = WasiCtxBuilder::new()
            .allow_blocking_current_thread(true)
            .preopened_dir(path, "/", FsPerms::ReadWrite)
            .expect("the folder is there")
            .build();
        Self {
            wasi,
            table: ResourceTable::new(),
            folder: folder.expect("the folder is counted"),
            listings: Listings::default(),
        }
    }

    fn files(&mut self) -> FilesView<'_> {
        FilesView {
            wasi: WasiFilesystemCtxView {
                ctx: self.wasi.filesystem(),
                table: &mut self.table,
            },
            folder: &self.folder,
            listings: &mut self.listings,
        }
    }
}

/// Otherwise a plugin that makes and removes folders without end would fill
/// the memory of the host.
#[test]
fn a_folder_that_is_gone_is_forgotten() {
    let folder = TempDir::new().expect("a folder");
    let mut plugin = Plugin::new(folder.path());
    let mut files = plugin.files();
    let (root, _) = files.wasi.get_directories().expect("one").remove(0);
    for number in 0..5 {
        let name = format!("folder {number}");
        files.make_folder(again(&root), name.clone()).expect("made");
        assert_eq!(files.folder.ledger().tree.known(), 1);
        files.remove_folder(again(&root), name).expect("removed");
        assert_eq!(files.folder.ledger().tree.known(), 0);
    }
    // An empty one goes when another takes its name, where the system lets it.
    for name in ["a", "b"] {
        files.make_folder(again(&root), name.into()).expect("made");
    }
    let took = files.rename(again(&root), "a".into(), again(&root), "b".into());
    let left = if took.is_ok() { 1 } else { 2 };
    assert_eq!(files.folder.ledger().tree.known(), left);
}

/// Asks for room until there is none: how many entries the books have.
fn entries(files: &FilesView<'_>) -> u64 {
    let mut ledger = files.folder.ledger();
    let left = (0..=100)
        .rev()
        .find(|more| ledger.promise(0, 0, *more).is_ok());
    100 - left.expect("nothing always fits")
}

fn on_disk(folder: &TempDir) -> u64 {
    let entries = std::fs::read_dir(folder.path()).expect("it is there");
    entries.count() as u64
}

#[test]
fn whatever_opening_says_the_books_have_what_is_there() {
    let folder = TempDir::new().expect("a folder");
    let mut plugin = Plugin::new(folder.path());
    let mut files = plugin.files();
    let (root, _) = files.wasi.get_directories().expect("one").remove(0);
    files.make_folder(again(&root), "box".into()).expect("made");
    let ways = [
        OpenFlags::CREATE,
        OpenFlags::CREATE | OpenFlags::EXCLUSIVE,
        OpenFlags::CREATE | OpenFlags::TRUNCATE,
        OpenFlags::CREATE | OpenFlags::DIRECTORY,
        OpenFlags::TRUNCATE,
    ];
    let rights = [
        DescriptorFlags::READ,
        DescriptorFlags::READ | DescriptorFlags::WRITE,
        DescriptorFlags::READ | DescriptorFlags::MUTATE_DIRECTORY,
    ];
    let names = [
        "",
        "/",
        ".",
        "..",
        "new",
        "new/",
        "new\\",
        "new/.",
        "new/./",
        "new/..",
        "new/x",
        "box",
        "box/",
        "box/.",
        "box/../other",
        "no\0ne",
    ];
    for (how, right) in ways
        .iter()
        .flat_map(|how| rights.map(|right| (*how, right)))
    {
        for name in names {
            let follow = PathFlags::SYMLINK_FOLLOW;
            let opened = files.open(again(&root), follow, name.into(), how, right);
            let what = format!("{name:?} {how:?} {right:?}");
            assert_eq!(entries(&files), on_disk(&folder), "{what}");
            if let Ok(opened) = opened {
                files.wasi.table.delete(opened).expect("it is open");
            }
            // A backslash is a letter like any other except on Windows.
            for name in ["new", "new\\", "other"] {
                let _ = files.remove_file(again(&root), name.into());
            }
        }
    }
    assert_eq!(entries(&files), 1);
}

#[test]
fn what_cannot_be_looked_at_may_be_there() {
    assert!(!may_be_there(&Ok(None)));
    for code in [ErrorCode::NotDirectory, ErrorCode::Access, ErrorCode::Loop] {
        assert!(may_be_there(&Err(code.into())), "{code:?}");
    }
    assert_eq!(bytes_of(Err(ErrorCode::Access.into()), 7), 7);
}

/// Only a user with a right of its own makes links on Windows.
#[cfg(unix)]
#[test]
fn a_link_gives_way_to_what_it_led_to() {
    let folder = TempDir::new().expect("a folder");
    let mut plugin = Plugin::new(folder.path());
    let mut files = plugin.files();
    let (root, _) = files.wasi.get_directories().expect("one").remove(0);
    files.make_folder(again(&root), "box".into()).expect("made");
    files
        .make_link(again(&root), "box".into(), "link".into())
        .expect("made");
    let how = (OpenFlags::CREATE, DescriptorFlags::WRITE);
    let opened = files.open(
        again(&root),
        PathFlags::empty(),
        "box/x".into(),
        how.0,
        how.1,
    );
    opened.expect("made");
    assert_eq!(entries(&files), 3);
    // Afterwards the old name leads through a file.
    let renamed = files.rename(again(&root), "link/x".into(), again(&root), "link".into());
    renamed.expect("it takes the place of the link");
    assert_eq!(entries(&files), 2);
    // And a link to something that only a folder can be makes no file.
    files
        .make_link(again(&root), "gone/".into(), "to-folder".into())
        .expect("made");
    let follow = PathFlags::SYMLINK_FOLLOW;
    let _ = files.open(again(&root), follow, "to-folder".into(), how.0, how.1);
    assert_eq!(entries(&files), on_disk(&folder));
}
