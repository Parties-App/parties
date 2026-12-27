//! The mute and deafen flags of the user. They are the user's own and not a
//! server's: every session has the same, and tells its server.

use parties_proto::v2::{self, client_frame::Body};
use tokio::sync::oneshot;

use super::task::SessionTask;
use super::wire::{Answer, Flags, Live};
use super::{Command, Reply, SessionHandle};
use crate::error::RequestError;
use crate::state::Change;
use crate::voice::flags::{FlagsUndo, PressNumber};

/// A press of mute or deafen on its way to the session.
pub(crate) struct FlagsPress {
    number: PressNumber,
    muted: Option<bool>,
    deafened: Option<bool>,
    /// Hears that the engine has the flags, or those of a later press.
    taken: oneshot::Sender<()>,
    reply: Reply<()>,
}

/// A press of mute or deafen that a session has taken: the state of the
/// engine has the flags ([`EngineState::muted`](crate::EngineState::muted)),
/// or those of a later press, and the server may not have answered yet.
#[derive(Debug)]
pub struct FlagsTaken {
    answer: oneshot::Receiver<Result<(), RequestError>>,
}

impl FlagsTaken {
    /// Waits until the server has answered.
    ///
    /// # Errors
    ///
    /// As [`SessionHandle::set_muted`].
    pub async fn answered(self) -> Result<(), RequestError> {
        // The task dropped the reply: the connection or the session ended.
        self.answer.await.map_err(|_| RequestError::Disconnected)?
    }
}

impl SessionHandle {
    /// Mutes or unmutes the user. The flag is the user's, not that of a
    /// server: every session has the same, the one whose room the user is in
    /// and the one they are on the way to. It is kept while the user is in
    /// no voice channel and across reconnects, and a server is told whenever
    /// its session is in one.
    ///
    /// The flag takes effect at once: the microphone stops, or starts,
    /// before the server has answered. The last press counts, on whichever
    /// session it was made: one that a later press on another session has
    /// overtaken changes nothing, and is no failure.
    ///
    /// # Errors
    ///
    /// As [`SessionHandle::request`], when the server was told. When it
    /// refused, or the request could not be sent, the flag is back to
    /// what it was: the user and the server agree again. What was pressed
    /// on another session since stays. A connection that is lost before the
    /// answer leaves the flag set; the rejoin carries it.
    pub async fn set_muted(&self, muted: bool) -> Result<(), RequestError> {
        self.press_flags(Some(muted), None).await?.answered().await
    }

    /// Deafens or undeafens the user; see [`SessionHandle::set_muted`]. A
    /// deafened user hears nothing and sends nothing.
    ///
    /// # Errors
    ///
    /// As [`SessionHandle::set_muted`].
    pub async fn set_deafened(&self, deafened: bool) -> Result<(), RequestError> {
        self.press_flags(None, Some(deafened))
            .await?
            .answered()
            .await
    }

    /// Changes the flags that are given, as [`SessionHandle::set_muted`] and
    /// [`SessionHandle::set_deafened`] do, and returns once the session has
    /// taken the press. Until then the engine has the flags from before it,
    /// or those of a later press on another session; from then on it says
    /// itself what they are, whatever the server answers.
    ///
    /// # Errors
    ///
    /// The session ended before it took the press: the flags are as they
    /// were.
    pub async fn press_flags(
        &self,
        muted: Option<bool>,
        deafened: Option<bool>,
    ) -> Result<FlagsTaken, RequestError> {
        // The press counts from here on, before the session hears of it.
        let engine = self.shared.upgrade();
        let number = engine.ok_or(RequestError::NoSuchSession)?.flags_pressed();
        let (taken, heard) = oneshot::channel();
        let (reply, answer) = oneshot::channel();
        let press = FlagsPress {
            number,
            muted,
            deafened,
            taken,
            reply,
        };
        self.commands
            .send(Command::VoiceFlags(press))
            .await
            .map_err(|_| RequestError::NoSuchSession)?;
        heard.await.map_err(|_| RequestError::Disconnected)?;
        Ok(FlagsTaken { answer })
    }
}

