//! The mute and deafen flags of the user. They are the user's own and not a
//! server's: every session has the same, and tells its server.

use parties_proto::v2::{self, client_frame::Body};
use tokio::sync::oneshot;

use super::task::SessionTask;
use super::wire::{Answer, Flags, Job, Live, ToldPress};
use super::wish::Rest;
use super::{Command, Reply, SessionHandle};
use crate::error::RequestError;
use crate::state::Change;
use crate::voice::flags::PressNumber;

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
    /// what it is without this press: a press of another session since stays,
    /// and the server is told of it. A connection that is lost before the
    /// answer leaves the flag set; the rejoin carries it. A refusal for a room
    /// the user is not in any more, or is leaving, is no failure: the flag
    /// stays.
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
        let number = self.number_press()?;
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

    /// The number of a press that is made now. It counts from here on, before
    /// the session hears of it.
    pub(super) fn number_press(&self) -> Result<PressNumber, RequestError> {
        let engine = self.shared.upgrade();
        Ok(engine.ok_or(RequestError::NoSuchSession)?.flags_pressed())
    }
}

/// Whether an error says that the server does not have what it was told: it
/// refused, or was never asked. When the connection ended, or the answer did
/// not come, the flags stay as the user set them.
const fn is_refusal(error: &RequestError) -> bool {
    !matches!(
        error,
        RequestError::Disconnected | RequestError::NotConnected | RequestError::TimedOut
    )
}

impl SessionTask {
    /// The user mutes or deafens themselves, or undoes it.
    pub(super) fn change_flags(&mut self, live: &mut Live, press: FlagsPress) {
        // The user hears the effect at once: the voice follows the flags at
        // the end of this round, and does not wait for the server.
        let (muted, deafened) = self.take_press(&press);
        let _ = press.taken.send(());
        let is_overtaken = muted.is_none() && deafened.is_none();
        let Some(room) = self.room_told().filter(|_| !is_overtaken) else {
            // The flags are the user's alone. A server that has other ones is
            // told at the end of this round, or by a join.
            self.shared.settle_flags(press.number);
            // The state says so before the caller hears.
            self.publish();
            let _ = press.reply.send(Ok(()));
            return;
        };
        self.flags_told = self.flags_told.with(muted, deafened);
        let told = Body::SetVoiceState(v2::SetVoiceState {
            self_muted: muted,
            self_deafened: deafened,
        });
        let answer = Answer::Flags {
            reply: press.reply,
            press: ToldPress {
                number: press.number,
                room,
                muted,
                deafened,
            },
        };
        self.send(live, told, String::new(), answer);
    }

    /// The same without a connection: the flags are the user's, and are kept
    /// for the rejoin.
    pub(super) fn change_flags_offline(&mut self, press: FlagsPress) {
        self.take_press(&press);
        self.shared.settle_flags(press.number);
        self.publish();
        let _ = press.taken.send(());
        let _ = press.reply.send(Ok(()));
    }

    /// Returns what of the press no later one has overtaken: mute and deafen.
    fn take_press(&mut self, press: &FlagsPress) -> (Option<bool>, Option<bool>) {
        let shared = &self.shared;
        let taken = shared.take_flags_press(self.id, press.number, press.muted, press.deafened);
        self.take_flags_over();
        taken
    }

    /// What became of a press the server was told of. A refusal takes it back
    /// while the user stays in the room it was told in. They may have left
    /// since, or been put out, and then the server had no seat to put the flag
    /// on: it is the user's alone, as if it had been pressed now.
    pub(super) fn flags_answered(
        &mut self,
        reply: Reply<()>,
        press: ToldPress,
        mut result: Result<(), RequestError>,
    ) {
        if result.is_err() {
            // The server has the flags from before. It is told once more when
            // that is not how the user has them, and nobody waits for that.
            let before = |told: Option<bool>| told.map(|on| !on);
            let told = self.flags_told;
            self.flags_told = told.with(before(press.muted), before(press.deafened));
        }
        let has_no_seat = matches!(result, Err(RequestError::FailedPrecondition { .. }));
        let is_there = !has_no_seat && self.room_told() == Some(press.room) && self.stays();
        match &result {
            Err(error) if is_refusal(error) && !is_there => {
                self.shared.settle_flags(press.number);
                result = Ok(());
            }
            // Too many requests, and not this one: another may pass.
            Err(RequestError::RateLimited { .. } | RequestError::Busy) => {
                self.shared.give_flags_up(press.number);
            }
            Err(error) if is_refusal(error) => self.shared.refuse_flags(press.number),
            _ => self.shared.settle_flags(press.number),
        }
        self.take_flags_over();
        // The state says so before the caller hears.
        self.publish();
        let _ = reply.send(result);
    }

    /// The server carried out a request of a caller that may have set the
    /// user's flags: a press too, made when the caller asked.
    pub(super) fn flags_asked_for(&mut self, job: &Job) {
        let (muted, deafened) = job.told_flags();
        let number = job.flags_press;
        self.shared
            .take_flags_press(self.id, number, muted, deafened);
        self.shared.settle_flags(number);
        self.take_flags_over();
        self.note_told_flags(job);
    }

    /// The server has, or may have, the flags a request told. They are other
    /// ones than the user's when a caller asked for that. What the session told
    /// since comes after it.
    pub(super) fn note_told_flags(&mut self, job: &Job) {
        if self.flags_told == job.flags {
            let (muted, deafened) = job.told_flags();
            self.flags_told = self.flags_told.with(muted, deafened);
        }
    }

    /// The room whose server is told the flags: the one the user is in, unless
    /// they are leaving it, or the session has yet to join it again.
    fn room_told(&self) -> Option<u64> {
        let room = self.state.voice.channel_id;
        room.filter(|_| matches!(self.wish.rest(), Rest::Stays))
    }

    /// Takes the flags from the engine, and tells nobody.
    pub(super) fn take_flags_over(&mut self) {
        let flags = Flags::from(&**self.engine.borrow());
        let voice = &mut self.state.voice;
        if flags != Flags::from(&*voice) {
            (voice.muted, voice.deafened) = (flags.muted, flags.deafened);
            self.batch.push(Change::Voice);
        }
    }

    /// Takes the mute and deafen flags from the engine: the user may have
    /// pressed them on another session. The server of the room the user is
    /// in is told when it has other ones; one they are on the way to hears
    /// them with the join.
    pub(super) fn follow_flags(&mut self, live: &mut Live) {
        self.take_flags_over();
        let flags = Flags::from(&self.state.voice);
        if flags == self.flags_told || self.room_told().is_none() {
            return;
        }
        self.flags_told = flags;
        let told = Body::SetVoiceState(v2::SetVoiceState {
            self_muted: Some(flags.muted),
            self_deafened: Some(flags.deafened),
        });
        self.send(live, told, String::new(), Answer::Quiet);
    }
}
