//! Where a phone hears the voice room the user is in: what the user chose for
//! this stay, and what a stream they opened does to it.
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
//! | The user opens a stream, and the sound is at the ear | The loudspeaker, until the stream is closed or the user chooses |
//!
//! Without a stay, and for whoever chose nothing in it, the default holds. A
//! phone has no saved output device, and one that is saved is not asked for
//! there ([`Stay::is_on_a_phone`]). A computer says of no device what it is for
//! a call, so there nothing of this ever happens by itself, and the saved
//! device of the settings holds.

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

/// See the module documentation.
#[derive(Clone, Debug, Default)]
pub(crate) struct Stay {
    /// The room the user is in.
    room: Option<Room>,
    /// The press of a user who is on the way into a room.
    way: Option<Press>,
    chosen: Option<Chosen>,
    /// The loudspeaker, while a stream the user opened has it in place of the
    /// ear.
    for_a_stream: Option<Wish>,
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
        self.for_a_stream.as_ref().or(chosen)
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
            self.for_a_stream = None;
            let is_for_it = |chosen: &mut Chosen| chosen.on_the_way == Some(press);
            self.chosen = self.chosen.take_if(is_for_it);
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
            self.for_a_stream = None;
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
        self.for_a_stream = None;
        self.chosen = Some(Chosen {
            wish: Wish::Device(device),
            on_the_way: self.way,
        });
    }

    /// The user opened a stream, or another one.
    pub(super) fn opened_a_stream(&mut self) {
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
            self.for_a_stream = Some(Wish::Device(speaker.id.clone()));
        }
    }

    /// The stream was left, or ended.
    fn closed_the_stream(&mut self) {
        self.for_a_stream = None;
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
        self.for_a_stream
            .take_if(|speaker| a_headset_came || is_gone(speaker));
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
    /// stream that came back by itself was not opened.
    pub fn opened_a_stream(&self) {
        self.engine.audio.tell_the_stay(Stay::opened_a_stream);
    }

    /// The user left the stream, or it ended, and no other took its place.
    pub fn closed_the_stream(&self) {
        self.engine.audio.tell_the_stay(Stay::closed_the_stream);
    }
}

#[cfg(test)]
mod tests;
