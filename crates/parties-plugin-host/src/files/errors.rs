//! The errors of files in both versions of WASI.

use std::io;

use wasmtime_wasi::p2::FsError;
use wasmtime_wasi::p2::bindings::filesystem::types::ErrorCode as Code2;
use wasmtime_wasi::p3::bindings::filesystem::types::ErrorCode as Code3;
use wasmtime_wasi::p3::filesystem::FilesystemError;

/// What a plugin is told. An error of ours has no number of the system, and
/// wasmtime-wasi would make a fault of the disk of it.
pub(crate) fn code(error: &io::Error) -> Code2 {
    if error.kind() == io::ErrorKind::StorageFull {
        Code2::InsufficientSpace
    } else {
        Code2::from(error)
    }
}

pub(crate) fn refused(error: &io::Error) -> FsError {
    code(error).into()
}

/// The same error in WASI 0.3. What is no error of a file ends the plugin.
pub(crate) fn newer(error: FsError) -> FilesystemError {
    match error.downcast() {
        Ok(code) => newer_code(code).into(),
        Err(trap) => FilesystemError::trap(trap),
    }
}

pub(crate) fn newer_code(code: Code2) -> Code3 {
    match code {
        Code2::Access => Code3::Access,
        // WASI 0.3 has no word for what would block; nothing here does.
        Code2::WouldBlock => Code3::Busy,
        Code2::Already => Code3::Already,
        Code2::BadDescriptor => Code3::BadDescriptor,
        Code2::Busy => Code3::Busy,
        Code2::Deadlock => Code3::Deadlock,
        Code2::Quota => Code3::Quota,
        Code2::Exist => Code3::Exist,
        Code2::FileTooLarge => Code3::FileTooLarge,
        Code2::IllegalByteSequence => Code3::IllegalByteSequence,
        Code2::InProgress => Code3::InProgress,
        Code2::Interrupted => Code3::Interrupted,
        Code2::Invalid => Code3::Invalid,
        Code2::Io => Code3::Io,
        Code2::IsDirectory => Code3::IsDirectory,
        Code2::Loop => Code3::Loop,
        Code2::TooManyLinks => Code3::TooManyLinks,
        Code2::MessageSize => Code3::MessageSize,
        Code2::NameTooLong => Code3::NameTooLong,
        Code2::NoDevice => Code3::NoDevice,
        Code2::NoEntry => Code3::NoEntry,
        Code2::NoLock => Code3::NoLock,
        Code2::InsufficientMemory => Code3::InsufficientMemory,
        Code2::InsufficientSpace => Code3::InsufficientSpace,
        Code2::NotDirectory => Code3::NotDirectory,
        Code2::NotEmpty => Code3::NotEmpty,
        Code2::NotRecoverable => Code3::NotRecoverable,
        Code2::Unsupported => Code3::Unsupported,
        Code2::NoTty => Code3::NoTty,
        Code2::NoSuchDevice => Code3::NoSuchDevice,
        Code2::Overflow => Code3::Overflow,
        Code2::NotPermitted => Code3::NotPermitted,
        Code2::Pipe => Code3::Pipe,
        Code2::ReadOnly => Code3::ReadOnly,
        Code2::InvalidSeek => Code3::InvalidSeek,
        Code2::TextFileBusy => Code3::TextFileBusy,
        Code2::CrossDevice => Code3::CrossDevice,
    }
}
