//! Archives as this crate makes them: without times, attributes or anything
//! else of the machine, so that the same files give the same bytes.

use std::io::Read as _;

use flate2::Compression;
use flate2::read::DeflateEncoder;

use super::{DEFLATED, DIRECTORY_END, DIRECTORY_HEADER, Entry, LOCAL_HEADER, STORED, checksum};

/// Version 2.0 of the format, the first with deflate.
const VERSION: u16 = 20;
/// 1980-01-01, the first day there is; its time is 0.
const DATE: u16 = 1 << 5 | 1;

/// Makes an archive of the files it is given, in their order. Names are the
/// caller's to check, and that everything stays far below 4 GiB.
#[derive(Default)]
pub(crate) struct Writer {
    files: Vec<u8>,
    directory: Vec<u8>,
    count: u16,
    unpacked: usize,
}

impl Writer {
    /// A file as it is.
    pub(crate) fn store(&mut self, name: &str, contents: &[u8]) {
        self.copy(&Entry {
            name,
            method: STORED,
            checksum: checksum(contents),
            packed: contents,
            size: contents.len(),
        });
    }

    /// A file, compressed if that makes it smaller.
    pub(crate) fn compress(&mut self, name: &str, contents: &[u8]) -> std::io::Result<()> {
        let mut packed = Vec::new();
        DeflateEncoder::new(contents, Compression::best()).read_to_end(&mut packed)?;
        if packed.len() < contents.len() {
            self.copy(&Entry {
                name,
                method: DEFLATED,
                checksum: checksum(contents),
                packed: &packed,
                size: contents.len(),
            });
        } else {
            self.store(name, contents);
        }
        Ok(())
    }

    /// A file of another archive, as it is packed there.
    pub(crate) fn copy(&mut self, entry: &Entry<'_>) {
        let at = self.files.len();
        let mut described = Vec::with_capacity(24);
        for value in [0, entry.method, 0, DATE] {
            described.extend_from_slice(&value.to_le_bytes());
        }
        for value in [entry.checksum, entry.packed.len() as u32, entry.size as u32] {
            described.extend_from_slice(&value.to_le_bytes());
        }
        // The length of the name, and that of the fields others may add.
        described.extend_from_slice(&(entry.name.len() as u16).to_le_bytes());
        described.extend_from_slice(&[0; 2]);

        self.files.extend_from_slice(&LOCAL_HEADER.to_le_bytes());
        self.files.extend_from_slice(&VERSION.to_le_bytes());
        self.files.extend_from_slice(&described);
        self.files.extend_from_slice(entry.name.as_bytes());
        self.files.extend_from_slice(entry.packed);

        self.directory
            .extend_from_slice(&DIRECTORY_HEADER.to_le_bytes());
        self.directory.extend_from_slice(&VERSION.to_le_bytes());
        self.directory.extend_from_slice(&VERSION.to_le_bytes());
        self.directory.extend_from_slice(&described);
        // The length of its comment, its disk, and both kinds of attributes.
        self.directory.extend_from_slice(&[0; 10]);
        self.directory.extend_from_slice(&(at as u32).to_le_bytes());
        self.directory.extend_from_slice(entry.name.as_bytes());
        self.count += 1;
        self.unpacked += entry.size;
    }

    /// The size of all files so far, unpacked.
    pub(crate) fn unpacked(&self) -> usize {
        self.unpacked
    }

    /// The archive.
    pub(crate) fn finish(mut self) -> Vec<u8> {
        let at = self.files.len() as u32;
        let count = self.count.to_le_bytes();
        self.files.extend_from_slice(&self.directory);
        self.files.extend_from_slice(&DIRECTORY_END.to_le_bytes());
        self.files.extend_from_slice(&[0; 4]);
        self.files.extend_from_slice(&count);
        self.files.extend_from_slice(&count);
        self.files
            .extend_from_slice(&(self.directory.len() as u32).to_le_bytes());
        self.files.extend_from_slice(&at.to_le_bytes());
        self.files.extend_from_slice(&[0; 2]);
        self.files
    }
}
