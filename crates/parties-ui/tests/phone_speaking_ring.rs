//! What lights somebody up who speaks: the ring around their picture, which is
//! drawn outside of it, and the border of their tile. Nothing they are in may
//! cut them off.

mod common;

use std::{collections::BTreeSet, thread};

use common::{
    looks::{SIZES, ids, safe_area},
    people::{card, list, party_of},
    phone::{KEYBOARD, Phone, SAFE},
    room::{quiet, room, shared},
};
use lurq::{
    app::window::SafeAreaInsets,
    layout::quad::{ClipRect, Quad, RoundedClip},
};
use parties_ui::{
    model::{MemberActions, ProfileCard, RoomActivity, ShellState, UserId},
    theme::Tokens,
};

/// Whom these tests open the sheet of.
const SPEAKER: UserId = UserId(2);

/// The rings painted in the element `id`, `width` wide around a picture of
/// `side`.
fn rings(phone: &mut Phone, id: &str, side: f32, width: f32) -> Vec<Quad> {
    let accent = Tokens::for_light(phone.window.model.light()).accent;
    let outer = side + 2.0 * width;
    // Those that hang over the element count too.
    let (x, y, wide, high) = if phone.exists("sheet") {
        phone.in_sheet(id)
    } else {
        phone.bounds(id)
    };
    let is_there = |quad: &Quad| {
        let middle = (quad.x + outer / 2.0, quad.y + outer / 2.0);
        (x..x + wide).contains(&middle.0) && (y..y + high).contains(&middle.1)
    };
    let mut quads = phone.window.tree.painted_quads();
    quads.retain(|quad| {
        let line = quad.border.and_then(|border| border.top);
        (quad.width, quad.height) == (outer, outer)
            && line.is_some_and(|line| line.color == accent && line.width == width)
            && is_there(quad)
    });
    quads
}

/// Whether `clip` leaves the point `at`.
fn leaves(clip: &ClipRect, at: (f32, f32)) -> bool {
    let is_in = |(x, y, width, height): (f32, f32, f32, f32)| {
        let to_side = (at.0 - x).min(x + width - at.0);
        let to_end = (at.1 - y).min(y + height - at.1);
        to_side >= -0.01 && to_end >= -0.01
    };
    let is_in_corners = |clip: &RoundedClip| {
        let (left, top) = (at.0 - clip.x, at.1 - clip.y);
        let (right, bottom) = (clip.width - left, clip.height - top);
        let radius = clip.radius;
        let corners = [
            (radius.top_left, left, top),
            (radius.top_right, right, top),
            (radius.bottom_left, left, bottom),
            (radius.bottom_right, right, bottom),
        ];
        is_in((clip.x, clip.y, clip.width, clip.height))
            && corners.into_iter().all(|(radius, across, down)| {
                across >= radius
                    || down >= radius
                    || (radius - across).hypot(radius - down) <= radius + 0.01
            })
    };
    !clip.active
        || is_in((clip.x, clip.y, clip.width, clip.height))
            && clip.rounded.iter().flatten().all(is_in_corners)
}

/// Looks at the line around `quad`: all the way round, it is in every clip.
fn is_uncut(quad: &Quad, what: &str) {
    let most = quad.width.min(quad.height) / 2.0;
    let radius = quad.border_radius.map_or(0.0, |radius| radius.top_left);
    let radius = radius.min(most);
    // From the side the point is on, over the middle of that corner.
    let along = |start: f32, length: f32, part: f32| {
        let middle = if part < 0.0 { radius } else { length - radius };
        start + middle + part * radius
    };
    for step in 0..64_u8 {
        let (sine, cosine) = (f32::from(step) * core::f32::consts::TAU / 64.0).sin_cos();
        let at = (
            along(quad.x, quad.width, cosine),
            along(quad.y, quad.height, sine),
        );
        let clip = &quad.clip;
        assert!(
            leaves(clip, at),
            "{what}: the line at {}, {}, {} x {} is cut at {at:?} by {}, {}, {} x {}",
            quad.x,
            quad.y,
            quad.width,
            quad.height,
            clip.x,
            clip.y,
            clip.width,
            clip.height
        );
    }
}

/// Looks at the one ring in `id`.
fn is_whole(phone: &mut Phone, id: &str, (side, width): (f32, f32), what: &str) {
    let rings = rings(phone, id, side, width);
    assert_eq!(rings.len(), 1, "{what}: the ring in {id}");
    is_uncut(&rings[0], &format!("{what}: {id}"));
}

