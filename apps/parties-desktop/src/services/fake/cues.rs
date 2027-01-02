//! What would have been heard.

use std::sync::Mutex;

use parties_audio::sounds::{Cue, PluginSound};

use super::lock;
use crate::services::{CueSink, StillWanted};

/// Cues that are kept, not played.
#[derive(Default)]
pub struct FakeCues {
    played: Mutex<Vec<(Cue, f32)>>,
    of_plugins: Mutex<Vec<(PluginSound, f32, StillWanted)>>,
}

impl core::fmt::Debug for FakeCues {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("FakeCues").finish_non_exhaustive()
    }
}

impl FakeCues {
    /// Every cue with its volume, oldest first.
    pub fn played(&self) -> Vec<(Cue, f32)> {
        lock(&self.played).clone()
    }

    /// The cues alone.
    pub fn cues(&self) -> Vec<Cue> {
        lock(&self.played).iter().map(|(cue, _)| *cue).collect()
    }

    /// Every sound of a plugin with its volume, and whether its page still wants
    /// it to be heard, oldest first.
    pub fn of_plugins(&self) -> Vec<(PluginSound, f32, bool)> {
        let all = lock(&self.of_plugins);
        let all = all.iter();
        all.map(|(sound, volume, wanted)| (sound.clone(), *volume, wanted()))
            .collect()
    }
}

impl CueSink for FakeCues {
    fn play(&self, cue: Cue, volume: f32) {
        lock(&self.played).push((cue, volume));
    }

    fn play_plugin(&self, sound: PluginSound, volume: f32, wanted: StillWanted) {
        lock(&self.of_plugins).push((sound, volume, wanted));
    }
}
