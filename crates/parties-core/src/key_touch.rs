//! Which hardware key a party is missing, and whether the client may ask
//! for a touch of it
//! (`docs/architecture/13-profiles-access-and-hardware-keys.md` section
//! 6.4).
//!
//! The secret of a hardware key is at hand in the run it was touched in and
//! in no other. A party that was away then gets the key silently while that
//! run lasts; after it only a touch links the key. This module says which
//! key that is, for which parties, and which of them is asked for first:
//!
//! - **What is missing** ([`KeyTouches::missing`]) is said of every key: the
//!   page that lists the keys offers it for as long as it is so.
//! - **What is asked for** ([`KeyTouches::request`]) is one key at most, for
//!   the party in view: the key that was added first, unless the user put it
//!   off, the party refused it, or it is about to be linked silently.
//! - **What an answer does** is [`KeyTouches::failed`],
//!   [`KeyTouches::touched`] and [`KeyTouches::answered`]. A request the
//!   user ended is none of them: it leaves everything as it was.
//!
//! It is a state machine without I/O and without a clock. Keys and parties
//! are named by the ids they have in the client database. Nothing of it is
//! stored: it begins anew with each run of the client.

/// How many answers of parties are remembered in one run. The one that was
/// given longest ago goes first: its party may be asked once more.
pub const MAX_KEY_ANSWERS: usize = 512;

/// A key of the identity that a touch can link.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TouchKey {
    /// Its id.
    pub key: u32,
    /// Its secret is at hand in this run: it is linked without a touch.
    pub at_hand: bool,
    /// The parties that are not known to hold it, in the order of the list.
    /// One that was asked and never answered is one of them.
    pub lacking: Vec<u64>,
}

/// What an authenticator is asked for right now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Asking {
    /// Nothing.
    #[default]
    Nothing,
    /// A touch of this key, to link it; also while the parties are asked to
    /// take it.
    Touch(u32),
    /// Something else: a new key, the identity.
    Other,
}

/// What the rule goes by.
#[derive(Clone, Copy, Debug)]
pub struct KeyFacts<'a> {
    /// This client can ask for a hardware key at all. One that cannot, a
    /// phone, neither asks for one nor says that one is missing.
    pub hardware_keys: bool,
    /// The keys, the one that was added first at the front.
    pub keys: &'a [TouchKey],
    /// The parties the client is signed in to.
    pub connected: &'a [u64],
    /// What is asked for right now.
    pub asking: Asking,
    /// The keys that are being removed.
    pub removing: &'a [u32],
}

/// The parties that lack a key.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Missing {
    /// Those a touch links it to now.
    pub connected: Vec<u64>,
    /// Those it can be linked to once they are connected.
    pub offline: Vec<u64>,
}

/// How far the touch of a key is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Touch {
    /// It can be asked for.
    Ready,
    /// Not now: something else is asked of an authenticator, or the key is
    /// being removed.
    Waits,
    /// It is being asked for, or was given and the parties take the key.
    Asked,
}

/// The touch a party is asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TouchRequest {
    /// The key.
    pub key: u32,
    /// The parties one touch links it to: the one in view at the front.
    pub parties: Vec<u64>,
}

/// What a party said when it was asked to take a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartyAnswer {
    /// It holds the key.
    Took,
    /// It refused.
    Refused,
    /// Nothing that counts: the connection broke, or the time ran out.
    Nothing,
}

/// A party that did not take a key in this run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct NotTaken {
    key: u32,
    party: u64,
    refused: bool,
}

/// What the client remembers of the touches of one run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeyTouches {
    /// The user said "Later".
    put_off: bool,
    /// The parties whose silent linking is under way, once for each.
    linking: Vec<u64>,
    not_taken: Vec<NotTaken>,
    /// The keys whose last touch came to nothing.
    failed: Vec<u32>,
}

impl KeyTouches {
    /// "Later": no party asks for a key any more in this run.
    pub const fn put_off(&mut self) {
        self.put_off = true;
    }

    /// `party` is connected, and the keys whose secrets are at hand are
    /// being linked to it.
    pub fn linking_began(&mut self, party: u64) {
        self.linking.push(party);
    }

    /// That is over, however it went.
    pub fn linking_ended(&mut self, party: u64) {
        if let Some(at) = self.linking.iter().position(|linking| *linking == party) {
            self.linking.swap_remove(at);
        }
    }

    /// A touch of `key` was asked for and came to nothing, and it was not
    /// the user who ended it here.
    pub fn failed(&mut self, key: u32) {
        if !self.failed.contains(&key) {
            self.failed.push(key);
        }
    }

    /// `key` was touched.
    pub fn touched(&mut self, key: u32) {
        self.failed.retain(|failed| *failed != key);
    }

