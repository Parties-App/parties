//! What the user asks of their own voice: the room it is in, mute and deafen.

use std::sync::Arc;

use parties_core::{Engine, SessionHandle};

use super::super::effect::{JoinEnd, Outcome, RoomJoin, VoiceRefusal};
use super::super::route::{Flag, FlagSet};
use super::super::source::{SessionKey, Sources};
use super::{Shared, lock};
use crate::{msg, view_model::ShellModel};

impl Shared {
    /// Asks for a voice room, and says when that ended, whatever became of it:
    /// the user is on the way until then. The session takes the microphone by
    /// itself once the server has confirmed the join.
    pub(super) async fn join_room(
        self: &Arc<Self>,
        model: &ShellModel,
        engine: &Engine,
        join: RoomJoin,
    ) -> Outcome {
        // The room is told what this client can decode, so that those who
        // share there pick a codec it can show.
        let codecs = engine.video().decode_codecs();
        let result = match Self::session(engine, join.session) {
            Some(session) => session.join_voice(join.channel, &codecs).await,
            // It was given up meanwhile, and the room with it.
            None => Ok(()),
        };
        // The window has them in the room before it hears that they arrived: the
        // server says where they are before it answers, and the session keeps that
        // order. A press for a page counts on it (`route::activity_page::open`): one in
        // the room they came from would open a page that goes at once.
        self.refresh_sessions(model);
        Outcome::JoinVoice(JoinEnd {
            number: join.number,
            result,
        })
    }

    pub(super) async fn leave_room(engine: &Engine, session: SessionKey) -> Option<Outcome> {
        let result = Self::session(engine, session)?.leave_voice().await;
        result
            .err()
            .map(VoiceRefusal::Leave)
            .map(Outcome::VoiceRefused)
    }

    /// Tells the engine of a press of mute or deafen. The press is on its way
    /// until the session has taken it, or never will, and not until the
    /// server has answered: from then on the window shows what the engine has,
    /// which takes the end of a mute back when a server refuses it.
    pub(super) async fn set_flag(
        self: &Arc<Self>,
        model: &ShellModel,
        engine: &Engine,
        session: SessionKey,
        press: FlagSet,
    ) -> Option<Outcome> {
        let (muted, deafened) = match press.flag {
            Flag::Mute => (Some(press.on), None),
            Flag::Deafen => (None, Some(press.on)),
        };
        let taken = match Self::session(engine, session) {
            Some(session) => Some(session.press_flags(muted, deafened).await),
            None => None,
        };
        let was_last = lock(&self.presses).arrived(press.flag);
        if was_last {
            // The window takes the engine's word for the flag again.
            self.refresh_sessions(model);
        }
        if press.on {
            // It stands, whatever the server says of it.
            return None;
        }
        let result = match taken? {
            Ok(taken) => taken.answered().await,
            Err(error) => Err(error),
        };
        let failed = match press.flag {
            Flag::Mute => msg::failed_unmute_you(),
            Flag::Deafen => msg::failed_undeafen_you(),
        };
        result.err().map(|error| {
            let failed = failed.to_owned();
            Outcome::VoiceRefused(VoiceRefusal::Flag { failed, error })
        })
    }

    /// Shows the user's flags as they are in every party: as the engine has
    /// them, but for one whose press is still on its way.
    pub(super) fn show_flags(&self, sources: &mut Sources) {
        // Read before the engine: a press that arrives in between still
        // counts, and what it set is what the engine has by then.
        let presses = *lock(&self.presses);
        let Some(engine) = self.engine() else {
            return;
        };
        let engine = engine.state().engine();
        for (flag, on) in [(Flag::Mute, engine.muted), (Flag::Deafen, engine.deafened)] {
            presses.over(FlagSet { flag, on }).show(sources);
        }
    }

    fn session(engine: &Engine, key: SessionKey) -> Option<SessionHandle> {
        engine.session(Self::session_id(engine, key)?)
    }
}
