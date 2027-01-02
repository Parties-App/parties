//! The bell without Parties.

use parties_plugin::testing::{TestPage, TestParty, TestRoom, TestServer};

use crate::page::Page;
use crate::server::{SWINGS_MS, Server};
use crate::{Bell, Ring};

#[test]
fn everybody_sees_who_rang_and_it_rings_again_when_it_is_still() {
    let mut room = TestRoom::<Server, Page>::new(TestParty::new());
    let (olena, frost) = (room.open(1), room.open(2));
    assert!(room.page(frost).shows("silent"));

    room.at(olena, |page| page.press("ring"));
    for page in [olena, frost] {
        assert!(room.page(page).shows("rang(who: 1, count: 1)"));
        assert!(room.page(page).shows("swings"));
    }

    room.pass(SWINGS_MS);
    assert!(!room.page(frost).shows("swings"));
    room.at(frost, |page| page.press("ring"));
    assert!(room.page(olena).shows("rang(who: 2, count: 2)"));
}

/// The button is off then, and a client of somebody's own may send it still.
#[test]
fn a_bell_that_swings_is_not_rung() {
    let mut server = TestServer::<Server>::new(TestParty::new());
    let activity = server.start_activity(1, 1).expect("an activity");
    let page = server.open(activity, 1);
    server.say(page, &Ring);
    server.pass(SWINGS_MS - 1);
    server.say(page, &Ring);
    server.pass(1);
    server.say(page, &Ring);
    let rung: Vec<u64> = server.told(page).iter().map(|bell| bell.rung).collect();
    assert_eq!(rung, [0, 1, 1, 2]);
}

#[test]
fn the_count_outlives_the_server_and_a_bell_that_swung_hangs_still() {
    let mut room = TestRoom::<Server, Page>::new(TestParty::new());
    let olena = room.open(1);
    room.at(olena, |page| page.press("ring"));
    let olena = room.restart()[&olena];
    assert!(room.page(olena).shows("rang(who: 1, count: 1)"));
    room.at(olena, |page| page.press("ring"));
    assert!(room.page(olena).shows("rang(who: 1, count: 2)"));
}

#[test]
fn the_bell_moves_to_the_other_side() {
    let mut page = TestPage::<Page>::new(1);
    let mut side = |rung| {
        page.hear(&Bell {
            rung,
            ..Bell::default()
        });
        let bell = page.nodes().iter().find_map(|node| node.style.place);
        bell.expect("it hangs in a scene").x
    };
    assert_eq!([side(0), side(1), side(2)], [100.0, 220.0, 100.0]);
}
