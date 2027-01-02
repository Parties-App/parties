//! What a client takes of a page, by its own count: four sounds at once and four
//! a second, and one in ten seconds of a page nobody sees.

use super::*;

/// The client of `crates/parties-plugin-host` and `parties-core`.
struct Client {
    saved: f64,
    at_ms: u64,
    unseen_ms: Option<u64>,
    heard: Vec<(u64, String)>,
}

impl Client {
    fn new() -> Self {
        Self {
            saved: 4.0,
            at_ms: 0,
            unseen_ms: None,
            heard: Vec::new(),
        }
    }

    fn cue(&mut self, now_ms: u64, is_seen: bool, name: &str) {
        let more = (now_ms - self.at_ms) as f64 * 4.0 / 1_000.0;
        (self.saved, self.at_ms) = ((self.saved + more).min(4.0), now_ms);
        assert!(self.saved >= 1.0, "{name} at {now_ms} is one too much");
        self.saved -= 1.0;
        if !is_seen {
            let last = self.unseen_ms.replace(now_ms);
            assert!(last.is_none_or(|last| now_ms - last >= 10_000), "{now_ms}");
            assert_eq!(name, TURN, "nobody sees what moves");
        }
        self.heard.push((now_ms, name.to_owned()));
    }
}

fn turn(number: u32) -> Option<Turn> {
    Some(Turn { hand: 1, number })
}

/// However much there is to hear, each turn is heard, once, and as soon as the
/// client takes it.
#[test]
fn whatever_happens_each_turn_is_heard() {
    for is_seen in [true, false] {
        let (mut sounds, mut client) = (Sounds::default(), Client::new());
        let (mut number, mut now_ms) = (0, 0);
        // A new turn as soon as the last one was heard: more often than people
        // play. Something moves all the time.
        while now_ms < 60_000 {
            let heard =
                |client: &Client| client.heard.iter().filter(|(_, name)| name == TURN).count();
            let before = heard(&client);
            let cue = |name: &str| client.cue(now_ms, is_seen, name);
            sounds.play(
                &[Note::Card, Note::Chips],
                turn(number),
                (now_ms, is_seen),
                cue,
            );
            if heard(&client) > before {
                number += 1;
            } else {
                assert!(sounds.turn_at(turn(number), is_seen) > Some(now_ms));
            }
            now_ms += 10;
        }
        // One of four a second at the least, and one in ten seconds.
        let least = if is_seen { 59 } else { 5 };
        assert!(number >= least, "{number}");
    }
}

#[test]
fn cards_and_chips_leave_room_for_a_turn() {
    let (mut sounds, mut client) = (Sounds::default(), Client::new());
    let all = [Note::Card, Note::Chips];
    for now_ms in [0, 1, 2] {
        let cue = |name: &str| client.cue(now_ms, true, name);
        sounds.play(&all, None, (now_ms, true), cue);
    }
    assert_eq!(client.heard.len(), MOST_BEFORE_A_TURN);
    sounds.play(&all, turn(1), (3, true), |name| client.cue(3, true, name));
    assert_eq!(client.heard[3..], [(3, TURN.to_owned())]);
}

#[test]
fn a_turn_nobody_saw_waits_for_its_ten_seconds_or_for_who_comes_back() {
    let (mut sounds, mut heard) = (Sounds::default(), Vec::new());
    let mut play = |number, now_ms, is_seen| {
        let before = heard.len();
        sounds.play(&[Note::Card], turn(number), (now_ms, is_seen), |name| {
            heard.push(name.to_owned());
        });
        let next = sounds.turn_at(turn(number), is_seen);
        (heard[before..].join(" "), next)
    };
    assert_eq!(play(1, 1_000, false), (TURN.to_owned(), None));
    let at = 1_000 + UNSEEN_EACH_MS;
    assert_eq!(play(2, 5_000, false), (String::new(), Some(at)));
    assert_eq!(play(2, at, false), (TURN.to_owned(), None));
    assert_eq!(play(3, at + 100, false).0, "");
    // Now they see it, and the cards with it.
    let both = format!("{TURN} sounds/card.wav");
    assert_eq!(play(3, at + 200, true), (both, None));
}

#[test]
fn what_comes_too_late_is_not_heard() {
    let mut notes = Notes::default();
    notes
        .0
        .extend([(0, Note::Card), (0, Note::Card), (1_000, Note::Chips)]);
    assert_eq!(notes.next(), Some(0));
    assert_eq!(notes.take(LATE_MS + 1), []);
    assert_eq!(notes.take(999), []);
    assert_eq!(notes.take(1_000 + LATE_MS), [Note::Chips]);
    assert_eq!(notes.next(), None);
}
