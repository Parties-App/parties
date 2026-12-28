//! What the window of a client that has just started begins with.

use std::collections::BTreeMap;
use std::sync::Arc;

use parties_core::Engine;

use super::{KeyRequests, ViewState};
use crate::live::LiveOptions;
use crate::live::source::{AudioData, ClientData, IdentityData, Sources};
use crate::model::Licences;

impl ViewState {
    /// The window over what the client database holds, in a host that gives
    /// the core `options`.
    pub(in crate::live) fn at_start(client: &ClientData, options: &LiveOptions) -> Self {
        let name = &client.settings.account.display_name;
        let mut view = Self::new(client.identity.is_some(), name);
        view.own_camera.phone = options.phone_camera;
        view.shares = options.shares();
        view.hotkeys.reader = options.key_reader;
        view.hotkeys.leave_out(options.unavailable_actions);
        view.keys = KeyRequests::of(options.authenticator.as_deref());
        // A key that is on record and not in the keystore is brought back
        // before anything else: by its phrase, its passkey or its hardware
        // key.
        if let Some(step) = client.identity.as_ref().and_then(IdentityData::locked_step) {
            view.onboarding = Some(step);
        }
        view.licences = options.licences.is_some().then(Licences::default);
        view
    }
}

impl Sources {
    /// What the window reads before the first turn: what the client database
    /// holds, and what `engine` says without being asked anything.
    pub(in crate::live) fn at_start(client: ClientData, engine: &Engine) -> Self {
        Self {
            client,
            sessions: Vec::new(),
            microphone: None,
            on_the_way: None,
            // The first use of the engine's audio lists the devices; none is
            // opened for it.
            audio: AudioData::of(&engine.audio().state(), 0.0),
            // Nothing was asked yet: the first turn does, for Home.
            reach: BTreeMap::new(),
            kept: engine.picture_cache().usage(),
            diagnostics: Arc::default(),
            camera_preview: engine.video().camera_preview().borrow().clone(),
            // The engine is asked for its encoders when the driver
            // starts; what it finds comes as a turn of its own.
            encoders: None,
        }
    }
}
