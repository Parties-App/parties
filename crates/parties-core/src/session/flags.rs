//! The mute and deafen flags of the user. They are the user's own and not a
//! server's: every session has the same, and tells its server.
//!
//! What closes the microphone or the sound is told and not asked: it holds
//! whatever the server answers, and nobody waits for that. What opens one of
//! them is a request, and is taken back when the server refuses it.

use parties_proto::request::RequestKind;
use parties_proto::v2::{self, client_frame::Body};
use tokio::sync::oneshot;

use super::task::SessionTask;
use super::wire::{Answer, AskedPress, Flags, Job, Live};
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

/// Whether flags that are given turn mute or deafen off: what a server may
/// refuse.
pub(super) fn turns_off(muted: Option<bool>, deafened: Option<bool>) -> bool {
    muted == Some(false) || deafened == Some(false)
}

/// A press of mute or deafen that has arrived: the state of the engine has the
/// flags ([`EngineState::muted`](crate::EngineState::muted)), or those of a
/// later press. The server may not have answered yet one that turns a flag off.
#[derive(Debug)]
pub struct FlagsTaken {
    turns_off: bool,
    answer: oneshot::Receiver<Result<(), RequestError>>,
}

impl FlagsTaken {
    /// Waits until the server has answered a press that turns a flag off. One
    /// that does not stands already.
    ///
    /// # Errors
    ///
    /// As [`SessionHandle::set_muted`].
    pub async fn answered(self) -> Result<(), RequestError> {
        match self.answer.await {
            Ok(answer) => answer,
            // The task dropped the reply: the connection or the session ended.
            Err(_) if self.turns_off => Err(RequestError::Disconnected),
            Err(_) => Ok(()),
        }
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
    /// To mute oneself needs nobody's leave. A mute stands whatever the server
    /// says, and also when the session is over: that never fails, unless the
    /// engine is gone, and does not wait for the server.
    ///
    /// # Errors
    ///
    /// [`RequestError::NoSuchSession`] when the engine is gone.
    ///
    /// Of an unmute, as [`SessionHandle::request`], when the server was asked.
    /// When it refused, or the request could not be sent, the flag is back to
    /// what it is without this press: a press of another session since stays,
    /// and the server is told of it. A connection that is lost before the
    /// answer leaves the user unmuted; the rejoin says so. A refusal for a
    /// room the user is not in any more, or is leaving, is no failure: the
    /// user stays unmuted.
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
    /// taken the press. What it turns on is on before that. What it turns off
    /// the engine has as it was until then, or by a later press on another
    /// session; from then on it says itself what the flags are, whatever the
    /// server answers.
    ///
    /// # Errors
    ///
    /// The session ended before it took a press that turns a flag off: that
    /// flag is as it was. Or the engine is gone.
    pub async fn press_flags(
        &self,
        muted: Option<bool>,
        deafened: Option<bool>,
    ) -> Result<FlagsTaken, RequestError> {
        let number = self.number_press(muted, deafened)?;
        let turns_off = turns_off(muted, deafened);
        let (taken, heard) = oneshot::channel();
        let (reply, answer) = oneshot::channel();
        let press = FlagsPress {
            number,
            muted,
            deafened,
            taken,
            reply,
        };
        let taken = match self.commands.send(Command::VoiceFlags(press)).await {
            Ok(()) => heard.await.map_err(|_| RequestError::Disconnected),
            Err(_) => Err(RequestError::NoSuchSession),
        };
        match taken {
            Err(error) if turns_off => Err(error),
            _ => Ok(FlagsTaken { turns_off, answer }),
        }
    }

    /// The number of a press that is made now, which turns the flags on that
    /// are given as on. It counts from here on, before the session hears of it.
    pub(super) fn number_press(
        &self,
        muted: Option<bool>,
        deafened: Option<bool>,
    ) -> Result<PressNumber, RequestError> {
        let engine = self.shared.upgrade();
        let engine = engine.ok_or(RequestError::NoSuchSession)?;
        Ok(engine.flags_pressed(muted, deafened))
    }
}

/// How often a server is told of a flag it does not have: at once, and once
/// more. Then something new has to happen first: a press, or a room that is
/// joined. A server that refuses is likely to go on, and each try is one of
/// its rate that something else may need.
const TIMES_TOLD: u8 = 2;

/// The mute and deafen of the user as the server of a session has them.
pub(super) struct ServerFlags {
    /// What it carried out last, by its own word. `None` when nobody knows:
    /// it did not answer.
    muted: Option<bool>,
    deafened: Option<bool>,
    /// How often it may still be told what it does not have.
    tries: u8,
    /// The last press those are for. What a press turns on is seen before the
    /// press itself arrives, and is new only once.
    counted: PressNumber,
}

impl ServerFlags {
    /// Those of a new connection.
    pub(super) fn new() -> Self {
        Self {
            muted: None,
            deafened: None,
            tries: TIMES_TOLD,
            counted: PressNumber::default(),
        }
    }

