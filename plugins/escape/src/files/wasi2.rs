//! `wasi:filesystem` 0.2, every call by its name.

use wasip2::filesystem::preopens::get_directories;
use wasip2::filesystem::types::{
    Descriptor, DescriptorFlags, ErrorCode, NewTimestamp, OpenFlags, PathFlags,
    filesystem_error_code,
};
use wasip2::io::streams::StreamError;

use super::{STEP, count};
use crate::{name, number, told};

type Done<T = ()> = Result<T, ErrorCode>;

pub fn root() -> Descriptor {
    get_directories().remove(0).0
}

pub fn open(path: &str, how: OpenFlags) -> Done<Descriptor> {
    let flags = DescriptorFlags::READ | DescriptorFlags::WRITE;
    root().open_at(PathFlags::SYMLINK_FOLLOW, path, how, flags)
}

fn read(path: &str) -> Done<String> {
    let file = root().open_at(
        PathFlags::SYMLINK_FOLLOW,
        path,
        OpenFlags::empty(),
        DescriptorFlags::READ,
    )?;
    let (bytes, _) = file.read(1024, 0)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn failed(error: StreamError) -> ErrorCode {
    match error {
        StreamError::Closed => ErrorCode::Pipe,
        StreamError::LastOperationFailed(error) => {
            filesystem_error_code(&error).unwrap_or(ErrorCode::Io)
        }
    }
}

/// Writes through a stream and answers how much of it is there afterwards.
fn stream(path: &str, how: OpenFlags, append: bool, len: u64) -> Done<u64> {
    let file = open(path, how)?;
    let output = if append {
        file.append_via_stream()?
    } else {
        file.write_via_stream(0)?
    };
    let mut left = len;
    while left > 0 {
        let part = left.min(4096);
        output
            .blocking_write_and_flush(&vec![b'x'; part as usize])
            .map_err(failed)?;
        left -= part;
    }
    drop(output);
    Ok(file.stat()?.size)
}

/// Writes at a place without a stream.
fn write_at(path: &str, len: u64, offset: u64) -> Done<u64> {
    let file = open(path, OpenFlags::CREATE)?;
    let mut done = 0;
    while done < len {
        let part = (len - done).min(STEP as u64);
        done += file.write(&vec![b'y'; part as usize], offset + done)?;
    }
    Ok(file.stat()?.size)
}

fn set_size(path: &str, len: u64) -> Done {
    open(path, OpenFlags::CREATE)?.set_size(len)
}

fn list(path: &str) -> Done<String> {
    let folder = root().open_at(
        PathFlags::empty(),
        path,
        OpenFlags::DIRECTORY,
        DescriptorFlags::READ,
    )?;
    let entries = folder.read_directory()?;
    let mut names = Vec::new();
    while let Some(entry) = entries.read_directory_entry()? {
        names.push(entry.name);
    }
    names.sort();
    Ok(names.join(","))
}

/// Writes, removes the file while it is open, and writes on.
fn nameless(path: &str, len: u64) -> Done<u64> {
    let file = open(path, OpenFlags::CREATE)?;
    file.set_size(len)?;
    root().unlink_file_at(path)?;
    let other = format!("{path}-2");
    let refused = set_size(&other, len).is_err();
    drop(file);
    set_size(&other, len)?;
    Ok(u64::from(refused))
}

/// Moves a folder it has open, and makes another one in it through what is
/// open.
fn move_open(path: &str, to: &str, inner: &str) -> Done {
    let flags = DescriptorFlags::READ | DescriptorFlags::MUTATE_DIRECTORY;
    let folder = root().open_at(PathFlags::empty(), path, OpenFlags::DIRECTORY, flags)?;
    root().rename_at(path, &root(), to)?;
    folder.create_directory_at(inner)
}

pub fn attempt(words: &[&str]) -> String {
    let root = root();
    match words {
        ["read", path] => told(read(path)),
        ["write", path, len] => told(stream(
            path,
            OpenFlags::CREATE | OpenFlags::TRUNCATE,
            false,
            number(len),
        )),
        ["append", path, len] => told(stream(path, OpenFlags::CREATE, true, number(len))),
        ["write-at", path, len, offset] => told(write_at(path, number(len), number(offset))),
        ["set-size", path, len] => told(set_size(path, number(len)).map(|()| "")),
        ["empty", path] => told(open(path, OpenFlags::TRUNCATE).map(|_| "")),
        ["folder", path] => told(root.create_directory_at(path).map(|()| "")),
        ["remove", path] => told(root.unlink_file_at(path).map(|()| "")),
        ["remove-folder", path] => told(root.remove_directory_at(path).map(|()| "")),
        ["rename", old, new] => told(root.rename_at(old, &root, new).map(|()| "")),
        ["symlink", target, path] => told(root.symlink_at(target, path).map(|()| "")),
        ["link", old, new] => {
            let done = root.link_at(PathFlags::empty(), old, &root, new);
            told(done.map(|()| ""))
        }
        ["follow", old, new] => {
            let done = root.link_at(PathFlags::SYMLINK_FOLLOW, old, &root, new);
            told(done.map(|()| ""))
        }
        ["stat", path] => told(
            root.stat_at(PathFlags::SYMLINK_FOLLOW, path)
                .map(|stat| stat.size),
        ),
        ["target", path] => told(root.readlink_at(path)),
        ["hash", path] => told(root.metadata_hash_at(PathFlags::empty(), path).map(|_| "")),
        ["times", path] => {
            let (now, flags) = (NewTimestamp::Now, PathFlags::empty());
            told(root.set_times_at(flags, path, now, now).map(|()| ""))
        }
        ["list", path] => told(list(path)),
        ["move-open", path, to, inner] => told(move_open(path, to, inner).map(|()| "")),
        ["nameless", path, len] => told(nameless(path, number(len))),
        ["many", what, most] => count(number(most), |index| {
            let path = format!("{what}-{index}");
            let made = match *what {
                "files" => open(&path, OpenFlags::CREATE).map(drop),
                "folders" => root.create_directory_at(&path),
                "links" => root.symlink_at("files-0", &path),
                "names" => root.link_at(PathFlags::empty(), "files-0", &root, &path),
                _ => Err(ErrorCode::Unsupported),
            };
            made.map_err(|error| name(&error))
        }),
        _ => format!("WASI 0.2 does not {words:?}"),
    }
}
