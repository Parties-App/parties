//! Archives that lie: every one is an error, and the one that says so.
//!
//! What reading them may allocate is held to a bound in `parties-fuzz`
//! (`plugin_package`, whose corpus has archives like these).

use parties_plugin_api::limits::{MAX_PACKAGE_FILES, MAX_PACKAGE_LEN};
use parties_plugin_api::{ArchiveError, Package, PackageError};

use crate::made::{File, Plugin, archive};

/// What the error of an archive of these files is.
fn fault(files: &[File]) -> ArchiveError {
    fault_of(&archive(files))
}

fn fault_of(bytes: &[u8]) -> ArchiveError {
    match Package::read(bytes).expect_err("an archive that lies") {
        PackageError::Archive(error) => error,
        other => panic!("{other}"),
    }
}

/// The files of a plugin that is right, and the place of the largest text
/// among them.
fn files() -> (Vec<File>, usize) {
    let files = Plugin::music().packed();
    let at = files
        .iter()
        .position(|file| file.local.name == b"l10n/en.ftl")
        .expect("the texts");
    (files, at)
}

const TEXTS: &str = "l10n/en.ftl";

/// The plugin with its English texts changed as a file of an archive.
fn changed(change: impl FnOnce(File) -> File) -> ArchiveError {
    let (mut files, at) = files();
    files[at] = change(files[at].clone());
    fault(&files)
}

#[test]
fn archives_of_other_programs_are_read() {
    let (mut files, _) = files();
    // Info-ZIP on Unix, with the kind and the rights of a file, its times and
    // its owner; the times of NTFS; and the mark for names in UTF-8.
    let fields = [0x5455, 0x7875, 0x5855, 0x7855, 0x000A].map(|field| extra(field, &[0; 8]));
    for file in &mut files {
        file.attributes = 0o100_644 << 16;
        *file = file.clone().both(|header| {
            header.flags = 1 << 11;
            header.extra = fields.concat();
        });
    }
    assert_eq!(Package::read(&archive(&files)), Plugin::music().read());
}

#[test]
fn a_size_that_is_smaller_than_the_real_one_is_found() {
    let size = ArchiveError::Size(TEXTS.into());
    assert_eq!(changed(|file| file.both(|header| header.size -= 1)), size);
    assert_eq!(changed(|file| file.both(|header| header.size = 0)), size);
    assert_eq!(changed(|file| file.both(|header| header.size += 1)), size);
    // Stored: the two sizes are one.
    let stored = |file: File| File::stored(TEXTS, &file.data).both(|header| header.size -= 1);
    assert_eq!(changed(stored), size);
}

#[test]
fn a_bomb_is_refused_before_it_is_unpacked() {
    // 16 MiB of zeros are 16 KiB packed: more than a file of texts may have.
    let bomb = File::deflated(TEXTS, &vec![0; 16 << 20]);
    assert!(bomb.data.len() < 20_000);
    let (mut files, at) = files();
    files[at] = bomb.clone();
    let large = PackageError::FileTooLarge {
        file: TEXTS.into(),
        most: 256 << 10,
    };
    assert_eq!(Package::read(&archive(&files)), Err(large));
    // One that says it is small.
    let small = |_| bomb.both(|header| header.size = 1000);
    assert_eq!(changed(small), ArchiveError::Size(TEXTS.into()));
    // A size no deflate of that length can have, in a place that may be large.
    let assets = File::deflated("assets/a.png", &[0; 100]).both(|header| header.size = 60 << 20);
    files[at] = assets;
    assert_eq!(fault(&files), ArchiveError::Size("assets/a.png".into()));
}

#[test]
fn a_name_stays_inside() {
    for name in [
        "../plugin.toml",
        "assets/../../x.png",
        "assets/./x.png",
        "/plugin.toml",
        "C:/plugin.toml",
        "C:plugin.toml",
        "\\\\server\\share",
        "assets\\x.png",
        "..\\x.png",
        "assets//x.png",
        "assets/",
        "",
        ".hidden",
        "assets/.x.png",
        "assets/x y.png",
        "assets/x\0.png",
        "assets/ü.png",
        "assets/foo./x.png",
        "assets/x.png.",
        "assets/con.png",
        "assets/AUX/x.png",
        "assets/Com1.old.png",
        &format!("assets/{}.png", "a".repeat(120)),
    ] {
        let error = changed(|file| file.both(|header| header.name = name.into()));
        assert!(matches!(error, ArchiveError::Name(_)), "{name:?}: {error}");
    }
    let error = changed(|file| file.both(|header| header.name = b"assets/\xFF.png".to_vec()));
    assert_eq!(error, ArchiveError::Name("assets/\u{FFFD}.png".into()));
    let error = changed(|file| file.both(|header| header.name = b"\x1b[2J".to_vec()));
    assert_eq!(
        error,
        ArchiveError::Name("\\u{1b}[2J".into()),
        "shown without its effect"
    );
}

