//! What a session does with its requests: queueing and sending them, and
//! what an answer means.
//!
//! Every request goes through its lane ([`super::lanes`]). One the server
//! refuses for its rate is not carried out and not lost: it is made again
//! when the server said, for as long as it is wanted
//! ([`SessionTask::is_wanted`]), and nobody hears of it unless they waited
//! all their time. This is the one place that knows `RATE_LIMITED`; the
//! exceptions are the slow mode of a channel, which is a rule of the channel
//! and not of the connection, and a message a server refuses again and
//! again: the user is told how long it takes.
//!
//! # From room to room
//!
//! A user who jumps between voice rooms wants to be in the last one. At
//! most one join or leave is under way, and of the ones asked for meanwhile
//! only the last waits: it takes the place of the one before, whose caller
//! then hears what became of the last. It goes before everything else in its
//! lane. The microphone's track is not asked for on the way, and nothing is
//! sent on the one of the room that is left ([`super::rooms`]).

use core::time::Duration;

use parties_perm::Permissions;
use parties_proto::limits::RateClass;
use parties_proto::v2::{Response, StatusCode, client_frame::Body};
use parties_transport::FrameWriteError;
use tokio::time::{Instant, timeout};

use super::flags::turns_off;
use super::lanes::Entry;
use super::plugins::changes_the_list;
use super::rooms::replace;
use super::task::SessionTask;
use super::wire::{
    Answer, BulkDone, Effect, Flags, Job, Live, Pending, after, bulk_exchange, push,
};
use super::{Command, Reply, SessionHandle};
use crate::error::RequestError;
use crate::limits::{
    MAX_IN_FLIGHT_REQUESTS, MAX_QUEUED_BULK_REQUESTS, MAX_REQUEST_OUTBOX_BYTES,
    MESSAGE_RATE_WAIT_MAX,
};
use crate::request::Request;
use crate::state::texts;
use crate::voice::flags::PressNumber;

/// A request of a caller, on its way to the session.
pub(crate) struct Asked {
    /// The request may set the user's mute and deafen, and is then a press of
    /// the moment it was made.
    flags_press: PressNumber,
    body: Body,
    reason: String,
    pub(super) reply: Reply<Response>,
}

impl SessionHandle {
    /// Sends a request and waits for its typed result.
    ///
    /// # Errors
    ///
    /// A [`RequestError`]: what the server answered, or what went wrong on
    /// the way.
    pub async fn request<R: Request>(&self, request: R) -> Result<R::Response, RequestError> {
        self.request_with_reason(request, "").await
    }

    /// Sends an administrative request with the text the audit log keeps
    /// for it (`docs/architecture/07-server-management.md` section 5).
    ///
    /// # Errors
    ///
    /// As [`SessionHandle::request`].
    pub async fn request_with_reason<R: Request>(
        &self,
        request: R,
        reason: &str,
    ) -> Result<R::Response, RequestError> {
        // What it says of the flags counts once the server has carried it out.
        let flags_press = self.number_press(None, None)?;
        let body = request.into_body();
        let changes_plugins = changes_the_list(&body);
        let reason = reason.to_owned();
        let asked = |reply| {
            Command::Request(Asked {
                flags_press,
                body,
                reason,
                reply,
            })
        };
        let answer = self.ask(asked).await;
        if changes_plugins {
            self.plugins_changed();
        }
        R::result(answer?.payload)
    }
}

impl SessionTask {
    /// Queues a request and sends it when it may go now. Nothing here waits
    /// for the network.
    ///
    /// When the control stream failed, the request is answered with
    /// `Disconnected` and the connection is marked as broken: the session
    /// loop ends it after this round.
    pub(super) fn send(&mut self, live: &mut Live, body: Body, reason: String, answer: Answer) {
        let flags = Flags::from(&self.state.voice);
        self.enqueue(live, Job::new(body, reason, answer, flags));
    }

    /// Sends what a caller asked for with [`SessionHandle::request`].
    pub(super) fn send_asked(&mut self, live: &mut Live, asked: Asked) {
        let answer = Answer::Caller(asked.reply);
        self.note_press(&asked.body, &answer);
        let flags = Flags::from(&self.state.voice);
        let mut job = Job::new(asked.body, asked.reason, answer, flags);
        job.flags_press = asked.flags_press;
        self.enqueue(live, job);
    }

