//! The moments in the texts of plugins, in the time zone of the user. One test:
//! the zone is one for the process.

#![cfg(feature = "live")]

use std::sync::Arc;

use parties_proto::limits::MAX_PLUGIN_MOMENT_MS;
use parties_proto::v2::{PluginMoment, PluginMomentPart};
use parties_ui::live::text::{moment, set_local_offset};

const HOUR: i32 = 60 * 60;
/// The last Sundays of March and of October 2026, 01:00 UTC.
const SUMMER_BEGINS: i64 = 1_774_746_000_000;
const SUMMER_ENDS: i64 = 1_792_890_000_000;

/// Two hours ahead of UTC, and three in summer.
fn offset(unix_ms: i64) -> i32 {
    if (SUMMER_BEGINS..SUMMER_ENDS).contains(&unix_ms) {
        3 * HOUR
    } else {
        2 * HOUR
    }
}

#[test]
fn a_moment_is_written_in_the_time_of_the_user() {
    let written = |at_ms: i64, part: PluginMomentPart| {
        let at_ms = u64::try_from(at_ms).expect("after 1970");
        let part = part.into();
        moment(&PluginMoment { at_ms, part })
    };
    let (time, day) = (PluginMomentPart::Time, PluginMomentPart::Day);
    let both = PluginMomentPart::DayAndTime;
    // The last millisecond of winter and the first of summer, and back again.
    let before = SUMMER_BEGINS - 1;
    set_local_offset(Some(Arc::new(offset)));
    assert_eq!(written(before, both), "29 Mar 2026 02:59");
    assert_eq!(written(SUMMER_BEGINS, both), "29 Mar 2026 04:00");
    assert_eq!(written(SUMMER_ENDS - 1, time), "03:59");
    assert_eq!(written(SUMMER_ENDS, time), "03:00");
    // 21:30 UTC is the next day there in summer, and the same one in winter.
    let evening = 21 * 3_600_000 + 30 * 60_000;
    let (winter, summer) = (1_768_348_800_000, 1_783_987_200_000);
    assert_eq!(written(winter + evening, both), "14 Jan 2026 23:30");
    assert_eq!(written(winter + evening, day), "14 Jan 2026");
    assert_eq!(written(summer + evening, both), "15 Jul 2026 00:30");
    assert_eq!(written(summer + evening, day), "15 Jul 2026");
    assert_eq!(written(summer + evening, time), "00:30");
    // A part of a later version, and the last moment there is.
    let later = |at_ms| moment(&PluginMoment { at_ms, part: 99 });
    assert_eq!(later(0), "1 Jan 1970 02:00");
    assert_eq!(later(MAX_PLUGIN_MOMENT_MS), "1 Jan 10000 01:59");
}
