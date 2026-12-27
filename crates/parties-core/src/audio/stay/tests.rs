//! Where a room is heard, line by line of the rule.

use super::*;
use crate::voice::microphone::Microphone;

const NIGHT: SessionId = SessionId(1);
const DAY: SessionId = SessionId(2);
const LOBBY: Room = (NIGHT, 10);
const WORKSHOP: Room = (NIGHT, 11);

const EAR: &str = "ear";
const SPEAKER: &str = "speaker";
const CABLE: &str = "cable";
const HEADSET: &str = "headset";

fn device(id: &str) -> DeviceInfo {
    let kind = match id {
        EAR => CallDeviceKind::Earpiece,
        SPEAKER => CallDeviceKind::Speaker,
        CABLE => CallDeviceKind::Wired,
        _ => CallDeviceKind::Bluetooth,
    };
    DeviceInfo::new(id, id).of_kind(kind)
}

/// The devices of a phone: its own two, and what is connected, which is the
/// default.
fn phone(connected: &[&str]) -> DeviceList {
    let of_its_own = [device(EAR), device(SPEAKER)];
    let connected_ones = connected.iter().map(|id| device(id));
    DeviceList {
        devices: of_its_own.into_iter().chain(connected_ones).collect(),
        default: Some(DeviceId::new(connected.last().copied().unwrap_or(EAR))),
    }
}

/// A user with a phone.
struct User {
    stay: Stay,
    microphone: Microphone,
}

impl User {
    fn new() -> Self {
        let mut stay = Stay::default();
        stay.listed(&phone(&[]));
        Self {
            stay,
            microphone: Microphone::default(),
        }
    }

    /// A user in the lobby.
    fn in_the_lobby() -> Self {
        let mut user = Self::new();
        let press = user.presses(NIGHT);
        user.is_let_into(LOBBY, press);
        user
    }

    fn presses(&mut self, session: SessionId) -> Press {
        let press = self.microphone.pressed(session, true);
        self.stay.on_the_way(self.microphone.way());
        press
    }

    /// What the engine says when a room lets the user in.
    fn is_let_into(&mut self, room: Room, press: Press) {
        assert!(self.microphone.joined(room.0, press));
        self.stay.entered(room, press);
        self.stay.on_the_way(self.microphone.way());
        self.is_answered(room.0, press);
    }

    /// The press led somewhere, or was refused.
    fn is_answered(&mut self, session: SessionId, press: Press) {
        self.microphone.settled(session, press);
        self.stay.on_the_way(self.microphone.way());
    }

    fn chooses(&mut self, id: &str) {
        self.stay.choose(DeviceId::new(id));
    }

    fn has_connected(&mut self, connected: &[&str]) {
        self.stay.listed(&phone(connected));
    }

    fn opens_a_stream(&mut self) {
        self.stay.opened_a_stream();
    }

    fn closes_the_stream(&mut self) {
        self.stay.closed_the_stream();
    }

    /// The system has the sound at `id`, wherever it was sent.
    fn is_really_heard_on(&mut self, id: &str) {
        let wish = self.stay.wish().unwrap_or(&Wish::Default).clone();
        self.stay.is_heard(wish, DeviceId::new(id));
    }

    /// The device the room is sent to.
    fn hears_on(&self) -> String {
        match self.stay.wish() {
            Some(Wish::Device(id)) => id.0.clone(),
            Some(other) => panic!("{other:?} is no device of the list"),
            None => (self.stay.list.default.clone()).map_or_else(String::new, |id| id.0),
        }
    }
}

#[test]
fn a_choice_holds_until_the_room_is_left() {
    let mut user = User::in_the_lobby();
    assert_eq!(user.hears_on(), EAR);
    user.chooses(SPEAKER);
    assert_eq!(user.hears_on(), SPEAKER);
    // Another session that is in no room is not the one the user is in.
    user.stay.left(DAY);
    assert_eq!(user.hears_on(), SPEAKER);

    user.stay.left(NIGHT);
    assert_eq!(user.stay.wish(), None);
    let press = user.presses(NIGHT);
    user.is_let_into(LOBBY, press);
    assert_eq!(user.hears_on(), EAR, "the next stay begins anew");
}

