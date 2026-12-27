//! Where a phone hears the voice room the user is in: what the user chose for
//! this stay, and what a stream they opened or their own camera does to it.
//!
//! The rule has its home here and not at the call of the phone
//! (`parties_audio::device::call`), which knows streams and devices: a stream
//! that closes and opens again is not a room that is left. The engine knows
//! the room, the press that led to it and the connection that comes back.
//!
//! | What happens | What follows |
//! |---|---|
//! | The user chooses a device | The room is heard there, for this stay |
//! | They enter another room, or none | The stay is over, and the choice with it. One made on the way into a room is for that room |
//! | The connection is lost, and the session is in the same room again | The same stay |
//! | A headset is connected that was not there | It takes the sound, whatever was chosen |
//! | The device in use goes | The default takes the sound: at the ear, unless another headset is there |
//! | The user opens a stream, or their camera goes live in the room, and the sound is at the ear | The loudspeaker, until that ends or the user chooses |
//! | They come back to a room their camera is live in still, before their leave reached its server | As if it went live now, unless they chose on the way |
//! | A stream and the camera both hold, whichever came first | The loudspeaker, until the last of them ends or the user chooses |
//!
//! Without a stay, and for whoever chose nothing in it, the default holds. A
//! phone has no saved output device, and one that is saved is not asked for
//! there ([`Stay::is_on_a_phone`]). A computer says of no device what it is for
//! a call, so there nothing of this ever happens by itself, and the saved
//! device of the settings holds.

use std::collections::{BTreeMap, BTreeSet};

use parties_audio::device::call::CallDeviceKind;
use parties_audio::device::{DeviceId, DeviceInfo, DeviceList};

use super::AudioControl;
use super::service::{AudioService, Wish, lock};
use crate::engine::SessionId;
use crate::voice::microphone::Press;

/// A voice room of a session.
pub(crate) type Room = (SessionId, u64);

/// A device the user chose.
#[derive(Clone, Debug)]
struct Chosen {
    wish: Wish,
    /// It was chosen on the way into a room, by the press that led there.
    on_the_way: Option<Press>,
}

/// Why a room is loud that was heard at the ear: the phone is held in front of
/// the face.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum LoudFor {
    /// A stream the user opened.
    Stream,
    /// Their own camera, live in the room.
    Camera,
}

/// The loudspeaker in place of the ear.
#[derive(Clone, Debug)]
struct Loud {
    speaker: Wish,
    /// Never empty: it ends with the last of them.
    reasons: BTreeSet<LoudFor>,
}

/// See the module documentation.
#[derive(Clone, Debug, Default)]
pub(crate) struct Stay {
    /// The room the user is in.
    room: Option<Room>,
    /// The press of a user who is on the way into a room.
    way: Option<Press>,
    chosen: Option<Chosen>,
    /// The loudspeaker, while something has the sound there in place of the
    /// ear.
    loud: Option<Loud>,
    /// The rooms the camera of the user is live in: at most one of a session,
    /// and of more than one only while the leave of a room is under way.
    cameras: BTreeMap<SessionId, u64>,
    /// The devices, as they were last listed.
    list: DeviceList,
    /// The system says of its devices what they are for a call.
    is_on_a_phone: bool,
    /// Where the sound went for a wish: elsewhere, when the device did not open
    /// or the system insists. Forgotten when the devices change.
    heard: Option<(Wish, DeviceId)>,
}

impl Stay {
    /// The device this stay is heard on, when it is not the saved one.
    pub(super) fn wish(&self) -> Option<&Wish> {
        let chosen = self.chosen.as_ref().map(|chosen| &chosen.wish);
        let speaker = self.loud.as_ref().map(|loud| &loud.speaker);
        speaker.or(chosen)
    }

    /// Whether the devices are those of a phone.
    pub(super) const fn is_on_a_phone(&self) -> bool {
        self.is_on_a_phone
    }

    /// The user is on the way into a room by this press, or is not any more.
    fn on_the_way(&mut self, way: Option<Press>) {
        self.way = way;
        if way.is_none() {
            self.settle_the_choice(None);
        }
    }

