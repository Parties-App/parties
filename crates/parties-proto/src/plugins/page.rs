//! The stream of an open page of a plugin
//! (`docs/architecture/21-plugins.md` section 6): what its frames may hold, and
//! how much each side sends before the other has taken it. Both sides count
//! with this.

use bytes::{Bytes, BytesMut};
use thiserror::Error;

use crate::limits::{
    MAX_LANGUAGE_LEN, MAX_PAGE_LEN, MAX_PAGE_MESSAGE_LEN, MAX_PAGE_MESSAGES, MAX_PAGE_PICTURE_LEN,
    MAX_PAGE_PICTURE_NAME, MAX_PAGE_PICTURE_SIDE, MAX_PAGE_REQUEST_LEN, PAGE_FRAME_OVERHEAD,
    PAGE_PICTURE_PART_LEN, PAGE_TAKEN_AT_LEAST,
};
use crate::picture;
use crate::text::is_forbidden_in_names;
use crate::v2::{OpenPage, PageCredit, PagePicture};

/// Which rule of the stream a peer broke. The page ends with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Error)]
pub enum PageError {
    /// The language is no tag of BCP 47.
    #[error("a language is a tag of up to {MAX_LANGUAGE_LEN} letters, digits and hyphens")]
    Language,
    /// A message is too long.
    #[error(
        "a message has {MAX_PAGE_REQUEST_LEN} bytes at most, and one to a page {MAX_PAGE_MESSAGE_LEN}"
    )]
    TooLong,
    /// More than there was room for.
    #[error("more was sent than there was room for")]
    NoRoom,
    /// Something was taken that was not sent.
    #[error("more was taken than was sent, or nothing")]
    NotSent,
    /// A picture without a name, or with one that is too long.
    #[error(
        "the name of a picture has 1 to {MAX_PAGE_PICTURE_NAME} characters, none of them hidden"
    )]
    PictureName,
    /// The parts of a picture do not make one.
    #[error("the parts of a picture do not fit each other")]
    PictureParts,
}

/// Checks what opens a page.
///
/// # Errors
///
/// [`PageError::Language`].
pub fn check_open(open: &OpenPage) -> Result<(), PageError> {
    let tag = open.language.as_bytes();
    let is_tag = |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b'-';
    if (1..=MAX_LANGUAGE_LEN).contains(&tag.len()) && tag.iter().all(is_tag) {
        Ok(())
    } else {
        Err(PageError::Language)
    }
}

/// Checks the name of a picture.
///
/// # Errors
///
/// [`PageError::PictureName`].
pub fn check_picture_name(name: &str) -> Result<(), PageError> {
    // Four bytes are the most of a character, so few names are counted.
    let is_short = name.len() <= MAX_PAGE_PICTURE_NAME * 4;
    let is_named = is_short && (1..=MAX_PAGE_PICTURE_NAME).contains(&name.chars().count());
    if is_named && !name.contains(is_forbidden_in_names) {
        Ok(())
    } else {
        Err(PageError::PictureName)
    }
}

/// Whether an activity can have this as a picture: a PNG, JPEG or WebP that is
/// not too long and says of itself that it is not too large.
#[must_use]
pub fn is_picture(data: &[u8]) -> bool {
    let size = picture::png_size(data)
        .or_else(|| picture::webp_size(data))
        .or_else(|| picture::jpeg_size(data));
    let allowed = 1..=MAX_PAGE_PICTURE_SIDE;
    data.len() <= MAX_PAGE_PICTURE_LEN
        && size.is_some_and(|(width, height)| allowed.contains(&width) && allowed.contains(&height))
}

/// What a message or a part of a picture of this length counts on its way to a
/// page.
#[must_use]
pub const fn cost(len: usize) -> usize {
    len + PAGE_FRAME_OVERHEAD
}

/// What a page sent and its plugin has not taken.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Untaken {
    messages: usize,
    bytes: usize,
}

impl Untaken {
    /// Whether another message of this length may be sent.
    #[must_use]
    pub const fn has_room(&self, len: usize) -> bool {
        len <= MAX_PAGE_REQUEST_LEN
            && self.messages < MAX_PAGE_MESSAGES
            && self.bytes + len <= MAX_PAGE_LEN
    }

    /// Counts a message that arrived, and gives it by itself: what arrives is a
    /// piece of what was read, and would keep all of that.
    ///
    /// # Errors
    ///
    /// Those of [`send`](Self::send).
    pub fn keep(&mut self, data: &[u8]) -> Result<Vec<u8>, PageError> {
        self.send(data.len())?;
        Ok(data.to_vec())
    }