#[test]
fn two_files_have_two_names() {
    let (mut files, at) = files();
    let second = files[at].clone();
    files.push(second.clone());
    assert_eq!(fault(&files), ArchiveError::Twice(TEXTS.into()));
    *files.last_mut().expect("the second") =
        second.both(|header| header.name = b"l10n/EN.ftl".to_vec());
    assert_eq!(
        fault(&files),
        ArchiveError::OnlyCase(TEXTS.into(), "l10n/EN.ftl".into())
    );
}

/// All files can lie in one folder of any system.
#[test]
fn folders_have_names_of_their_own_too() {
    let with = |first: &str, second: &str| {
        let (mut files, _) = files();
        files.extend([first, second].map(|name| File::stored(name, b"")));
        fault(&files)
    };
    assert_eq!(
        with("assets/A/x.png", "assets/a/y.png"),
        ArchiveError::OnlyCase("assets/A".into(), "assets/a".into())
    );
    assert_eq!(
        with("Assets/x.png", "assets/y.png"),
        ArchiveError::OnlyCase("assets".into(), "Assets".into())
    );
    for (first, second) in [
        ("assets/a.png", "assets/a.png/b.png"),
        ("assets/a.png/b/c.png", "assets/a.png"),
    ] {
        let error = with(first, second);
        assert_eq!(error, ArchiveError::FileAndFolder("assets/a.png".into()));
    }
    assert_eq!(
        with("assets/a.png", "assets/A.png/b.png"),
        ArchiveError::OnlyCase("assets/a.png".into(), "assets/A.png".into())
    );
}

/// An extra field with this number and contents.
fn extra(field: u16, contents: &[u8]) -> Vec<u8> {
    let len = contents.len() as u16;
    [&field.to_le_bytes(), &len.to_le_bytes(), contents].concat()
}

#[test]
fn a_field_that_changes_what_is_read_is_refused() {
    // Another name: `unzip` lists this file as server.exe.
    let name = extra(0x7075, b"\x01\0\0\0\0server.exe");
    let comment = extra(0x6375, b"\x01\0\0\0\0hello");
    let zip64 = extra(0x0001, &[0; 16]);
    let encryption = extra(0x9901, &[0; 7]);
    let unknown = extra(0xCAFE, b"");
    for field in [name, comment, zip64, encryption, unknown] {
        let refused = ArchiveError::Extra {
            file: TEXTS.into(),
            field: u16::from_le_bytes([field[0], field[1]]),
        };
        // Behind one that is allowed, before the file or in the directory.
        let field = [extra(0x5455, &[7]), field].concat();
        let in_file = changed(|mut file| {
            file.local.extra.clone_from(&field);
            file
        });
        assert_eq!(in_file, refused);
        let in_directory = changed(|mut file| {
            file.directory.extra = field;
            file
        });
        assert_eq!(in_directory, refused);
    }
    for damaged in [vec![0x55], vec![0x55, 0x54, 2, 0, 7]] {
        let error = changed(|file| file.both(|header| header.extra.clone_from(&damaged)));
        assert_eq!(error, ArchiveError::BrokenExtra(TEXTS.into()));
    }
}

#[test]
fn a_comment_on_a_file_is_refused() {
    let error = changed(|mut file| {
        file.comment = b"the real one".to_vec();
        file
    });
    assert_eq!(error, ArchiveError::Comment(TEXTS.into()));
}

#[test]
fn a_link_is_no_file() {
    let of_kind = |attributes| move |file: File| File { attributes, ..file };
    let (folder, disk) = (0x10, 0x08);
    for attributes in [
        0o120_777 << 16,
        0o040_755 << 16,
        0o060_644 << 16,
        folder,
        disk,
    ] {
        assert_eq!(
            changed(of_kind(attributes)),
            ArchiveError::NotAFile(TEXTS.into())
        );
    }
}

#[test]
fn encryption_and_other_features_are_refused() {
    for flag in [1, 1 << 6, 1 << 13] {
        let error = changed(|file| file.both(|header| header.flags = flag));
        assert_eq!(error, ArchiveError::Encrypted(TEXTS.into()));
    }
    // Sizes behind the data, and a patch.
    for flag in [1 << 3, 1 << 5] {
        let error = changed(|file| file.both(|header| header.flags = flag));
        assert_eq!(error, ArchiveError::Unsupported(TEXTS.into()));
    }
    // Deflate64, bzip2, LZMA, Zstandard.
    for method in [9, 12, 14, 93] {
        let error = changed(|file| file.both(|header| header.method = method));
        assert_eq!(error, ArchiveError::Unsupported(TEXTS.into()));
    }
}

