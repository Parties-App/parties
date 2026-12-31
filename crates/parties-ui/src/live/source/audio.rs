//! What the window shows of the audio of the engine.

use std::collections::BTreeMap;

use parties_core::{AudioSettings, AudioState, DeviceState, UserAudio};

use super::SessionKey;

/// The audio of the engine, as the window shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioData {
    /// What the user set on the Voice and audio page. The engine keeps it
    /// between runs.
    pub settings: AudioSettings,
    /// The microphones: what there is, what was chosen, what runs.
    pub input: DeviceState,
    /// The speakers and headphones.
    pub output: DeviceState,
    /// How the user hears single members, by session and user id. Only
    /// what differs from the default is held.
    pub users: BTreeMap<(SessionKey, u64), UserAudio>,
    /// How the user hears the sound of the stream a member shares, by
    /// session and user id of that member: apart from their voice. Only
    /// what differs from the default is held.
    pub streams: BTreeMap<(SessionKey, u64), UserAudio>,
    /// How the user hears the music a member shares, by session and user
    /// id of that member: apart from their voice. Only what differs from
    /// the default is held.
    pub music: BTreeMap<(SessionKey, u64), UserAudio>,
    /// The level of the microphone, between 0 (the bottom of the meter)
    /// and 1. It has its own path into the window; here it is what a whole
    /// projection carries so that it agrees with that path.
    pub level: f32,
    /// The microphone test is on: the user hears their own microphone.
    pub microphone_test: bool,
    /// The test sound plays right now.
    pub output_test: bool,
}

impl AudioData {
    /// No device, the settings of a new installation, silence.
    pub fn silent() -> Self {
        Self {
            settings: AudioSettings::default(),
            input: DeviceState::default(),
            output: DeviceState::default(),
            users: BTreeMap::new(),
            streams: BTreeMap::new(),
            music: BTreeMap::new(),
            level: 0.0,
            microphone_test: false,
            output_test: false,
        }
    }

    /// The parts of the engine's audio the window shows.
    pub fn of(state: &AudioState, level: f32) -> Self {
        Self {
            settings: state.settings,
            input: state.input.clone(),
            output: state.output.clone(),
            users: state
                .users
                .iter()
                .map(|((session, user), audio)| ((SessionKey(session.get()), *user), *audio))
                .collect(),
            streams: state
                .streams
                .iter()
                .map(|((session, user), audio)| ((SessionKey(session.get()), *user), *audio))
                .collect(),
            music: state
                .music
                .iter()
                .map(|((session, user), audio)| ((SessionKey(session.get()), *user), *audio))
                .collect(),
            level,
            microphone_test: state.microphone_test,
            output_test: state.output_test,
        }
    }

    /// The engine's audio with what the window set and the engine has
    /// not been told yet: the settings, the chosen devices, the microphone
    /// test and how single members are heard stay as `set` has them; what
    /// only the engine knows (the devices there are, the ones that run,
    /// what went wrong, whether the test sound plays) is the engine's.
    #[must_use]
    pub fn keeping_what_was_set(mut self, set: &Self) -> Self {
        self.settings = set.settings;
        self.microphone_test = set.microphone_test;
        for (state, set) in [
            (&mut self.input, &set.input),
            (&mut self.output, &set.output),
        ] {
            state.choice.clone_from(&set.choice);
            state.wanted_name.clone_from(&set.wanted_name);
        }
        self.users.clone_from(&set.users);
        self.streams.clone_from(&set.streams);
        self.music.clone_from(&set.music);
        self
    }

    /// How the user hears a member: what was set, or the default.
    pub fn user(&self, session: SessionKey, user: u64) -> UserAudio {
        self.users
            .get(&(session, user))
            .copied()
            .unwrap_or_default()
    }

    /// How the user hears the sound of the stream a member shares: what
    /// was set, or the default.
    pub fn stream(&self, session: SessionKey, user: u64) -> UserAudio {
        self.streams
            .get(&(session, user))
            .copied()
            .unwrap_or_default()
    }

    /// How the user hears the music a member shares: what was set, or
    /// the default.
    pub fn music(&self, session: SessionKey, user: u64) -> UserAudio {
        self.music
            .get(&(session, user))
            .copied()
            .unwrap_or_default()
    }
}
