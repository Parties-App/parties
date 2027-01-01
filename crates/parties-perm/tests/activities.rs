//! Who starts an activity of a plugin and who ends it
//! (`docs/architecture/21-plugins.md` section 8).

use parties_perm::activities::{
    StartRefusal, Starter, Starting, check_end_activity, check_start_activity, manages_activity,
    plays_aux_audio, takes_part,
};
use parties_perm::{Denied, Permissions};

const VIEW: Permissions = Permissions::VIEW_CHANNEL;
const USE: Permissions = Permissions::USE_ACTIVITIES;
const CONNECT: Permissions = Permissions::CONNECT;
const AUX: Permissions = Permissions::USE_AUX_AUDIO;
const MUTE: Permissions = Permissions::MUTE_MEMBERS;
const MANAGE: Permissions = Permissions::MANAGE_CHANNELS;

const fn missing(permissions: Permissions) -> Denied {
    Denied::MissingPermissions(permissions)
}

const QUIET: Starting = Starting {
    in_voice_channel: true,
    plays_sound: false,
};
const LOUD: Starting = Starting {
    in_voice_channel: true,
    plays_sound: true,
};

#[test]
fn whoever_starts_one_needs_to_take_part() {
    let starts = |held, what| {
        let who = Starter {
            held,
            is_in_room: false,
            is_muted: true,
        };
        check_start_activity(who, what)
    };
    let in_text = Starting {
        in_voice_channel: false,
        plays_sound: true,
    };
    let cases = [
        // A text channel has no sound: nothing more is asked.
        (VIEW | USE, in_text, Ok(())),
        (VIEW, in_text, Err(missing(USE))),
        (USE, in_text, Err(missing(VIEW))),
        (VIEW | USE | CONNECT, QUIET, Ok(())),
        (VIEW | USE, QUIET, Err(missing(CONNECT))),
        (VIEW | CONNECT, QUIET, Err(missing(USE))),
    ];
    for (held, what, expected) in cases {
        let expected = expected.map_err(StartRefusal::Denied);
        assert_eq!(starts(held, what), expected, "{held:?} {what:?}");
    }
}

#[test]
fn sound_is_brought_by_who_is_there_and_is_heard() {
    let all = takes_part(true) | AUX;
    let starts = |held, is_in_room, is_muted| {
        let who = Starter {
            held,
            is_in_room,
            is_muted,
        };
        check_start_activity(who, LOUD)
    };
    assert_eq!(starts(all, true, false), Ok(()));
    let without = starts(takes_part(true), true, false);
    assert_eq!(without, Err(StartRefusal::Denied(missing(AUX))));
    assert_eq!(starts(all, false, true), Err(StartRefusal::NotInRoom));
    assert_eq!(starts(all, true, true), Err(StartRefusal::Muted));
    assert!(plays_aux_audio(AUX, false) && !plays_aux_audio(AUX, true));
    assert!(!plays_aux_audio(VIEW, false));
}

#[test]
fn one_is_ended_by_who_started_it_and_by_who_manages_it() {
    let nothing = Permissions::EMPTY;
    assert_eq!(check_end_activity(nothing, true, false), Ok(()));
    for (held, plays_sound, may) in [
        (nothing, true, false),
        (MUTE, false, false),
        (MUTE, true, true),
        (MANAGE, false, true),
        (MANAGE, true, true),
    ] {
        let expected = if may { Ok(()) } else { Err(missing(MANAGE)) };
        assert_eq!(check_end_activity(held, false, plays_sound), expected);
        assert_eq!(manages_activity(held, plays_sound), expected);
    }
}