#[test]
fn the_directory_says_what_the_file_says() {
    let changes: [fn(&mut File); 6] = [
        |file| file.local.name = b"l10n/ru.ftl".to_vec(),
        |file| file.local.size += 1,
        |file| file.local.packed -= 1,
        |file| file.local.checksum ^= 1,
        |file| file.local.method = 0,
        |file| file.local.flags = 1 << 11,
    ];
    for change in changes {
        let error = changed(|mut file| {
            change(&mut file);
            file
        });
        assert_eq!(error, ArchiveError::Disagrees(TEXTS.into()));
    }
}

#[test]
fn damaged_contents_are_found() {
    let checksum = ArchiveError::Checksum(TEXTS.into());
    assert_eq!(
        changed(|file| file.both(|header| header.checksum ^= 1)),
        checksum
    );
    let garbage = |mut file: File| {
        file.data.fill(0xFF);
        file
    };
    assert_eq!(changed(garbage), ArchiveError::Size(TEXTS.into()));
    // Something hidden behind the end of the packed data.
    let longer = |mut file: File| {
        file.data.push(0);
        file.both(|header| header.packed += 1)
    };
    assert_eq!(changed(longer), ArchiveError::Size(TEXTS.into()));
}

#[test]
fn nothing_lies_between_or_around_the_files() {
    let whole = Plugin::music().archive();
    let end = whole.len() - 22;
    let field = |at: usize| u32::from_le_bytes(whole[at..at + 4].try_into().expect("four bytes"));
    let with = |at: usize, value: u32| {
        let mut bytes = whole.clone();
        bytes[at..at + 4].copy_from_slice(&value.to_le_bytes());
        bytes
    };
    let (directory_len, directory) = (field(end + 12), field(end + 16));

    assert_eq!(fault_of(b""), ArchiveError::NotAnArchive);
    assert_eq!(fault_of(&[b'x'; 100]), ArchiveError::NotAnArchive);
    // One that was not copied whole, and one with something behind it.
    assert_eq!(fault_of(b"PK\x03\x04"), ArchiveError::NoEnd);
    assert_eq!(fault_of(&whole[..whole.len() - 1]), ArchiveError::NoEnd);
    assert_eq!(fault_of(&[&whole[..], b"x"].concat()), ArchiveError::NoEnd);
    // A comment, although it says how long it is.
    let mut comment = [&whole[..], b"x"].concat();
    comment[end + 20] = 1;
    assert_eq!(fault_of(&comment), ArchiveError::NoEnd);

    assert_eq!(
        fault_of(&[b"MZ", &whole[..]].concat()),
        ArchiveError::Layout
    );
    assert_eq!(
        fault_of(&with(end + 4, 1)),
        ArchiveError::Layout,
        "several disks"
    );
    assert_eq!(
        fault_of(&with(end + 12, directory_len - 1)),
        ArchiveError::Layout
    );
    assert_eq!(
        fault_of(&with(end + 16, directory + 1)),
        ArchiveError::Layout
    );
    assert_eq!(fault_of(&with(end + 16, u32::MAX)), ArchiveError::Layout);
    // The first file twice in the directory, in place of the second: they lie
    // on each other.
    let first = directory as usize + 42;
    let offset = |value| with(first, value);
    assert_eq!(fault_of(&offset(u32::MAX)), ArchiveError::Layout);
    assert_eq!(fault_of(&offset(1)), ArchiveError::Layout);

    // Bytes between two files that no header mentions.
    let (mut files, _) = files();
    files[0].data.push(0);
    assert_eq!(fault(&files), ArchiveError::Layout);
    // Data that reaches past the files.
    let (mut files, _) = self::files();
    let last = files.last_mut().expect("the last file");
    *last = last.clone().both(|header| header.packed += 1);
    assert_eq!(fault(&files), ArchiveError::Layout);
}

#[test]
fn an_archive_has_no_more_files_than_a_package() {
    let most = MAX_PACKAGE_FILES;
    let file = |index: usize| File::stored(&format!("assets/{index}.png"), b"");
    let files: Vec<File> = (0..=most).map(file).collect();
    assert_eq!(
        fault(&files),
        ArchiveError::TooManyFiles {
            files: most + 1,
            most
        }
    );
}

#[test]
fn a_package_that_is_too_large_is_not_looked_at() {
    let error = Package::read(&vec![0; MAX_PACKAGE_LEN + 1]).expect_err("too large");
    assert_eq!(
        error,
        PackageError::TooLarge {
            most: MAX_PACKAGE_LEN
        }
    );
}
