//! `wasi:filesystem` 0.3, every call by its name.

use super::STEP;
use crate::bindings::wasi::cli::stdout;
use crate::bindings::wasi::filesystem::preopens::get_directories;
use crate::bindings::wasi::filesystem::types::{
    Descriptor, DescriptorFlags, DirectoryEntry, ErrorCode, NewTimestamp, OpenFlags, PathFlags,
};
use crate::bindings::wit_stream;
use crate::{name, number, told};
use wit_bindgen::StreamReader;

type Done<T = ()> = Result<T, ErrorCode>;

fn root() -> Descriptor {
    get_directories().remove(0).0
}

async fn open(path: &str, how: OpenFlags) -> Done<Descriptor> {
    let flags = DescriptorFlags::READ | DescriptorFlags::WRITE;
    let follow = PathFlags::SYMLINK_FOLLOW;
    root().open_at(follow, path.to_owned(), how, flags).await
}

async fn read(path: &str) -> Done<String> {
    let file = root()
        .open_at(
            PathFlags::SYMLINK_FOLLOW,
            path.to_owned(),
            OpenFlags::empty(),
            DescriptorFlags::READ,
        )
        .await?;
    let (bytes, result) = file.read_via_stream(0);
    let bytes = bytes.collect().await;
    result.await?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Writes through a stream and answers how much of it is there afterwards.
async fn stream(path: &str, how: OpenFlags, offset: Option<u64>, len: u64) -> Done<u64> {
    let file = open(path, how).await?;
    let (mut output, bytes) = wit_stream::new();
    let result = match offset {
        Some(offset) => file.write_via_stream(bytes, offset),
        None => file.append_via_stream(bytes),
    };
    let mut left = len;
    while left > 0 {
        let part = left.min(STEP as u64);
        let unwritten = output.write_all(vec![b'z'; part as usize]).await;
        if !unwritten.is_empty() {
            break;
        }
        left -= part;
    }
    drop(output);
    result.await?;
    Ok(file.stat().await?.size)
}

/// Hands a file to other files or to the standard output, so many times at
/// once, and answers how often all of it arrived.
async fn pipe(from: &str, to: &str, count: u64) -> Done<u64> {
    let from = open(from, OpenFlags::empty()).await?;
    let (mut files, mut lines) = (Vec::new(), Vec::new());
    for index in 0..count {
        let (bytes, _) = from.read_via_stream(0);
        if to == "output" {
            lines.push(stdout::write_via_stream(bytes));
        } else {
            let to = open(&format!("{to}-{index}"), OpenFlags::CREATE).await?;
            files.push(to.write_via_stream(bytes, 0));
        }
    }
    for file in files {
        file.await?;
    }
    for line in lines {
        line.await.map_err(|_| ErrorCode::Io)?;
    }
    Ok(count)
}

async fn set_size(path: &str, len: u64) -> Done {
    open(path, OpenFlags::CREATE).await?.set_size(len).await
}

async fn list(path: &str) -> Done<String> {
    let folder = root()
        .open_at(
            PathFlags::empty(),
            path.to_owned(),
            OpenFlags::DIRECTORY,
            DescriptorFlags::READ,
        )
        .await?;
    let (entries, result) = folder.read_directory();
    let entries = entries.collect().await;
    result.await?;
    let mut names: Vec<_> = entries.into_iter().map(|entry| entry.name).collect();
    names.sort();
    Ok(names.join(","))
}

/// Reads the first entry of its folder and none of the others.
pub async fn begin_list() -> Done<StreamReader<DirectoryEntry>> {
    let (mut entries, result) = root().read_directory();
    match entries.next().await {
        Some(_) => Ok(entries),
        None => result.await.and(Err(ErrorCode::NoEntry)),
    }
}

async fn many(root: &Descriptor, what: &str, most: u64) -> String {
    for done in 0..most {
        let path = format!("{what}-{done}");
        let made = match what {
            "files" => open(&path, OpenFlags::CREATE).await.map(drop),
            "folders" => root.create_directory_at(path).await,
            "links" => root.symlink_at("files-0".to_owned(), path).await,
            "names" => {
                let old = "files-0".to_owned();
                root.link_at(PathFlags::empty(), old, root, path).await
            }
            _ => Err(ErrorCode::Unsupported),
        };
        if let Err(error) = made {
            return format!("{done} then {}", name(&error));
        }
    }
    format!("{most}")
}

pub async fn attempt(words: &[&str]) -> String {
    let root = root();
    let own = |word: &str| word.to_owned();
    match words {
        ["read", path] => told(read(path).await),
        ["write", path, len] => {
            let how = OpenFlags::CREATE | OpenFlags::TRUNCATE;
            told(stream(path, how, Some(0), number(len)).await)
        }
        ["append", path, len] => told(stream(path, OpenFlags::CREATE, None, number(len)).await),
        ["write-at", path, len, offset] => {
            let offset = Some(number(offset));
            told(stream(path, OpenFlags::CREATE, offset, number(len)).await)
        }
        ["set-size", path, len] => told(set_size(path, number(len)).await.map(|()| "")),
        ["empty", path] => told(open(path, OpenFlags::TRUNCATE).await.map(|_| "")),
        ["folder", path] => told(root.create_directory_at(own(path)).await.map(|()| "")),
        ["remove", path] => told(root.unlink_file_at(own(path)).await.map(|()| "")),
        ["remove-folder", path] => told(root.remove_directory_at(own(path)).await.map(|()| "")),
        ["rename", old, new] => told(root.rename_at(own(old), &root, own(new)).await.map(|()| "")),
        ["symlink", target, path] => {
            told(root.symlink_at(own(target), own(path)).await.map(|()| ""))
        }
        ["link", old, new] => {
            let done = root.link_at(PathFlags::empty(), own(old), &root, own(new));
            told(done.await.map(|()| ""))
        }
        ["follow", old, new] => {
            let done = root.link_at(PathFlags::SYMLINK_FOLLOW, own(old), &root, own(new));
            told(done.await.map(|()| ""))
        }
        ["stat", path] => {
            let stat = root.stat_at(PathFlags::SYMLINK_FOLLOW, own(path));
            told(stat.await.map(|stat| stat.size))
        }
        ["target", path] => told(root.readlink_at(own(path)).await),
        ["hash", path] => {
            let hash = root.metadata_hash_at(PathFlags::empty(), own(path));
            told(hash.await.map(|_| ""))
        }
        ["times", path] => {
            let (now, flags) = (NewTimestamp::Now, PathFlags::empty());
            let set = root.set_times_at(flags, own(path), now, now);
            told(set.await.map(|()| ""))
        }
        ["list", path] => told(list(path).await),
        ["pipe", from, to, count] => told(pipe(from, to, number(count)).await),
        ["many", what, most] => many(&root, what, number(most)).await,
        _ => format!("WASI 0.3 does not {words:?}"),
    }
}
