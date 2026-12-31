//! ZIP, as far as a package and its parts need it, and read strictly.
//!
//! The archive is one run of files, their directory and its end, without a
//! gap, an overlap or a byte before, between or behind them, and the two
//! descriptions a ZIP has of each file must agree, so there is one way to read
//! it. The ordinary readers are made for the opposite, to get something out of
//! any file: they let the last of two files of one name win and do not compare
//! the descriptions. That is why it is read here.
//!
//! Left out: ZIP64 (a package is far below 4 GiB), sizes that stand behind the
//! data, encryption, a comment, and every compression but deflate. Of the
//! extra fields, with which others add to a file or change what it says of
//! itself, only a few that keep times and owners are let through.

mod names;
mod write;

use flate2::{Crc, Decompress, FlushDecompress, Status};

use names::different_names;

pub(crate) use names::allowed_name;
pub(crate) use write::Writer;

const LOCAL_HEADER: u32 = 0x0403_4B50;
const LOCAL_HEADER_LEN: usize = 30;
const DIRECTORY_HEADER: u32 = 0x0201_4B50;
const DIRECTORY_HEADER_LEN: usize = 46;
const DIRECTORY_END: u32 = 0x0605_4B50;
const DIRECTORY_END_LEN: usize = 22;

const STORED: u16 = 0;
const DEFLATED: u16 = 8;

/// Bits of the flags: encryption in its three forms.
const FLAGS_ENCRYPTED: u16 = 1 | 1 << 6 | 1 << 13;
/// Bits that change nothing here: how hard the compressor tried, and that the
/// name is UTF-8 (it is ASCII).
const FLAGS_WITHOUT_MEANING: u16 = 1 << 1 | 1 << 2 | 1 << 11;

/// Deflate makes at most this many bytes out of one: 258 for two bits.
const MOST_OUT_OF_ONE: usize = 1032;

/// What the attributes of Unix say of a file: the bits for its kind, and the
/// value for one with contents.
const UNIX_KIND: u32 = 0o170_000;
const UNIX_FILE: u32 = 0o100_000;
/// What the attributes of DOS say of a folder and of the name of a disk.
const DOS_NOT_A_FILE: u32 = 0x10 | 0x08;

/// The extra fields that are passed over, by their numbers in the list of
/// PKWARE: times of NTFS, times of Info-ZIP, and its older and newer forms
/// for times and owners on Unix. Others can give a file another name
/// (0x7075), another comment (0x6375) or other sizes and places (0x0001), and
/// then two programs see two archives.
const EXTRA_WITHOUT_MEANING: [u16; 5] = [0x000A, 0x5455, 0x5855, 0x7855, 0x7875];

/// Why bytes are not an archive this crate reads. Files are named as the
/// archive names them, cut to a length that can be shown.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ArchiveError {
    /// It neither begins nor ends as one.
    #[error("it is not a ZIP archive")]
    NotAnArchive,
    /// It begins as an archive and does not end as one.
    #[error(
        "the end of the ZIP archive is missing: the file is not whole, or something follows it (a comment, for example)"
    )]
    NoEnd,
    /// The files, their directory and its end do not follow each other.
    #[error("its files and their directory do not lie one behind the other")]
    Layout,
    /// It has more files than allowed.
    #[error("it has {files} files, {most} are allowed")]
    TooManyFiles {
        /// How many it says it has.
        files: usize,
        /// How many it may have.
        most: usize,
    },
    /// The name of a file is a path out of the archive, a folder, or has
    /// characters that are not allowed.
    #[error(
        "the name \"{0}\" is not allowed: folders and files are named with a to z, 0 to 9, - _ and ., \
         without a dot at either end and not like a device of Windows (con, nul, com1)"
    )]
    Name(String),
    /// Two files have one name.
    #[error("the file {0} is in it twice")]
    Twice(String),
    /// Two names are the same on a system that does not tell a from A.
    #[error("the names of {0} and {1} differ only in upper and lower case")]
    OnlyCase(String, String),
    /// One path is a file and, for another file, a folder.
    #[error("{0} is a file and a folder")]
    FileAndFolder(String),
    /// A file has an extra field that can change what is read.
    #[error(
        "{file} has the extra field {field:#06x}, which is not known here; leave such fields out"
    )]
    Extra {
        /// The file.
        file: String,
        /// The number of the field.
        field: u16,
    },
    /// The extra fields of a file do not end where they say.
    #[error("the extra fields of {0} are damaged")]
    BrokenExtra(String),
    /// A file has a comment in the directory.
    #[error("{0} has a comment in the directory of the archive; leave it out")]
    Comment(String),
    /// It is a link, a folder or a device.
    #[error("{0} is a link or something else than a plain file")]
    NotAFile(String),
    /// It is encrypted.
    #[error("{0} is encrypted")]
    Encrypted(String),
    /// It uses a feature of ZIP or a compression that is not read here.
    #[error(
        "{0} is packed in a way that is not supported: only plain files and deflate are, with their sizes in front"
    )]
    Unsupported(String),
    /// The directory and the header before the data describe two files.
    #[error("the directory of the archive describes {0} otherwise than the file itself")]
    Disagrees(String),
    /// What comes out is longer or shorter than stated, or no deflate.
    #[error("{0} is damaged: what is packed is not what its size says")]
    Size(String),
    /// What comes out is not what went in.
    #[error("{0} is damaged: its checksum is wrong")]
    Checksum(String),
}