    /// Counts a message.
    ///
    /// # Errors
    ///
    /// [`PageError::TooLong`] or [`PageError::NoRoom`]: it may not be sent, and
    /// is not counted.
    pub fn send(&mut self, len: usize) -> Result<(), PageError> {
        if len > MAX_PAGE_REQUEST_LEN {
            return Err(PageError::TooLong);
        }
        if !self.has_room(len) {
            return Err(PageError::NoRoom);
        }
        self.messages += 1;
        self.bytes += len;
        Ok(())
    }

    /// The plugin took this.
    ///
    /// # Errors
    ///
    /// [`PageError::NotSent`]: so much was not there.
    pub fn take(&mut self, taken: PageCredit) -> Result<(), PageError> {
        let left = |have: usize, taken: u32| have.checked_sub(usize::try_from(taken).ok()?);
        let messages = left(self.messages, taken.messages);
        let bytes = left(self.bytes, taken.bytes);
        let (messages, bytes) = messages.zip(bytes).ok_or(PageError::NotSent)?;
        if taken.messages == 0 {
            return Err(PageError::NotSent);
        }
        *self = Self { messages, bytes };
        Ok(())
    }
}

/// What a server sent a page and the page has not taken, in [`cost`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UnderWay(usize);

impl UnderWay {
    /// How much it is.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.0
    }

    /// Whether everything was taken.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.0 == 0
    }

    /// Whether this much more stays within a window.
    #[must_use]
    pub const fn has_room(&self, cost: usize, window: usize) -> bool {
        self.0 + cost <= window
    }

    /// Counts what was sent.
    pub const fn send(&mut self, cost: usize) {
        self.0 += cost;
    }

    /// The page took this.
    ///
    /// # Errors
    ///
    /// [`PageError::NotSent`]: so much was not under way, or it is nothing.
    pub fn take(&mut self, taken: u32) -> Result<(), PageError> {
        let taken = usize::try_from(taken).ok().filter(|taken| *taken > 0);
        let left = taken.and_then(|taken| self.0.checked_sub(taken));
        self.0 = left.ok_or(PageError::NotSent)?;
        Ok(())
    }
}

/// What a page took and has not told its server yet, in [`cost`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Took(usize);

impl Took {
    /// The page took a message of its plugin. What to tell the server, if it is
    /// enough.
    ///
    /// # Errors
    ///
    /// [`PageError::TooLong`]: no plugin says so much at once.
    pub fn message(&mut self, len: usize) -> Result<Option<u32>, PageError> {
        if len > MAX_PAGE_MESSAGE_LEN {
            return Err(PageError::TooLong);
        }
        Ok(self.take(cost(len)))
    }

    /// The page took something. What to tell the server, if it is enough.
    pub fn take(&mut self, cost: usize) -> Option<u32> {
        self.0 += cost;
        if self.0 < PAGE_TAKEN_AT_LEAST {
            return None;
        }
        u32::try_from(core::mem::take(&mut self.0)).ok()
    }
}

/// What became of a picture a page wants.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArrivedPicture {
    /// Its name.
    pub name: String,
    /// The file; none when there is no picture with this name, or no more.
    pub file: Option<Bytes>,
}

/// Puts pictures together from their parts.
#[derive(Debug, Default)]
pub struct PictureParts {
    /// The name, the length and what is there of the one that arrives.
    arriving: Option<(String, usize, BytesMut)>,
}

impl PictureParts {
    /// Takes the next part. A picture, once it is whole or gone.
    ///
    /// # Errors
    ///
    /// A [`PageError`]: this is no part of anything. Whoever sent it does not
    /// know the rules, and the page is to be closed.
    pub fn add(&mut self, part: &PagePicture) -> Result<Option<ArrivedPicture>, PageError> {
        if part.data.len() > PAGE_PICTURE_PART_LEN {
            return Err(PageError::PictureParts);
        }
        if !part.name.is_empty() {
            self.begin(part)?;
        }
        let Some((name, len, mut file)) = self.arriving.take() else {
            return Err(PageError::PictureParts);
        };
        file.extend_from_slice(&part.data);
        // A part without anything in it would come for ever.
        if file.len() > len || (part.data.is_empty() && len > 0) {
            return Err(PageError::PictureParts);
        }
        if file.len() < len {
            self.arriving = Some((name, len, file));
            return Ok(None);
        }
        let file = (len > 0).then(|| file.freeze());
        Ok(Some(ArrivedPicture { name, file }))
    }

    fn begin(&mut self, part: &PagePicture) -> Result<(), PageError> {
        check_picture_name(&part.name)?;
        let len = usize::try_from(part.len).ok();
        let len = len.filter(|len| *len <= MAX_PAGE_PICTURE_LEN);
        let len = len.ok_or(PageError::PictureParts)?;
        self.arriving = Some((part.name.clone(), len, BytesMut::new()));
        Ok(())
    }
}
