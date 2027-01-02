//! What the two parts say to each other, as values of Rust.
//!
//! Both parts come from one package, so they always speak of the same types and
//! a message carries no version. It is written with
//! [postcard](https://docs.rs/postcard): short, and not for reading. What that
//! cannot write or read back (`#[serde(flatten)]`, `#[serde(untagged)]`,
//! `#[serde(tag)]` and `#[serde(skip_serializing_if)]`) has no place in a
//! message.

mod bounded;

use std::fmt;

use serde::Serialize;
use serde::de::DeserializeOwned;

use bounded::{Bounded, Left};

/// How deep the lists, structures and choices of a message may lie in each
/// other. Only a type that holds itself can get there.
pub const MAX_DEPTH: usize = 64;
/// The most things in all lists and maps of a message together. Each takes a
/// byte at least, so this is as many as the longest message has, and bounds the
/// lists of things that take none, as `()` does.
pub const MAX_THINGS: usize = 64 * 1024;

/// What a plugin says: what its pages say to the server part, and what that
/// says to them. Name it once, and both parts use it.
///
/// ```
/// use serde::{Deserialize, Serialize};
///
/// #[derive(Serialize, Deserialize)]
/// enum Press { Ring }
///
/// #[derive(Serialize, Deserialize)]
/// struct Count(u64);
///
/// struct Talk;
///
/// impl parties_plugin::Talk for Talk {
///     type FromPage = Press;
///     type FromServer = Count;
/// }
/// ```
pub trait Talk: 'static {
    /// What a page says to the server part. Anybody can have a changed client:
    /// whatever fits the type may come, whether a page of yours says it or not.
    type FromPage: Serialize + DeserializeOwned;
    /// What the server part says to its pages.
    type FromServer: Serialize + DeserializeOwned;
}

/// Why bytes are no message of a type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotAMessage {
    /// They say nothing that fits.
    Garbled,
    /// There is more behind the message.
    TooMuch,
    /// It lies deeper in itself than [`MAX_DEPTH`].
    TooDeep,
    /// Its lists have more in them than [`MAX_THINGS`].
    TooManyThings,
}

impl fmt::Display for NotAMessage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Garbled => "it is no message of this plugin",
            Self::TooMuch => "there is more behind the message",
            Self::TooDeep => "it lies too deep in itself",
            Self::TooManyThings => "it has too many things in its lists",
        })
    }
}

impl std::error::Error for NotAMessage {}

/// Why something was not sent.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SendError {
    /// The page is closed.
    Closed,
    /// The message has this many bytes, and so many are allowed.
    TooLong {
        /// How many it has.
        len: usize,
        /// How many it may have.
        most: usize,
    },
    /// As many messages wait already as can
    /// ([`MAX_WAITING`](crate::client::MAX_WAITING)).
    Full,
    /// A value of this type cannot be written, and this is why.
    Unwritable(String),
}

impl fmt::Display for SendError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Closed => write!(formatter, "the page is closed"),
            Self::TooLong { len, most } => {
                write!(formatter, "the message has {len} bytes, {most} are allowed")
            }
            Self::Full => write!(formatter, "too many messages wait already"),
            Self::Unwritable(why) => write!(formatter, "the message cannot be written: {why}"),
        }
    }
}

impl std::error::Error for SendError {}

/// How much of a value is read.
#[derive(Clone, Copy)]
pub(crate) struct Bounds {
    pub(crate) depth: usize,
    pub(crate) things: usize,
}

const OF_A_MESSAGE: Bounds = Bounds {
    depth: MAX_DEPTH,
    things: MAX_THINGS,
};

/// Writes a message that has at most so many bytes.
pub(crate) fn write(message: &impl Serialize, most: usize) -> Result<Vec<u8>, SendError> {
    let data =
        postcard::to_allocvec(message).map_err(|error| SendError::Unwritable(error.to_string()))?;
    match data.len() {
        len if len > most => Err(SendError::TooLong { len, most }),
        _ => Ok(data),
    }
}

/// Reads a message, whoever wrote it.
pub(crate) fn read<T: DeserializeOwned>(data: &[u8]) -> Result<T, NotAMessage> {
    read_within(data, OF_A_MESSAGE)
}

/// Reads a value with no more in it than this. What it takes of the memory is
/// bounded by the length of `data` and the sizes of its types: nothing is set
/// aside for what a message only claims to have.
pub(crate) fn read_within<T: DeserializeOwned>(
    data: &[u8],
    bounds: Bounds,
) -> Result<T, NotAMessage> {
    let left = Left::new(bounds);
    let mut reader = postcard::Deserializer::from_bytes(data);
    let message = T::deserialize(Bounded::new(&mut reader, &left));
    let message = message.map_err(|_| left.why())?;
    match reader.finalize() {
        Ok([]) => Ok(message),
        _ => Err(NotAMessage::TooMuch),
    }
}

#[cfg(test)]
mod tests;
