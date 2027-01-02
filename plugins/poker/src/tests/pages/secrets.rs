//! Nobody reads on their page what they may not know, and nobody reads the end
//! of a hand before its cards are up.
//!
//! What a page is told has nothing of the cards of others before the showdown
//! (`tests/secrets.rs`). The state that ends a hand has: the same hand is
//! played with two decks, and until the cards are turned both pages have to be
//! the same, whatever those cards are and will make.

use parties_plugin::client::Any;
use parties_plugin::client::build::Picture;
use poker_rules::Card;

use super::room::{Around, SIZES};
use crate::tests::support::{deck, number};

const SETTINGS: [(&str, u64); 1] = [("stack", 200)];

/// Both bet everything before the first card is on the table.
fn all_in(cards: [Card; 52]) -> Around {
    let settings = SETTINGS.map(|(key, value)| (key, number(value)));
    let mut around = Around::dealt(2, cards, &settings);
    around.open(3);
    around.presses(&[(1, "amount all"), (1, "raise")]);
    around.press(2, "call");
    around
}

/// The whole page, as the client gets it.
fn page(around: &Around, member: u64) -> String {
    format!("{:#?}", around.page(member).nodes())
}

/// The cards on the table, by their pictures.
fn board(around: &Around, member: u64) -> usize {
    let nodes = around.page(member).nodes().iter();
    nodes.filter(|node| node.key.starts_with("board ")).count()
}

#[test]
fn until_the_cards_are_up_nothing_says_what_they_are() {
    // The second wins with the one and loses with the other, and the last card
    // is another one.
    let first = "Qd 9s 4h 2c 3s";
    let decks = [
        deck(&["Ah 3c", "Qh 9c"], first),
        deck(&["Qs Qc", "Qh 9c"], "Qd 9s 4h 2c Ad"),
    ];
    for size in SIZES {
        let mut both = decks.map(all_in);
        for around in &mut both {
            around.size(1, size);
        }
        let mut seen = 0;
        loop {
            // The same for who has the other cards, as long as they lie there.
            let [one, other] = &both;
            if board(one, 1) == 5 {
                break;
            }
            seen += 1;
            assert!(page(one, 1) == page(other, 1), "{seen}: {}", page(one, 1));
            assert!(page(one, 3) == page(other, 3), "{seen}: {}", page(one, 3));
            for around in &mut both {
                around.pass(50);
            }
        }
        assert!(seen > 30, "{seen}");
        // And when they are up they are not the same.
        for around in &mut both {
            around.comes_to_rest(1);
        }
        assert_ne!(page(&both[0], 1), page(&both[1], 1));
    }
}

/// A card that lies face down is a back and a place, and no more.
#[test]
fn a_back_says_nothing_of_its_card() {
    let mut around = Around::dealt(3, deck(&["Ah 3c", "Qh 9c"], "Qd 9s 4h 2c 3s"), &[]);
    around.open(9);
    let hand = around.told(1).turn.hand;
    for member in [1, 2, 9] {
        for size in SIZES {
            around.size(member, size);
            let nodes = around.page(member).nodes().iter();
            let backs = nodes.filter(
                |node| matches!(&node.element, Any::Image(Picture::Packed(name)) if name == "back.png"),
            );
            let backs: Vec<_> = backs.collect();
            assert_eq!(backs.len(), if member == 9 { 6 } else { 4 });
            for back in backs {
                assert_eq!(back.name, None);
                let place = back.key.strip_prefix(&format!("card {hand} "));
                let (seat, nth) = place.and_then(|one| one.split_once(' ')).expect("a key");
                assert!(["0", "1", "2"].contains(&seat) && ["0", "1"].contains(&nth));
            }
        }
    }
}
