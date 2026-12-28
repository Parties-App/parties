//! Whether the user has settled in a place: they are there for the servers,
//! for the sessions and for the microphone, it stays so, and whoever talks is
//! heard there and nowhere else. And if not, what is known of why.

use parties_core::VoiceDiagnostics;
use tokio::time::Instant;

use super::pauses::{LOOK, Looks};
use super::*;

/// A wait for the user to settle, as far as its message tells of it.
struct Wait {
    looks: Looks,
    wrong: Vec<WrongSound>,
    /// How many datagrams with sound either server had when the wait began.
    arrived: [usize; 2],
}

/// The user was in a place for [`LASTS`], and the sound was wrong.
struct WrongSound {
    place: Place,
    times: usize,
    /// Which servers heard them the last time.
    heard: [bool; 2],
}

impl Wait {
    fn sound_was_wrong(&mut self, place: Place, heard: [bool; 2]) {
        let known = self.wrong.iter_mut().find(|wrong| wrong.place == place);
        if let Some(wrong) = known {
            wrong.times += 1;
            wrong.heard = heard;
        } else {
            self.wrong.push(WrongSound {
                place,
                times: 1,
                heard,
            });
        }
    }
}

impl Two {
    /// Who does not have the user in `place` and nowhere else.
    fn astray_for(&self, place: Place) -> Vec<&'static str> {
        let rooms = [0, 1].map(|index| {
            let here = place.filter(|(site, _)| *site == index);
            here.map(|(_, room)| room)
        });
        let owner = self.client.engine.microphone_owner();
        let of_the_microphone = place.map(|(site, _)| self.session(site));
        let all = [
            (
                "the servers",
                self.seats() == rooms.map(Option::unwrap_or_default),
            ),
            ("the sessions", self.joined() == rooms),
            ("the microphone", owner == of_the_microphone),
        ];
        let astray = all.into_iter().filter(|(_, has_them)| !has_them);
        astray.map(|(who, _)| who).collect()
    }

    /// The rooms the servers have the user in, 0 for none.
    fn seats(&self) -> [u64; 2] {
        [0, 1].map(|site| self.sites[site].seat())
    }

    /// The rooms the sessions have the user in.
    fn joined(&self) -> [Option<u64>; 2] {
        [0, 1].map(|site| self.client.state(self.session(site)).voice.channel_id)
    }

    /// Waits until the user is in `place`, and stays there.
    pub async fn ends_in(&self, place: Place) -> bool {
        self.ends_in_one_of(&[place]).await.is_ok()
    }

    /// Waits until the user is in one of the `places`, and stays there. If
    /// they do not, the error is what is known of why.
    pub async fn ends_in_one_of(&self, places: &[Place]) -> Result<Place, String> {
        let mut wait = Wait {
            looks: Looks::begin(Instant::now()),
            wrong: Vec::new(),
            arrived: self.arrived(),
        };
        let mut since: Option<(Place, Instant)> = None;
        loop {
            let now = Instant::now();
            if !wait.looks.look(now) {
                return Err(self.why_not(places, &wait));
            }
            let mut places = self.or_kept_out(places);
            let there = places.find(|place| self.astray_for(*place).is_empty());
            match (there, since) {
                (Some(place), Some((before, at))) if place == before => {
                    if now - at >= LASTS {
                        let heard = self.heard_since(at);
                        if heard == self.is_to_be_heard(place) {
                            return Ok(place);
                        }
                        wait.sound_was_wrong(place, heard);
                        since = None;
                    }
                }
                (there, _) => since = there.map(|place| (place, now)),
            }
            tokio::time::sleep(LOOK).await;
        }
    }

    /// The `places`, and none for who came back and was told that the room did
    /// not take them.
    fn or_kept_out(&self, places: &[Place]) -> impl Iterator<Item = Place> {
        let mut sites = places.iter().flatten().map(|(site, _)| &self.sites[*site]);
        let out = sites.any(Site::is_kept_out).then_some(None);
        places.iter().copied().chain(out)
    }

    /// Which servers got sound of the user since `from`.
    fn heard_since(&self, from: Instant) -> [bool; 2] {
        [0, 1].map(|site| self.sites[site].sound_at().is_some_and(|at| at > from))
    }

    /// Which servers are to hear a user who is in `place`: the one of the
    /// place if they talk, and no other.
    fn is_to_be_heard(&self, place: Place) -> [bool; 2] {
        let there = place.filter(|_| self.voice.is_some());
        [0, 1].map(|index| there.is_some_and(|(site, _)| site == index))
    }

    /// Where everybody has the user, for a message.
    pub fn whereabouts(&self) -> String {
        let (seats, rooms) = (self.seats(), self.joined());
        let owner = self.client.engine.microphone_owner();
        format!("servers {seats:?}, sessions {rooms:?}, microphone {owner:?}")
    }

    /// How many datagrams with sound either server got.
    fn arrived(&self) -> [usize; 2] {
        [0, 1].map(|site| self.sites[site].sounds())
    }

    /// Why the user has not settled in one of the `places`: which condition
    /// does not hold, and how far the sound came.
    fn why_not(&self, places: &[Place], wait: &Wait) -> String {
        let mut there = None;
        let conditions = self.or_kept_out(places).map(|place| {
            let astray = self.astray_for(place);
            if astray.is_empty() {
                there = Some(place);
                return format!("in {place:?} for all");
            }
            format!("not in {place:?} for {}", astray.join(", "))
        });
        let mut known: Vec<String> = conditions.collect();
        known.extend(wait.wrong.iter().map(|wrong| {
            let (place, times, heard) = (wrong.place, wrong.times, wrong.heard);
            let wanted = self.is_to_be_heard(place);
            format!(
                "the sound was wrong {times} times in {place:?}: \
                 servers that heard them {heard:?}, that had to {wanted:?}"
            )
        }));
        if wait.wrong.is_empty() {
            known.push(format!("nowhere for {LASTS:?}"));
        }
        let audio = self.client.engine.audio();
        let (state, levels) = (audio.state(), audio.levels());
        let audio = format!(
            "running {}, fault {:?}, level {:.2}, gate open {}",
            state.running, state.fault, levels.input, levels.gate_open
        );
        let sounds = [0, 1].map(|site| self.sound_of(site, there, wait));
        let whereabouts = self.whereabouts();
        format!(
            "{}, {}: {whereabouts}, audio {audio}; {}",
            known.join("; "),
            wait.looks,
            sounds.join("; ")
        )
    }

    /// What is known of the sound of one server, for a user who is `there`, or
    /// in none of the places they should be in.
    fn sound_of(&self, site: usize, there: Option<Place>, wait: &Wait) -> String {
        let wanted = match there.map(|place| self.is_to_be_heard(place)[site]) {
            None => "not judged",
            Some(true) => "has to come",
            Some(false) => "has to stay away",
        };
        let last = self.sites[site].sound_at();
        let last = last.map_or("never".to_owned(), |at| {
            format!("{} ms ago", at.elapsed().as_millis())
        });
        let arrived = self.arrived()[site];
        let more = arrived - wait.arrived[site];
        let given = self.sites[site].has_track();
        let session = self.client.engine.session(self.session(site));
        let sample = session.expect("the session").voice_diagnostics();
        format!(
            "server {site}: sound {wanted}, last came {last}, arrived {arrived} (+{more}), \
             gave a track {given}, last sample of the session, which can be old: {}",
            counted(&sample)
        )
    }
}

/// What a session counted on the way of its packets to the server. It is
/// sampled at most once a second while in a voice room, and when a connection
/// ends; it can be old. `unsent` is a count of the engine, and 0 for a session
/// that does not have the microphone.
fn counted(voice: &VoiceDiagnostics) -> String {
    let counts = [
        ("unsent", voice.unsent),
        ("stale", voice.stale),
        ("withheld", voice.withheld),
        ("gate_dropped", voice.gate_dropped),
        ("send_failed", voice.send_failed),
        ("sent", voice.sent),
        ("evicted", voice.evicted),
        ("queued", voice.queued.into()),
    ];
    let counts = counts.map(|(name, count)| format!("{name} {count}"));
    format!("track {:?}, {}", voice.track, counts.join(", "))
}