    /// `party` was asked to take `key`.
    pub fn answered(&mut self, key: u32, party: u64, answer: PartyAnswer) {
        self.not_taken
            .retain(|known| (known.key, known.party) != (key, party));
        let refused = match answer {
            PartyAnswer::Took => return,
            PartyAnswer::Refused => true,
            PartyAnswer::Nothing => false,
        };
        if self.not_taken.len() == MAX_KEY_ANSWERS {
            self.not_taken.remove(0);
        }
        self.not_taken.push(NotTaken {
            key,
            party,
            refused,
        });
    }

    /// The keys changed: what is remembered of one that is gone, or of a
    /// party that holds it by now or is gone, is forgotten. An id may come
    /// back for another key.
    pub fn follow(&mut self, keys: &[TouchKey]) {
        let lacks = |key: u32, party: u64| {
            keys.iter()
                .any(|known| known.key == key && known.lacking.contains(&party))
        };
        self.not_taken.retain(|known| lacks(known.key, known.party));
        self.failed
            .retain(|failed| keys.iter().any(|known| known.key == *failed));
    }

    /// Whether the last touch of `key` came to nothing.
    pub fn has_failed(&self, key: u32) -> bool {
        self.failed.contains(&key)
    }

    /// The parties that lack `key`. While its secret is at hand a connected
    /// party counts only once it did not take the key: until then it is
    /// about to be asked.
    pub fn missing(&self, facts: &KeyFacts<'_>, key: u32) -> Missing {
        let known = facts.keys.iter().find(|known| known.key == key);
        let Some(known) = known.filter(|_| facts.hardware_keys) else {
            return Missing::default();
        };
        let silently = known.at_hand && facts.asking != Asking::Touch(key);
        let (connected, offline): (Vec<_>, Vec<_>) = known
            .lacking
            .iter()
            .partition(|party| facts.connected.contains(party));
        Missing {
            connected: connected
                .into_iter()
                .filter(|party| !silently || self.not_taken_by(key, *party).is_some())
                .collect(),
            offline,
        }
    }

    /// How far the touch of `key` is.
    pub fn touch(facts: &KeyFacts<'_>, key: u32) -> Touch {
        match facts.asking {
            Asking::Touch(asked) if asked == key => Touch::Asked,
            Asking::Nothing if !facts.removing.contains(&key) => Touch::Ready,
            Asking::Nothing | Asking::Touch(_) | Asking::Other => Touch::Waits,
        }
    }

    /// Whether a touch of `key` may be asked for now: one is possible, and
    /// there is a party to link the key to.
    pub fn may_ask(&self, facts: &KeyFacts<'_>, key: u32) -> bool {
        Self::touch(facts, key) == Touch::Ready && !self.missing(facts, key).connected.is_empty()
    }

    /// The touch that is asked for in front of `party`, the one in view.
    pub fn request(&self, facts: &KeyFacts<'_>, party: u64) -> Option<TouchRequest> {
        if self.put_off || self.linking.contains(&party) {
            return None;
        }
        facts.keys.iter().find_map(|known| {
            let asked = facts.asking == Asking::Touch(known.key);
            if known.at_hand && !asked || self.not_taken_by(known.key, party) == Some(true) {
                return None;
            }
            let mut parties = self.missing(facts, known.key).connected;
            let in_view = parties.iter().position(|lacking| *lacking == party)?;
            parties[..=in_view].rotate_right(1);
            Some(TouchRequest {
                key: known.key,
                parties,
            })
        })
    }

