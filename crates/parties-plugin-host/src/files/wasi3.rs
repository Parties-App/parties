//! `wasi:filesystem` 0.3. What changes the folder takes the same way as in
//! 0.2, the rest goes to wasmtime-wasi as it is.

use tokio::sync::oneshot;
use wasmtime::AsContextMut;
use wasmtime::component::{Access, Accessor, FutureReader, Linker, Resource, StreamReader};
use wasmtime_wasi::filesystem::{Descriptor, WasiFilesystem, WasiFilesystemCtxView};
use wasmtime_wasi::p2::FsResult;
use wasmtime_wasi::p2::bindings::filesystem::types as older;
use wasmtime_wasi::p3::bindings::filesystem::preopens;
use wasmtime_wasi::p3::bindings::filesystem::types::{
    self, Advice, DescriptorFlags, DescriptorStat, DescriptorType, DirectoryEntry, ErrorCode,
    HostDescriptor, HostDescriptorWithStore, MetadataHashValue, NewTimestamp, OpenFlags, PathFlags,
};
use wasmtime_wasi::p3::filesystem::{FilesystemError, FilesystemResult};

use super::changes::Place;
use super::errors::{newer, newer_code};
use super::listings::Entries;
use super::streams::Consumer;
use super::{Files, FilesView, paths};
use crate::plugin::Plugin;

type Fd = Resource<Descriptor>;
type Done = FutureReader<Result<(), ErrorCode>>;

/// Gives a component this version of the interface.
pub(crate) fn add_to_linker(linker: &mut Linker<Plugin>) -> wasmtime::Result<()> {
    types::add_to_linker::<_, Files>(linker, Plugin::files)?;
    preopens::add_to_linker::<_, Files>(linker, Plugin::files)
}

impl preopens::Host for FilesView<'_> {
    fn get_directories(&mut self) -> wasmtime::Result<Vec<(Fd, String)>> {
        preopens::Host::get_directories(&mut self.wasi)
    }
}

impl types::Host for FilesView<'_> {
    fn convert_error_code(&mut self, error: FilesystemError) -> wasmtime::Result<ErrorCode> {
        error.downcast()
    }
}

impl HostDescriptor for FilesView<'_> {
    fn drop(&mut self, fd: Fd) -> wasmtime::Result<()> {
        HostDescriptor::drop(&mut self.wasi, fd)
    }
}

fn view(plugin: &mut Plugin) -> WasiFilesystemCtxView<'_> {
    plugin.files().wasi
}

fn wasi(store: &Accessor<Plugin, Files>) -> Accessor<Plugin, WasiFilesystem> {
    store.with_getter::<WasiFilesystem>(view)
}

