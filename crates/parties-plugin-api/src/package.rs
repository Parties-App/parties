//! A `.pplug` file, read as a whole (section 3).

use core::fmt;
use std::fs::File;
use std::io::{self, Read as _};
use std::path::Path;

use crate::archive::{self, ArchiveError, Entry};
use crate::component::{self, ComponentError};
use crate::limits::{
    MAX_ASSET_FILES, MAX_ASSETS_UNPACKED_LEN, MAX_FACE_LEN, MAX_LANGUAGES, MAX_MANIFEST_LEN,
    MAX_PACKAGE_FILES, MAX_PACKAGE_LEN,
};
use crate::manifest::{Manifest, ManifestError, Opens};
use crate::media::{PictureError, SoundError};
use crate::named::NamedTexts;
use crate::parts::Parts;
use crate::place::{self, Place};
use crate::texts::{TextsError, named_in};

/// Why a package, or a part of one, is refused.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum PackageError {
    /// The file could not be read.
    #[error("the file cannot be read: {0}")]
    Read(io::ErrorKind),
    /// It is larger than allowed, as a file.
    #[error("it has more than {most} bytes")]
    TooLarge {
        /// How many it may have.
        most: usize,
    },
    /// It is no archive this crate reads.
    #[error(transparent)]
    Archive(#[from] ArchiveError),
    /// A file has no place there.
    #[error("{0} has no place in it")]
    Place(String),
    /// A file has to be there.
    #[error("{0} is missing")]
    Missing(&'static str),
    /// A file is larger than allowed.
    #[error("{file} has more than {most} bytes")]
    FileTooLarge {
        /// The file.
        file: String,
        /// How many bytes it may have, unpacked.
        most: usize,
    },
    /// It has more languages than allowed.
    #[error("it has {0} languages, {MAX_LANGUAGES} are allowed")]
    TooManyLanguages(usize),
    /// It has more pictures and sounds than allowed.
    #[error("assets/ has {0} files, {MAX_ASSET_FILES} are allowed")]
    TooManyAssets(usize),
    /// Its pictures and sounds are too large together.
    #[error("assets/ has more than {MAX_ASSETS_UNPACKED_LEN} bytes")]
    AssetsTooLarge,
    /// What a client would fetch is too large.
    #[error("{part} would have more than {most} bytes for the clients")]
    PartTooLarge {
        /// Which part.
        part: &'static str,
        /// How many bytes it may have.
        most: usize,
    },
    /// Something is wrong with the manifest.
    #[error("plugin.toml: {0}")]
    Manifest(#[from] ManifestError),
    /// Something is wrong with a picture.
    #[error("{file}: {error}")]
    Picture {
        /// The file.
        file: String,
        /// What is wrong with it.
        error: PictureError,
    },
    /// Something is wrong with a sound.
    #[error("{file}: {error}")]
    Sound {
        /// The file.
        file: String,
        /// What is wrong with it.
        error: SoundError,
    },
    /// Something is wrong with the texts of a language.
    #[error("{file}: {error}")]
    Texts {
        /// The file.
        file: String,
        /// What is wrong with it.
        error: TextsError,
    },
    /// A file that is to be read by people is no text.
    #[error("{0} is not UTF-8")]
    NotText(String),
    /// Something is wrong with one of the two components.
    #[error("{file}: {error}")]
    Component {
        /// The file.
        file: &'static str,
        /// What is wrong with it.
        error: ComponentError,
    },
    /// An activity opens a page that is not there.
    #[error("the activity opens a page, and there is no client.wasm to make one")]
    PageWithoutClient,
    /// There is a page that nothing opens.
    #[error("there is a client.wasm, and no activity with opens = \"page\" to show it")]
    ClientWithoutPage,
}

/// A package that keeps every rule of section 3 that can be checked without
/// running or compiling it.
#[derive(Clone, PartialEq)]
pub struct Package {
    manifest: Manifest,
    server: Vec<u8>,
    parts: Parts,
    texts: NamedTexts,
}

impl PackageError {
    pub(crate) const FACE_TOO_LARGE: Self = Self::PartTooLarge {
        part: "the face (icon, texts and manifest)",
        most: MAX_FACE_LEN,
    };
}

impl fmt::Debug for Package {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Package")
            .field("manifest", &self.manifest)
            .field("parts", &self.parts)
            .finish_non_exhaustive()
    }
}

impl Package {
    /// Reads a package from a file.
    ///
    /// # Errors
    ///
    /// As [`Package::read`], and [`PackageError::Read`].
    pub fn open(path: &Path) -> Result<Self, PackageError> {
        let read = |error: io::Error| PackageError::Read(error.kind());
        let mut bytes = Vec::new();
        // One byte more than allowed, so that a longer file shows.
        File::open(path)
            .and_then(|file| {
                file.take(MAX_PACKAGE_LEN as u64 + 1)
                    .read_to_end(&mut bytes)
            })
            .map_err(read)?;
        Self::read(&bytes)
    }

    /// Reads a package.
    ///
    /// # Errors
    ///
    /// A [`PackageError`] with the first rule that is broken.
    pub fn read(bytes: &[u8]) -> Result<Self, PackageError> {
        if bytes.len() > MAX_PACKAGE_LEN {
            return Err(PackageError::TooLarge {
                most: MAX_PACKAGE_LEN,
            });
        }
        let entries = archive::read(bytes, MAX_PACKAGE_FILES)?;
        // A package for a newer server may have places nobody knows here. That
        // it is one is what counts, and the manifest says it first.
        let early = entries
            .iter()
            .find(|entry| entry.name() == place::MANIFEST && entry.size() <= MAX_MANIFEST_LEN);
        if let Some(Err(error)) = early.map(read_manifest)
            && error.is_of_another_interface()
        {
            return Err(error);
        }
        let files = place::placed(entries, |place| place != Place::FaceManifest)?;
        for wanted in [
            place::MANIFEST,
            place::SERVER,
            place::ICON,
            place::ENGLISH,
            place::LICENCES,
        ] {
            find(&files, wanted)?;
        }
        let manifest = read_manifest(find(&files, place::MANIFEST)?)?;

        let named = manifest.named();
        let mut texts = NamedTexts::new(manifest.text_keys());
        let mut server = Vec::new();
        for (place, entry) in &files {
            let contents = place::unpack(*place, entry, &named)?;
            let api = manifest.face.plugin.api;
            match place {
                Place::Server => {
                    component::check_server(&contents, api, &manifest.capabilities).map_err(
                        |error| PackageError::Component {
                            file: place::SERVER,
                            error,
                        },
                    )?;
                    server = contents;
                }
                Place::Client => component::check_client(&contents, api).map_err(|error| {
                    PackageError::Component {
                        file: place::CLIENT,
                        error,
                    }
                })?,
                Place::Texts(language) => {
                    texts.insert(language, &named_in(&contents, &named));
                }
                _ => {}
            }
        }
        drop(named);

        let activity = manifest.face.activity.as_ref();
        let opens_page = activity.is_some_and(|activity| activity.opens == Opens::Page);
        match (opens_page, find(&files, place::CLIENT).is_ok()) {
            (true, false) => return Err(PackageError::PageWithoutClient),
            (false, true) => return Err(PackageError::ClientWithoutPage),
            _ => {}
        }
        let parts = Parts::of(&manifest.face, &files)?;
        Ok(Self {
            manifest,
            server,
            parts,
            texts,
        })
    }

    /// What the plugin says about itself.
    #[must_use]
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// The texts behind the keys of the manifest.
    #[must_use]
    pub fn texts(&self) -> &NamedTexts {
        &self.texts
    }

    /// The component `server.wasm`.
    #[must_use]
    pub fn server(&self) -> &[u8] {
        &self.server
    }

    /// What the clients fetch.
    #[must_use]
    pub fn parts(&self) -> &Parts {
        &self.parts
    }
}

fn read_manifest(entry: &Entry<'_>) -> Result<Manifest, PackageError> {
    let source = entry.unpack()?;
    let source = core::str::from_utf8(&source).map_err(|_| ManifestError::NotText)?;
    Ok(Manifest::parse(source)?)
}

/// The file of this name.
pub(crate) fn find<'a, 'b>(
    files: &'b [(Place<'a>, Entry<'a>)],
    name: &'static str,
) -> Result<&'b Entry<'a>, PackageError> {
    files
        .iter()
        .map(|(_, entry)| entry)
        .find(|entry| entry.name() == name)
        .ok_or(PackageError::Missing(name))
}
