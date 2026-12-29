//! What a client fetches of a plugin: the face, the assets and the code
//! (sections 3 and 7).
//!
//! A part is a ZIP like the package it is made of. So there is one reader for
//! both, and the files go from one into the other as they are packed: nothing
//! is compressed for a second time, and the bytes of a part do not depend on
//! the version of a compressor in the server. Its files stand in the order of
//! their names, without times.

use core::fmt;
use std::collections::BTreeMap;

use sha2::{Digest as _, Sha512};

use crate::ApiVersion;
use crate::archive::{self, Entry, Writer};
use crate::component;
use crate::limits::{MAX_ASSET_FILES, MAX_ASSETS_LEN, MAX_CODE_LEN, MAX_FACE_LEN, MAX_LANGUAGES};
use crate::manifest::{FaceManifest, ManifestError};
use crate::package::{PackageError, find};
use crate::place::{self, Place};
use crate::texts::Named;

/// Files of a face beside its texts: its part of the manifest and the icon.
const FACE_FILES: usize = 2;

/// One file for the clients. It is named by its hash.
#[derive(Clone, PartialEq, Eq)]
pub struct Part {
    bytes: Vec<u8>,
    sha512: [u8; 64],
}

impl Part {
    fn new(bytes: Vec<u8>) -> Self {
        Self {
            sha512: Sha512::digest(&bytes).into(),
            bytes,
        }
    }

    /// The file.
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The SHA-512 of the file.
    #[must_use]
    pub fn sha512(&self) -> &[u8; 64] {
        &self.sha512
    }
}

impl fmt::Debug for Part {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Part({} bytes)", self.bytes.len())
    }
}

/// The parts of one package.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parts {
    /// The icon, the texts, and what a client needs of the manifest.
    pub face: Part,
    /// The pictures and sounds; none for a plugin without any.
    pub assets: Option<Part>,
    /// The client part; none for a plugin without one.
    pub code: Option<Part>,
}

impl Parts {
    /// Makes the parts of the files of a package, which are in the order of
    /// their names.
    pub(crate) fn of(
        manifest: &FaceManifest,
        files: &[(Place<'_>, Entry<'_>)],
    ) -> Result<Self, PackageError> {
        let mut face = Writer::default();
        face.store(place::FACE_MANIFEST, manifest.to_toml().as_bytes());
        let (mut assets, mut code) = (None, None);
        for (place, entry) in files {
            match place {
                Place::Icon | Place::Texts(_) => face.copy(entry),
                Place::Asset(..) => assets.get_or_insert_with(Writer::default).copy(entry),
                Place::Client => code.get_or_insert_with(Writer::default).copy(entry),
                Place::Manifest | Place::FaceManifest | Place::Server | Place::Licences => {}
            }
        }
        if face.unpacked() > MAX_FACE_LEN {
            return Err(PackageError::FACE_TOO_LARGE);
        }
        let part = |writer: Writer, most, too_large| {
            let bytes = writer.finish();
            if bytes.len() > most {
                Err(too_large)
            } else {
                Ok(Part::new(bytes))
            }
        };
        let optional = |writer: Option<Writer>, name, most| {
            let too_large = PackageError::PartTooLarge { part: name, most };
            writer
                .map(|writer| part(writer, most, too_large))
                .transpose()
        };
        Ok(Self {
            face: part(face, MAX_FACE_LEN, PackageError::FACE_TOO_LARGE)?,
            assets: optional(assets, "assets/", MAX_ASSETS_LEN)?,
            code: optional(code, "client.wasm", MAX_CODE_LEN)?,
        })
    }
}

/// The files of a part of at most `most_len` bytes and `most_files` files.
fn read_part<'a>(
    bytes: &'a [u8],
    (most_len, most_files): (usize, usize),
    belongs: impl Fn(Place<'a>) -> bool,
) -> Result<Vec<(Place<'a>, Entry<'a>)>, PackageError> {
    if bytes.len() > most_len {
        return Err(PackageError::TooLarge { most: most_len });
    }
    place::placed(archive::read(bytes, most_files)?, belongs)
}

/// The face of a plugin, read back. A client trusts the server with nothing
/// here: every rule of the package is checked again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    /// What the client needs of the manifest.
    pub manifest: FaceManifest,
    /// The icon, a PNG.
    pub icon: Vec<u8>,
    /// The Fluent files by the tags of their languages. English is there.
    pub texts: BTreeMap<String, String>,
}

impl Face {
    /// Reads a face.
    ///
    /// # Errors
    ///
    /// A [`PackageError`] with the first rule that is broken.
    pub fn read(bytes: &[u8]) -> Result<Self, PackageError> {
        let files = read_part(bytes, (MAX_FACE_LEN, MAX_LANGUAGES + FACE_FILES), |place| {
            matches!(place, Place::FaceManifest | Place::Icon | Place::Texts(_))
        })?;
        find(&files, place::ENGLISH)?;
        let manifest = find(&files, place::FACE_MANIFEST)?.unpack()?;
        let manifest = core::str::from_utf8(&manifest).map_err(|_| ManifestError::NotText)?;
        let manifest = FaceManifest::parse(manifest)?;
        let named = manifest.named();
        let icon = place::unpack(Place::Icon, find(&files, place::ICON)?, &named)?;
        let mut texts = BTreeMap::new();
        for (place, entry) in &files {
            if let Place::Texts(language) = place {
                let text = String::from_utf8(place::unpack(*place, entry, &named)?)
                    .map_err(|_| PackageError::NotText(entry.name().to_owned()))?;
                texts.insert((*language).to_owned(), text);
            }
        }
        drop(named);
        Ok(Self {
            manifest,
            icon,
            texts,
        })
    }
}

/// The pictures and sounds of a plugin, read back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assets {
    /// The files by the names a page gives them: their paths below `assets/`.
    pub files: BTreeMap<String, Vec<u8>>,
}

impl Assets {
    /// Reads the assets.
    ///
    /// # Errors
    ///
    /// A [`PackageError`] with the first rule that is broken.
    pub fn read(bytes: &[u8]) -> Result<Self, PackageError> {
        let files = read_part(bytes, (MAX_ASSETS_LEN, MAX_ASSET_FILES), |place| {
            matches!(place, Place::Asset(..))
        })?;
        let mut unpacked = BTreeMap::new();
        for (place, entry) in &files {
            if let Place::Asset(name, _) = place {
                unpacked.insert(
                    (*name).to_owned(),
                    place::unpack(*place, entry, &Named::default())?,
                );
            }
        }
        Ok(Self { files: unpacked })
    }
}

/// The client part of a plugin, read back: it imports nothing but its side of
/// the interface.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code {
    /// The component.
    pub component: Vec<u8>,
}

impl Code {
    /// Reads the code.
    ///
    /// # Errors
    ///
    /// A [`PackageError`] with the first rule that is broken.
    pub fn read(bytes: &[u8]) -> Result<Self, PackageError> {
        let files = read_part(bytes, (MAX_CODE_LEN, 1), |place| place == Place::Client)?;
        let component = find(&files, place::CLIENT)?.unpack()?;
        component::check_client(&component, ApiVersion::CURRENT).map_err(|error| {
            PackageError::Component {
                file: place::CLIENT,
                error,
            }
        })?;
        Ok(Self { component })
    }
}
