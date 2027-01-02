//! The places of a package: what may stand where, and how large it may be.

use unic_langid::LanguageIdentifier;

use crate::archive::{Entry, allowed_name};
use crate::limits::{
    MAX_ASSET_FILES, MAX_ASSETS_UNPACKED_LEN, MAX_CODE_LEN, MAX_FACE_LEN, MAX_ICON_LEN,
    MAX_LANGUAGES, MAX_LICENCES_LEN, MAX_MANIFEST_LEN, MAX_NAME_LEN, MAX_SERVER_CODE_LEN,
    MAX_SOUND_LEN, MAX_TEXTS_LEN,
};
use crate::package::PackageError;
use crate::texts::Named;
use crate::{media, texts};

/// `plugin.toml`
pub(crate) const MANIFEST: &str = "plugin.toml";
/// The part of the manifest in a face.
pub(crate) const FACE_MANIFEST: &str = "face.toml";
pub(crate) const SERVER: &str = "server.wasm";
pub(crate) const CLIENT: &str = "client.wasm";
pub(crate) const ICON: &str = "icon.png";
pub(crate) const LICENCES: &str = "LICENSES.txt";
pub(crate) const ENGLISH: &str = "l10n/en.ftl";
const ENGLISH_TAG: &str = "en";

/// Where a file of a package or of a part stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Place<'a> {
    Manifest,
    FaceManifest,
    Server,
    Client,
    Icon,
    Licences,
    /// The texts in this language.
    Texts(&'a str),
    /// A picture or a sound, by its path below `assets/`.
    Asset(&'a str, AssetKind),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AssetKind {
    Png,
    Webp,
    Wav,
}

impl<'a> Place<'a> {
    /// The place of this name, if it is one.
    pub(crate) fn of(name: &'a str) -> Option<Self> {
        let place = match name {
            MANIFEST => Self::Manifest,
            FACE_MANIFEST => Self::FaceManifest,
            SERVER => Self::Server,
            CLIENT => Self::Client,
            ICON => Self::Icon,
            LICENCES => Self::Licences,
            _ => {
                if let Some(file) = name.strip_prefix("l10n/") {
                    Self::Texts(file.strip_suffix(".ftl").filter(|tag| is_language(tag))?)
                } else {
                    let asset = name.strip_prefix("assets/")?;
                    let kind = match asset.rsplit_once('.')?.1 {
                        "png" => AssetKind::Png,
                        "webp" => AssetKind::Webp,
                        "wav" => AssetKind::Wav,
                        _ => return None,
                    };
                    Self::Asset(asset, kind)
                }
            }
        };
        Some(place)
    }

    /// How large a file may be there.
    fn most(self) -> usize {
        match self {
            Self::Manifest | Self::FaceManifest => MAX_MANIFEST_LEN,
            Self::Server => MAX_SERVER_CODE_LEN,
            Self::Client => MAX_CODE_LEN,
            Self::Icon => MAX_ICON_LEN,
            Self::Licences => MAX_LICENCES_LEN,
            Self::Texts(_) => MAX_TEXTS_LEN,
            Self::Asset(_, AssetKind::Wav) => MAX_SOUND_LEN,
            Self::Asset(_, AssetKind::Png | AssetKind::Webp) => MAX_ASSETS_UNPACKED_LEN,
        }
    }
}

/// Whether a picture of a package can have this name in a page: its path below
/// `assets/`.
pub(crate) fn is_packed_picture(name: &str) -> bool {
    matches!(asset_kind(name), Some(AssetKind::Png | AssetKind::Webp))
}

/// Whether a sound of a package can have this name in a page: its path below
/// `assets/`.
#[must_use]
pub fn is_packed_sound(name: &str) -> bool {
    asset_kind(name) == Some(AssetKind::Wav)
}

fn asset_kind(name: &str) -> Option<AssetKind> {
    // Before a longer one is made of it.
    if name.len() > MAX_NAME_LEN {
        return None;
    }
    let path = format!("assets/{name}");
    allowed_name(path.as_bytes()).ok()?;
    match Place::of(&path)? {
        Place::Asset(_, kind) => Some(kind),
        _ => None,
    }
}

/// A language as `parties-l10n` names it: a tag of BCP 47 in the usual
/// spelling, such as `en`, `pt-BR`, `sr-Latn`.
fn is_language(tag: &str) -> bool {
    tag.parse::<LanguageIdentifier>()
        .is_ok_and(|language| language == tag)
}

/// The files of an archive with their places, each of which `belongs` there.
/// Compares the sizes and numbers they state with the limits, before any of
/// them is unpacked.
pub(crate) fn placed<'a>(
    entries: Vec<Entry<'a>>,
    belongs: impl Fn(Place<'a>) -> bool,
) -> Result<Vec<(Place<'a>, Entry<'a>)>, PackageError> {
    let mut placed = Vec::with_capacity(entries.len());
    let (mut languages, mut assets) = (0, 0);
    let (mut assets_len, mut face_len) = (0_usize, 0_usize);
    for entry in entries {
        let place = Place::of(entry.name())
            .filter(|place| belongs(*place))
            .ok_or_else(|| PackageError::Place(entry.name().to_owned()))?;
        if entry.size() > place.most() {
            return Err(PackageError::FileTooLarge {
                file: entry.name().to_owned(),
                most: place.most(),
            });
        }
        match place {
            Place::Texts(_) => {
                languages += 1;
                face_len = face_len.saturating_add(entry.size());
            }
            Place::Icon | Place::FaceManifest => face_len = face_len.saturating_add(entry.size()),
            Place::Asset(..) => {
                assets += 1;
                assets_len = assets_len.saturating_add(entry.size());
            }
            Place::Manifest | Place::Server | Place::Client | Place::Licences => {}
        }
        placed.push((place, entry));
    }
    if languages > MAX_LANGUAGES {
        return Err(PackageError::TooManyLanguages(languages));
    }
    if assets > MAX_ASSET_FILES {
        return Err(PackageError::TooManyAssets(assets));
    }
    if assets_len > MAX_ASSETS_UNPACKED_LEN {
        return Err(PackageError::AssetsTooLarge);
    }
    if face_len > MAX_FACE_LEN {
        return Err(PackageError::FACE_TOO_LARGE);
    }
    Ok(placed)
}

/// The contents of one file, checked by the rules of its place. Those of the
/// manifests and of the components take more than the file and are the
/// caller's.
pub(crate) fn unpack(
    place: Place<'_>,
    entry: &Entry<'_>,
    named: &Named<'_>,
) -> Result<Vec<u8>, PackageError> {
    let contents = entry.unpack()?;
    check(place, entry.name(), &contents, named)?;
    Ok(contents)
}

/// The rules for the contents of `file` that need nothing but the keys of the
/// texts the manifest names.
pub(crate) fn check(
    place: Place<'_>,
    file: &str,
    contents: &[u8],
    named: &Named<'_>,
) -> Result<(), PackageError> {
    let picture = |error| PackageError::Picture {
        file: file.to_owned(),
        error,
    };
    match place {
        Place::Icon => media::check_icon(contents).map_err(picture),
        Place::Asset(_, AssetKind::Png) => media::check_png(contents).map_err(picture),
        Place::Asset(_, AssetKind::Webp) => media::check_webp(contents).map_err(picture),
        Place::Asset(_, AssetKind::Wav) => {
            let sound = media::read_sound(contents).map_err(|error| PackageError::Sound {
                file: file.to_owned(),
                error,
            });
            sound.map(|_| ())
        }
        Place::Texts(language) => {
            texts::check(contents, named, language == ENGLISH_TAG).map_err(|error| {
                PackageError::Texts {
                    file: file.to_owned(),
                    error,
                }
            })
        }
        Place::Licences => match core::str::from_utf8(contents) {
            Ok(_) => Ok(()),
            Err(_) => Err(PackageError::NotText(file.to_owned())),
        },
        Place::Manifest | Place::FaceManifest | Place::Server | Place::Client => Ok(()),
    }
}
