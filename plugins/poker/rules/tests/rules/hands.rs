//! What hands are called and which is worth more.

use std::collections::BTreeMap;

use poker_rules::{Best, Called, Card, Rank};

use crate::support::{Random, card, cards, fives, plain_worth};

fn best(names: &str) -> Best {
    let all: Vec<_> = names.split_whitespace().map(card).collect();
    Best::of(&all).unwrap()
}

fn kind(called: Called) -> usize {
    match called {
        Called::HighCard(_) => 0,
        Called::Pair(_) => 1,
        Called::TwoPairs { .. } => 2,
        Called::Three(_) => 3,
        Called::Straight { .. } => 4,
        Called::Flush { .. } => 5,
        Called::FullHouse { .. } => 6,
        Called::Four(_) => 7,
        Called::StraightFlush { .. } => 8,
    }
}

/// Calls `each` with every hand of `N` cards.
fn every_hand<const N: usize>(mut each: impl FnMut([Card; N])) {
    let mut places: [usize; N] = std::array::from_fn(|place| place);
    loop {
        each(places.map(|place| Card::ALL[place]));
        // The last place that can go on does, and those after it follow.
        let Some(moved) = (0..N).rev().find(|place| places[*place] < 52 - N + place) else {
            return;
        };
        places[moved] += 1;
        for place in moved + 1..N {
            places[place] = places[place - 1] + 1;
        }
    }
}

/// The published counts of all hands of five; and 7,462 values, as published,
/// in the order the plain reckoning has them in.
#[test]
fn every_hand_of_five() {
    let mut counts = [0; 9];
    let mut worths = BTreeMap::new();
    every_hand(|five: [Card; 5]| {
        let best = Best::of(&five).unwrap();
        counts[kind(best.called)] += 1;
        worths
            .entry(best.strength())
            .or_insert_with(|| plain_worth(five));
    });
    assert_eq!(
        counts,
        [
            1_302_540, 1_098_240, 123_552, 54_912, 10_200, 5_108, 3_744, 624, 40
        ]
    );
    assert_eq!(worths.len(), 7_462);
    assert!(worths.values().is_sorted_by(|lower, higher| lower < higher));
}

/// The published counts of all hands of seven. Run it with `--release
/// -- --ignored`.
#[test]
#[ignore = "133,784,560 hands are for a build with optimisation"]
fn every_hand_of_seven() {
    let mut counts = [0; 9];
    every_hand(|seven: [Card; 7]| counts[kind(Best::of(&seven).unwrap().called)] += 1);
    let published = [
        23_294_460, 58_627_800, 31_433_400, 6_461_620, 6_180_020, 4_047_644, 3_473_184, 224_848,
        41_584,
    ];
    assert_eq!(counts, published);
}

#[test]
fn seven_cards_are_worth_the_best_five_of_them() {
    let mut random = Random(7);
    for _ in 0..20_000 {
        let seven: [Card; 7] = random.cards()[..7].try_into().unwrap();
        let best = Best::of(&seven).unwrap();
        let of_fives = fives(seven)
            .map(|five| Best::of(&five).unwrap().strength())
            .max();
        assert_eq!(Some(best.strength()), of_fives, "{seven:?}");

        // The five that are named are of the seven, and are worth as much.
        assert!(
            best.cards.iter().all(|card| seven.contains(card)),
            "{seven:?}"
        );
        assert_eq!(Best::of(&best.cards).unwrap().strength(), best.strength());
        let plain = fives(seven).map(plain_worth).max().unwrap();
        assert_eq!(plain_worth(best.cards), plain);
    }
}

