//! Who gets a seat in a voice channel that is full.

use super::*;

#[test]
fn a_full_voice_channel_takes_only_members_who_may_bypass_the_limit() {
    let mut f = fixture();
    let base_revision = f.h.revision(f.voice);
    f.h.ok(
        f.owner,
        Body::UpdateChannel(v2::UpdateChannel {
            channel_id: f.voice.0,
            base_revision,
            user_limit: Some(1),
            ..Default::default()
        }),
    );
    f.h.join_voice(f.target, f.voice);
    let join = Body::JoinVoice(v2::JoinVoice {
        channel_id: f.voice.0,
        ..Default::default()
    });
    f.h.refused(f.actor, join.clone(), StatusCode::LimitExceeded);
    // Joining again from the session that is inside is not a second seat.
    f.h.ok(f.target, join.clone());

    f.set_permissions(f.granted, Permissions::BYPASS_USER_LIMIT);
    f.h.ok(f.actor, join);
    f.h.check();
}

/// Finding C-21: a member whose connection dropped signs in again before
/// the server gave the dead session up, and joins the room they were in.
/// The seat the older session still holds is their own: it is ended, not
/// counted against the limit of the room.
#[test]
fn a_member_takes_over_the_seat_of_their_older_session_in_a_full_room() {
    let mut f = fixture();
    let base_revision = f.h.revision(f.voice);
    f.h.ok(
        f.owner,
        Body::UpdateChannel(v2::UpdateChannel {
            channel_id: f.voice.0,
            base_revision,
            user_limit: Some(2),
            ..Default::default()
        }),
    );
    let join = || {
        Body::JoinVoice(v2::JoinVoice {
            channel_id: f.voice.0,
            ..Default::default()
        })
    };
    f.h.join_voice(f.target, f.voice);
    f.h.join_voice(f.actor, f.voice);
    f.h.publish(f.actor, v2::TrackKind::Camera, None);
    // The room is full. The actor's connection is gone, the server does
    // not know it yet, and the actor is back.
    f.h.advance(common::SECOND);
    let back = f.h.join(2, "Actor");
    assert_eq!(back.user, f.actor.user);
    f.h.ok(back, join());

    assert_eq!(f.h.world.session_voice_channel(back.session), Some(f.voice));
    assert_eq!(
        f.h.world.session_voice_channel(f.actor.session),
        None,
        "the older session lost its seat"
    );
    assert_eq!(
        f.h.world.session_voice_channel(f.target.session),
        Some(f.voice)
    );
    // The older session is still connected: it lost a seat, not its
    // connection, and what it published is over.
    assert!(
        f.h.world
            .sessions()
            .any(|session| session == f.actor.session)
    );
    assert!(f.h.closed.is_empty());
    assert!(f.h.mirror(f.target).tracks.is_empty());
    assert_eq!(f.h.mirror(f.target).voice.len(), 2, "two seats, as before");
    f.h.check();

    // The older session cannot take the seat back from the newer one, and
    // a seat of somebody else is nobody's to take.
    f.h.refused(f.actor, join(), StatusCode::LimitExceeded);
    let other = f.h.join(40, "Other");
    f.h.refused(other, join(), StatusCode::LimitExceeded);
    f.h.check();

    // In a room with space the same member sits twice, as before: two
    // devices are two seats.
    let base_revision = f.h.revision(f.voice);
    f.h.ok(
        f.owner,
        Body::UpdateChannel(v2::UpdateChannel {
            channel_id: f.voice.0,
            base_revision,
            user_limit: Some(3),
            ..Default::default()
        }),
    );
    f.h.ok(f.actor, join());
    assert_eq!(f.h.world.session_voice_channel(back.session), Some(f.voice));
    assert_eq!(
        f.h.world.session_voice_channel(f.actor.session),
        Some(f.voice)
    );
    f.h.check();
}