    /// Whether `party` refused `key`, where it did not take it.
    fn not_taken_by(&self, key: u32, party: u64) -> Option<bool> {
        self.not_taken
            .iter()
            .find(|known| (known.key, known.party) == (key, party))
            .map(|known| known.refused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESK: u32 = 2;
    const SPARE: u32 = 3;
    const NIGHT: u64 = 10;
    const RAIDERS: u64 = 11;
    const ATTIC: u64 = 12;

    fn key(key: u32, lacking: &[u64]) -> TouchKey {
        TouchKey {
            key,
            at_hand: false,
            lacking: lacking.to_vec(),
        }
    }

    fn at_hand(id: u32, lacking: &[u64]) -> TouchKey {
        TouchKey {
            at_hand: true,
            ..key(id, lacking)
        }
    }

    fn facts<'a>(keys: &'a [TouchKey], connected: &'a [u64]) -> KeyFacts<'a> {
        KeyFacts {
            hardware_keys: true,
            keys,
            connected,
            asking: Asking::Nothing,
            removing: &[],
        }
    }

    fn asked(touches: &KeyTouches, facts: &KeyFacts<'_>, party: u64) -> Option<(u32, Vec<u64>)> {
        let request = touches.request(facts, party)?;
        Some((request.key, request.parties))
    }

    #[test]
    fn a_party_that_lacks_a_key_asks_for_it_and_names_itself_first() {
        let keys = [key(DESK, &[NIGHT, RAIDERS, ATTIC])];
        let touches = KeyTouches::default();
        let facts = facts(&keys, &[ATTIC, NIGHT]);
        let request = |party| asked(&touches, &facts, party);
        assert_eq!(request(NIGHT), Some((DESK, vec![NIGHT, ATTIC])));
        assert_eq!(request(ATTIC), Some((DESK, vec![ATTIC, NIGHT])));
        assert_eq!(request(RAIDERS), None, "it is not connected");
        let missing = touches.missing(&facts, DESK);
        assert_eq!(missing.connected, [NIGHT, ATTIC]);
        assert_eq!(missing.offline, [RAIDERS]);
        assert!(touches.may_ask(&facts, DESK));
    }

    #[test]
    fn a_client_without_hardware_keys_says_nothing_of_them() {
        let keys = [key(DESK, &[NIGHT, RAIDERS])];
        let touches = KeyTouches::default();
        let phone = KeyFacts {
            hardware_keys: false,
            ..facts(&keys, &[NIGHT])
        };
        assert_eq!(asked(&touches, &phone, NIGHT), None);
        assert_eq!(touches.missing(&phone, DESK), Missing::default());
        assert!(!touches.may_ask(&phone, DESK));
    }

    #[test]
    fn a_key_at_hand_is_linked_without_a_touch() {
        let mut touches = KeyTouches::default();
        let keys = [at_hand(DESK, &[NIGHT, RAIDERS])];
        let facts = facts(&keys, &[NIGHT]);
        assert_eq!(asked(&touches, &facts, NIGHT), None);
        assert_eq!(touches.missing(&facts, DESK).connected, [0; 0]);
        assert_eq!(touches.missing(&facts, DESK).offline, [RAIDERS]);
        // The party did not take it: the list of the keys says so, and the
        // party itself still asks for nothing.
        for answer in [PartyAnswer::Nothing, PartyAnswer::Refused] {
            touches.answered(DESK, NIGHT, answer);
            assert_eq!(touches.missing(&facts, DESK).connected, [NIGHT]);
            assert!(touches.may_ask(&facts, DESK));
            assert_eq!(asked(&touches, &facts, NIGHT), None);
        }
        touches.answered(DESK, NIGHT, PartyAnswer::Took);
        assert_eq!(touches.missing(&facts, DESK).connected, [0; 0]);
    }

    #[test]
    fn nothing_is_asked_before_the_silent_linking_of_the_connection_is_over() {
        let keys = [key(DESK, &[NIGHT, ATTIC])];
        let facts = facts(&keys, &[NIGHT, ATTIC]);
        let mut touches = KeyTouches::default();
        // Lost and back again before the first was over.
        touches.linking_began(NIGHT);
        touches.linking_began(NIGHT);
        assert_eq!(asked(&touches, &facts, NIGHT), None);
        assert!(asked(&touches, &facts, ATTIC).is_some());
        touches.linking_ended(NIGHT);
        assert_eq!(asked(&touches, &facts, NIGHT), None);
        touches.linking_ended(NIGHT);
        assert!(asked(&touches, &facts, NIGHT).is_some());
    }

    #[test]
    fn the_key_that_was_added_first_is_asked_for_first() {
        let both = [key(DESK, &[NIGHT]), key(SPARE, &[NIGHT, ATTIC])];
        let mut touches = KeyTouches::default();
        let connected = [NIGHT, ATTIC];
        let before = facts(&both, &connected);
        assert_eq!(asked(&touches, &before, NIGHT), Some((DESK, vec![NIGHT])));
        // A party that lacks the second alone asks for that one.
        let second = Some((SPARE, vec![ATTIC, NIGHT]));
        assert_eq!(asked(&touches, &before, ATTIC), second);
        // The first is linked: the second is next.
        let after = [at_hand(DESK, &[]), both[1].clone()];
        let after = facts(&after, &connected);
        let next = Some((SPARE, vec![NIGHT, ATTIC]));
        assert_eq!(asked(&touches, &after, NIGHT), next);
        // "Later" puts off both, everywhere, and the list of the keys
        // offers them still.
        touches.put_off();
        for party in connected {
            assert_eq!(asked(&touches, &before, party), None);
            assert_eq!(asked(&touches, &after, party), None);
        }
        assert!(touches.may_ask(&before, DESK));
        assert!(touches.may_ask(&before, SPARE));
    }

    #[test]
    fn a_party_that_refused_a_key_asks_for_the_next_one() {
        let keys = [key(DESK, &[NIGHT, ATTIC]), key(SPARE, &[NIGHT])];
        let facts = facts(&keys, &[NIGHT, ATTIC]);
        let mut touches = KeyTouches::default();
        touches.answered(DESK, NIGHT, PartyAnswer::Refused);
        assert_eq!(asked(&touches, &facts, NIGHT), Some((SPARE, vec![NIGHT])));
        // Another party may still take it, and the one that refused is asked
        // along with it.
        let other = Some((DESK, vec![ATTIC, NIGHT]));
        assert_eq!(asked(&touches, &facts, ATTIC), other);
        // An answer that never came is no refusal.
        touches.answered(DESK, NIGHT, PartyAnswer::Nothing);
        assert_eq!(
            asked(&touches, &facts, NIGHT).map(|(key, _)| key),
            Some(DESK)
        );
    }

    #[test]
    fn one_key_is_asked_at_a_time_and_none_that_is_being_removed() {
        let keys = [key(DESK, &[NIGHT]), key(SPARE, &[NIGHT])];
        let touches = KeyTouches::default();
        let idle = facts(&keys, &[NIGHT]);
        let state = |facts: &KeyFacts<'_>| {
            let of = |key| (KeyTouches::touch(facts, key), touches.may_ask(facts, key));
            (of(DESK), of(SPARE))
        };
        let ready = (Touch::Ready, true);
        let waits = (Touch::Waits, false);
        assert_eq!(state(&idle), (ready, ready));
        let desk = KeyFacts {
            asking: Asking::Touch(DESK),
            ..idle
        };
        assert_eq!(state(&desk), ((Touch::Asked, false), waits));
        let other = KeyFacts {
            asking: Asking::Other,
            ..idle
        };
        assert_eq!(state(&other), (waits, waits));
        let removing = KeyFacts {
            removing: &[DESK],
            ..idle
        };
        assert_eq!(state(&removing), (waits, ready));
        // A key nobody knows, and one that no connected party lacks.
        assert!(!touches.may_ask(&idle, 99));
        assert!(!touches.may_ask(&facts(&keys, &[ATTIC]), DESK));
    }

    /// The secret comes to hand while the parties are still being asked.
    #[test]
    fn a_touch_is_shown_until_the_parties_have_answered() {
        let keys = [at_hand(DESK, &[NIGHT, ATTIC])];
        let idle = facts(&keys, &[NIGHT, ATTIC]);
        let touches = KeyTouches::default();
        let asking = KeyFacts {
            asking: Asking::Touch(DESK),
            ..idle
        };
        let shown = Some((DESK, vec![NIGHT, ATTIC]));
        assert_eq!(asked(&touches, &asking, NIGHT), shown);
        assert_eq!(touches.missing(&asking, DESK).connected, [NIGHT, ATTIC]);
        assert_eq!(asked(&touches, &idle, NIGHT), None);
    }

    #[test]
    fn a_failed_touch_is_over_with_the_next_that_works() {
        let mut touches = KeyTouches::default();
        touches.failed(DESK);
        touches.failed(DESK);
        assert!(touches.has_failed(DESK));
        assert!(!touches.has_failed(SPARE));
        touches.touched(DESK);
        assert_eq!(touches, KeyTouches::default());
    }

    #[test]
    fn what_was_said_of_a_key_that_is_gone_is_not_said_of_the_next() {
        let mut touches = KeyTouches::default();
        touches.failed(DESK);
        touches.answered(DESK, NIGHT, PartyAnswer::Refused);
        touches.answered(DESK, ATTIC, PartyAnswer::Refused);
        touches.follow(&[key(DESK, &[NIGHT])]);
        assert!(touches.has_failed(DESK));
        // The party of that id is another by now.
        let keys = [key(DESK, &[NIGHT, ATTIC])];
        let facts = facts(&keys, &[NIGHT, ATTIC]);
        assert_eq!(asked(&touches, &facts, NIGHT), None);
        assert!(asked(&touches, &facts, ATTIC).is_some());
        touches.follow(&[]);
        assert_eq!(touches, KeyTouches::default());
    }

    #[test]
    fn the_answers_that_are_remembered_are_bounded() {
        let mut touches = KeyTouches::default();
        for party in 0..=MAX_KEY_ANSWERS as u64 {
            touches.answered(DESK, party, PartyAnswer::Refused);
        }
        assert_eq!(touches.not_taken.len(), MAX_KEY_ANSWERS);
        assert_eq!(touches.not_taken_by(DESK, 0), None);
        assert_eq!(touches.not_taken_by(DESK, 1), Some(true));
    }
}
