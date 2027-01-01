//! Members who are on a page before and after a change, but on other nodes: none
//! of them goes blank, becomes letters or is decoded again, in no frame between.

mod common;

use std::{ops::Range, time::Instant};

use common::page::{AT_MOST, PageHarness, wait_for};
use lurq::layout::quad::QuadContent;
use parties_plugin_api::page::TextRole;
use parties_ui::{
    components::plugin_page::PagePerson,
    fixtures::plugin_pages::{
        Thing,
        many::{crowd, seated},
    },
};

/// More than are drawn in one turn.
const MANY: u32 = 200;
/// What one takes that is drawn 20 pixels wide.
const ONE: usize = 48 * 48 * 4;
/// The largest pictures that have room together.
const FIT: u32 = 455;

/// The members whose pictures the window draws, in their order. The files are no
/// larger than they are drawn, and in each test of another size: what the toolkit
/// has decoded is for all of the process.
fn members(harness: &mut PageHarness) -> Vec<u32> {
    let quads = harness.quads();
    let members = quads.iter().filter_map(|quad| match &quad.content {
        // The first pixel has the number of the member.
        QuadContent::Image { data, .. } => match data.data()[..3] {
            [high, middle, low] => Some(u32::from_be_bytes([0, high, middle, low])),
            _ => None,
        },
        _ => None,
    });
    members.collect()
}

fn sorted(mut members: Vec<u32>) -> Vec<u32> {
    members.sort_unstable();
    members
}

/// As many frames as the page can need for the change, the one in which it is
/// drawn first among them.
fn frames(harness: &mut PageHarness, mut each: impl FnMut(&mut PageHarness)) {
    let clock = harness.clock();
    for _ in 0..8 {
        harness.tree.pass_headless(&mut harness.app);
        each(harness);
        harness.tree.tick_timers_at(clock);
    }
}

/// A page on which all `people` have their pictures.
fn with_all(people: Vec<PagePerson>, size: f32) -> PageHarness {
    let count = people.len() as u32;
    let mut harness = PageHarness::new(Thing::row("before"));
    harness.board.set_people(people);
    harness.show_page(seated(count, size, 0));
    wait_for(&mut harness, "all pictures", |harness| {
        members(harness).len() as u32 == count.min(FIT)
    });
    assert_eq!(
        members(&mut harness),
        (1..=count.min(FIT)).collect::<Vec<_>>()
    );
    harness
}

/// Members on seats, each of which has a key.
fn sitting(seats: impl IntoIterator<Item = (String, u32)>, size: f32) -> Thing {
    let seats = seats.into_iter();
    let members = seats.map(|(seat, member)| Thing::avatar(seat, member.into(), size));
    Thing::stack("seats").holding(members)
}

/// Ways in which the same members sit otherwise: by the number of the way, where
/// they sat and how many they are.
const WAYS: Range<u32> = 0..5;

fn another_way(way: u32, count: u32, size: f32) -> Thing {
    let seats = (0..count).map(|seat| {
        let (key, member) = match way {
            // The first two change places.
            0 => (seat, [1, 0].get(seat as usize).map_or(seat, |one| *one)),
            // Everybody goes one further, and back.
            1 => (seat, (seat + count - 1) % count),
            2 => (seat, (seat + 1) % count),
            // The last seat is put before the others, with who sits on it.
            3 => ((seat + count - 1) % count, (seat + count - 1) % count),
            // The same order on other seats.
            _ => (seat + count, seat),
        };
        (format!("seat {key}"), member + 1)
    });
    sitting(seats, size)
}

#[test]
fn who_changes_seats_keeps_their_picture_in_every_frame() {
    for count in [6, MANY] {
        let mut harness = with_all(crowd(count, 48), 20.0);
        let all: Vec<_> = (1..=count).collect();
        for way in WAYS {
            harness.put(another_way(way, count, 20.0));
            frames(&mut harness, |harness| {
                assert_eq!(sorted(members(harness)), all, "{way} of {count}");
            });
        }
        assert_eq!(members(&mut harness), all);
        assert_eq!(harness.board.faces_decoded(), u64::from(count));
        assert_eq!(harness.board.face_bytes(), count as usize * ONE);
    }
}

