//! The finished package of the poker, played by two members in their windows on the
//! real server: everything is done by pressing what is drawn, and read from it.
//!
//! Which cards come is by chance. So they play what they are offered, and what is
//! compared is the chips, what the two pages say of them, and who won with what.
//! Jonas has the large window, in which everything moves; Mila has the smallest one
//! there is, with less motion and another layout of the page.

#![cfg(feature = "live")]

mod activity_seat;
mod common;
mod live_support;
mod poker_table;

#[path = "../../parties-plugin-host/tests/common/guest.rs"]
mod guest;

use std::{
    cell::Cell,
    collections::BTreeMap,
    time::{Duration, Instant},
};

use activity_seat::{Seat, texts};
use common::Harness;
use live_support::{Live, POLL, STEP, plugins::install_package, soon, table::Table, table::lines};
use lurq::app::events::MouseButton;
use parties_proto::v2::{self, plugin_setting_change::Value};
use parties_ui::{
    model::{PageOffer, ShellState},
    theme::metrics::{WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH},
};
use poker_table::{
    SEATS, Seen, drawn, number,
    package::{newer, package},
    texts_in, winnings,
};

const POKER: &str = "app.parties.poker";
/// What everybody sits down with, by the manifest.
const STACK: u64 = 2_000;
/// So many seats are drawn while the table is empty.
const DRAWN_SEATS: usize = 6;
/// Half the width of what one takes a slider by. It stays inside of the slider.
const THUMB: f32 = 8.0;
/// So long somebody looks at what is new before they do something with it. The page
/// takes nothing that comes sooner than 200 ms: nobody can have meant it.
const LOOKS: Duration = Duration::from_millis(250);
/// Two who only check and call are through with a hand long before that.
const MOST_TURNS: usize = 20;

/// Somebody at the table, and where they sit there once they do.
struct Member {
    name: &'static str,
    number: u8,
    at: Seat,
}

impl Member {
    fn of(live: Live, name: &'static str, size: (u32, u32), moves: bool) -> Self {
        let window = Harness::on_model_in(live.model.clone(), false, size);
        window.app.theme().set_reduced_motion(Some(!moves));
        let at = Seat { live, window };
        let number = SEATS;
        Self { name, number, at }
    }

    /// Sits down on the chair that is drawn highest in the window.
    async fn sits_at_the_top(&mut self) {
        let chairs = |window: &mut Harness| drawn(window, "Sit down");
        // One more is in the bar.
        let all = |window: &mut Harness| chairs(window).len() == DRAWN_SEATS + 1;
        self.looks_at("the free chairs", all).await;
        let chairs = chairs(&mut self.at.window).into_iter();
        let top = chairs.min_by(|one, other| one.y.total_cmp(&other.y));
        let top = top.expect("there are some");
        self.at.window.click_at((top.x, top.y));
        self.sits_beside(&[]).await;
    }

    /// Waits until there is somebody on a chair that is none of these, and takes that
    /// for theirs.
    async fn sits_beside(&mut self, others: &[u8]) {
        let own = |window: &Harness| {
            let mut taken = Seen::on(window)?.players.into_keys();
            taken.find(|seat| !others.contains(seat))
        };
        let is_there = |window: &mut Harness| own(window).is_some();
        self.at.draws("a chair that is taken", is_there).await;
        self.number = own(&self.at.window).expect("it was there");
    }

    /// Waits until it has been on the page for as long as somebody looks at it.
    async fn looks_at(&mut self, what: &str, is_so: impl Fn(&mut Harness) -> bool) {
        let since = Cell::new(None);
        let was_seen = |window: &mut Harness| {
            if !is_so(window) {
                since.set(None);
                return false;
            }
            let first = since.get().unwrap_or_else(Instant::now);
            since.set(Some(first));
            first.elapsed() >= LOOKS
        };
        self.at.draws(what, was_seen).await;
    }

    async fn presses(&mut self, key: &str) {
        let id = format!("page:{key}");
        self.looks_at(key, |window| window.exists(&id)).await;
        self.at.window.click(&id);
        self.at.passes();
    }