#[test]
fn a_choice_ends_with_the_way_into_another_room() {
    for (room, session) in [(WORKSHOP, NIGHT), ((DAY, 10), DAY)] {
        let mut user = User::in_the_lobby();
        user.chooses(SPEAKER);
        let press = user.presses(session);
        assert_eq!(user.hears_on(), SPEAKER, "still in the first one");
        user.is_let_into(room, press);
        assert_eq!(user.hears_on(), EAR, "{room:?}");
    }
}

#[test]
fn a_moderator_who_moves_the_user_ends_the_stay() {
    let mut user = User::in_the_lobby();
    let seat = user.presses(NIGHT);
    user.is_let_into(LOBBY, seat);
    user.chooses(SPEAKER);
    user.stay.entered(WORKSHOP, seat);
    assert_eq!(user.hears_on(), EAR);
}

#[test]
fn a_room_that_is_come_back_to_is_the_same_stay() {
    let mut user = User::new();
    let press = user.presses(NIGHT);
    user.is_let_into(LOBBY, press);
    user.chooses(SPEAKER);
    // The connection was lost and is there again: the session says once more
    // that it is in the room, by the press that led there.
    user.stay.entered(LOBBY, press);
    assert_eq!(user.hears_on(), SPEAKER);
}

#[test]
fn a_choice_on_the_way_is_for_the_room_the_way_leads_to() {
    let mut user = User::new();
    user.chooses(SPEAKER);
    assert_eq!(user.stay.wish(), None, "in no room, and on the way to none");

    let press = user.presses(NIGHT);
    user.chooses(SPEAKER);
    assert_eq!(user.hears_on(), SPEAKER);
    user.is_let_into(LOBBY, press);
    assert_eq!(user.hears_on(), SPEAKER);

    // On the way from one room to the next: the old one ends before the new
    // one lets the user in, or after it.
    for leaves_first in [true, false] {
        let mut user = User::in_the_lobby();
        let press = user.presses(DAY);
        user.chooses(SPEAKER);
        if leaves_first {
            user.stay.left(NIGHT);
        }
        user.is_let_into((DAY, 10), press);
        user.stay.left(NIGHT);
        assert_eq!(user.hears_on(), SPEAKER, "leaves first: {leaves_first}");
        user.stay.left(DAY);
        assert_eq!(user.stay.wish(), None);
    }
}

#[test]
fn a_way_that_leads_nowhere_leaves_the_choice_to_the_room_the_user_is_in() {
    let mut user = User::in_the_lobby();
    let press = user.presses(DAY);
    user.chooses(SPEAKER);
    user.is_answered(DAY, press);
    assert_eq!(user.hears_on(), SPEAKER, "refused, and still in the lobby");

    let mut user = User::new();
    let press = user.presses(DAY);
    user.chooses(SPEAKER);
    user.is_answered(DAY, press);
    assert_eq!(user.stay.wish(), None, "refused, and in no room");
}

#[test]
fn a_headset_that_is_connected_takes_the_sound() {
    for headset in [CABLE, HEADSET] {
        for chosen in [EAR, SPEAKER] {
            let mut user = User::in_the_lobby();
            user.chooses(chosen);
            user.has_connected(&[headset]);
            assert_eq!(user.hears_on(), headset);
            // Beside it either can be chosen, and holds: it is not new.
            user.chooses(chosen);
            user.has_connected(&[headset]);
            assert_eq!(user.hears_on(), chosen);
            // Until something is connected anew.
            let both = [CABLE, HEADSET];
            user.has_connected(&both);
            assert_eq!(user.hears_on(), HEADSET);
        }
    }
}