impl SessionTask {
    /// The user mutes or deafens themselves, or undoes it.
    pub(super) fn change_flags(&mut self, live: &mut Live, press: FlagsPress) {
        let FlagsPress {
            number,
            muted,
            deafened,
            taken,
            reply,
        } = press;
        self.follow_flags(live);
        // The user hears the effect at once: the voice follows the flags at
        // the end of this round, and does not wait for the server.
        let undo = self.shared.set_flags(self.id, number, muted, deafened);
        let _ = taken.send(());
        // Without a flag that a later press on another session has set.
        let set = |change: Option<(bool, bool)>| change.map(|(_, wanted)| wanted);
        let (muted, deafened) = (set(undo.muted), set(undo.deafened));
        self.set_flags(muted, deafened);
        let is_overtaken = muted.is_none() && deafened.is_none();
        // In a voice channel the server is told. On the way into one it is
        // when the join is answered.
        if self.state.voice.channel_id.is_some() && !is_overtaken {
            let flags = Body::SetVoiceState(v2::SetVoiceState {
                self_muted: muted,
                self_deafened: deafened,
            });
            self.send(live, flags, String::new(), Answer::Flags { reply, undo });
        } else {
            // A later press may have come since the engine was read above.
            self.follow_flags(live);
            // The state says so before the caller hears.
            self.publish();
            let _ = reply.send(Ok(()));
        }
    }

    /// The same without a connection: the flags are the user's, and are kept
    /// for the rejoin.
    pub(super) fn change_flags_offline(&mut self, press: FlagsPress) {
        self.shared
            .set_flags(self.id, press.number, press.muted, press.deafened);
        self.take_flags_over();
        self.publish();
        let _ = press.taken.send(());
        let _ = press.reply.send(Ok(()));
    }

    /// The server carried out a request of a caller that sets flags of the
    /// user: a press too, made when the session was asked. The session has
    /// what its server was told; where the user pressed something else since,
    /// it follows at the end of this round and tells the server.
    pub(super) fn say_flags(
        &mut self,
        press: PressNumber,
        muted: Option<bool>,
        deafened: Option<bool>,
    ) {
        self.shared.set_flags(self.id, press, muted, deafened);
        self.set_flags(muted, deafened);
    }

    /// Takes the flags from the engine, and tells nobody.
    pub(super) fn take_flags_over(&mut self) {
        let flags = Flags::from(&**self.engine.borrow());
        self.set_flags(Some(flags.muted), Some(flags.deafened));
    }

    /// Takes the mute and deafen flags from the engine: the user may have
    /// pressed them on another session. The server of the room the user is
    /// in is told; one they are on the way to hears it with the join.
    pub(super) fn follow_flags(&mut self, live: &mut Live) {
        let before = Flags::from(&self.state.voice);
        self.take_flags_over();
        let flags = Flags::from(&self.state.voice);
        if flags == before {
            return;
        }
        if self.state.voice.channel_id.is_some() {
            let told = Body::SetVoiceState(v2::SetVoiceState {
                self_muted: Some(flags.muted),
                self_deafened: Some(flags.deafened),
            });
            self.send(live, told, String::new(), Answer::Quiet);
        }
    }

    /// Puts the flags back that a refused request had changed. A flag that
    /// was changed again meanwhile, or pressed on another session, is left
    /// alone.
    pub(super) fn undo_flags(&mut self, undo: FlagsUndo) {
        let (muted, deafened) = self.shared.put_flags_back(self.id, undo);
        self.set_flags(muted, deafened);
    }

    pub(super) fn set_flags(&mut self, muted: Option<bool>, deafened: Option<bool>) {
        let voice = &mut self.state.voice;
        let before = (voice.muted, voice.deafened);
        voice.muted = muted.unwrap_or(voice.muted);
        voice.deafened = deafened.unwrap_or(voice.deafened);
        if before != (voice.muted, voice.deafened) {
            self.batch.push(Change::Voice);
        }
    }
}
