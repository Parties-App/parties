//! How much somebody may press.

use std::collections::BTreeMap;

use parties_plugin::MemberId;

/// So many presses of one member are heard in [`PRESSES_MS`], on all their pages
/// and at all tables together. Nobody who plays comes near it.
pub const MAX_PRESSES: u32 = 20;
pub const PRESSES_MS: u64 = 10_000;

/// Who pressed something lately, and how often.
#[derive(Default)]
pub struct Presses(BTreeMap<MemberId, Lately>);

struct Lately {
    since: u64,
    count: u32,
}

impl Presses {
    /// Counts one more, and says whether it is heard.
    pub fn count(&mut self, member: MemberId, now: u64) -> bool {
        let is_over = |lately: &Lately| lately.since + PRESSES_MS <= now;
        if self.0.get(&member).is_none_or(is_over) {
            // So there are never more than those of this time.
            self.0.retain(|_, lately| !is_over(lately));
            let since = now;
            self.0.insert(member, Lately { since, count: 0 });
        }
        let Some(lately) = self.0.get_mut(&member) else {
            return false;
        };
        lately.count = lately.count.saturating_add(1);
        lately.count <= MAX_PRESSES
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_presses_too_much_is_heard_again_later_and_the_others_all_the_while() {
        let mut presses = Presses::default();
        let heard = (0..50).filter(|_| presses.count(1, 1_000)).count();
        assert_eq!(heard, MAX_PRESSES as usize);
        assert!(presses.count(2, 1_000));
        assert!(!presses.count(1, 1_000 + PRESSES_MS - 1));
        assert!(presses.count(1, 1_000 + PRESSES_MS));
    }

    #[test]
    fn nobody_is_remembered_for_longer() {
        let mut presses = Presses::default();
        for member in 0..1_000 {
            presses.count(member, member * 100);
        }
        assert!(presses.0.len() <= 101, "{}", presses.0.len());
    }
}
