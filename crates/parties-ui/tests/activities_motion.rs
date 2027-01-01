//! How the lines of the activities in the list of channels come and go.

mod common;

use common::{Harness, close};
use lurq::layout::quad::QuadContent;
use parties_ui::{
    fixtures::{Pictures, activities::glass_activities},
    model::{RoomId, ShellState},
};

fn rooms() -> ShellState {
    glass_activities(&Pictures::none())
}

/// A7: it leaves as a member does, and with less motion at once.
#[test]
fn a_line_that_ends_gives_its_place_back() {
    let mut gone = rooms();
    gone.activities.rooms[0].lines.remove(1);
    let mut still = Harness::with(rooms());
    let before = still.bounds("room-2").1;
    still.model.apply(gone.clone());
    still.pass();
    let after = still.bounds("room-2").1;
    assert!(close(before - after, 28.0) || before - after > 28.0);

    let mut moving = Harness::moving(rooms());
    assert_eq!(moving.bounds("room-2").1, before);
    moving.model.apply(gone);
    moving.pass();
    moving.advance(240);
    let inside = moving.bounds("room-2").1;
    assert!(
        inside < before && inside > after,
        "{after} {inside} {before}"
    );
    moving.settle();
    assert_eq!(moving.bounds("room-2").1, after);
    assert!(!moving.tree.has_active_timeline());

    // The last one of a channel leaves in the same way.
    let mut last = rooms();
    last.activities.rooms.pop();
    let mut moving = Harness::moving(rooms());
    let before = moving.bounds("room-3").1;
    moving.model.apply(last);
    moving.pass();
    moving.advance(240);
    let inside = moving.bounds("room-3").1;
    assert!(inside < before, "{inside} {before}");
    moving.settle();
    assert!(moving.bounds("room-3").1 < inside);
}

/// One that comes while the list is on show comes in as a message does; what
/// the window opens with is there, and with less motion it is there at once.
#[test]
fn a_line_that_comes_rises_into_its_place() {
    let height = |shell: &mut Harness| {
        let quads = shell.quads();
        let line = quads.iter().find(|quad| {
            matches!(&quad.content, QuadContent::Text { text, .. } if text == "Round 3 of 5")
        });
        line.expect("it is drawn").y
    };
    let mut before = rooms();
    before.activities.rooms.pop();
    let mut still = Harness::with(before.clone());
    still.model.apply(rooms());
    still.pass();
    let place = height(&mut still);

    // A channel that comes to the list, as with another party, has its own.
    let mut elsewhere = before.clone();
    elsewhere.voice_rooms[1].id = RoomId(99);
    let mut shows = Harness::moving(elsewhere);
    shows.model.apply(rooms());
    shows.pass();
    shows.advance(60);
    assert!(close(height(&mut shows), place), "it was there");

    let mut moving = Harness::moving(before);
    moving.model.apply(rooms());
    moving.pass();
    moving.advance(60);
    assert!(height(&mut moving) > place + 0.5);
    // What the plugin says meanwhile does not stop it.
    let mut says = rooms();
    says.activities.rooms[1].lines[0].can_end = false;
    moving.model.apply(says);
    moving.pass();
    assert!(moving.tree.has_active_timeline());
    moving.settle();
    assert!(close(height(&mut moving), place));
    assert!(!moving.tree.has_active_timeline());
}