fn change<T>(
    store: &Accessor<Plugin, Files>,
    change: impl FnOnce(FilesView<'_>) -> FsResult<T>,
) -> FilesystemResult<T> {
    store.with(|mut store| change(store.get())).map_err(newer)
}

fn older_path(flags: PathFlags) -> older::PathFlags {
    let follows = flags.contains(PathFlags::SYMLINK_FOLLOW);
    if follows {
        older::PathFlags::SYMLINK_FOLLOW
    } else {
        older::PathFlags::empty()
    }
}

fn older_open(flags: OpenFlags) -> older::OpenFlags {
    type Old = older::OpenFlags;
    let pairs = [
        (OpenFlags::CREATE, Old::CREATE),
        (OpenFlags::DIRECTORY, Old::DIRECTORY),
        (OpenFlags::EXCLUSIVE, Old::EXCLUSIVE),
        (OpenFlags::TRUNCATE, Old::TRUNCATE),
    ];
    let given = pairs.into_iter().filter(|(new, _)| flags.contains(*new));
    given.fold(Old::empty(), |all, (_, old)| all | old)
}

fn older_flags(flags: DescriptorFlags) -> older::DescriptorFlags {
    type New = DescriptorFlags;
    type Old = older::DescriptorFlags;
    let pairs = [
        (New::READ, Old::READ),
        (New::WRITE, Old::WRITE),
        (New::FILE_INTEGRITY_SYNC, Old::FILE_INTEGRITY_SYNC),
        (New::DATA_INTEGRITY_SYNC, Old::DATA_INTEGRITY_SYNC),
        (New::REQUESTED_WRITE_SYNC, Old::REQUESTED_WRITE_SYNC),
        (New::MUTATE_DIRECTORY, Old::MUTATE_DIRECTORY),
    ];
    let given = pairs.into_iter().filter(|(new, _)| flags.contains(*new));
    given.fold(Old::empty(), |all, (_, old)| all | old)
}

/// Writes what comes to the file, for as long as there is room.
fn write(
    mut store: Access<'_, Plugin, Files>,
    fd: &Fd,
    mut bytes: StreamReader<u8>,
    place: Place,
) -> wasmtime::Result<Done> {
    let (sender, result) = oneshot::channel();
    match store
        .get()
        .writer(fd, place)
        .map_err(|error| error.downcast())
    {
        Ok(writer) => bytes.pipe(&mut store, Consumer::new(writer, sender))?,
        Err(refused) => {
            bytes.close(&mut store)?;
            // The other side is in this function.
            let _ = sender.send(Err(newer_code(refused?)));
        }
    }
    FutureReader::new(&mut store, result)
}

impl HostDescriptorWithStore<Plugin> for Files {
    fn read_via_stream(
        mut store: Access<'_, Plugin, Self>,
        fd: Fd,
        offset: u64,
    ) -> wasmtime::Result<(StreamReader<u8>, Done)> {
        WasiFilesystem::read_via_stream(
            Access::<_, WasiFilesystem>::new(store.as_context_mut(), view),
            fd,
            offset,
        )
    }

    fn write_via_stream(
        store: Access<'_, Plugin, Self>,
        fd: Fd,
        bytes: StreamReader<u8>,
        offset: u64,
    ) -> wasmtime::Result<Done> {
        write(store, &fd, bytes, Place::At(offset))
    }

    fn append_via_stream(
        store: Access<'_, Plugin, Self>,
        fd: Fd,
        bytes: StreamReader<u8>,
    ) -> wasmtime::Result<Done> {
        write(store, &fd, bytes, Place::End)
    }

    fn read_directory(
        mut store: Access<'_, Plugin, Self>,
        fd: Fd,
    ) -> wasmtime::Result<(StreamReader<DirectoryEntry>, Done)> {
        let (sender, result) = oneshot::channel();
        let list = store.get().list_newer(fd);
        let entries = match list.map_err(|error| error.downcast()) {
            Ok(listed) => StreamReader::new(&mut store, Entries::new(listed, sender))?,
            Err(refused) => {
                // The other side is in this function.
                let _ = sender.send(Err(newer_code(refused?)));
                StreamReader::new(&mut store, std::iter::empty())?
            }
        };
        Ok((entries, FutureReader::new(&mut store, result)?))
    }

    async fn advise(
        store: &Accessor<Plugin, Self>,
        fd: Fd,
        offset: u64,
        len: u64,
        advice: Advice,
    ) -> FilesystemResult<()> {
        WasiFilesystem::advise(&wasi(store), fd, offset, len, advice).await
    }

    async fn sync_data(store: &Accessor<Plugin, Self>, fd: Fd) -> FilesystemResult<()> {
        WasiFilesystem::sync_data(&wasi(store), fd).await
    }

    async fn get_flags(
        store: &Accessor<Plugin, Self>,
        fd: Fd,
    ) -> FilesystemResult<DescriptorFlags> {
        WasiFilesystem::get_flags(&wasi(store), fd).await
    }

    async fn get_type(store: &Accessor<Plugin, Self>, fd: Fd) -> FilesystemResult<DescriptorType> {
        WasiFilesystem::get_type(&wasi(store), fd).await
    }

    async fn set_size(store: &Accessor<Plugin, Self>, fd: Fd, size: u64) -> FilesystemResult<()> {
        change(store, |mut files| files.resize(fd, size))
    }

    async fn set_times(
        store: &Accessor<Plugin, Self>,
        fd: Fd,
        accessed: NewTimestamp,
        modified: NewTimestamp,
    ) -> FilesystemResult<()> {
        WasiFilesystem::set_times(&wasi(store), fd, accessed, modified).await
    }

    async fn sync(store: &Accessor<Plugin, Self>, fd: Fd) -> FilesystemResult<()> {
        WasiFilesystem::sync(&wasi(store), fd).await
    }

    async fn create_directory_at(
        store: &Accessor<Plugin, Self>,
        fd: Fd,
        path: String,
    ) -> FilesystemResult<()> {
        change(store, |mut files| files.make_folder(fd, path))
    }

    async fn stat(store: &Accessor<Plugin, Self>, fd: Fd) -> FilesystemResult<DescriptorStat> {
        WasiFilesystem::stat(&wasi(store), fd).await
    }

    async fn stat_at(
        store: &Accessor<Plugin, Self>,
        fd: Fd,
        follow: PathFlags,
        path: String,
    ) -> FilesystemResult<DescriptorStat> {
        paths::check(&path).map_err(newer)?;
        WasiFilesystem::stat_at(&wasi(store), fd, follow, path).await
    }

    async fn set_times_at(
        store: &Accessor<Plugin, Self>,
        fd: Fd,
        follow: PathFlags,
        path: String,
        accessed: NewTimestamp,
        modified: NewTimestamp,
    ) -> FilesystemResult<()> {
        paths::check(&path).map_err(newer)?;
        WasiFilesystem::set_times_at(&wasi(store), fd, follow, path, accessed, modified).await
    }

    async fn link_at(
        store: &Accessor<Plugin, Self>,
        fd: Fd,
        follow: PathFlags,
        path: String,
        new_fd: Fd,
        new_path: String,
    ) -> FilesystemResult<()> {
        change(store, |mut files| {
            files.add_name(fd, older_path(follow), path, new_fd, new_path)
        })
    }

    async fn open_at(
        store: &Accessor<Plugin, Self>,
        fd: Fd,
        follow: PathFlags,
        path: String,
        how: OpenFlags,
        flags: DescriptorFlags,
    ) -> FilesystemResult<Fd> {
        change(store, |mut files| {
            files.open(
                fd,
                older_path(follow),
                path,
                older_open(how),
                older_flags(flags),
            )
        })
    }

    async fn readlink_at(
        store: &Accessor<Plugin, Self>,
        fd: Fd,
        path: String,
    ) -> FilesystemResult<String> {
        paths::check(&path).map_err(newer)?;
        WasiFilesystem::readlink_at(&wasi(store), fd, path).await
    }

    async fn remove_directory_at(
        store: &Accessor<Plugin, Self>,
        fd: Fd,
        path: String,
    ) -> FilesystemResult<()> {
        change(store, |mut files| files.remove_folder(fd, path))
    }

    async fn rename_at(
        store: &Accessor<Plugin, Self>,
        fd: Fd,
        path: String,
        new_fd: Fd,
        new_path: String,
    ) -> FilesystemResult<()> {
        change(store, |mut files| files.rename(fd, path, new_fd, new_path))
    }

    async fn symlink_at(
        store: &Accessor<Plugin, Self>,
        fd: Fd,
        target: String,
        path: String,
    ) -> FilesystemResult<()> {
        change(store, |mut files| files.make_link(fd, target, path))
    }

    async fn unlink_file_at(
        store: &Accessor<Plugin, Self>,
        fd: Fd,
        path: String,
    ) -> FilesystemResult<()> {
        change(store, |mut files| files.remove_file(fd, path))
    }

    async fn is_same_object(
        store: &Accessor<Plugin, Self>,
        fd: Fd,
        other: Fd,
    ) -> wasmtime::Result<bool> {
        WasiFilesystem::is_same_object(&wasi(store), fd, other).await
    }

    async fn metadata_hash(
        store: &Accessor<Plugin, Self>,
        fd: Fd,
    ) -> FilesystemResult<MetadataHashValue> {
        WasiFilesystem::metadata_hash(&wasi(store), fd).await
    }

    async fn metadata_hash_at(
        store: &Accessor<Plugin, Self>,
        fd: Fd,
        follow: PathFlags,
        path: String,
    ) -> FilesystemResult<MetadataHashValue> {
        paths::check(&path).map_err(newer)?;
        WasiFilesystem::metadata_hash_at(&wasi(store), fd, follow, path).await
    }
}
