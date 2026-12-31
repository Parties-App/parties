//! The pictures a page wants to know of: which they are, when the server is
//! asked for one, and how one is put together.

use std::collections::VecDeque;

use parties_proto::limits::{MAX_PAGE_PICTURES, PAGE_PICTURES_ASKED_A_SECOND};
use parties_proto::plugins::page::{ArrivedPicture, PageError, PictureParts};
use parties_proto::v2::PagePicture;
use tokio::time::Instant;

use super::Pace;

/// The pictures of one stream.
#[derive(Debug)]
pub(super) struct Pictures {
    /// The last a page asked for, the oldest first. The server remembers as
    /// many, in the same order.
    wanted: VecDeque<Wanted>,
    pace: Pace,
    parts: PictureParts,
}

#[derive(Debug)]
struct Wanted {
    name: String,
    /// The server was not asked yet.
    is_due: bool,
}

impl Default for Pictures {
    fn default() -> Self {
        let at_once = u32::try_from(MAX_PAGE_PICTURES).unwrap_or(u32::MAX);
        Self {
            wanted: VecDeque::new(),
            pace: Pace::new(PAGE_PICTURES_ASKED_A_SECOND, at_once),
            parts: PictureParts::default(),
        }
    }
}

impl Pictures {
    /// The page wants this one. It forgets the one it asked for longest ago
    /// when these are too many.
    pub fn want(&mut self, name: &str) {
        self.wanted.retain(|wanted| wanted.name != name);
        if self.wanted.len() >= MAX_PAGE_PICTURES {
            self.wanted.pop_front();
        }
        self.wanted.push_back(Wanted {
            name: name.to_owned(),
            is_due: true,
        });
    }

    /// The next to ask the server for.
    ///
    /// # Errors
    ///
    /// When it may be asked again: there is one, and it is too early.
    pub fn next(&mut self, now: Instant) -> Result<Option<String>, Instant> {
        let Some(wanted) = self.wanted.iter_mut().find(|wanted| wanted.is_due) else {
            return Ok(None);
        };
        self.pace.take(now)?;
        wanted.is_due = false;
        Ok(Some(wanted.name.clone()))
    }

    /// Takes the next part. A picture the page wants, once it is whole or gone.
    ///
    /// One it does not want is passed over: it may have been forgotten while
    /// its parts were on their way, and a server that never was asked for it
    /// looks the same.
    ///
    /// # Errors
    ///
    /// A [`PageError`] when this is no part of anything.
    pub fn add(&mut self, part: &PagePicture) -> Result<Option<ArrivedPicture>, PageError> {
        let whole = self.parts.add(part)?;
        Ok(whole.filter(|picture| self.wants(&picture.name)))
    }

    fn wants(&self, name: &str) -> bool {
        self.wanted.iter().any(|wanted| wanted.name == name)
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.wanted.len()
    }
}
