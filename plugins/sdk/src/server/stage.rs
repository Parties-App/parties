//! The life of a server part: one event after the other, and the alarms
//! between them.

use super::alarms::Round;
use super::{Event, EventOf, Outside, Party, ServerPart};
use crate::message::read;
use crate::wit::server::parties::plugin::events::Event as Given;

/// After how long a round of alarms makes room for a turn of the server. There
/// may be 4,096 in one, and each may write a file: without an end the plugin would
/// not hear in time that it is stopping, and be taken for one that hangs.
const ROUND_MS: u64 = 100;

/// A server part and what is kept for it.
pub(crate) struct Stage<S: ServerPart> {
    part: S,
    party: Party<S>,
    /// The round of alarms that [`ROUND_MS`] broke off.
    broken_off: Option<Round>,
}

impl<S: ServerPart> Stage<S> {
    /// Begins a run. The error is for the owner of the party.
    pub(crate) fn start(outside: Outside) -> Result<Self, String> {
        let mut party = Party::new(outside);
        let part = S::start(&mut party).map_err(|error| error.to_string())?;
        Ok(Self {
            part,
            party,
            broken_off: None,
        })
    }

    /// Hands an event on.
    pub(crate) async fn hear(&mut self, given: Given) {
        if let Some(event) = self.understand(given) {
            self.hand_on(event).await;
        }
    }

    /// Hands on every alarm whose time has come, for [`ROUND_MS`] at most and the
    /// handler that is under way then. What is left comes the next time, before
    /// every other alarm. One that is set meanwhile waits for the next round, or there
    /// might be no end to this one. False when there is none.
    pub(crate) async fn ring(&mut self) -> bool {
        let begun = self.party.now();
        let alarms = &self.party.alarms;
        let rest = self.broken_off.take().filter(|round| alarms.has(round));
        let round = rest.unwrap_or_else(|| alarms.round(begun));
        let mut has_rung = false;
        while let Some(alarm) = self.party.alarms.take(&round) {
            self.hand_on(Event::Alarm(alarm)).await;
            has_rung = true;
            // The clock of a computer may also be put back.
            if !(begun..begun + ROUND_MS).contains(&self.party.now()) {
                self.broken_off = Some(round);
                break;
            }
        }
        has_rung
    }

    /// How long it is until the next alarm.
    #[cfg(any(target_family = "wasm", test))]
    fn next_alarm_in(&self) -> Option<u64> {
        let at = self.party.alarms.next_at()?;
        Some(at.saturating_sub(self.party.now()))
    }

    /// When the next alarm is.
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn next_alarm(&self) -> Option<u64> {
        self.party.alarms.next_at()
    }

    /// The fault of one event is written down, and the next one comes.
    async fn hand_on(&mut self, event: EventOf<S>) {
        let name = event.name();
        if let Err(error) = self.part.hear(event, &mut self.party).await {
            self.party.outside.log(&format!("{name}: {error}"));
        }
    }

    /// Puts together what belongs together, and keeps the list of the
    /// activities and the pages. The server tells of a page and of an activity
    /// before anything of it, so what is not in the list is gone.
    fn understand(&mut self, given: Given) -> Option<EventOf<S>> {
        let Party {
            activities, views, ..
        } = &mut self.party;
        Some(match given {
            Given::Configured => Event::Configured,
            Given::ActivityStarted(activity) => {
                activities.insert(activity.id, activity);
                Event::ActivityStarted(activity)
            }
            Given::ActivityEnded(id) => Event::ActivityEnded(activities.remove(&id)?),
            Given::ViewOpened(view) => {
                views.insert(view.id, view.clone());
                Event::ViewOpened(view)
            }
            Given::ViewClosed(id) => Event::ViewClosed(views.remove(&id)?),
            Given::ViewMessage(message) => {
                let view = views.get(&message.view)?.clone();
                match read(&message.data) {
                    Ok(said) => Event::Message(view, said),
                    Err(why) => Event::Garbled(view, why),
                }
            }
            Given::VoiceJoined(presence) => Event::VoiceJoined(presence),
            Given::VoiceLeft(presence) => Event::VoiceLeft(presence),
            Given::SoundEnded(end) => Event::SoundEnded(end),
            Given::Command(command) => Event::Command(command),
            Given::ChatMessage(message) => Event::ChatMessage(message),
            Given::Stopping => Event::Stopping,
        })
    }

    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn part(&self) -> &S {
        &self.part
    }

    #[cfg(test)]
    pub(crate) fn party(&self) -> &Party<S> {
        &self.party
    }
}

/// Runs a server part until its last event.
///
/// # Errors
///
/// Why it did not start.
#[cfg(target_family = "wasm")]
pub async fn run<S: ServerPart>(mut events: super::Events) -> Result<(), String> {
    use crate::wit::server::wasi::clocks::monotonic_clock::wait_for;

    const NANOSECONDS: u64 = 1_000_000;

    let mut stage = Stage::<S>::start(Outside)?;
    let next = async || events.next().await;
    live(&mut stage, next, async |ms| {
        wait_for(ms * NANOSECONDS).await
    })
    .await;
    Ok(())
}

/// The longest sleep in one piece, an hour. The clock of the party is looked at
/// again behind it.
#[cfg(any(target_family = "wasm", test))]
const LONGEST_SLEEP_MS: u64 = 3_600_000;

/// How long a round of alarms waits that are due already. The next event is there
/// only after the part has stood still for a moment, so this is a turn of the
/// server: without it an alarm that is always due keeps every event from coming.
/// It is the least that can be asked for. On Windows it becomes about 15 ms, and
/// so there is one for a round and not for each alarm.
#[cfg(any(target_family = "wasm", test))]
const TURN_MS: u64 = 1;

/// Hands on every event and every alarm until the last event.
#[cfg(any(target_family = "wasm", test))]
async fn live<S: ServerPart>(
    stage: &mut Stage<S>,
    mut next: impl AsyncFnMut() -> Option<Given>,
    sleep: impl AsyncFn(u64),
) {
    // The first one says that the settings can be read. No alarm comes before.
    let mut came = next().await;
    while let Some(event) = came {
        let is_last = matches!(event, Given::Stopping);
        stage.hear(event).await;
        if is_last {
            return;
        }
        // A round of them, and then the next event: many events do not keep the
        // alarms from coming.
        stage.ring().await;
        came = until_event(stage, next(), &sleep).await;
    }
}

/// Waits for the next event and hands on the alarms until then, each round after
/// a turn of the server. The wait for the event is never given up: what it has
/// already would be lost.
#[cfg(any(target_family = "wasm", test))]
async fn until_event<S: ServerPart>(
    stage: &mut Stage<S>,
    event: impl Future<Output = Option<Given>>,
    sleep: &impl AsyncFn(u64),
) -> Option<Given> {
    use std::pin::pin;
    use std::task::Poll;

    let mut event = pin!(event);
    loop {
        let alarm_in = stage.next_alarm_in();
        let mut alarm = pin!(async {
            match alarm_in {
                Some(ms) => sleep(ms.clamp(TURN_MS, LONGEST_SLEEP_MS)).await,
                None => std::future::pending().await,
            }
        });
        let came = std::future::poll_fn(|context| {
            if let Poll::Ready(event) = event.as_mut().poll(context) {
                return Poll::Ready(Some(event));
            }
            alarm.as_mut().poll(context).map(|()| None)
        });
        if let Some(event) = came.await {
            return event;
        }
        stage.ring().await;
    }
}

#[cfg(test)]
mod tests;