/// One file of an archive.
#[derive(Clone, Debug)]
pub(crate) struct Entry<'a> {
    name: &'a str,
    method: u16,
    checksum: u32,
    packed: &'a [u8],
    size: usize,
}

impl<'a> Entry<'a> {
    pub(crate) fn name(&self) -> &'a str {
        self.name
    }

    /// The size it states. [`Entry::unpack`] holds it to that.
    pub(crate) fn size(&self) -> usize {
        self.size
    }

    /// Its contents. Allocates the size it states, which the caller has
    /// compared with a limit.
    pub(crate) fn unpack(&self) -> Result<Vec<u8>, ArchiveError> {
        let contents = if self.method == STORED {
            self.packed.to_vec()
        } else {
            self.inflate()
                .ok_or_else(|| ArchiveError::Size(self.name.to_owned()))?
        };
        if checksum(&contents) != self.checksum {
            return Err(ArchiveError::Checksum(self.name.to_owned()));
        }
        Ok(contents)
    }

    fn inflate(&self) -> Option<Vec<u8>> {
        // One byte more than stated, so that a longer file shows.
        let mut contents = vec![0; self.size + 1];
        let mut inflater = Decompress::new(false);
        let status = inflater
            .decompress(self.packed, &mut contents, FlushDecompress::Finish)
            .ok()?;
        let whole = status == Status::StreamEnd
            && inflater.total_in() == self.packed.len() as u64
            && inflater.total_out() == self.size as u64;
        contents.truncate(self.size);
        whole.then_some(contents)
    }
}

fn checksum(contents: &[u8]) -> u32 {
    let mut crc = Crc::new();
    crc.update(contents);
    crc.sum()
}

/// The files of an archive of at most `most` files, in the order of their
/// names.
///
/// Nothing is unpacked, and what is allocated is in proportion to `most`. The
/// sizes the files state are at most what their packed bytes can hold.
pub(crate) fn read(data: &[u8], most: usize) -> Result<Vec<Entry<'_>>, ArchiveError> {
    let no_end = if data.starts_with(&LOCAL_HEADER.to_le_bytes()) {
        ArchiveError::NoEnd
    } else {
        ArchiveError::NotAnArchive
    };
    let end_at = data.len().checked_sub(DIRECTORY_END_LEN);
    let end_at = end_at.ok_or_else(|| no_end.clone())?;
    let end = Fields(&data[end_at..]);
    if end.u32(0) != DIRECTORY_END || end.u16(20) != 0 {
        return Err(no_end);
    }
    let files = usize::from(end.u16(10));
    // It lies on one disk and has as many files there as in all.
    if end.u32(4) != 0 || end.u16(8) != end.u16(10) {
        return Err(ArchiveError::Layout);
    }
    if files > most {
        return Err(ArchiveError::TooManyFiles { files, most });
    }
    let directory_at = end.u32(16) as usize;
    if directory_at.checked_add(end.u32(12) as usize) != Some(end_at) {
        return Err(ArchiveError::Layout);
    }

    let mut entries = Vec::with_capacity(files);
    let mut places = Vec::with_capacity(files);
    let mut directory = &data[directory_at..end_at];
    for _ in 0..files {
        let (header, rest) = Header::read(directory)?;
        directory = rest;
        let (entry, place) = header.entry(&data[..directory_at])?;
        entries.push(entry);
        places.push(place);
    }
    places.sort_unstable();
    let behind_the_last = places
        .iter()
        .try_fold(0, |at, &(start, end)| (start == at).then_some(end));
    if !directory.is_empty() || behind_the_last != Some(directory_at) {
        return Err(ArchiveError::Layout);
    }
    different_names(&entries)?;
    entries.sort_unstable_by_key(|entry| entry.name);
    Ok(entries)
}

/// Little-endian numbers of a header whose length was checked.
struct Fields<'a>(&'a [u8]);

impl Fields<'_> {
    fn u16(&self, at: usize) -> u16 {
        u16::from_le_bytes([self.0[at], self.0[at + 1]])
    }

    fn u32(&self, at: usize) -> u32 {
        u32::from(self.u16(at)) | u32::from(self.u16(at + 2)) << 16
    }
}

/// What both descriptions of a file say.
#[derive(PartialEq, Eq)]
struct Described<'a> {
    flags: u16,
    method: u16,
    checksum: u32,
    packed: u32,
    size: u32,
    name: &'a [u8],
}

