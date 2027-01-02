//! Who wins what.

use super::{Hand, Player, Stage};
use crate::best::Best;
use crate::event::{Event, Happened, PotWon, Share, Shown};
use crate::pots::{self, Pot};
use crate::view::Ending;

impl Hand {
    /// Gives the pots to who won them. All bets are in them.
    pub(super) fn finish(&mut self, happened: &mut Happened) {
        let still_in: Vec<&Player> = self
            .players
            .iter()
            .filter(|player| !player.folded)
            .collect();
        let ending = if let [winner] = still_in[..] {
            let chips = self.players.iter().map(|player| player.in_pots).sum();
            let share = Share {
                seat: winner.seat,
                chips,
                best: None,
            };
            Ending::Uncontested {
                won: PotWon {
                    chips,
                    shares: vec![share],
                },
            }
        } else {
            let show = |player: &&Player| Shown {
                seat: player.seat,
                cards: player.cards,
                best: Best::at_showdown(player.cards, self.board),
            };
            let shown: Vec<_> = still_in.iter().map(show).collect();
            let won = self.pots().iter().map(|pot| pot_won(pot, &shown)).collect();
            Ending::Showdown { shown, won }
        };

        let won = match &ending {
            Ending::Uncontested { won } => std::slice::from_ref(won),
            Ending::Showdown { shown, won } => {
                shown
                    .iter()
                    .for_each(|shown| happened.push(Event::Shown(*shown)));
                won
            }
            Ending::BrokenOff => &[],
        };
        for won in won {
            self.pay(won);
            happened.push(Event::Won(won.clone()));
        }
        self.stage = Stage::Over(ending);
    }

    fn pay(&mut self, won: &PotWon) {
        for share in &won.shares {
            for player in self
                .players
                .iter_mut()
                .filter(|player| player.seat == share.seat)
            {
                player.stack += share.chips;
            }
        }
    }
}

/// Shares a pot among the best hands that can win it.
fn pot_won(pot: &Pot, shown: &[Shown]) -> PotWon {
    let can_win = || shown.iter().filter(|shown| pot.seats.contains(&shown.seat));
    let strongest = can_win().map(|shown| shown.best.strength()).max();
    let winners: Vec<_> = can_win()
        .filter(|shown| Some(shown.best.strength()) == strongest)
        .collect();
    let chips = pots::shares(pot.chips, winners.len() as u64);
    let share = |(winner, chips): (&&Shown, u64)| Share {
        seat: winner.seat,
        chips,
        best: Some(winner.best),
    };
    PotWon {
        chips: pot.chips,
        shares: winners.iter().zip(chips).map(share).collect(),
    }
}