    const fn something_new(&mut self) {
        self.tries = TIMES_TOLD;
    }

    /// The flags are others, and `last` is the last press made until now.
    const fn changed(&mut self, last: PressNumber) {
        self.counted = last;
        self.something_new();
    }

    /// A press has arrived. Also when it changes nothing the user asked once
    /// more.
    fn pressed(&mut self, number: PressNumber) {
        if number > self.counted {
            self.changed(number);
        }
    }

    const fn told(&mut self) {
        self.tries = self.tries.saturating_sub(1);
    }

    fn carried_out(&mut self, (muted, deafened): (Option<bool>, Option<bool>)) {
        self.muted = muted.or(self.muted);
        self.deafened = deafened.or(self.deafened);
    }

    /// The server may have carried it out, or not.
    fn not_answered(&mut self, (muted, deafened): (Option<bool>, Option<bool>)) {
        self.muted = self.muted.filter(|_| muted.is_none());
        self.deafened = self.deafened.filter(|_| deafened.is_none());
    }

    /// What of `flags` the server does not have, once it has carried out what
    /// is on its way.
    fn lacks(&self, flags: Flags, live: &Live) -> (Option<bool>, Option<bool>) {
        let (mut muted, mut deafened) = (self.muted, self.deafened);
        for sent in live.wire.pending.values() {
            let told = sent.entry.job.told_flags();
            muted = told.0.or(muted);
            deafened = told.1.or(deafened);
        }
        (
            (muted != Some(flags.muted)).then_some(flags.muted),
            (deafened != Some(flags.deafened)).then_some(flags.deafened),
        )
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
        // the end of this round, before it sends anything, and does not wait
        // for the server.
        let is_asked = self.take_press(&press);
        let _ = press.taken.send(());
        let Some(room) = self.room_told().filter(|_| is_asked) else {
            // Nobody's leave is needed. A server that has other flags is told
            // at the end of this round, or by a join.
            self.shared.settle_flags(press.number);
            // The state says so before the caller hears.
            self.publish();
            let _ = press.reply.send(Ok(()));
            return;
        };
        self.server_flags.told();
        let told = Body::SetVoiceState(v2::SetVoiceState {
            self_muted: press.muted,
            self_deafened: press.deafened,
        });
        let answer = Answer::Flags {
            reply: press.reply,
            press: AskedPress {
                number: press.number,
                room,
                turns_off: true,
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

    /// Returns whether the press turns a flag off that no later one has set.
    fn take_press(&mut self, press: &FlagsPress) -> bool {
        let shared = &self.shared;
        let is_asked = shared.take_flags_press(self.id, press.number, press.muted, press.deafened);
        self.take_flags_over();
        self.server_flags.pressed(press.number);
        is_asked
    }

    /// What became of a press that turned a flag off. A refusal takes it back
    /// while the user stays in the room it was asked in. They may have left
    /// since, or been put out, and then the server had no seat to put the flag
    /// on: it is the user's alone, as if it had been pressed now.
    pub(super) fn flags_answered(
        &mut self,
        reply: Reply<()>,
        press: AskedPress,
        mut result: Result<(), RequestError>,
    ) {
        let is_refused = result.as_ref().is_err_and(is_refusal);
        let has_no_seat = matches!(result, Err(RequestError::FailedPrecondition { .. }));
        let is_there = !has_no_seat && self.room_told() == Some(press.room) && self.stays();
        if is_refused && is_there && press.turns_off {
            self.shared.take_flags_back(press.number);
        } else {
            self.shared.settle_flags(press.number);
        }
        // Of a press the user took back themselves the server heard nothing.
        if !press.turns_off || (is_refused && !is_there) {
            result = Ok(());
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
        self.server_flags.pressed(number);
    }

    /// What a request says of the flags the server has now: it carried it
    /// out, or `error` came of it. One it refused leaves it those it had.
    pub(super) fn note_flags(&mut self, job: &Job, error: Option<&RequestError>) {
        let told = job.told_flags();
        match error {
            None => self.server_flags.carried_out(told),
            Some(RequestError::TimedOut) => {
                self.server_flags.not_answered(told);
                if job.is_room_change() {
                    // It may have let the user in.
                    self.server_flags.something_new();
                }
            }
            Some(_) => {}
        }
        if let Some(error) = error
            && job.kind == RequestKind::SetVoiceState
        {
            // A mute stands all the same, and nobody else says this of it.
            let session = self.id.get();
            tracing::debug!(session, %error, ?told, "the server did not take the user's flags");
        }
    }

    /// The room whose server is told the flags: the one the user is in, unless
    /// they are leaving it, or the session has yet to join it again.
    fn room_told(&self) -> Option<u64> {
        let room = self.state.voice.channel_id;
        room.filter(|_| matches!(self.wish.rest(), Rest::Stays))
    }

    /// Sends the packets of the microphone that wait. The user may have pressed
    /// mute since the last round, on this session or on another: nothing they
    /// said leaves after that.
    pub(super) fn send_voice(&mut self, live: &mut Live) {
        self.sync_media(live);
        let audio = &self.shared.audio;
        let own_session = self.state.server_session_id;
        self.media.pump(&live.connection, audio, own_session);
    }

    /// Takes the flags from the engine, and tells nobody.
    pub(super) fn take_flags_over(&mut self) {
        let flags = Flags::from(&**self.engine.borrow());
        let voice = &mut self.state.voice;
        if flags != Flags::from(&*voice) {
            (voice.muted, voice.deafened) = (flags.muted, flags.deafened);
            self.batch.push(Change::Voice);
            // Also when that is published before the end of the round.
            self.media_stale = true;
            self.server_flags.changed(self.shared.last_flags_press());
        }
    }

    /// Takes the mute and deafen flags from the engine: the user may have
    /// pressed them on another session. The server of the room the user is
    /// in is told of those it does not have; one they are on the way to hears
    /// them with the join.
    pub(super) fn follow_flags(&mut self, live: &mut Live) {
        self.take_flags_over();
        let flags = Flags::from(&self.state.voice);
        let (self_muted, self_deafened) = self.server_flags.lacks(flags, live);
        let has_them = self_muted.is_none() && self_deafened.is_none();
        // A change that waits says what the flags are when it goes. One that
        // finds no room now is made when an answer has left some.
        let has_to_wait = live.wire.changes_flags() || live.wire.is_full_for_the_voice();
        if has_them || has_to_wait || self.server_flags.tries == 0 || self.room_told().is_none() {
            return;
        }
        self.server_flags.told();
        let told = Body::SetVoiceState(v2::SetVoiceState {
            self_muted,
            self_deafened,
        });
        self.send(live, told, String::new(), Answer::Quiet);
    }
}

#[cfg(test)]
mod tests;