    fn has(&mut self, key: &str) -> bool {
        self.at.window.exists(&format!("page:{key}"))
    }

    /// All they have, and so the most they can raise to.
    fn stack(&self) -> u64 {
        let seen = Seen::on(&self.at.window).expect("a table in a turn");
        seen.stacks()[&self.number]
    }

    /// What the button that raises says it raises to.
    fn raises_to(&self) -> Option<u64> {
        let words = texts_in(&self.at.window, "page:raise")?;
        number(words.first()?.strip_prefix("Raise to ")?)
    }

    /// Takes the slider at its beginning, draws it a third of the way, and presses
    /// the button. Gives what that raised to.
    async fn raises(&mut self) -> u64 {
        if self.has("open raise") {
            self.presses("open raise").await;
        }
        let slider = |window: &mut Harness| window.exists("page:slider");
        self.looks_at("the slider", slider).await;
        let least = self.raises_to().expect("the least to begin with");
        let (x, y, width, height) = self.at.window.bounds("page:slider");
        let (x, width, y) = (x + THUMB, width - 2.0 * THUMB, y + height / 2.0);
        let tree = &mut self.at.window.tree;
        tree.mouse_move(x, y);
        tree.mouse_down(x, y, MouseButton::Left);
        self.at.passes();
        for part in [0.1, 0.2, 1.0 / 3.0] {
            self.at.window.tree.mouse_move(x + part * width, y);
            self.at.passes();
        }
        let tree = &mut self.at.window.tree;
        tree.mouse_up(x + width / 3.0, y, MouseButton::Left);
        let aim = least + (self.stack() - least) / 3;
        let deadline = tokio::time::Instant::now() + STEP;
        loop {
            self.at.passes();
            let to = self.raises_to().expect("it is their turn yet");
            if to.abs_diff(aim) <= STACK / 20 {
                self.presses("raise").await;
                return to;
            }
            let is_late = tokio::time::Instant::now() >= deadline;
            assert!(!is_late, "the slider stands at {to} and not near {aim}");
            tokio::time::sleep(POLL).await;
        }
    }
}

/// What the two see after something was done.
enum Step {
    /// It is the turn of the one with this number in [`Two`].
    Turn(usize, Seen),
    /// Who won how much.
    Over(BTreeMap<String, u64>),
}

/// Both at the table.
struct Two([Member; 2]);

impl Two {
    /// Draws both windows until they show it.
    async fn see<T>(
        &mut self,
        what: &str,
        mut is_so: impl FnMut(&mut [Member; 2]) -> Option<T>,
    ) -> T {
        let deadline = tokio::time::Instant::now() + STEP;
        loop {
            for member in &mut self.0 {
                member.at.passes();
            }
            if let Some(seen) = is_so(&mut self.0) {
                return seen;
            }
            if tokio::time::Instant::now() >= deadline {
                let read = self.0.each_ref().map(|member| {
                    let window = &member.at.window;
                    (Seen::on(window), texts(window))
                });
                panic!("never drawn: {what}. They see {read:#?}");
            }
            tokio::time::sleep(POLL).await;
        }
    }

    /// What is under the voice channel in both windows.
    async fn line(&mut self, line: &str) {
        let is_there = |member: &Member| texts(&member.at.window).iter().any(|text| text == line);
        self.see(&format!("the line: {line}"), |two| {
            two.iter().all(is_there).then_some(())
        })
        .await;
    }

    /// Waits for what comes after `before`: a turn in which both pages show the same
    /// table, with all the chips there are, or how the hand ended.
    async fn next(&mut self, before: Option<&(usize, Seen)>) -> Step {
        let step = self
            .see("a turn or an end", |two| {
                let won = two
                    .each_ref()
                    .map(|member| winnings(&member.at.window, member.name));
                if let [his, hers] = won
                    && his == hers
                    && !his.is_empty()
                {
                    return Some(Step::Over(his));
                }
                let turns = two.each_mut().map(|member| member.has("fold"));
                let turn = turns.iter().position(|has| *has)?;
                let seen = two.each_ref().map(|member| Seen::on(&member.at.window));
                let [Some(his), Some(hers)] = seen else {
                    return None;
                };
                let is_it = turns[0] != turns[1]
                    && his == hers
                    && his.players.len() == 2
                    && his.sum() == 2 * STACK
                    && before.is_none_or(|before| *before != (turn, his.clone()));
                is_it.then_some(Step::Turn(turn, his))
            })
            .await;
        if let Step::Turn(turn, _) = &step {
            let next = self.0[*turn].name;
            self.line(&format!("2 at the table, {next} to play")).await;
        }
        step
    }

