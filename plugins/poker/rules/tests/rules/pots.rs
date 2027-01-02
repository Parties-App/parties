//! Main and side pots, who wins them, and what comes back.

use poker_rules::{Ending, Pot, PotWon, Stage};

use crate::support::{Game, deck, seat, setup};

/// A pot with who can win it.
fn pot(chips: u64, seats: &[u8]) -> Pot {
    Pot {
        chips,
        seats: seats.iter().map(|number| seat(*number)).collect(),
    }
}

/// Of each pot who won how much.
fn won(game: &Game) -> Vec<Vec<(u8, u64)>> {
    let won = match game.table().stage {
        Stage::Over(Ending::Showdown { won, .. }) => won,
        Stage::Over(Ending::Uncontested { won }) => vec![won],
        other => panic!("{other:?}"),
    };
    won.iter().map(shares).collect()
}

fn shares(won: &PotWon) -> Vec<(u8, u64)> {
    assert_eq!(won.chips, won.shares.iter().map(|share| share.chips).sum());
    won.shares
        .iter()
        .map(|share| (share.seat.number(), share.chips))
        .collect()
}

/// Nothing on it helps anybody.
const BOARD: &str = "2c 7d 9h Js 3c";

/// Seats 1, 2, 3 and the dealer 0 with 100, 200, 300 and 1,000, all in; the
/// less somebody has, the better are their cards.
#[test]
fn three_all_ins_make_three_pots_and_the_rest_comes_back() {
    let cards = deck(&["As Ah", "Ks Kh", "Qs Qh", "Ts Th"], BOARD);
    let mut game = Game::new(&setup(&[1_000, 100, 200, 300], 0, (5, 10)), &cards);
    game.raise(3, 300).raise(0, 1_000).call(1).call(2);
    assert_eq!(won(&game), [vec![(1, 400)], vec![(2, 300)], vec![(3, 200)]]);
    assert_eq!(game.stacks(), [700, 400, 300, 200]);
}

/// Four all-ins with the best cards in the middle, who wins no more from each
/// than they put in.
#[test]
fn a_winner_takes_from_each_only_what_they_put_in() {
    let cards = deck(&["Ts Th", "Ks Kh", "As Ah", "Qs Qh", "8s 8h"], BOARD);
    let mut game = Game::new(&setup(&[1_000, 50, 400, 250, 800], 0, (5, 10)), &cards);
    game.raise(3, 250)
        .raise(4, 800)
        .raise(0, 1_000)
        .call(1)
        .call(2);
    // Seat 3 has 250 against all; of what is above them seat 2 wins up to 400,
    // and seat 4 the 400 that only seat 0 matched.
    let pots = [
        vec![(3, 250)],
        vec![(3, 800)],
        vec![(2, 450)],
        vec![(4, 800)],
    ];
    assert_eq!(won(&game), pots);
    assert_eq!(game.stacks(), [200, 0, 450, 1_050, 800]);
}

/// Chips of who folded stay in the pots they went to.
#[test]
fn folded_chips_stay_in_the_pots() {
    let cards = deck(&["As Ah", "Ks Kh", "Qs Qh", "Ts Th"], BOARD);
    let mut game = Game::new(&setup(&[1_000, 100, 1_000, 1_000], 0, (5, 10)), &cards);
    game.raise(3, 200).call(0).call(1).call(2);
    let pots = [pot(400, &[1, 2, 3, 0]), pot(300, &[2, 3, 0])];
    assert_eq!(game.table().pots, pots);
    game.raise(2, 300).fold(3).call(0);
    assert_eq!(game.table().pots, [pot(400, &[1, 2, 0]), pot(900, &[2, 0])]);
    // Seat 2 is alone in the side pot, and wins it without the main pot.
    game.raise(2, 500).fold(0);
    assert_eq!(won(&game), [vec![(1, 400)], vec![(2, 900)]]);
    assert_eq!(game.stacks(), [500, 400, 1_400, 800]);
}

/// What nobody called is no win: of the 100 the big blind matched 10.
#[test]
fn a_bet_nobody_called_comes_back() {
    let mut game = Game::blind(&[500, 500, 500], 0, (5, 10));
    game.raise(0, 100).fold(1).fold(2);
    assert_eq!(won(&game), [vec![(0, 25)]]);
    assert_eq!(game.stacks(), [515, 495, 490]);

    // Also of the big blind, when all fold to it.
    let mut game = Game::blind(&[500, 500, 500], 0, (5, 10));
    game.fold(0).fold(1);
    assert_eq!(won(&game), [vec![(2, 10)]]);
    assert_eq!(game.stacks(), [500, 495, 505]);
}

/// Three play the board; the dealer is seat 2, so seat 3 is first from the
/// left, then seat 0. The pot is 3 * 10 and the 5 of who folded.
#[test]
fn equal_hands_share_and_the_odd_chips_go_left_of_the_dealer() {
    let cards = deck(&["2s 3h", "2h 3d", "2d 3s", "4c 5d"], "Ts Jd Qh Kc As");
    let mut game = Game::new(&setup(&[500, 500, 500, 500], 2, (5, 10)), &cards);
    // The small blind is seat 3, the big one seat 0.
    game.call(1).fold(2).call(3).check(0);
    game.check(3).check(0).check(1).check(3).check(0).check(1);
    game.raise(3, 10).call(0).call(1);
    assert_eq!(won(&game), [vec![(3, 20), (0, 20), (1, 20)]]);

    // 35 chips: the small blind folds, and the dealer plays.
    let cards = deck(&["4c 5d", "2h 3d", "2d 3s", "2s 3h"], "Ts Jd Qh Kc As");
    let mut game = Game::new(&setup(&[500, 500, 500, 500], 2, (5, 10)), &cards);
    game.call(1).call(2).fold(3).check(0);
    for _ in 0..3 {
        game.check(0).check(1).check(2);
    }
    assert_eq!(won(&game), [vec![(0, 12), (1, 12), (2, 11)]]);
    assert_eq!(game.stacks(), [502, 502, 501, 495]);
}

/// Two share the main pot with an odd chip, and one of them wins the side pot.
#[test]
fn each_pot_is_shared_for_itself() {
    let cards = deck(&["As 4h", "Ah 4s", "Ks Qh"], "2c 7d 9h Js Jc");
    let mut game = Game::new(&setup(&[500, 33, 500], 0, (5, 10)), &cards);
    game.call(0).raise(1, 33).call(2).call(0);
    assert_eq!(game.table().pots, [pot(99, &[1, 2, 0])]);
    game.raise(2, 100)
        .call(0)
        .check(2)
        .check(0)
        .check(2)
        .check(0);
    assert_eq!(won(&game), [vec![(1, 50), (2, 49)], vec![(2, 200)]]);
}
