//! What is heard of a page, by the rule a client counts with.

use std::time::Duration;

use parties_plugin_api::page::Cues;

use super::*;

/// The client, for as long as the page is open in it.
#[derive(Default)]
struct Client {
    cues: Cues,
    heard: Vec<(u64, &'static str)>,
}

impl Client {
    /// The page has this to play, and is woken when it asks for that. When it
    /// heard its turn, if it did in this time.
    fn plays(
        &mut self,
        sounds: &mut Sounds,
        (notes, turn): (&[Note], Option<Turn>),
        (from_ms, to_ms): (u64, u64),
        is_seen: bool,
    ) -> Vec<(u64, &'static str)> {
        let before = self.heard.len();
        let (mut now_ms, mut notes) = (from_ms, notes);
        while now_ms < to_ms {
            sounds.play(notes, turn, (now_ms, is_seen), |name| {
                self.cue(now_ms, is_seen, name)
            });
            notes = &[];
            now_ms = sounds.again_at(turn, now_ms).unwrap_or(to_ms);
        }
        self.heard[before..].to_vec()
    }

    fn cue(&mut self, now_ms: u64, is_seen: bool, name: &str) -> bool {
        let files = [TURN, Note::Card.file(), Note::Chips.file()];
        let file = files.into_iter().find(|file| *file == name);
        let takes = self.cues.takes(Duration::from_millis(now_ms), is_seen);
        if takes {
            self.heard.push((now_ms, file.expect("a file of the page")));
        }
        takes
    }
}

fn turn(number: u32) -> Option<Turn> {
    Some(Turn { hand: 1, number })
}

const ALL: [Note; 2] = [Note::Card, Note::Chips];

/// However much there is to hear, each turn is heard, once, and as soon as the
/// client takes it.
#[test]
fn whatever_happens_each_turn_is_heard() {
    for is_seen in [true, false] {
        let (mut sounds, mut client) = (Sounds::default(), Client::default());
        let (mut number, mut now_ms) = (0, 0);
        // A new turn as soon as the last one was heard: more often than people
        // play. Something moves all the time.
        while now_ms < 60_000 {
            sounds.play(&ALL, turn(number), (now_ms, is_seen), |name| {
                client.cue(now_ms, is_seen, name)
            });
            if sounds.again_at(turn(number), now_ms).is_none() {
                number += 1;
            }
            now_ms += 10;
        }
        let turns = client.heard.iter().filter(|(_, name)| *name == TURN);
        assert_eq!(turns.count(), number as usize, "each of them once");
        assert!(is_seen || client.heard.iter().all(|(_, name)| *name == TURN));
        // One of four a second at the least, and one in ten seconds.
        let least = if is_seen { 59 } else { 6 };
        assert!(number >= least, "{number}");
    }
}

#[test]
fn cards_and_chips_leave_room_for_a_turn() {
    let (mut sounds, mut client) = (Sounds::default(), Client::default());
    for now_ms in [0, 1, 2] {
        client.plays(&mut sounds, (&ALL, None), (now_ms, now_ms + 1), true);
    }
    assert_eq!(client.heard.len(), MOST_BEFORE_A_TURN);
    let heard = client.plays(&mut sounds, (&ALL, turn(1)), (3, 4), true);
    assert_eq!(heard, [(3, TURN)]);
}

#[test]
fn a_turn_nobody_saw_waits_for_its_ten_seconds_or_for_who_comes_back() {
    let (mut sounds, mut client) = (Sounds::default(), Client::default());
    let card = &[Note::Card][..];
    let mut plays =
        |number, times, is_seen| client.plays(&mut sounds, (card, turn(number)), times, is_seen);
    assert_eq!(plays(1, (1_000, 5_000), false), [(1_000, TURN)]);
    assert_eq!(plays(2, (5_000, 11_000), false), []);
    assert_eq!(plays(2, (11_000, 11_100), false), [(11_000, TURN)]);
    assert_eq!(plays(3, (11_100, 12_000), false), []);
    // Now they see it, and the cards with it.
    let both = [(12_000, TURN), (12_000, Note::Card.file())];
    assert_eq!(plays(3, (12_000, 20_000), true), both);
}

/// The connection was lost and the page begins anew. It knows nothing of what
/// was heard, and its client does.
#[test]
fn a_turn_after_a_reconnect_is_heard_when_its_time_comes() {
    let mut client = Client::default();
    let mut before = Sounds::default();
    let heard = client.plays(&mut before, (&[], turn(1)), (0, 4_000), false);
    assert_eq!(heard, [(0, TURN)]);
    let mut again = Sounds::default();
    let heard = client.plays(&mut again, (&[], turn(2)), (8_000, 30_000), false);
    assert_eq!(heard, [(10_000, TURN)]);
}

/// One that is over by then is not.
#[test]
fn a_turn_that_is_over_is_not_heard_any_more() {
    let (mut sounds, mut client) = (Sounds::default(), Client::default());
    client.plays(&mut sounds, (&[], turn(1)), (0, 1_000), false);
    let heard = client.plays(&mut sounds, (&[], turn(2)), (1_000, 9_000), false);
    assert_eq!(heard, []);
    let heard = client.plays(&mut sounds, (&[], None), (9_000, 30_000), false);
    assert_eq!(heard, []);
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
