//! The freezes of a watched stream in the last minute: how many, how long,
//! and what each of them was.

use parties_core::video::{FreezeCause, ReceiveStats};

use super::super::super::text;
use crate::l10n::decimal;
use crate::model::{FreezeKind, FreezeLine, Health};
use crate::msg;

/// How far back the freezes of a card and of the overlay go: a minute, as
/// the graphs do.
const FREEZE_WINDOW_US: i64 = 60_000_000;

const fn freeze_kind(cause: FreezeCause) -> FreezeKind {
    match cause {
        FreezeCause::Sender => FreezeKind::Sender,
        FreezeCause::Network => FreezeKind::Network,
        FreezeCause::Lost => FreezeKind::Lost,
        FreezeCause::Decode => FreezeKind::Decode,
    }
}

/// "12 s ago · 840 ms · network", with `whose` between the two when it is
/// said, and how many frames were missing for a freeze of lost frames.
fn freeze_text(
    age_us: i64,
    whose: Option<&str>,
    duration_us: i64,
    cause: FreezeCause,
    lost: u32,
) -> String {
    let mut line = msg::freeze_ago(age_us.max(0) / 1_000_000);
    if let Some(whose) = whose {
        line.push_str(" \u{b7} ");
        line.push_str(whose);
    }
    let what = if cause == FreezeCause::Lost && lost > 0 {
        msg::freeze_lost_frames(lost)
    } else {
        freeze_kind(cause).label().to_owned()
    };
    line.push_str(&format!(
        " \u{b7} {} \u{b7} {what}",
        text::whole_millis(duration_us)
    ));
    line
}

/// The freezes of the last minute of a stream.
pub(super) struct Recent {
    pub(super) count: usize,
    longest_us: i64,
    /// A line for each and how long ago it was, the newest first.
    pub(super) lines: Vec<(i64, FreezeLine)>,
}

pub(super) fn recent_freezes(stats: &ReceiveStats, whose: Option<&str>) -> Recent {
    let recent: Vec<_> = stats
        .freeze_log
        .within(stats.at_us, FREEZE_WINDOW_US)
        .collect();
    let longest_us = recent
        .iter()
        .map(|freeze| freeze.duration_us)
        .max()
        .unwrap_or(0);
    let lines = recent
        .iter()
        .rev()
        .map(|freeze| {
            let age = stats.at_us.saturating_sub(freeze.at_us);
            (
                age,
                FreezeLine {
                    text: freeze_text(
                        age,
                        whose,
                        freeze.duration_us,
                        freeze.cause,
                        freeze.frames_lost,
                    ),
                    kind: freeze_kind(freeze.cause),
                },
            )
        })
        .collect();
    Recent {
        count: recent.len(),
        longest_us,
        lines,
    }
}

/// "No freezes in the last minute", or how many and the longest, and how
/// long the stream has been frozen when it is.
pub(super) fn freeze_summary(stats: &ReceiveStats, recent: &Recent) -> (Health, String) {
    let longest = text::whole_millis(recent.longest_us);
    let mut summary = msg::freezes_last_minute(recent.count, &longest);
    if stats.frozen_for_us > 0 {
        summary.push_str(&format!(
            " \u{b7} {}",
            msg::freeze_now(decimal(stats.frozen_for_us as f64 / 1e6, 1))
        ));
        return (Health::Bad, summary);
    }
    (
        if recent.count == 0 {
            Health::Good
        } else {
            Health::Fair
        },
        summary,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_freeze_is_a_line_with_what_it_was() {
        assert_eq!(
            freeze_text(12_400_000, None, 840_200, FreezeCause::Network, 0),
            "12 s ago \u{b7} 840 ms \u{b7} network"
        );
        assert_eq!(
            freeze_text(3_000_000, Some("ivan"), 250_000, FreezeCause::Lost, 12),
            "3 s ago \u{b7} ivan \u{b7} 250 ms \u{b7} lost frames (12)"
        );
        assert_eq!(
            freeze_text(0, None, 400_000, FreezeCause::Sender, 0),
            "0 s ago \u{b7} 400 ms \u{b7} sender"
        );
    }
}