impl<'a> Described<'a> {
    /// Reads the fields that lie the same way in both headers, from `at` on.
    fn read(fields: &Fields<'_>, at: usize, name: &'a [u8]) -> Self {
        Self {
            flags: fields.u16(at),
            method: fields.u16(at + 2),
            checksum: fields.u32(at + 8),
            packed: fields.u32(at + 12),
            size: fields.u32(at + 16),
            name,
        }
    }
}

/// A file as the directory has it.
struct Header<'a> {
    said: Described<'a>,
    name: &'a str,
    attributes: u32,
    at: usize,
}

impl<'a> Header<'a> {
    /// The header `directory` starts with, and what follows it.
    fn read(directory: &'a [u8]) -> Result<(Self, &'a [u8]), ArchiveError> {
        let (fixed, rest) = directory
            .split_at_checked(DIRECTORY_HEADER_LEN)
            .ok_or(ArchiveError::Layout)?;
        let fields = Fields(fixed);
        if fields.u32(0) != DIRECTORY_HEADER {
            return Err(ArchiveError::Layout);
        }
        let (name, rest) = rest
            .split_at_checked(fields.u16(28).into())
            .ok_or(ArchiveError::Layout)?;
        let (extra, rest) = rest
            .split_at_checked(fields.u16(30).into())
            .ok_or(ArchiveError::Layout)?;
        let text = allowed_name(name)?;
        check_extra(extra, text)?;
        if fields.u16(32) != 0 {
            return Err(ArchiveError::Comment(text.to_owned()));
        }
        // It starts on the one disk there is.
        if fields.u16(34) != 0 {
            return Err(ArchiveError::Layout);
        }
        let header = Self {
            said: Described::read(&fields, 8, name),
            name: text,
            attributes: fields.u32(38),
            at: fields.u32(42) as usize,
        };
        Ok((header, rest))
    }

    /// The file itself, which lies in `files`, and from where to where it
    /// does with its header.
    fn entry(&self, files: &'a [u8]) -> Result<(Entry<'a>, (usize, usize)), ArchiveError> {
        let name = || self.name.to_owned();
        let kind = self.attributes >> 16 & UNIX_KIND;
        if self.attributes & DOS_NOT_A_FILE != 0 || (kind != 0 && kind != UNIX_FILE) {
            return Err(ArchiveError::NotAFile(name()));
        }
        if self.said.flags & FLAGS_ENCRYPTED != 0 {
            return Err(ArchiveError::Encrypted(name()));
        }
        if self.said.flags & !FLAGS_WITHOUT_MEANING != 0
            || !matches!(self.said.method, STORED | DEFLATED)
        {
            return Err(ArchiveError::Unsupported(name()));
        }
        let (packed, behind) = self.data(files)?;
        let size = self.said.size as usize;
        let possible = match self.said.method {
            STORED => size == packed.len(),
            _ => size <= packed.len().saturating_mul(MOST_OUT_OF_ONE),
        };
        if !possible {
            return Err(ArchiveError::Size(name()));
        }
        let entry = Entry {
            name: self.name,
            method: self.said.method,
            checksum: self.said.checksum,
            packed,
            size,
        };
        Ok((entry, (self.at, behind)))
    }

    /// The packed bytes, whose header has to say what the directory says, and
    /// where they end.
    fn data(&self, files: &'a [u8]) -> Result<(&'a [u8], usize), ArchiveError> {
        let whole = files.get(self.at..).ok_or(ArchiveError::Layout)?;
        let (fixed, rest) = whole
            .split_at_checked(LOCAL_HEADER_LEN)
            .ok_or(ArchiveError::Layout)?;
        let fields = Fields(fixed);
        if fields.u32(0) != LOCAL_HEADER {
            return Err(ArchiveError::Layout);
        }
        let (name, rest) = rest
            .split_at_checked(fields.u16(26).into())
            .ok_or(ArchiveError::Layout)?;
        if Described::read(&fields, 6, name) != self.said {
            return Err(ArchiveError::Disagrees(self.name.to_owned()));
        }
        let (extra, rest) = rest
            .split_at_checked(fields.u16(28).into())
            .ok_or(ArchiveError::Layout)?;
        check_extra(extra, self.name)?;
        let packed = rest
            .get(..self.said.packed as usize)
            .ok_or(ArchiveError::Layout)?;
        Ok((packed, files.len() - rest.len() + packed.len()))
    }
}

/// Lets through the extra fields of a header that change nothing.
fn check_extra(mut extra: &[u8], file: &str) -> Result<(), ArchiveError> {
    let broken = || ArchiveError::BrokenExtra(file.to_owned());
    while !extra.is_empty() {
        let (header, rest) = extra.split_at_checked(4).ok_or_else(broken)?;
        let fields = Fields(header);
        let field = fields.u16(0);
        if !EXTRA_WITHOUT_MEANING.contains(&field) {
            return Err(ArchiveError::Extra {
                file: file.to_owned(),
                field,
            });
        }
        extra = rest.get(fields.u16(2).into()..).ok_or_else(broken)?;
    }
    Ok(())
}
