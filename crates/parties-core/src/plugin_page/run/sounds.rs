//! The sounds a page asks for. Each is read where the page has its task, which
//! is neither the thread of the window nor one of the sound, and kept for the
//! next time.

use std::collections::BTreeMap;
use std::sync::Arc;

use parties_plugin_api::{SoundError, read_sound};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::time::Instant;

use crate::limits::{MAX_KEPT_SOUNDS_LEN, UNSEEN_SOUND_EVERY};
use crate::parts::PluginAssets;
use crate::plugin_page::PluginSound;

const KIB: usize = 1024;

/// How much of them is kept for all pages together, by the KiB.
#[derive(Clone)]
pub(super) struct SoundRoom(Arc<Semaphore>);

impl Default for SoundRoom {
    fn default() -> Self {
        Self(Arc::new(Semaphore::new(MAX_KEPT_SOUNDS_LEN / KIB)))
    }
}

/// The sounds of one page, for as long as it is open.
pub(super) struct Sounds {
    room: SoundRoom,
    /// The files those that are kept were read from.
    assets: Option<Arc<PluginAssets>>,
    kept: BTreeMap<String, Kept>,
    /// When one was last heard while nobody saw the page.
    unseen_at: Option<Instant>,
    /// Whether the log says that one was not heard.
    is_told: bool,
}

struct Kept {
    sound: PluginSound,
    _room: OwnedSemaphorePermit,
}

/// Why a sound is not heard.
#[derive(Debug, PartialEq, thiserror::Error)]
enum Silent {
    #[error("the package has no such sound")]
    Missing,
    #[error("{0}")]
    Broken(#[from] SoundError),
}

impl Sounds {
    pub fn new(room: &SoundRoom) -> Self {
        Self {
            room: room.clone(),
            assets: None,
            kept: BTreeMap::new(),
            unseen_at: None,
            is_told: false,
        }
    }

    /// The page asks for this one, and is seen or not. `None` when nothing is
    /// heard.
    pub fn ask(
        &mut self,
        name: &str,
        assets: &Arc<PluginAssets>,
        is_seen: bool,
        now: Instant,
    ) -> Option<PluginSound> {
        let is_soon = |at: Instant| now.saturating_duration_since(at) < UNSEEN_SOUND_EVERY;
        if !is_seen && self.unseen_at.is_some_and(is_soon) {
            return None;
        }
        let sound = match self.get(name, assets) {
            Ok(sound) => sound,
            Err(why) => {
                self.tell(&why);
                return None;
            }
        };
        if !is_seen {
            self.unseen_at = Some(now);
        }
        Some(sound)
    }

    /// It asked for what no package can have.
    pub fn no_sound(&mut self) {
        self.tell(&Silent::Missing);
    }

    fn get(&mut self, name: &str, assets: &Arc<PluginAssets>) -> Result<PluginSound, Silent> {
        let same = |had: &Arc<PluginAssets>| Arc::ptr_eq(had, assets);
        if !self.assets.as_ref().is_some_and(same) {
            self.kept.clear();
            self.assets = Some(Arc::clone(assets));
        }
        if let Some(kept) = self.kept.get(name) {
            return Ok(kept.sound.clone());
        }
        let file = assets.files.get(name).ok_or(Silent::Missing)?;
        let sound = PluginSound::from_pcm(read_sound(file)?);
        let len = size_of_val(sound.samples()).div_ceil(KIB);
        let len = u32::try_from(len).unwrap_or(u32::MAX);
        if let Ok(room) = Arc::clone(&self.room.0).try_acquire_many_owned(len) {
            let (sound, _room) = (sound.clone(), room);
            self.kept.insert(name.to_owned(), Kept { sound, _room });
        }
        Ok(sound)
    }

    /// Once for each page: one that asks again and again does not fill the log.
    /// The name is left out, which a plugin may put together of anything.
    fn tell(&mut self, why: &Silent) {
        if !core::mem::replace(&mut self.is_told, true) {
            tracing::info!(%why, "a sound a page of a plugin asked for is not heard");
        }
    }
}

#[cfg(test)]
mod tests;