    /// See [`SessionTask::send`].
    pub(super) fn enqueue(&mut self, live: &mut Live, mut job: Job) {
        let class = job.class();
        let now = Instant::now();
        let full = if job.is_bulk() {
            live.wire.bulk_waiting() >= MAX_QUEUED_BULK_REQUESTS
        } else if job.is_of_the_voice() {
            live.wire.is_full_for_the_voice()
        } else {
            live.wire.unanswered() >= MAX_IN_FLIGHT_REQUESTS
                || live.control.pending_len() >= MAX_REQUEST_OUTBOX_BYTES
        };
        if full {
            self.deliver(job.answer, Err(RequestError::Busy));
            return;
        }
        // Who types says so again soon, and an old notice is a wrong one.
        if passes(&job) && live.wire.lanes.held(class, now) {
            let over_the_rate = over_the_rate(live, class);
            self.finish(job, Err(over_the_rate));
            return;
        }
        if job.is_room_change() {
            if let Some(before) = live.wire.lanes.take(|entry| entry.job.is_room_change()) {
                replace(before.job, &mut job);
            }
            self.wish.asked(&mut job, self.press);
            // Before the tracks of the room that is left.
            live.wire.lanes.add_first(class, now, job);
        } else {
            live.wire.lanes.add(class, now, job);
        }
        self.send_waiting(live, class);
    }

    /// Sends the requests of a class that may go now.
    fn send_waiting(&mut self, live: &mut Live, class: RateClass) {
        let now = Instant::now();
        self.give_up_waiting(live, now);
        while live.broken.is_none()
            && let Some(entry) = live.wire.next(class, now)
        {
            if entry.job.is_bulk() {
                self.start_bulk(live, entry);
            } else {
                self.transmit(live, entry, now);
            }
        }
    }

    /// Gives up the requests that wait and that nobody wants or waits for
    /// any more.
    fn give_up_waiting(&mut self, live: &mut Live, now: Instant) {
        let moving = self.is_moving(live);
        while let Some(entry) = live.wire.lanes.take(|entry| {
            !self.is_wanted(&entry.job, moving) || self.ran_out_of_time(entry, Duration::ZERO, now)
        }) {
            let class = entry.job.class();
            // Without a rate it waited for the answer to one before it.
            let error = match live.wire.lanes.pause(class) {
                Some(_) => over_the_rate(live, class),
                None => RequestError::TimedOut,
            };
            self.finish(entry.job, Err(error));
            // It may have been a change of the flags, which the server is told
            // before a join that waits says them.
            self.follow_flags(live);
        }
    }

    /// At the end of a round: sends what may go now.
    pub(super) fn requests_pump(&mut self, live: &mut Live) {
        let now = Instant::now();
        for class in RateClass::ALL {
            self.send_waiting(live, class);
        }
        live.wire.looked_at = now;
    }

    /// Whether what a request asks for is still wanted: looked at before it
    /// is sent, when it had to wait. `moving` says that the user is on the
    /// way to another voice room or out of theirs.
    fn is_wanted(&self, job: &Job, moving: bool) -> bool {
        match &job.answer {
            // A page nobody waits for. What changes something is carried
            // out for a caller that stopped waiting too.
            Answer::Caller(reply) => !job.is_bulk() || !reply.is_closed(),
            Answer::Publish { attempt } => !moving && self.media.awaits_track(*attempt),
            Answer::Announce => !moving && self.is_own_room(job.body()),
            Answer::UploadBegin { id, attempt } => self.upload_waits(*id, *attempt),
            Answer::ChatSend { channel_id, key } => self.chat.awaits(*channel_id, *key),
            Answer::VideoGiveBack { again, .. } => !self.video.carry_overtaken(again),
            answer => self.video_waits(answer),
        }
    }

    /// Whether a `JoinVoice` is of the room the user is in.
    fn is_own_room(&self, body: Option<&Body>) -> bool {
        let own = self.state.voice.channel_id;
        matches!(body, Some(Body::JoinVoice(join)) if own == Some(join.channel_id))
    }

    /// How long the caller of a request waits for its answer.
    pub(super) fn patience(&self, job: &Job) -> Duration {
        let config = &self.shared.config;
        match job.body() {
            _ if job.is_bulk() => config.bulk_timeout,
            Some(Body::InstallIncludedPlugin(_)) => config.included_install_timeout,
            _ => config.request_timeout,
        }
    }

    /// Whether the time of whoever waits for a request is over `wait` from
    /// now.
    fn ran_out_of_time(&self, entry: &Entry<Job>, wait: Duration, now: Instant) -> bool {
        entry.job.answer.has_caller()
            && after(now, wait) >= after(entry.asked, self.patience(&entry.job))
    }