    /// The user is in a room, where `press` led.
    fn entered(&mut self, room: Room, press: Press) {
        if self.room != Some(room) {
            self.room = Some(room);
            self.loud = None;
            let is_for_it = |chosen: &mut Chosen| chosen.on_the_way == Some(press);
            self.chosen = self.chosen.take_if(is_for_it);
            // The camera of the room before is live still on the way from one
            // room of a session to the next, and says nothing of this one.
            if self.chosen.is_none() && self.films_in(room) {
                self.begins(LoudFor::Camera);
            }
        }
        self.settle_the_choice(Some(press));
    }

    /// A choice that was made on the way is one of the room the user is in
    /// now: `press` led there, or no press leads anywhere. Without a room it
    /// was for nothing.
    fn settle_the_choice(&mut self, press: Option<Press>) {
        if self.room.is_none() {
            self.chosen = None;
        } else if let Some(chosen) = &mut self.chosen
            && (press.is_none() || chosen.on_the_way == press)
        {
            chosen.on_the_way = None;
        }
    }

    /// A session is in no room any more.
    fn left(&mut self, session: SessionId) {
        if self.room.is_some_and(|(of, _)| of == session) {
            self.room = None;
            self.loud = None;
            self.chosen.take_if(|chosen| chosen.on_the_way.is_none());
        }
    }

    /// The user chose a device, here or in a view of the system. One that is
    /// gone by now is none: the window showed it a moment longer.
    pub(super) fn choose(&mut self, device: DeviceId) {
        let has_a_room = self.room.is_some() || self.way.is_some();
        if !has_a_room || !self.list.contains(&device) {
            return;
        }
        self.loud = None;
        self.chosen = Some(Chosen {
            wish: Wish::Device(device),
            on_the_way: self.way,
        });
    }

    /// Something began that the phone is held in front of the face for.
    pub(super) fn begins(&mut self, reason: LoudFor) {
        if let Some(loud) = &mut self.loud {
            loud.reasons.insert(reason);
            return;
        }
        let of_kind = |kind| {
            self.list
                .devices
                .iter()
                .find(|known| known.kind == Some(kind))
        };
        if self.room.is_some()
            && self.is_at_the_ear()
            && let Some(speaker) = of_kind(CallDeviceKind::Speaker)
        {
            self.loud = Some(Loud {
                speaker: Wish::Device(speaker.id.clone()),
                reasons: BTreeSet::from([reason]),
            });
        }
    }

    /// It is over.
    fn ends(&mut self, reason: LoudFor) {
        self.loud.take_if(|loud| {
            loud.reasons.remove(&reason);
            loud.reasons.is_empty()
        });
    }

    /// The camera of the user went live in this room of a session, or is live
    /// in none of it any more. One in a room they are leaving says nothing of
    /// the room they are in.
    fn own_camera(&mut self, session: SessionId, room: Option<u64>) {
        let before = self.cameras.remove(&session);
        self.cameras.extend(room.map(|room| (session, room)));
        let is_here = |room: Option<u64>| {
            let room = room.map(|room| (session, room));
            room.is_some() && room == self.room
        };
        if is_here(room) {
            self.begins(LoudFor::Camera);
        } else if is_here(before) {
            self.ends(LoudFor::Camera);
        }
    }

    /// Whether the camera of the user is live in this room.
    fn films_in(&self, (session, room): Room) -> bool {
        self.cameras.get(&session) == Some(&room)
    }

    /// The sound that was sent where `wish` says goes to this device.
    pub(super) fn is_heard(&mut self, wish: Wish, device: DeviceId) {
        self.heard = Some((wish, device));
    }