    /// The same where the hand cannot be over.
    async fn turn(&mut self, before: Option<&(usize, Seen)>) -> (usize, Seen) {
        match self.next(before).await {
            Step::Turn(turn, seen) => (turn, seen),
            Step::Over(won) => panic!("the hand is over, and {won:?} won it"),
        }
    }

    /// The first turn of the hand after this one, whose end is still on the pages.
    async fn next_hand(&mut self) -> (usize, Seen) {
        self.see("the next hand", |two| {
            let is_told = |member: &Member| !winnings(&member.at.window, member.name).is_empty();
            (!two.iter().any(is_told)).then_some(())
        })
        .await;
        self.turn(None).await
    }

    /// Whoever is next raises, and the other one calls. Gives the turn after that,
    /// and how much each has bet.
    async fn raise_and_call(&mut self, first: &(usize, Seen)) -> ((usize, Seen), u64) {
        let (one, _) = *first;
        let to = self.0[one].raises().await;
        let raised = self.turn(Some(first)).await;
        let (other, seen) = &raised;
        assert_ne!(one, *other);
        assert_eq!(seen.players[&self.0[one].number].bet, to);
        self.0[*other].presses("call").await;
        let called = self.turn(Some(&raised)).await;
        assert_eq!((called.1.pot, called.1.board.len()), (2 * to, 3));
        (called, to)
    }

    /// Nobody bets any more, until the cards decide.
    async fn checks_to_the_end(&mut self, from: (usize, Seen)) -> BTreeMap<String, u64> {
        let mut last = from;
        for _ in 0..MOST_TURNS {
            self.0[last.0].presses("check").await;
            match self.next(Some(&last)).await {
                Step::Turn(turn, seen) => last = (turn, seen),
                Step::Over(won) => return won,
            }
        }
        panic!("the hand does not end")
    }
}

/// What a page says somebody has in the hand.
fn own_hand(member: &Member) -> Option<String> {
    texts_in(&member.at.window, "page:own hand")?.pop()
}

/// What both were told at the showdown is what the winner has, in both windows.
async fn is_told_with_what(two: &mut Two, won: &BTreeMap<String, u64>) {
    let winner = two
        .0
        .iter()
        .position(|member| won.contains_key(member.name));
    let winner = winner.expect("one of the two");
    let hand = own_hand(&two.0[winner]).expect("the winner has cards");
    two.see("what won", |two| {
        let says = |member: &Member| {
            let bar = texts_in(&member.at.window, "page:bar").unwrap_or_default();
            bar.iter().any(|text| text.starts_with(&hand))
        };
        two.iter().all(says).then_some(())
    })
    .await;
}

/// Seconds enough for a slow machine: here nobody lets the time run out.
async fn gives_time(table: &Table) {
    let change = v2::PluginSettingChange {
        key: "time-to-act".to_owned(),
        value: Some(Value::Text("120".to_owned())),
    };
    let configure = v2::ConfigurePlugin {
        plugin_id: POKER.to_owned(),
        changes: vec![change],
    };
    let set = soon(table.owner.request(configure)).await;
    set.expect("the seconds are set");
}