/// The window shows a list that is a moment old.
#[test]
fn a_device_that_is_gone_already_is_not_chosen() {
    let mut user = User::in_the_lobby();
    user.chooses(SPEAKER);
    user.chooses(HEADSET);
    assert_eq!(user.hears_on(), SPEAKER, "what holds goes on");
    let mut user = User::in_the_lobby();
    user.chooses(HEADSET);
    assert_eq!(user.stay.wish(), None);
    user.opens_a_stream();
    assert_eq!(user.hears_on(), SPEAKER);
}

#[test]
fn a_headset_that_goes_leaves_the_sound_at_the_ear() {
    let mut user = User::in_the_lobby();
    // Also when the loudspeaker was chosen before it came.
    user.chooses(SPEAKER);
    user.has_connected(&[HEADSET]);
    user.has_connected(&[]);
    assert_eq!(user.hears_on(), EAR);

    // And when the headset itself was chosen.
    user.has_connected(&[HEADSET]);
    user.chooses(EAR);
    user.chooses(HEADSET);
    user.has_connected(&[]);
    assert_eq!(user.hears_on(), EAR);

    // One that is not in use changes nothing by going.
    user.has_connected(&[HEADSET]);
    user.chooses(SPEAKER);
    user.has_connected(&[]);
    assert_eq!(user.hears_on(), SPEAKER);
}

/// Line 1 of what a stream does, and line 2 for a user who chose nothing.
#[test]
fn a_stream_that_is_opened_has_the_loudspeaker_until_it_is_closed() {
    let mut user = User::in_the_lobby();
    user.opens_a_stream();
    assert_eq!(user.hears_on(), SPEAKER);
    user.closes_the_stream();
    assert_eq!(user.hears_on(), EAR);

    for headset in [CABLE, HEADSET] {
        user.has_connected(&[headset]);
        user.opens_a_stream();
        assert_eq!(user.hears_on(), headset);
        user.closes_the_stream();
        assert_eq!(user.hears_on(), headset);
        user.has_connected(&[]);
    }
}

/// Line 1 speaks of where the sound is, and not of where it was sent.
#[test]
fn a_stream_leaves_the_ear_the_sound_is_really_at() {
    // The headset did not open, or the system takes the sound from it.
    for chosen in [None, Some(HEADSET)] {
        let mut user = User::in_the_lobby();
        user.has_connected(&[HEADSET]);
        chosen.into_iter().for_each(|id| user.chooses(id));
        user.is_really_heard_on(EAR);
        user.opens_a_stream();
        assert_eq!(user.hears_on(), SPEAKER, "{chosen:?}");
        user.closes_the_stream();
        assert_eq!(user.hears_on(), HEADSET, "where it was sent before");
    }

    // Sent to the ear, and the system keeps it in the headset.
    let mut user = User::in_the_lobby();
    user.has_connected(&[HEADSET]);
    user.chooses(EAR);
    user.is_really_heard_on(HEADSET);
    user.opens_a_stream();
    assert_eq!(user.hears_on(), EAR, "the headset is in use");

    // What was heard before another choice, or before the devices changed,
    // says nothing.
    user.chooses(HEADSET);
    user.is_really_heard_on(EAR);
    user.chooses(SPEAKER);
    user.chooses(HEADSET);
    user.has_connected(&[HEADSET, CABLE]);
    user.opens_a_stream();
    assert_eq!(user.hears_on(), CABLE);
}

/// Line 2: what the user chose by hand is theirs.
#[test]
fn a_loudspeaker_chosen_by_hand_stays_after_the_stream() {
    let mut before = User::in_the_lobby();
    before.chooses(SPEAKER);
    before.opens_a_stream();
    before.closes_the_stream();
    assert_eq!(before.hears_on(), SPEAKER);

    let mut meanwhile = User::in_the_lobby();
    meanwhile.opens_a_stream();
    meanwhile.chooses(SPEAKER);
    meanwhile.closes_the_stream();
    assert_eq!(meanwhile.hears_on(), SPEAKER);
}