    /// Whether the room is heard at the ear, or is about to be: what was heard
    /// for an earlier wish says nothing of this one.
    fn is_at_the_ear(&self) -> bool {
        let wish = self.wish().unwrap_or(&Wish::Default);
        let heard = self.heard.as_ref().filter(|(sent, _)| sent == wish);
        let device = match (heard, wish) {
            (Some((_, device)), _) | (None, Wish::Device(device)) => Some(device),
            (None, Wish::Default | Wish::Named(_)) => self.list.default.as_ref(),
        };
        device
            .and_then(|id| self.list.devices.iter().find(|known| known.id == *id))
            .is_some_and(|device| device.kind == Some(CallDeviceKind::Earpiece))
    }

    /// The devices were listed.
    pub(super) fn listed(&mut self, list: &DeviceList) {
        if self.list == *list {
            return;
        }
        self.heard = None;
        self.is_on_a_phone |= list.devices.iter().any(|device| device.kind.is_some());
        let is_new = |device: &DeviceInfo| !self.list.contains(&device.id);
        let is_headset = |device: &DeviceInfo| device.kind.is_some_and(CallDeviceKind::is_headset);
        let a_headset_came = list
            .devices
            .iter()
            .any(|device| is_headset(device) && is_new(device));
        let is_gone = |wish: &Wish| matches!(wish, Wish::Device(id) if !list.contains(id));
        self.chosen
            .take_if(|chosen| a_headset_came || is_gone(&chosen.wish));
        self.loud
            .take_if(|loud| a_headset_came || is_gone(&loud.speaker));
        self.list.clone_from(list);
    }
}

impl AudioService {
    /// Something happened to the stay. The audio thread is woken when the
    /// room is to be heard elsewhere for it.
    pub(super) fn tell_the_stay(&self, happened: impl FnOnce(&mut Stay)) {
        let moves = {
            let stay = &mut lock(&self.inner.wanted).stay;
            let before = stay.wish().cloned();
            happened(stay);
            stay.wish() != before.as_ref()
        };
        if moves {
            self.wake();
        }
    }

    /// The user is on the way into a voice room by this press, or is not.
    pub(crate) fn on_the_way(&self, way: Option<Press>) {
        self.tell_the_stay(|stay| stay.on_the_way(way));
    }

    /// The user is in a voice room, where `press` led.
    pub(crate) fn entered(&self, room: Room, press: Press) {
        self.tell_the_stay(|stay| stay.entered(room, press));
    }

    /// A session is in no voice room any more.
    pub(crate) fn left(&self, session: SessionId) {
        self.tell_the_stay(|stay| stay.left(session));
    }

    /// The camera of the user is live in this room of a session, or in none of
    /// it any more. Said when it changes; another camera in its place is no
    /// change.
    pub(crate) fn own_camera(&self, session: SessionId, room: Option<u64>) {
        self.tell_the_stay(|stay| stay.own_camera(session, room));
    }
}

impl AudioControl {
    /// Hears the voice room the user is in, or on the way into, on this device
    /// of the list, for this stay: the next room begins with the default
    /// again. Nothing is saved, and the devices of the settings stay as they
    /// are; a phone has none that is asked for. A headset that is connected
    /// later takes the sound, and a device that goes leaves it to the default.
    /// Outside a voice room this does nothing. For a phone, whose system says
    /// what each device is ([`DeviceInfo::kind`]).
    pub fn hear_the_room_on(&self, device: DeviceId) {
        let audio = &self.engine.audio;
        audio.tell_the_stay(|stay| stay.choose(device));
    }

    /// The user opened a stream to watch it, or went from one to another. With
    /// the sound at the ear of a phone the room is heard on the loudspeaker
    /// until [`AudioControl::closed_the_stream`]: the phone is looked at now. A
    /// stream that came back by itself was not opened. The user's own camera
    /// does the same, and the engine knows of it without being told.
    pub fn opened_a_stream(&self) {
        self.engine
            .audio
            .tell_the_stay(|stay| stay.begins(LoudFor::Stream));
    }

    /// The user left the stream, or it ended, and no other took its place.
    pub fn closed_the_stream(&self) {
        self.engine
            .audio
            .tell_the_stay(|stay| stay.ends(LoudFor::Stream));
    }
}

#[cfg(test)]
mod tests;
