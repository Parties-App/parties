//! Which page there is, and where everybody sits on it.

use super::room::{Around, BESIDE, SIZES, SMALL, UPRIGHT, WIDE};

use crate::page::place::Which;
use crate::tests::support::{Random, number};
use parties_plugin::client::Any;

#[test]
fn the_page_goes_by_the_room_there_is() {
    let wide = |is_beside| Which::Wide { is_beside };
    for (size, which) in [
        ((1_040.0, 520.0), wide(true)),
        ((1_039.0, 520.0), wide(false)),
        ((640.0, 520.0), wide(false)),
        // Not wider than high.
        ((640.0, 640.0), Which::Upright),
        ((639.0, 640.0), Which::Upright),
        ((400.0, 708.0), Which::Upright),
        ((360.0, 630.0), Which::Upright),
        ((359.0, 630.0), Which::Small),
        ((360.0, 629.0), Which::Small),
        // Too low for a table that lies.
        ((1_920.0, 519.0), Which::Small),
        ((340.0, 404.0), Which::Small),
        ((339.0, 404.0), Which::Less),
        ((340.0, 403.0), Which::Less),
    ] {
        assert_eq!(Which::of(size), which, "{size:?}");
    }
}

#[test]
fn the_session_is_beside_the_table_or_behind_a_button() {
    let mut around = Around::of(2, &[]);
    let has = |around: &Around, key: &str| {
        around.words(1, key).is_some() || around.page(1).nodes().iter().any(|node| node.key == key)
    };
    for size in SIZES {
        around.size(1, size);
        assert_eq!(has(&around, "session"), size == BESIDE, "{size:?}");
        assert_eq!(has(&around, "open session"), size != BESIDE, "{size:?}");
    }
    for size in [WIDE, UPRIGHT, SMALL] {
        around.size(1, size);
        around.press(1, "open session");
        assert!(has(&around, "session"));
        assert!(!has(&around, "open session"));
        assert!(has(&around, "bar"), "what one does stays within reach");
        around.press(1, "close session");
        assert!(!has(&around, "session"));
    }
}

/// Under an open session nothing can be pressed.
#[test]
fn nobody_sits_down_through_the_session() {
    let mut around = Around::of(1, &[]);
    around.open(2);
    let free = |around: &Around| {
        let nodes = around.page(2).nodes().iter();
        let keys = nodes.filter_map(|node| node.key.strip_prefix("sit "));
        keys.filter(|seat| *seat != "down").count()
    };
    assert_eq!(free(&around), 5);
    around.press(2, "open session");
    assert_eq!(free(&around), 0);
    assert!(
        around.words(2, "sit down").is_some(),
        "the bar is beside it"
    );
}

#[test]
fn without_room_it_says_so_and_whose_turn_it_is() {
    let mut around = Around::of(2, &[]);
    around.size(1, (300.0, 300.0));
    let hint = "Make the window larger, or stop watching a stream. \
                The page can also fill the screen.";
    assert_eq!(around.read(1), ["Poker needs more room", hint]);
    around.pass(5_000);
    let read = around.read(1);
    assert_eq!(read[..3], ["Your turn", "Poker needs more room", hint]);
    let clocks = around.page(1).nodes().iter();
    let clocks = clocks.filter(|node| matches!(node.element, Any::Clock(_)));
    assert_eq!(clocks.count(), 1);
}