/// What it is called, and the five that count in the order in which they do.
#[test]
fn hands_say_what_they_are_called_and_which_five_count() {
    use Rank::{Ace, Four, King, Nine, Queen};
    let five = Rank::Five;
    let cases = [
        (
            "Ah Kd 9c 7s 5d 3h 2c",
            Called::HighCard(Ace),
            "Ah Kd 9c 7s 5d",
        ),
        (
            "Qh Qd 9c 7s 5d 3h 2c",
            Called::Pair(Queen),
            "Qd Qh 9c 7s 5d",
        ),
        (
            "Qh Qd 9c 9s 5d 5h Ac",
            Called::TwoPairs {
                high: Queen,
                low: Nine,
            },
            "Qd Qh 9c 9s Ac",
        ),
        // The third pair is the card beside the two.
        (
            "Qh Qd 9c 9s 5d 5h 2c",
            Called::TwoPairs {
                high: Queen,
                low: Nine,
            },
            "Qd Qh 9c 9s 5d",
        ),
        (
            "Qh Qd Qs 9s 5d 3h 2c",
            Called::Three(Queen),
            "Qd Qh Qs 9s 5d",
        ),
        (
            "Kh Qd Js Ts 9d 9h 2c",
            Called::Straight { to: King },
            "Kh Qd Js Ts 9d",
        ),
        (
            "Ah 2d 3s 4s 5d Kh Kc",
            Called::Straight { to: five },
            "5d 4s 3s 2d Ah",
        ),
        (
            "Ah Kh 9h 7h 5h 3h Ac",
            Called::Flush { high: Ace },
            "Ah Kh 9h 7h 5h",
        ),
        (
            "Qh Qd Qs 9s 9d 3h 2c",
            Called::FullHouse {
                three: Queen,
                pair: Nine,
            },
            "Qd Qh Qs 9d 9s",
        ),
        // Of two threes the lower one gives the pair.
        (
            "Qh Qd Qs 9s 9d 9h 2c",
            Called::FullHouse {
                three: Queen,
                pair: Nine,
            },
            "Qd Qh Qs 9d 9h",
        ),
        ("4h 4d 4s 4c 9d 9h Ac", Called::Four(Four), "4c 4d 4h 4s Ac"),
        (
            "Ah Kh Qh Jh Th 9h 8h",
            Called::StraightFlush { to: Ace },
            "Ah Kh Qh Jh Th",
        ),
        // The flush to the ace is none of a straight.
        (
            "Ah 2h 3h 4h 5h 6d 7d",
            Called::StraightFlush { to: five },
            "5h 4h 3h 2h Ah",
        ),
        (
            "Ah 9h 3h 4h 5h 6d 7d",
            Called::Flush { high: Ace },
            "Ah 9h 5h 4h 3h",
        ),
    ];
    for (seven, called, counting) in cases {
        let best = best(seven);
        assert_eq!(best.called, called, "{seven}");
        assert_eq!(best.cards, cards(counting), "{seven}");
    }
}

#[test]
fn each_hand_beats_the_one_before() {
    let rising = [
        "Ah Kd 9c 7s 4d",
        "Ah Kd 9c 7s 5d",
        "2h 2d 5c 4s 3d",
        "Ah Ad Kc 7s 4d",
        "Ah Ad Kc 7s 5d",
        "3h 3d 2c 2s 4d",
        "Ah Ad 2c 2s Kd",
        "Ah Ad Kc Ks 2d",
        "2h 2d 2c 4s 3d",
        // The wheel is the lowest straight, and no other goes around the ace.
        "Ah 2d 3c 4s 5d",
        "2h 3d 4c 5s 6d",
        "Th Jd Qc Ks Ad",
        "7h 5h 4h 3h 2h",
        "2h 2d 2c 3s 3d",
        "2h 2d 2c As Ad",
        "3h 3d 3c 2s 2d",
        "2h 2d 2c 2s 3d",
        "2h 2d 2c 2s Ad",
        "Ah 2h 3h 4h 5h",
        "2h 3h 4h 5h 6h",
        "Th Jh Qh Kh Ah",
    ];
    for pair in rising.windows(2) {
        assert!(
            best(pair[0]).strength() < best(pair[1]).strength(),
            "{pair:?}"
        );
    }
    assert_eq!(best("Qh Kd Ac 2s 3d").called, Called::HighCard(Rank::Ace));
}

#[test]
fn equal_hands_are_equal() {
    assert_eq!(
        best("Ah Kd 9c 7s 5d").strength(),
        best("As Kh 9d 7c 5h").strength()
    );
    // The sixth and the seventh card do not count.
    assert_eq!(
        best("Ah Ad Kc Qs 9d 3h 2c").strength(),
        best("Ac As Kh Qd 9s 8h 7d").strength()
    );
}

#[test]
fn only_five_to_seven_different_cards_make_a_hand() {
    assert_eq!(Best::of(&Card::ALL[..4]), None);
    assert!(Best::of(&Card::ALL[..5]).is_some());
    assert!(Best::of(&Card::ALL[..7]).is_some());
    assert_eq!(Best::of(&Card::ALL[..8]), None);
    assert_eq!(Best::of(&cards::<6>("Ah Kd 9c 7s 5d Ah")), None);
}