/// Line 2: "Phone" holds for the stream it was chosen in, and keeps no other
/// from the loudspeaker.
#[test]
fn an_ear_chosen_by_hand_holds_until_the_next_stream_is_opened() {
    let mut user = User::in_the_lobby();
    user.chooses(EAR);
    user.opens_a_stream();
    assert_eq!(user.hears_on(), SPEAKER, "chosen before the stream");
    user.chooses(EAR);
    assert_eq!(user.hears_on(), EAR, "chosen while watching");
    user.opens_a_stream();
    assert_eq!(user.hears_on(), SPEAKER, "the next opening");
    user.closes_the_stream();
    assert_eq!(user.hears_on(), EAR);

    // Beside a headset, too: the ear is in use.
    user.has_connected(&[HEADSET]);
    user.chooses(EAR);
    user.opens_a_stream();
    assert_eq!(user.hears_on(), SPEAKER);
    user.closes_the_stream();
    assert_eq!(user.hears_on(), EAR);
}

/// Line 3.
#[test]
fn from_one_stream_to_another_the_way_back_is_still_the_ear() {
    let mut user = User::in_the_lobby();
    user.opens_a_stream();
    user.opens_a_stream();
    assert_eq!(user.hears_on(), SPEAKER);
    user.closes_the_stream();
    assert_eq!(user.hears_on(), EAR);
}

/// Line 5.
#[test]
fn a_headset_connected_while_watching_takes_the_sound_for_good() {
    let mut user = User::in_the_lobby();
    user.opens_a_stream();
    user.has_connected(&[HEADSET]);
    assert_eq!(user.hears_on(), HEADSET);
    user.has_connected(&[]);
    assert_eq!(user.hears_on(), EAR, "not loud by itself");
    user.opens_a_stream();
    assert_eq!(user.hears_on(), SPEAKER, "the next opening");
}

/// Line 6: nothing was opened, and nothing ended.
#[test]
fn a_connection_that_comes_back_leaves_a_stream_its_loudspeaker() {
    let mut user = User::new();
    let press = user.presses(NIGHT);
    user.is_let_into(LOBBY, press);
    user.opens_a_stream();
    user.stay.entered(LOBBY, press);
    assert_eq!(user.hears_on(), SPEAKER);
    // Chosen while watching, the ear stays as well.
    user.chooses(EAR);
    user.stay.entered(LOBBY, press);
    assert_eq!(user.hears_on(), EAR);
}

#[test]
fn a_stream_takes_the_loudspeaker_into_no_other_stay() {
    let mut user = User::in_the_lobby();
    user.opens_a_stream();
    let press = user.presses(NIGHT);
    user.is_let_into(WORKSHOP, press);
    assert_eq!(user.hears_on(), EAR);
    user.opens_a_stream();
    user.stay.left(NIGHT);
    assert_eq!(user.stay.wish(), None);
    user.opens_a_stream();
    assert_eq!(user.stay.wish(), None, "in no room there is none to open");
}

/// Line 8: a computer says of no device what it is.
#[test]
fn a_computer_hears_everything_where_its_settings_say() {
    let speakers = DeviceInfo::new(SPEAKER, "Speakers");
    let mut list = DeviceList {
        default: Some(speakers.id.clone()),
        devices: vec![speakers],
    };
    let mut user = User::in_the_lobby();
    user.stay.listed(&list);
    user.opens_a_stream();
    assert_eq!(user.stay.wish(), None);
    list.devices.push(DeviceInfo::new(HEADSET, "Headset"));
    list.default = Some(DeviceId::new(HEADSET));
    user.stay.listed(&list);
    assert_eq!(user.stay.wish(), None);
    user.closes_the_stream();
    assert_eq!(user.stay.wish(), None);
}