/// Looks at the lit border of the tile `id`.
fn is_lit_whole(phone: &mut Phone, id: &str, what: &str) {
    let lit = Tokens::for_light(phone.window.model.light())
        .block_lit
        .border;
    let bounds = phone.bounds(id);
    let mut quads = phone.window.tree.painted_quads();
    quads.retain(|quad| {
        let line = quad.border.and_then(|border| border.top);
        (quad.x, quad.y, quad.width, quad.height) == bounds
            && line.is_some_and(|line| line.color == lit)
    });
    assert_eq!(quads.len(), 1, "{what}: the border of {id}");
    is_uncut(&quads[0], &format!("{what}: {id}"));
}

fn speaks(state: &mut ShellState, speaking: bool) {
    let mut people = state
        .members
        .groups
        .iter_mut()
        .flat_map(|group| &mut group.members);
    let speaker = people.find(|member| member.user == SPEAKER);
    speaker.expect("they are in the list").speaking = speaking;
}

/// A window these tests look in.
#[derive(Clone, Copy, Debug)]
struct Window {
    size: (u32, u32),
    safe: SafeAreaInsets,
    /// How much larger the person wants every text.
    text: f32,
}

impl Window {
    /// Every size as the other tests have it, and the smallest of each kind
    /// with the largest texts.
    fn all() -> impl Iterator<Item = Self> {
        let usual = SIZES.into_iter().map(|size| (size, 1.0));
        let large = [SIZES[0], SIZES[4]].map(|size| (size, 2.0));
        usual.chain(large).map(|(size, text)| Self {
            size,
            safe: safe_area(size),
            text,
        })
    }

    /// The same window on a device that asks for nothing at the lower edge,
    /// on one with a line there and on one with three buttons.
    fn edges(self) -> impl Iterator<Item = Self> {
        [0.0, 14.0, self.safe.bottom, 48.0]
            .into_iter()
            .map(move |bottom| {
                let safe = SafeAreaInsets {
                    bottom,
                    ..self.safe
                };
                Self { safe, ..self }
            })
    }

    fn open(self, state: ShellState, press: &[&str]) -> Phone {
        let mut phone = Phone::sized(state, self.size, self.safe);
        phone.window.app.theme().set_text_scale(self.text);
        phone.settle();
        for id in press {
            phone.press(id);
        }
        phone
    }
}

/// Goes through `area` from its top to its end and `looks` at every one of
/// `rows` where it is seen whole. All of them are at some place.
fn go_through(
    phone: &mut Phone,
    area: &str,
    rows: &[String],
    what: &str,
    looks: impl Fn(&mut Phone, &str),
) {
    let (x, y, width, height) = phone.bounds(area);
    let mut seen = BTreeSet::new();
    let mut before = Vec::new();
    loop {
        let mut now = Vec::new();
        for row in rows {
            if !phone.exists(row) {
                continue;
            }
            let bounds = phone.bounds(row);
            now.push((row, bounds));
            if bounds.1 >= y && bounds.1 + bounds.3 <= y + height {
                looks(phone, row);
                seen.insert(row);
            }
        }
        if now == before {
            break;
        }
        before = now;
        // The people of a low room are at its right side.
        phone.scroll((x + width * 0.75, y + height / 2.0), height / 3.0);
    }
    assert_eq!(seen.len(), rows.len(), "{what}: only {seen:?} in {area}");
}