/// Where the middle of a seat is, and how large it is.
struct Lies {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

/// The seats on a page, in the order in which they are on it.
fn seats(around: &Around, member: u64) -> Vec<(u8, Lies)> {
    let page = around.page(member);
    let pixels = |length| match length {
        parties_plugin::client::build::Length::Pixels(pixels) => pixels,
        other => panic!("{other:?}"),
    };
    let nodes = page.nodes().iter().filter_map(|node| {
        let number = node.key.strip_prefix("seat ")?.parse().ok()?;
        let place = node.style.place.as_ref()?;
        let lies = Lies {
            x: place.x,
            y: place.y,
            width: pixels(node.style.width),
            height: pixels(node.style.height),
        };
        Some((number, lies))
    });
    nodes.collect()
}

fn scene(around: &Around, member: u64) -> (f32, f32) {
    match around.page(member).node("table").element {
        Any::Scene(ref size) => (size.width, size.height),
        ref other => panic!("{other:?}"),
    }
}

/// With two to nine at any seats, for each of them and for who watches: the
/// user is at the lower side, the others follow clockwise as they act, and
/// nobody lies over anybody else or beyond the edge.
#[test]
fn everybody_sits_around_the_user_as_they_act() {
    let mut random = Random(7);
    for players in 2..=9_u8 {
        let mut numbers: Vec<u8> = (0..9).collect();
        random.shuffle(&mut numbers);
        let mut numbers = numbers[..usize::from(players)].to_vec();
        numbers.sort_unstable();
        // Everybody is there before the first hand begins, and nobody plays.
        let mut around = Around::with(&[("stack", number(2_000))]);
        for (member, seat) in (1..).zip(&numbers) {
            around.open(member);
            let seat = crate::tests::support::seat(*seat);
            let view = around.views[&member];
            let seen = around.told(member).turn;
            let act = crate::talk::Act::SitDown(seat);
            let press = crate::talk::Press {
                seen,
                stack: 2_000,
                act,
            };
            around.room.with_server(|server| server.say(view, &press));
        }
        around.open(20);
        around.pass(1_500);
        for member in (1..=u64::from(players)).chain([20]) {
            for size in SIZES {
                around.size(member, size);
                sits_well(&around, member, &numbers, size);
            }
        }
    }
}

fn sits_well(around: &Around, member: u64, numbers: &[u8], size: (f32, f32)) {
    let what = format!("{numbers:?} for {member} at {size:?}");
    let own = usize::try_from(member - 1)
        .ok()
        .and_then(|at| numbers.get(at));
    let (width, height) = scene(around, member);
    let all = seats(around, member);
    let is_row = size == SMALL || (size == UPRIGHT && numbers.len() > 6);
    let has_plate = own.is_some() && (size == SMALL || size == UPRIGHT);

    // All that are taken are there, but for one's own where it is a plate.
    let mut shown: Vec<u8> = all.iter().map(|(number, _)| *number).collect();
    if let Some(own) = own {
        assert_eq!(shown.contains(own), !has_plate, "{what}");
        if has_plate {
            shown.insert(0, *own);
        }
    }
    assert!(
        numbers.iter().all(|number| shown.contains(number)),
        "{what}"
    );
    let count = match numbers.len() {
        taken if is_row => taken,
        ..=6 => 6,
        // Of a large table who may take one sees all.
        _ if own.is_none() => 9,
        taken => taken,
    };
    assert_eq!(shown.len(), count, "{what}");

    // From the first on each has the next higher number, once around.
    let first = own
        .copied()
        .unwrap_or_else(|| *shown.iter().min().expect("one"));
    assert_eq!(shown[0], first, "{what}");
    let steps: Vec<u8> = shown
        .iter()
        .map(|number| (number + 9 - first) % 9)
        .collect();
    assert!(steps.is_sorted(), "{what}: {shown:?}");

    if is_row {
        assert!(
            all.is_sorted_by(|(_, one), (_, next)| one.x < next.x && one.y == next.y),
            "{what}"
        );
    } else {
        // Clockwise on the screen, from straight down.
        let angle = |lies: &Lies| {
            let (x, y) = (lies.x - width / 2.0, lies.y - height / 2.0);
            (-x).atan2(y).rem_euclid(std::f32::consts::TAU)
        };
        let angles: Vec<f32> = all.iter().map(|(_, lies)| angle(lies)).collect();
        // The own seat is left of the cards, and who sits at the right of them
        // comes last.
        assert!(angles.is_sorted(), "{what}: {angles:?}");
        if !has_plate {
            let lowest = all.iter().map(|(_, lies)| lies.y).fold(0.0, f32::max);
            assert_eq!(all[0].1.y, lowest, "{what}");
        }
    }
    for (at, (_, one)) in all.iter().enumerate() {
        let inside = one.x >= one.width / 2.0
            && one.x <= width - one.width / 2.0
            && one.y >= one.height / 2.0 - 4.0
            && one.y <= height - one.height / 2.0 + 4.0;
        assert!(inside, "{what}: {} {}", one.x, one.y);
        for (_, other) in &all[at + 1..] {
            let apart = (one.x - other.x).abs() >= (one.width + other.width) / 2.0 - 0.1
                || (one.y - other.y).abs() >= (one.height + other.height) / 2.0 - 0.1;
            assert!(
                apart,
                "{what}: {} {} and {} {}",
                one.x, one.y, other.x, other.y
            );
        }
    }
}

/// A box: its middle, and how wide and high it is.
type Box = ((f32, f32), (f32, f32));

fn lie_over_each_other((one, size): Box, (other, its): Box) -> bool {
    (one.0 - other.0).abs() * 2.0 + 0.5 < size.0 + its.0
        && (one.1 - other.1).abs() * 2.0 + 0.5 < size.1 + its.1
}

/// The cards on the table, the pot, the bets and one's own cards have a place
/// each, with any number of people, and with the largest pile everywhere.
#[test]
fn nothing_on_the_table_lies_over_anything_else() {
    let mut faults = Vec::new();
    for size in SIZES {
        let which = Which::of(size);
        for (taken, has_own) in (2..=9).flat_map(|taken| [(taken, true), (taken, false)]) {
            let spots = which.spots(taken, has_own);
            // A pile stands on its lower edge, and the number is below it.
            let pile = |(x, low): (f32, f32), size: (f32, f32)| ((x, low - size.1 / 2.0), size);
            let mut all: Vec<(String, Box)> = Vec::new();
            for (at, place) in spots.board.into_iter().enumerate() {
                all.push((format!("board {at}"), (place, spots.card)));
            }
            all.push((
                "pot".into(),
                pile(spots.pot, (90.0 * spots.chips, 48.0 * spots.chips)),
            ));
            all.push(("pot words".into(), spots.pot_words));
            if has_own {
                all.push(("own plate".into(), spots.own_plate));
                let [(left, y), (right, _)] = spots.own_cards;
                let wide = right - left + spots.own_card.0;
                let middle = ((left + right) / 2.0, y);
                all.push(("own cards".into(), (middle, (wide, spots.own_card.1))));
            }
            for (at, seat) in spots.seats.iter().take(taken.max(6)).enumerate() {
                let is_plate = at == 0 && has_own && !spots.seat.has_own;
                if !is_plate {
                    all.push((format!("seat {at}"), (seat.at, spots.seat.all)));
                }
                // Beside the picture, over the edge of their own seat only. The
                // own ones are never face down.
                let size = spots.seat;
                let hand = |one: (f32, f32), gap| (one.0 + gap, one.1);
                if at > 0 || !has_own {
                    let back = hand(size.back, size.back_gap);
                    all.push((format!("backs of seat {at}"), (seat.cards, back)));
                }
                let bet = pile(seat.bet, spots.seat.bet);
                all.push((format!("bet {at}"), bet));
                let number = (seat.bet.0, seat.bet.1 + 11.0);
                all.push((
                    format!("number {at}"),
                    (number, (44.0 * spots.chips.max(0.8), 16.0)),
                ));
            }
            for (at, (what, one)) in all.iter().enumerate() {
                for (other, its) in &all[at + 1..] {
                    let is_own = what.ends_with(other.as_str()) || other.ends_with(what.as_str());
                    if !is_own && lie_over_each_other(*one, *its) {
                        faults.push(format!(
                            "{which:?} {taken} {has_own}: {what} {one:?} and {other} {its:?}"
                        ));
                    }
                }
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}
