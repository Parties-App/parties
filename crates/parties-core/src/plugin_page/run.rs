//! What runs the pages of plugins: what all of them share, and the begin of
//! one.
//!
//! Each page has a task ([`driver`]) that fetches its parts, has the code made
//! ready ([`code`]) and carries what is said between the page, its link to the
//! server ([`crate::page`]) and whoever draws ([`super::board`]). The page
//! itself runs on a thread of the host, behind those that carry voices.

mod code;
mod disk;
mod driver;
mod given;
mod instance;
mod notes;
mod parts;
mod rounds;
mod sounds;
mod standing;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use parties_plugin_host::client::Sending;
use parties_plugin_host::limits::MAX_HOST_PAGES;
use tokio::runtime::Handle;
use tokio::sync::watch;

use self::code::Codes;
use self::driver::Driver;
use self::given::{GivenRoom, GivenShare};
use self::sounds::SoundRoom;
use super::board::Board;
use super::{PageHand, PluginPage, RunPage, RunPageError};
use crate::engine::SessionId;
use crate::limits::{MAX_GIVEN_PICTURES_LEN_OF_SESSION, MAX_OPEN_PAGES, MAX_PLUGIN_PAGES};
use crate::session::SessionHandle;

/// The SHA-512 of a part of a plugin.
type Hash = [u8; 64];

// The host has a place for each.
const _: () = assert!(MAX_PLUGIN_PAGES <= MAX_HOST_PAGES);

/// What the pages of all sessions of an engine share. The host of the plugins
/// is made with the first page.
pub(crate) struct PluginPages {
    codes: Arc<Codes>,
    given: GivenRoom,
    sounds: SoundRoom,
    parties: Mutex<BTreeMap<SessionId, Party>>,
    /// How many there are in all parties.
    open: watch::Sender<usize>,
}

/// What the pages of one session share.
struct Party {
    open: usize,
    /// What they send. It stays while the session does, so that a page that is
    /// closed and opened again may not send more.
    sending: Sending,
    /// The room for the pictures plugins gave them.
    given: GivenShare,
}

/// The place of a page among those that may run, and what it shares with the
/// others of its session.
struct Place {
    pages: Arc<PluginPages>,
    session: SessionId,
    sending: Sending,
    given: GivenShare,
    sounds: SoundRoom,
}

impl PluginPages {
    /// With the folder of the notes, if there is one.
    pub fn new(notes: Option<PathBuf>, runtime: &Handle) -> Self {
        Self::with(Codes::new(notes, runtime.clone()))
    }

    fn with(codes: Codes) -> Self {
        Self {
            codes: Arc::new(codes),
            given: GivenRoom::default(),
            sounds: SoundRoom::default(),
            parties: Mutex::default(),
            open: watch::Sender::new(0),
        }
    }

    /// Parties ends because somebody wants it to. Waits for nothing.
    pub fn will_end(&self) {
        self.codes.will_end();
    }

    /// The same, and waits for the disk, but not for long.
    pub fn end(&self) {
        self.codes.end();
    }

    /// The same, and resolves once no page is left. The disk is not waited for
    /// on the thread of the caller.
    pub async fn close(self: &Arc<Self>, runtime: &Handle) {
        let pages = Arc::clone(self);
        // It fails only with the runtime.
        let _ = runtime.spawn_blocking(move || pages.end()).await;
        // It never fails: this has the sender.
        let _ = self.open.subscribe().wait_for(|open| *open == 0).await;
    }

    fn parties(&self) -> MutexGuard<'_, BTreeMap<SessionId, Party>> {
        self.parties.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A place for a page of this session.
    fn place(
        self: &Arc<Self>,
        session: SessionId,
        is_there: impl Fn(SessionId) -> bool,
    ) -> Option<Place> {
        let mut parties = self.parties();
        parties.retain(|session, party| party.open > 0 || is_there(*session));
        let party = parties.entry(session).or_insert_with(|| Party {
            open: 0,
            sending: Sending::default(),
            given: self.given.share(MAX_GIVEN_PICTURES_LEN_OF_SESSION),
        });
        if *self.open.borrow() >= MAX_PLUGIN_PAGES || party.open >= MAX_OPEN_PAGES {
            return None;
        }
        party.open += 1;
        self.open.send_modify(|open| *open += 1);
        Some(Place {
            pages: Arc::clone(self),
            session,
            sending: party.sending.clone(),
            given: party.given.clone(),
            sounds: self.sounds.clone(),
        })
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        if let Some(party) = self.pages.parties().get_mut(&self.session) {
            party.open = party.open.saturating_sub(1);
        }
        self.pages.open.send_modify(|open| *open -= 1);
    }
}

pub(super) fn begin(session: &SessionHandle, wanted: RunPage) -> Result<PluginPage, RunPageError> {
    let shared = session.engine().ok_or(RunPageError::NoSuchSession)?;
    if !shared.has_session(session.id()) {
        return Err(RunPageError::NoSuchSession);
    }
    let is_there = |session| shared.has_session(session);
    let place = shared.plugin_pages.place(session.id(), is_there);
    let place = place.ok_or(RunPageError::TooMany)?;
    if let Some(code) = wanted.all_the_same {
        shared.plugin_pages.codes.want(code.0);
    }
    let activity_id = wanted.activity_id;
    let board = Arc::new(Board::new(wanted.context.clone()));
    let driver = Driver::new(
        session.clone(),
        &shared.runtime,
        shared.shutdown(),
        Arc::clone(&board),
        &wanted,
        place,
    );
    shared.runtime.spawn(driver.drive());
    Ok(PluginPage {
        activity_id,
        hand: PageHand {
            board,
            shown: Arc::default(),
            run: 0,
        },
    })
}

#[cfg(test)]
mod tests;
