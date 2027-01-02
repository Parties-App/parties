//! What the owner of the party set. `package/plugin.toml` has the same keys,
//! bounds and defaults.

use parties_plugin::server::Value;

use crate::talk::Blinds;

const MINUTE_MS: u64 = 60_000;

/// What a buy-in brings at least, and at most.
const STACKS: std::ops::RangeInclusive<u64> = 200..=1_000_000;
/// How many seconds somebody has to act.
const SECONDS_TO_ACT: std::ops::RangeInclusive<u64> = 10..=120;

/// How often the blinds of the settings are taken, one step after the other.
/// They stay at the last. Each is a third, a half or once as much more than the
/// one before, so a stack of 100 big blinds is one of 6 after seven steps.
const LEVELS: [u64; 16] = [1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256];
pub const LAST_LEVEL: u32 = LEVELS.len() as u32 - 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// What a buy-in brings.
    pub stack: u64,
    /// So many big blinds are in a stack.
    pub depth: u64,
    /// How long the blinds stay the same. None when they never grow.
    pub growth_ms: Option<u64>,
    /// How long somebody has to act.
    pub act_ms: u64,
    pub buy_in_again: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            stack: 2_000,
            depth: 100,
            growth_ms: None,
            act_ms: 30_000,
            buy_in_again: true,
        }
    }
}

impl Settings {
    /// `ask` gives the value of a key. One that is not there or not of its kind
    /// is the default, and a number is brought within its bounds.
    pub fn read(ask: impl Fn(&str) -> Option<Value>) -> Self {
        let usual = Self::default();
        let number = |key| ask(key)?.number();
        let choice = |key| ask(key)?.text().map(str::to_owned);
        // A number that is none becomes 0, and so the least.
        let within = |bounds: std::ops::RangeInclusive<u64>, number: f64| {
            (number as u64).clamp(*bounds.start(), *bounds.end())
        };
        let depth = match choice("blinds").as_deref() {
            Some("200") => 200,
            Some("50") => 50,
            Some("20") => 20,
            _ => usual.depth,
        };
        let minutes = match choice("blinds-grow").as_deref() {
            Some("10") => Some(10),
            Some("15") => Some(15),
            Some("20") => Some(20),
            Some("30") => Some(30),
            _ => None,
        };
        Self {
            stack: number("stack").map_or(usual.stack, |stack| within(STACKS, stack)),
            depth,
            growth_ms: minutes.map(|minutes| minutes * MINUTE_MS),
            act_ms: number("time-to-act").map_or(usual.act_ms, |seconds| {
                within(SECONDS_TO_ACT, seconds) * 1_000
            }),
            buy_in_again: ask("buy-in-again")
                .and_then(|value| value.is_on())
                .unwrap_or(usual.buy_in_again),
        }
    }

    /// The blinds after so many steps. The big one is even, and the small one
    /// half of it.
    pub fn blinds(&self, level: u32) -> Blinds {
        let times = LEVELS[level.min(LAST_LEVEL) as usize];
        let small = (self.stack / self.depth / 2).max(1) * times;
        Blinds {
            small,
            big: 2 * small,
        }
    }
}
