//! A ZIP in which everything can be wrong.

use std::io::Read as _;

use flate2::read::DeflateEncoder;
use flate2::{Compression, Crc};

/// What an archive says of a file, in two places.
#[derive(Clone)]
pub struct Header {
    pub name: Vec<u8>,
    pub flags: u16,
    pub method: u16,
    pub checksum: u32,
    pub packed: u32,
    pub size: u32,
    pub extra: Vec<u8>,
}

/// A file of an archive: its data, and what the header before it and the
/// directory say of it.
#[derive(Clone)]
pub struct File {
    pub local: Header,
    pub directory: Header,
    pub attributes: u32,
    pub comment: Vec<u8>,
    pub data: Vec<u8>,
}

impl File {
    pub fn stored(name: &str, contents: &[u8]) -> Self {
        Self::new(name, 0, contents, contents.to_vec())
    }

    pub fn deflated(name: &str, contents: &[u8]) -> Self {
        let mut data = Vec::new();
        DeflateEncoder::new(contents, Compression::best())
            .read_to_end(&mut data)
            .expect("compressed");
        Self::new(name, 8, contents, data)
    }

    fn new(name: &str, method: u16, contents: &[u8], data: Vec<u8>) -> Self {
        let mut crc = Crc::new();
        crc.update(contents);
        let header = Header {
            name: name.into(),
            flags: 0,
            method,
            checksum: crc.sum(),
            packed: data.len() as u32,
            size: contents.len() as u32,
            // A time, as Info-ZIP writes it.
            extra: vec![0x55, 0x54, 1, 0, 7],
        };
        Self {
            local: header.clone(),
            directory: header,
            attributes: 0,
            comment: Vec::new(),
            data,
        }
    }

    /// The same change in both places.
    pub fn both(mut self, change: impl Fn(&mut Header)) -> Self {
        change(&mut self.local);
        change(&mut self.directory);
        self
    }
}

impl Header {
    /// The fields that lie alike in both headers.
    fn fields(&self) -> Vec<u8> {
        let mut fields = Vec::new();
        // A time and a date, which nobody looks at.
        for value in [self.flags, self.method, 0x5A21, 0x5B9D] {
            fields.extend_from_slice(&value.to_le_bytes());
        }
        for value in [self.checksum, self.packed, self.size] {
            fields.extend_from_slice(&value.to_le_bytes());
        }
        for len in [self.name.len(), self.extra.len()] {
            fields.extend_from_slice(&(len as u16).to_le_bytes());
        }
        fields
    }
}

/// The archive of these files.
pub fn archive(files: &[File]) -> Vec<u8> {
    let (mut bytes, mut directory) = (Vec::new(), Vec::new());
    for file in files {
        let at = bytes.len() as u32;
        bytes.extend_from_slice(b"PK\x03\x04\x14\0");
        bytes.extend_from_slice(&file.local.fields());
        bytes.extend_from_slice(&file.local.name);
        bytes.extend_from_slice(&file.local.extra);
        bytes.extend_from_slice(&file.data);

        directory.extend_from_slice(b"PK\x01\x02\x14\x03\x14\0");
        directory.extend_from_slice(&file.directory.fields());
        directory.extend_from_slice(&(file.comment.len() as u16).to_le_bytes());
        directory.extend_from_slice(&[0; 4]);
        directory.extend_from_slice(&file.attributes.to_le_bytes());
        directory.extend_from_slice(&at.to_le_bytes());
        directory.extend_from_slice(&file.directory.name);
        directory.extend_from_slice(&file.directory.extra);
        directory.extend_from_slice(&file.comment);
    }
    let (at, len) = (bytes.len() as u32, directory.len() as u32);
    bytes.extend_from_slice(&directory);
    bytes.extend_from_slice(b"PK\x05\x06\0\0\0\0");
    bytes.extend_from_slice(&(files.len() as u16).to_le_bytes());
    bytes.extend_from_slice(&(files.len() as u16).to_le_bytes());
    bytes.extend_from_slice(&len.to_le_bytes());
    bytes.extend_from_slice(&at.to_le_bytes());
    bytes.extend_from_slice(&[0; 2]);
    bytes
}