    /// Sends a request on the control stream.
    fn transmit(&mut self, live: &mut Live, mut entry: Entry<Job>, now: Instant) {
        self.bring_flags_up_to_date(&mut entry.job);
        let effect = Effect::of(&entry.job);
        if matches!(effect, Effect::Joined { .. } | Effect::Left) {
            // The session is on its way to another room, or out of its
            // room: what it shares there ends with that.
            self.video.moving = true;
            let cause = self.cause_of_leave(&entry.job.answer);
            self.departure.own_request(cause);
        }
        let patience = self.patience(&entry.job);
        let request_id = live.wire.allocate();
        entry.job.frame.request_id = request_id;
        match push(&mut live.control, &entry.job.frame) {
            Ok(()) => {
                live.wire
                    .deadlines
                    .insert((after(now, patience), request_id));
                live.wire
                    .pending
                    .insert(request_id, Pending { entry, effect });
            }
            // Longer than a frame may be: nothing was queued.
            Err(FrameWriteError::Frame(_)) => {
                self.finish(entry.job, Err(RequestError::TooLarge));
            }
            Err(FrameWriteError::Stream(error)) => {
                if entry.job.is_room_change() {
                    // Who waits hears of the end of the connection once the
                    // session knows which room it comes back to.
                    live.wire.lanes.put_back(entry.job.class(), entry);
                } else {
                    self.finish(entry.job, Err(RequestError::Disconnected));
                }
                live.broken.get_or_insert(error);
            }
        }
    }

    /// A request that waited says what the user's flags are now, not what
    /// they were when it was asked for.
    fn bring_flags_up_to_date(&self, job: &mut Job) {
        let flags = Flags::from(&self.state.voice);
        let changed = flags != job.flags;
        job.flags = flags;
        match &mut job.frame.body {
            Some(Body::JoinVoice(join)) if changed => {
                join.self_muted = flags.muted;
                join.self_deafened = flags.deafened;
            }
            Some(Body::SetVoiceState(told)) if !matches!(job.answer, Answer::Caller(_)) => {
                told.self_muted = told.self_muted.map(|_| flags.muted);
                told.self_deafened = told.self_deafened.map(|_| flags.deafened);
                if let Answer::Flags { press, .. } = &mut job.answer {
                    press.turns_off = turns_off(told.self_muted, told.self_deafened);
                }
            }
            _ => {}
        }
    }

    /// Starts a bulk request on a stream of its own.
    fn start_bulk(&self, live: &mut Live, mut entry: Entry<Job>) {
        // The stream tells the answers apart; the id is echoed.
        entry.job.frame.request_id = live.wire.allocate();
        let connection = live.connection.clone();
        let limit = self.shared.config.bulk_timeout;
        live.wire.bulk.spawn(async move {
            let result = timeout(limit, bulk_exchange(&connection, &entry.job.frame))
                .await
                .unwrap_or(Err(RequestError::TimedOut));
            BulkDone { entry, result }
        });
    }

    /// The server refused a request for the rate of its class: it goes back
    /// into its lane. Returns the requests that are not made again, to be
    /// answered.
    fn refused_for_rate(
        &mut self,
        live: &mut Live,
        entry: Entry<Job>,
        retry_after: Duration,
        now: Instant,
    ) -> Option<Entry<Job>> {
        if self.is_slow_mode(&entry.job, retry_after) {
            return Some(entry);
        }
        if let Answer::ChatSend { channel_id, key } = entry.job.answer
            && !self.chat_put_off(channel_id, key)
        {
            return Some(entry);
        }
        let class = entry.job.class();
        live.wire.lanes.refused(class, &entry, retry_after, now);
        if passes(&entry.job) || self.ran_out_of_time(&entry, retry_after, now) {
            return Some(entry);
        }
        if entry.job.is_room_change()
            && let Some(newer) = live.wire.lanes.find_mut(Job::is_room_change)
        {
            // Another room was asked for meanwhile.
            replace(entry.job, newer);
            return None;
        }
        live.wire.lanes.put_back(class, entry);
        None
    }

    /// Whether a message met the slow mode of its channel. The server says
    /// the same for the rate of the class, and nothing in its answer names
    /// the one or the other: who is not bound can only have met the rate,
    /// and for who is, the wait decides.
    fn is_slow_mode(&self, job: &Job, retry_after: Duration) -> bool {
        let Answer::ChatSend { channel_id, .. } = job.answer else {
            return false;
        };
        let channel = self.state.channels.get(channel_id);
        retry_after > MESSAGE_RATE_WAIT_MAX
            && channel.is_some_and(|channel| channel.slow_mode_seconds > 0)
            && !self.may(channel_id, Permissions::BYPASS_SLOW_MODE)
    }

