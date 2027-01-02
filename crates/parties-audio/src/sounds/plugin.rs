//! The sounds of plugins. They come from strangers, so how loud they are is not
//! theirs to say.

use core::fmt;
use std::sync::Arc;

/// The loudest sample of a sound of a plugin at volume 1: that of eleven of the
/// thirteen sounds of the client, and below the other two, which reach 0.35. So
/// whatever wave a file has, its level ([`PluginSound::from_pcm`]) stays under
/// that of the client's loudest sound.
pub const MAX_PLUGIN_SOUND_PEAK: f32 = 0.1;

/// How many sounds of plugins play at the same time. They have voices of their
/// own: none of the client's sounds waits for one of them.
pub const MAX_PLAYING_PLUGIN_SOUNDS: usize = 4;

/// A sound of a plugin, ready to be played: mono, 48 kHz. A clone shares the
/// samples.
#[derive(Clone, PartialEq)]
pub struct PluginSound(Arc<[f32]>);

impl PluginSound {
    /// The sound of these samples: 16 bits each, little-endian, mono, at 48 kHz.
    /// One whose loudest sample is over [`MAX_PLUGIN_SOUND_PEAK`] is turned down
    /// to it as a whole, and a quieter one stays as it is. It takes twice the
    /// memory `pcm` has; the caller bounds that.
    #[must_use]
    pub fn from_pcm(pcm: &[u8]) -> Self {
        let values = || {
            pcm.chunks_exact(2)
                .map(|pair| f32::from(i16::from_le_bytes([pair[0], pair[1]])) / 32768.0)
        };
        let peak = values().fold(0.0_f32, |most, value| most.max(value.abs()));
        let gain = if peak > MAX_PLUGIN_SOUND_PEAK {
            MAX_PLUGIN_SOUND_PEAK / peak
        } else {
            1.0
        };
        Self(values().map(|value| value * gain).collect())
    }

    /// What is played.
    #[must_use]
    pub fn samples(&self) -> &[f32] {
        &self.0
    }
}

impl fmt::Debug for PluginSound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("PluginSound").field(&self.0.len()).finish()
    }
}

#[cfg(test)]
mod tests;
