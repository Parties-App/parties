//! The profile pictures of members and the pictures of parties: what the
//! engine handed out of them, and what it was asked for.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Instant;

use parties_core::{PictureHash, PictureLookup, SessionHandle, SessionState};

use super::super::limits::{MAX_SHOWN_PICTURES, PICTURE_ASK_INTERVAL};
use super::super::source::Pictures;
use super::{Shared, lock};
use crate::model::Picture;

/// The profile pictures the driver has for the window, and the ones it
/// waits for.
#[derive(Default)]
pub(super) struct PictureBook {
    /// What the engine handed out, as the window draws it.
    ready: Pictures,
    /// When each picture that was not there was last asked for.
    asked: BTreeMap<PictureHash, Instant>,
}

impl Shared {
    /// The profile pictures of the members the sessions mirror and the
    /// pictures of their parties, as far as the engine has them. Nothing
    /// here waits: a picture the engine does not hold yet is asked for, and
    /// the engine says when it arrived ([`Shared::picture_arrived`]).
    pub(super) fn pictures<'a>(
        &self,
        sessions: impl Iterator<Item = (&'a SessionHandle, &'a SessionState)>,
    ) -> Pictures {
        let now = Instant::now();
        let mut book = lock(&self.pictures);
        let book = &mut *book;
        let mut wanted = BTreeSet::new();
        for (session, state) in sessions {
            // The picture of the party first: the bound on how many are
            // shown is for the members.
            let hashes = core::iter::once(&state.settings.picture_sha512).chain(
                state
                    .members
                    .values()
                    .map(|member| &**member)
                    .chain(core::iter::once(&*state.me))
                    .map(|member| &member.picture_sha512),
            );
            for hash in hashes {
                let Some(hash) = PictureHash::from_slice(hash) else {
                    continue;
                };
                // Beyond the bound a member is drawn with their initials.
                if wanted.len() >= MAX_SHOWN_PICTURES || !wanted.insert(hash) {
                    continue;
                }
                let asked_lately = book
                    .asked
                    .get(&hash)
                    .is_some_and(|asked| now.duration_since(*asked) < PICTURE_ASK_INTERVAL);
                if book.ready.contains_key(&hash) || asked_lately {
                    continue;
                }
                match session.picture(hash) {
                    PictureLookup::Ready(picture) => {
                        book.asked.remove(&hash);
                        Arc::make_mut(&mut book.ready)
                            .insert(hash, Picture::from_bytes(picture.bytes.to_vec()));
                    }
                    PictureLookup::Pending | PictureLookup::Unavailable => {
                        book.asked.insert(hash, now);
                    }
                    PictureLookup::None => {}
                }
            }
        }
        // What neither a member nor a party has any more is not kept.
        if book.ready.keys().any(|hash| !wanted.contains(hash)) {
            Arc::make_mut(&mut book.ready).retain(|hash, _| wanted.contains(hash));
        }
        book.asked.retain(|hash, _| wanted.contains(hash));
        Arc::clone(&book.ready)
    }

    /// The engine ended the fetch of a picture: the next turn asks for it.
    pub(super) fn picture_arrived(&self, hash: &PictureHash) {
        lock(&self.pictures).asked.remove(hash);
    }

    /// The driver fell behind the changes of a session: every picture it
    /// waits for is asked for again.
    pub(super) fn pictures_missed(&self) {
        lock(&self.pictures).asked.clear();
    }
}
