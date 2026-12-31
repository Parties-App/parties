//! A channel a member may not view is, for them, none.

use super::*;

#[test]
fn a_hidden_channel_is_answered_like_one_that_does_not_exist() {
    let mut checked = 0;
    for &kind in RequestKind::ALL {
        let mut f = fixture();
        let body = prepare(&mut f, kind);
        let channel = match requirement(&body).place {
            Place::Channel(channel) => channel,
            // The samples that name a message name one of this channel.
            Place::Message(_) => f.text,
            // And so does the activity.
            Place::Activity(_) => f.text,
            _ => continue,
        };
        // The actor holds everything a request could need: only visibility
        // stands in the way.
        f.set_permissions(
            f.granted,
            Permissions::MANAGE_CHANNELS
                | Permissions::MANAGE_ROLES
                | Permissions::MANAGE_MESSAGES
                | Permissions::PIN_MESSAGES,
        );
        checked += 1;

        let everyone = f.h.everyone();
        f.h.overwrite_role(
            f.owner,
            channel,
            everyone,
            Permissions::EMPTY,
            Permissions::VIEW_CHANNEL,
        );
        assert!(!f.h.mirror(f.actor).channels.contains_key(&channel.0));
        let hidden = send(&mut f.h, f.actor, body.clone(), "");
        assert_eq!(code(&hidden), StatusCode::NotFound, "{}", kind.name());

        // The same request for a channel or a message that never existed.
        let mut absent = body.clone();
        match &mut absent {
            Body::JoinVoice(request) => request.channel_id = 999,
            Body::CreateChannel(request) => request.parent_id = 999,
            Body::UpdateChannel(request) => request.channel_id = 999,
            Body::DeleteChannel(request) => request.channel_id = 999,
            Body::ReorderChannels(request) => request.parent_id = 999,
            Body::SetOverwrite(request) => request.channel_id = 999,
            Body::DeleteOverwrite(request) => request.channel_id = 999,
            Body::SyncChannelPermissions(request) => request.channel_id = 999,
            Body::SendMessage(request) => request.channel_id = 999,
            Body::AckRead(request) => request.channel_id = 999,
            Body::Typing(request) => request.channel_id = 999,
            Body::BeginUpload(request) => request.channel_id = 999,
            Body::FetchHistory(request) => request.channel_id = 999,
            Body::SearchMessages(request) => request.channel_id = 999,
            Body::FetchPins(request) => request.channel_id = 999,
            Body::StartActivity(request) => request.channel_id = 999,
            Body::RunCommand(request) => request.channel_id = 999,
            Body::EndActivity(request) => request.activity_id = 999,
            Body::EditMessage(request) => request.message_id = 999,
            Body::DeleteMessage(request) => request.message_id = 999,
            Body::AddReaction(request) => request.message_id = 999,
            Body::RemoveReaction(request) => request.message_id = 999,
            Body::PinMessage(request) => request.message_id = 999,
            Body::UnpinMessage(request) => request.message_id = 999,
            Body::SubmitReport(request) => {
                request.subject = Some(v2::submit_report::Subject::MessageId(999));
            }
            other => panic!("{other:?} names no channel"),
        }
        let missing = send(&mut f.h, f.actor, absent, "");
        assert_eq!(code(&missing), StatusCode::NotFound, "{}", kind.name());
        assert_eq!(
            hidden.status,
            missing.status,
            "{}: the two refusals are the same",
            kind.name()
        );
        f.h.check();
    }
    // Creating and reordering inside a hidden category is the next test:
    // their samples act at the top level.
    assert_eq!(
        checked, 23,
        "every request whose sample names a channel, a message or an activity"
    );
}

#[test]
fn the_parent_of_a_new_channel_and_the_destination_of_a_move_must_be_visible() {
    let mut f = fixture();
    f.set_permissions(f.granted, Permissions::MANAGE_CHANNELS);
    let everyone = f.h.everyone();
    f.h.overwrite_role(
        f.owner,
        f.category,
        everyone,
        Permissions::EMPTY,
        Permissions::VIEW_CHANNEL,
    );

    let create = Body::CreateChannel(v2::CreateChannel {
        kind: v2::ChannelKind::Text as i32,
        parent_id: f.category.0,
        name: "sneaky".to_owned(),
        ..Default::default()
    });
    f.h.refused(f.actor, create, StatusCode::NotFound);
    let reorder = Body::ReorderChannels(v2::ReorderChannels {
        parent_id: f.category.0,
        channel_ids: vec![f.child.0],
    });
    f.h.refused(f.actor, reorder, StatusCode::NotFound);
    let base_revision = f.h.revision(f.text);
    let moved = Body::UpdateChannel(v2::UpdateChannel {
        channel_id: f.text.0,
        base_revision,
        parent_id: Some(f.category.0),
        ..Default::default()
    });
    f.h.refused(f.actor, moved, StatusCode::NotFound);
    f.h.check();
}

// ----------------------------------------------------------------------
// Hierarchy rules, with the rule the client is told
// ----------------------------------------------------------------------
