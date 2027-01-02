//! Pictures and sounds of a package, as far as their headers tell. Nothing is
//! decoded.

use parties_proto::picture;

use crate::limits::{ICON_SIDE, MAX_PICTURE_SIDE, MAX_SOUND_LEN, MAX_SOUND_SECONDS};

/// Samples a second of a sound, as the client plays its own.
const SAMPLE_RATE: u32 = 48_000;
/// Bytes of a sample.
const SAMPLE_LEN: u32 = 2;

/// Why a picture is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum PictureError {
    /// Its first bytes are of no such picture.
    #[error("it is not a picture of the kind its name says")]
    Kind,
    /// It has another size.
    #[error("it has {width} by {height} pixels, the icon has {ICON_SIDE} by {ICON_SIDE}")]
    IconSize {
        /// The width it states.
        width: u32,
        /// The height it states.
        height: u32,
    },
    /// It is too large, or empty.
    #[error("it has {width} by {height} pixels, 1 to {MAX_PICTURE_SIDE} are allowed on each side")]
    Size {
        /// The width it states.
        width: u32,
        /// The height it states.
        height: u32,
    },
}

/// Why a sound is refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SoundError {
    /// It is no WAV file, or ends too early.
    #[error("it is not a whole WAV file")]
    Kind,
    /// Its samples are of another kind.
    #[error("its samples are not 16-bit PCM, mono, at 48 kHz")]
    Format,
    /// It is too long.
    #[error("it is longer than {MAX_SOUND_SECONDS} seconds")]
    TooLong,
    /// There is too much in the file beside its samples.
    #[error("it has more than {MAX_SOUND_LEN} bytes")]
    TooLarge,
}

pub(crate) fn check_icon(data: &[u8]) -> Result<(), PictureError> {
    match picture::png_size(data).ok_or(PictureError::Kind)? {
        (ICON_SIDE, ICON_SIDE) => Ok(()),
        (width, height) => Err(PictureError::IconSize { width, height }),
    }
}

pub(crate) fn check_png(data: &[u8]) -> Result<(), PictureError> {
    check_size(picture::png_size(data))
}

pub(crate) fn check_webp(data: &[u8]) -> Result<(), PictureError> {
    check_size(picture::webp_size(data))
}

fn check_size(size: Option<(u32, u32)>) -> Result<(), PictureError> {
    let (width, height) = size.ok_or(PictureError::Kind)?;
    let allowed = 1..=MAX_PICTURE_SIDE;
    if allowed.contains(&width) && allowed.contains(&height) {
        Ok(())
    } else {
        Err(PictureError::Size { width, height })
    }
}

/// The samples in the file of a sound: 16 bits each, little-endian, mono, at
/// 48 kHz. What makes a package, the server that installs it, and the client,
/// when it fetches the sounds and before it plays one, all ask here. Nothing is
/// allocated, and whatever the file says of itself is held to its length.
///
/// # Errors
///
/// [`SoundError`]: no client plays it.
pub fn read_sound(data: &[u8]) -> Result<&[u8], SoundError> {
    if data.len() > MAX_SOUND_LEN {
        return Err(SoundError::TooLarge);
    }
    let mut chunks = data
        .strip_prefix(b"RIFF")
        .and_then(|rest| rest.get(4..)?.strip_prefix(b"WAVE"))
        .ok_or(SoundError::Kind)?;
    let mut format_seen = false;
    loop {
        let (header, rest) = chunks.split_at_checked(8).ok_or(SoundError::Kind)?;
        let len = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
        let body = rest.get(..len as usize).ok_or(SoundError::Kind)?;
        match &header[..4] {
            b"fmt " => {
                check_format(body)?;
                format_seen = true;
            }
            b"data" if !format_seen => return Err(SoundError::Kind),
            b"data" if len > MAX_SOUND_SECONDS * SAMPLE_RATE * SAMPLE_LEN => {
                return Err(SoundError::TooLong);
            }
            b"data" => return Ok(body),
            _ => {}
        }
        // A chunk of an odd length has a byte behind it.
        let padded = body.len() + body.len() % 2;
        chunks = rest.get(padded..).ok_or(SoundError::Kind)?;
    }
}

fn check_format(body: &[u8]) -> Result<(), SoundError> {
    // The bytes a second and in a frame follow from the rest and are not
    // looked at.
    let (pcm, mono) = (1_u16.to_le_bytes(), 1_u16.to_le_bytes());
    let rate = SAMPLE_RATE.to_le_bytes();
    let bits = (8 * SAMPLE_LEN as u16).to_le_bytes();
    let same = body.get(..2) == Some(&pcm[..])
        && body.get(2..4) == Some(&mono[..])
        && body.get(4..8) == Some(&rate[..])
        && body.get(14..16) == Some(&bits[..]);
    if same {
        Ok(())
    } else {
        Err(SoundError::Format)
    }
}
