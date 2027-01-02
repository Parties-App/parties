//! How long a page takes and how large it gets.

use std::time::{Duration, Instant};

use parties_plugin::MemberId;
use parties_plugin::client::{ClientPart, Context};
use parties_plugin::testing::TestPage;

use super::belongs::holds;
use super::english::{read_out, things};
use super::room::{Around, BESIDE, SIZES, sized};
use crate::page::Page;
use crate::session::MAX_PEOPLE;
use crate::talk::{MAX_WATCHERS_NAMED, State};
use crate::tests::telling::largest_session;

/// What a page may have (`client.wit`).
const MAX_NODES: usize = 2_000;

/// 256 people of a session, fifty watchers with a name, nine all in.
#[test]
fn the_largest_session_fits_a_page() {
    let told = largest_session();
    for state in [told.first(), told.last()].into_iter().flatten() {
        assert_eq!(state.session.people.len(), MAX_PEOPLE);
        assert_eq!(state.watchers.members.len(), MAX_WATCHERS_NAMED);
        for member in [MemberId::MAX, MemberId::MAX - 200, 300] {
            for size in SIZES {
                let mut page: TestPage<Page> = TestPage::new(member);
                page.change(|context| sized(context, size));
                page.hear(state);
                if size != BESIDE {
                    page.press("open session");
                }
                // Until the last hand is told the balances are not there.
                things(&page);
                page.pass(60_000);
                let nodes = page.nodes().len();
                assert!(nodes > MAX_PEOPLE * 5, "all of them are there");
                assert!(nodes < MAX_NODES, "{nodes} at {size:?}");
                things(&page);
                assert!(holds(&page, size));
            }
        }
    }
}

/// Whoever comes after the 256 of a session hears why no seat is for them, and
/// whoever was there and has nothing hears another reason.
#[test]
fn nobody_new_sits_down_in_a_full_session() {
    let mut state = largest_session().pop().expect("the last one");
    state.seats.pop();
    state.you.sit_down = false;
    let full = "256 people have played in this session, and it counts no more. \
                You can stay and watch.";
    let others = "The seats that are free are for those who have chips. You can stay and watch.";
    for (member, why) in [(300, full), (MemberId::MAX - 200, others)] {
        let mut page: TestPage<Page> = TestPage::new(member);
        // It is over: what happened in the last step is not to be seen first.
        page.change(|context| context.still = true);
        state.hand = None;
        page.hear(&state);
        let read = read_out(&page);
        assert!(read.iter().any(|one| one == "You are watching."));
        assert!(read.iter().any(|one| one == why), "{read:?}");
        assert!(page.nodes().iter().all(|node| node.key != "sit down"));
    }
}

/// The best of some runs, each of this many pages.
fn each(pages: u32, mut make: impl FnMut()) -> Duration {
    let runs = (0..20).map(|_| {
        let start = Instant::now();
        (0..pages).for_each(|_| make());
        start.elapsed() / pages
    });
    runs.min().expect("some runs")
}

/// Printed for the document: what it takes depends on the computer, so nothing
/// is asserted of it but that it is far from the time of a frame.
#[test]
fn a_page_is_made_in_a_part_of_a_frame() {
    let around = Around::dealt(9, crate::tests::support::Random(3).cards(), &[]);
    let of_nine = around.told(1);
    let largest = largest_session().into_iter().next().expect("one");
    for (what, state) in [
        ("nine are dealt cards", of_nine),
        ("the largest session", largest),
    ] {
        let (nodes, made, heard) = measured(&state);
        println!("{what}: {nodes} nodes, made in {made:?}, heard, made and checked in {heard:?}");
        assert!(made < Duration::from_millis(16));
    }
}

fn measured(state: &State) -> (usize, Duration, Duration) {
    let mut page: TestPage<Page> = TestPage::new(1);
    page.change(|context| sized(context, BESIDE));
    page.hear(state);
    let context = page.look(|_, client| -> Context { client.context().clone() });
    let made = each(20, || page.look(|page, _| drop(page.page(&context))));
    let nodes = page.nodes().len();
    (nodes, made, each(5, || page.hear(state)))
}