#[test]
fn nor_does_who_waits_to_be_drawn_or_changes_pictures_with_another_one() {
    let mut harness = with_all(crowd(MANY, 47), 20.0);
    let all: Vec<_> = (1..=MANY).collect();
    // All of them speak, which is drawn some after the others, and meanwhile they
    // change seats.
    harness.board.set_speaking((1..=u64::from(MANY)).collect());
    harness.tree.pass_headless(&mut harness.app);
    harness.put(another_way(1, MANY, 20.0));
    frames(&mut harness, |harness| {
        assert_eq!(sorted(members(harness)), all);
    });
    // They stay on their seats, and each has the picture of the next one.
    let mut people = crowd(MANY, 47);
    let first = people[0].avatar.clone();
    for at in 1..people.len() {
        people[at - 1].avatar = people[at].avatar.clone();
    }
    people[MANY as usize - 1].avatar = first;
    harness.board.set_people(people);
    frames(&mut harness, |harness| {
        assert_eq!(sorted(members(harness)), all);
    });
    assert_eq!(members(&mut harness), all);
    assert_eq!(harness.board.faces_decoded(), u64::from(MANY));
}

#[test]
fn a_picture_that_counts_no_more_is_not_drawn_any_longer() {
    let mut harness = with_all(crowd(MANY, 44), 20.0);
    let mut people = crowd(MANY, 44);
    for person in &mut people {
        person.avatar.picture = None;
    }
    harness.board.set_people(people);
    harness.tree.pass_headless(&mut harness.app);
    assert_eq!(harness.board.face_bytes(), 0);
    assert_eq!(members(&mut harness), [0; 0]);
}

#[test]
fn nobody_who_waits_gets_the_room_of_one_who_changes_seats() {
    let count = FIT + 3;
    let mut harness = with_all(crowd(count, 8), 96.0);
    let all: Vec<_> = (1..=FIT).collect();
    for way in WAYS {
        harness.put(another_way(way, count, 96.0));
        frames(&mut harness, |harness| {
            assert_eq!(sorted(members(harness)), all, "{way}");
        });
    }
    assert_eq!(harness.board.faces_decoded(), u64::from(FIT));
}

#[test]
fn members_who_change_seats_with_every_page_have_their_pictures() {
    let mut harness = PageHarness::new(Thing::row("before"));
    harness.board.set_people(crowd(MANY, 46));
    let begun = Instant::now();
    let (mut drawn, mut pages, mut with_all) = (0, 0, 0);
    while with_all < 20 {
        assert!(begun.elapsed() < AT_MOST, "never: all pictures");
        pages += 1;
        harness.show_page(seated(MANY, 20.0, pages));
        let now = members(&mut harness).len() as u32;
        assert!(now >= drawn, "{now} after {drawn}");
        drawn = now;
        with_all += u32::from(drawn == MANY);
        // The pictures are decoded meanwhile.
        std::thread::yield_now();
    }
    assert_eq!(harness.board.faces_decoded(), u64::from(MANY));
}

#[test]
fn what_no_node_shows_any_more_is_not_held() {
    let mut harness = with_all(crowd(6, 45), 20.0);
    let decoded = harness.board.faces_decoded();
    assert_eq!((decoded, harness.board.face_bytes()), (6, 6 * ONE));
    // Half of them go while the others take their seats, and nobody looks any more
    // right after that.
    harness.put(sitting(
        (0..3).map(|seat| (format!("seat {seat}"), seat + 4)),
        20.0,
    ));
    harness.tree.pass_headless(&mut harness.app);
    harness.board.set_seen(false);
    assert_eq!(harness.board.face_bytes(), 3 * ONE);
    harness.pass();
    harness.board.set_seen(true);
    harness.pass();
    assert_eq!(members(&mut harness), [4, 5, 6]);

    // The same nodes are texts now, but for one.
    let texts = (0..2).map(|seat| Thing::line(format!("seat {seat}"), TextRole::Body, "Nobody"));
    let last = Thing::avatar("seat 2", 6, 20.0);
    harness.put(Thing::stack("seats").holding(texts.chain([last])));
    harness.tree.pass_headless(&mut harness.app);
    assert_eq!(harness.board.face_bytes(), ONE);
    harness.pass();
    assert_eq!(members(&mut harness), [6]);
    harness.show(Thing::line("seats", TextRole::Body, "Nobody"));
    assert_eq!(harness.board.face_bytes(), 0);
    assert_eq!(harness.board.faces_decoded(), decoded);
}