/// Jonas starts the poker by "Activities", and both open it and sit down.
async fn sit_down(table: &mut Table) -> Two {
    let (jonas, _) = table.jonas(103).await;
    let mut his = Member::of(jonas, "Jonas", (1440, 900), true);
    his.at.starts_one(POKER).await;
    his.at.clicks("prompt-accept").await;
    his.at.reads("The table is open.").await;
    his.at.reads("No one has sat down").await;
    // He chooses a chair, and she gets the first that is free.
    his.sits_at_the_top().await;
    his.at.reads("You are the first.").await;
    his.at.reads("Waiting for players").await;

    let mila = std::mem::replace(&mut table.mila, Live::start().await);
    let smallest = (WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT);
    let mut hers = Member::of(mila, "Mila", smallest, false);
    hers.at.opens().await;
    hers.at.clicks("prompt-accept").await;
    hers.at.reads("You are watching.").await;
    hers.presses("sit down").await;
    hers.sits_beside(&[his.number]).await;
    Two([his, hers])
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_members_play_poker_in_their_windows() {
    let made = package();
    let mut table = Table::with_package(101, POKER, made.bytes.clone()).await;
    gives_time(&table).await;
    let mut two = sit_down(&mut table).await;
    two.line("2 at the table").await;

    // A hand to the showdown. What was won is what the two have after it.
    let first = two.turn(None).await;
    let everybody = two.0.iter().map(|member| (member.number, STACK)).collect();
    assert_eq!((first.1.stacks(), first.1.pot), (everybody, 0));
    let (flop, bet) = two.raise_and_call(&first).await;
    let won = two.checks_to_the_end(flop).await;
    assert_eq!(won.values().sum::<u64>(), 2 * bet);
    is_told_with_what(&mut two, &won).await;
    two.line("2 at the table").await;
    let second = two.next_hand().await;
    let has = |member: &Member| {
        let won = won.get(member.name).copied().unwrap_or(0);
        (member.number, STACK - bet + won)
    };
    let before: BTreeMap<_, _> = two.0.iter().map(has).collect();
    assert_eq!(second.1.stacks(), before);

    // Mila closes the page in the middle of a hand, and is back at the same table
    // with the same cards.
    let (flop, _) = two.raise_and_call(&second).await;
    let hand = two.see("what she has", |two| own_hand(&two[1])).await;
    two.0[1].at.clicks("activity-page-close").await;
    two.0[1].at.has_no_page().await;
    two.0[1].at.opens().await;
    assert_eq!(two.turn(None).await, flop);
    two.see("the same cards", |two| {
        (own_hand(&two[1]).as_ref() == Some(&hand)).then_some(())
    })
    .await;
    two.0[flop.0].presses("check").await;
    two.turn(Some(&flop)).await;

    // The party gets a newer version in the middle of that hand: every bet goes
    // back, and both play on.
    install_package(&table.owner, newer(&made.package)).await;
    for member in &mut two.0 {
        let at = &mut member.at;
        at.is_over_and_offers("Poker was updated", PageOffer::OpenIt)
            .await;
        at.clicks("activity-page-again").await;
    }
    let third = two.turn(None).await;
    assert_eq!((third.1.stacks(), third.1.pot), (before.clone(), 0));
    two.0[third.0].presses("fold").await;
    let Step::Over(won) = two.next(Some(&third)).await else {
        panic!("there is nobody left to play with");
    };
    let fourth = two.next_hand().await;
    let [loser, winner] = [third.0, 1 - third.0].map(|at| &two.0[at]);
    let blind = third.1.players[&loser.number].bet;
    assert!(!won.contains_key(loser.name), "who folds wins nothing");
    let after = BTreeMap::from([
        (winner.number, before[&winner.number] + blind),
        (loser.number, before[&loser.number] - blind),
    ]);
    assert_eq!(fourth.1.stacks(), after);

    // "End for everybody", by who started it. Mila is there, so it asks.
    let Two([mut his, mut hers]) = two;
    his.at.clicks("activity-page-end").await;
    his.at.clicks("prompt-accept").await;
    hers.at.is_over("Jonas ended Poker").await;
    his.at.has_no_page().await;
    hers.at.clicks("activity-page-leave").await;
    hers.at.has_no_page().await;
    let none = |state: &ShellState| lines(state).is_empty();
    his.at.live.until("nothing that runs", none).await;
    table.mila.core.stop().await;
    table.mila = hers.at.live;
    table.stop(his.at.live).await;
}