    /// The response to a request.
    pub(super) fn answered(&mut self, mut response: Response, live: &mut Live) {
        let Some(pending) = live.wire.pending.remove(&response.request_id) else {
            // The request gave up before, or there never was one. Harmless
            // either way.
            tracing::debug!(
                session = self.id.get(),
                "a response without a waiting request was ignored"
            );
            return;
        };
        let Pending { mut entry, effect } = pending;
        let now = Instant::now();
        let refused = response
            .status
            .as_ref()
            .filter(|status| status.code != StatusCode::Ok as i32)
            .map(|status| RequestError::from_status(status, entry.job.class()));
        if matches!(effect, Effect::Joined { .. } | Effect::Left) {
            self.video.moving = false;
            // Its events came before the answer.
            self.departure.own_answered();
            // The microphone's track waited for the end of it.
            self.media_stale = true;
        }
        if let Some(RequestError::RateLimited { retry_after, .. }) = &refused {
            match self.refused_for_rate(live, entry, *retry_after, now) {
                Some(given_up) => entry = given_up,
                None => return,
            }
        } else {
            live.wire.lanes.passed(entry.job.class(), now);
        }
        self.note_flags(&entry.job, refused.as_ref());
        let result = match refused {
            Some(error) => Err(error),
            None => {
                texts::of_result(&mut response);
                self.state.learn_from_response(&response, &mut self.batch);
                self.apply_effect(effect, &entry.job);
                // A request of the chat a caller sent by itself: the
                // message it returns is the newest version of its row.
                if matches!(entry.job.answer, Answer::Caller(_)) {
                    self.chat_response(&response);
                }
                Ok(response)
            }
        };
        // What the answer changed is published before the caller hears of
        // it: a caller that reads the state next finds it there.
        self.publish();
        self.finish(entry.job, result);
    }

    /// A bulk request ended.
    pub(super) fn bulk_done(&mut self, live: &mut Live, done: BulkDone) {
        let BulkDone {
            mut entry,
            mut result,
        } = done;
        let now = Instant::now();
        if let Err(RequestError::RateLimited { retry_after, .. }) = &result {
            match self.refused_for_rate(live, entry, *retry_after, now) {
                Some(given_up) => entry = given_up,
                None => return,
            }
        } else {
            live.wire.lanes.passed(entry.job.class(), now);
        }
        if let Ok(response) = &mut result {
            texts::of_result(response);
            self.state.learn_from_response(response, &mut self.batch);
        }
        if matches!(entry.job.answer, Answer::Caller(_)) {
            // A caller that reads the state next finds the names there.
            self.publish();
        }
        self.finish(entry.job, result);
    }

    /// Tells everybody who waits for a request what became of it.
    pub(super) fn finish(&mut self, mut job: Job, result: Result<Response, RequestError>) {
        if let Err(error) = &result
            && job.is_room_change()
        {
            self.room_change_failed(&mut job, error);
        }
        for replaced in job.replaced {
            // A caller that stopped waiting is not an error.
            let _ = replaced.reply.send(result.clone());
        }
        self.deliver(job.answer, result);
    }

    /// Gives up on the requests whose time is over. An answer that still
    /// comes is ignored.
    pub(super) fn expire(&mut self, live: &mut Live) {
        let now = Instant::now();
        while let Some((deadline, request_id)) = live.wire.deadlines.first().copied() {
            if deadline > now {
                break;
            }
            live.wire.deadlines.pop_first();
            if let Some(Pending { entry, effect }) = live.wire.pending.remove(&request_id) {
                if matches!(effect, Effect::Joined { .. } | Effect::Left) {
                    self.departure.own_answered();
                    self.media_stale = true;
                    self.wish.unanswered(&entry.job);
                }
                self.note_flags(&entry.job, Some(&RequestError::TimedOut));
                self.finish(entry.job, Err(RequestError::TimedOut));
            }
        }
    }
}

/// What the callers of a request hear that is not made again.
fn over_the_rate(live: &Live, class: RateClass) -> RequestError {
    RequestError::RateLimited {
        retry_after: live.wire.lanes.pause(class).unwrap_or_default(),
        class,
    }
}

/// Whether a request is worth nothing later: it is never made again.
const fn passes(job: &Job) -> bool {
    matches!(job.body(), Some(Body::Typing(_)))
}