/// The cards with nothing under the head, with a row under it, and with all of
/// them.
fn cards() -> [(&'static str, ProfileCard); 4] {
    let own = ProfileCard {
        is_self: true,
        ..card(SPEAKER.0)
    };
    let with_key = ProfileCard {
        fingerprint: "a1b2 c3d4 e5f6 a7b8 c9d0 e1f2 a3b4 c5d6".to_owned(),
        ..own.clone()
    };
    let none = MemberActions {
        mute: false,
        kick: false,
        ..MemberActions::ALL
    };
    let plain = ProfileCard {
        actions: none,
        ..card(SPEAKER.0)
    };
    [
        ("own", own),
        ("own with a key", with_key),
        ("without moderation", plain),
        ("all", card(SPEAKER.0)),
    ]
}

/// The ring comes into a sheet that is up, and nothing makes room for it then.
fn look_in_the_sheet(window: Window) {
    let mut phone = window.open(party_of(list(1..=3, [])), &["phone-open-members"]);
    for (name, card) in cards() {
        let mut parts = vec!["sheet", "phone-member-name", "phone-member-status"];
        if !card.is_self {
            parts.extend(["phone-member-volume", "phone-member-mute"]);
        }
        phone.change(|state| state.profile_card = Some(card));
        let places = |phone: &mut Phone| -> Vec<_> {
            parts.iter().map(|part| phone.in_sheet(part)).collect()
        };
        let before = places(&mut phone);
        phone.change(|state| speaks(state, true));
        let what = format!("{window:?}, the card {name}");
        is_whole(&mut phone, "phone-member", (72.0, 3.0), &what);
        assert_eq!(places(&mut phone), before, "{what}");
        phone.change(|state| {
            speaks(state, false);
            state.profile_card = None;
        });
    }
}

fn look_in_the_members(window: Window) {
    for count in [1, 8] {
        let mut state = party_of(list(1..=count, []));
        let mut rows = Vec::new();
        for member in &mut state.members.groups[0].members {
            member.speaking = true;
            rows.push(format!("phone-member-{}", member.user.0));
        }
        let mut phone = window.open(state, &["phone-open-members"]);
        let what = format!("{window:?}, {count} members");
        go_through(
            &mut phone,
            "phone-member-list",
            &rows,
            &what,
            |phone, row| is_whole(phone, row, (40.0, 2.0), &what),
        );
    }
}

/// Everybody in every room speaks. The rows or tiles of them, which begin with
/// `start`.
fn all_speak(state: &mut ShellState, start: &str) -> Vec<String> {
    let rooms = state.voice_rooms.iter_mut();
    rooms
        .flat_map(|room| &mut room.members)
        .map(|person| {
            person.activity = RoomActivity::Speaking;
            format!("{start}{}", person.user.0)
        })
        .collect()
}

/// The room of the user with nobody else, and nothing else in the party.
fn alone() -> ShellState {
    let mut state = quiet();
    let me = state.me.user;
    let mut own = room(&mut state).clone();
    own.members.retain(|person| person.user == me);
    state.voice_rooms = vec![own];
    state.text_channels.clear();
    state
}

/// The people of the rooms on the page of the party, and under it the strip
/// with the picture of the user.
fn look_in_the_party(window: Window) {
    // The last thing on the page is somebody in a room the user is not in.
    let mut ends_with_a_person = alone();
    ends_with_a_person.me.room = None;
    let states = [
        ("full", quiet()),
        ("alone", alone()),
        ("outside", ends_with_a_person),
    ];
    for (name, mut state) in states {
        let rows = all_speak(&mut state, "phone-person-");
        let is_in_a_room = state.me.room.is_some();
        let mut phone = window.open(state, &["phone-tab-parties", "phone-party-1"]);
        let what = format!("{window:?}, {name}");
        go_through(&mut phone, "phone-rooms", &rows, &what, |phone, row| {
            is_whole(phone, row, (28.0, 2.0), &what);
        });
        // Beside the tabs the strip has no room for the picture.
        if is_in_a_room && window.size.0 < window.size.1 {
            is_whole(&mut phone, "phone-voice-strip", (36.0, 2.0), &what);
        }
    }
}

/// The tiles of the page of the room have no ring: their border is lit.
fn look_in_the_room(window: Window) {
    for (name, mut state) in [("quiet", quiet()), ("shared", shared()), ("alone", alone())] {
        all_speak(&mut state, "phone-tile-");
        let mut phone = window.open(state, &["phone-tab-room"]);
        let mut tiles = ids(&phone, "phone-tile-");
        tiles.retain(|id| !id.ends_with("-name") && !id.ends_with("-chip"));
        assert!(!tiles.is_empty());
        let what = format!("{window:?}, {name}");
        go_through(&mut phone, "phone-content", &tiles, &what, |phone, tile| {
            is_lit_whole(phone, tile, &what);
        });
    }
}

#[test]
fn who_speaks_is_lit_whole_wherever_they_are_seen() {
    let look = |window: Window| {
        window.edges().for_each(look_in_the_sheet);
        look_in_the_members(window);
        look_in_the_party(window);
        look_in_the_room(window);
    };
    // One after another they take a minute.
    thread::scope(|scope| {
        for window in Window::all() {
            scope.spawn(move || look(window));
        }
    });
}

/// The sheet comes up over the keyboard of the search, with all its motion, and
/// the keyboard goes.
#[test]
fn the_ring_is_whole_in_a_sheet_that_the_keyboard_leaves() {
    let (_, own) = cards()[0].clone();
    let mut state = party_of(list(1..=3, []));
    speaks(&mut state, true);
    let mut phone = Phone::new(state);
    phone.press("phone-open-members");
    phone.with_motion();
    phone.safe_area(KEYBOARD);
    phone.change(|state| state.profile_card = Some(own));
    is_whole(&mut phone, "phone-member", (72.0, 3.0), "over the keyboard");
    phone.safe_area(SAFE);
    is_whole(&mut phone, "phone-member", (72.0, 3.0), "without it");
}
