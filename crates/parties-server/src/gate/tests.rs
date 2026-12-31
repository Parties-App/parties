//! What requests need.

use super::*;

#[test]
fn the_catalogue_has_seventy_five_requests_and_the_bulk_ones_are_never_audited() {
    assert_eq!(RequestKind::ALL.len(), 75);
    for &kind in RequestKind::ALL {
        if kind.is_bulk() {
            assert!(!is_administrative(kind), "{}", kind.name());
        }
        if matches!(
            kind.area(),
            Area::Structure | Area::Roles | Area::Moderation
        ) {
            // A report is not an act of administration, and the log
            // does not name who made it.
            assert_eq!(
                is_administrative(kind),
                kind != RequestKind::SubmitReport,
                "{}",
                kind.name()
            );
        }
        if kind.area() == Area::Plugins {
            // The log and the list of the plugins are only read, and what runs
            // of one belongs to the members.
            let reads = kind.is_bulk() || kind == RequestKind::FetchPluginLog;
            let uses = matches!(
                kind,
                RequestKind::StartActivity | RequestKind::EndActivity | RequestKind::RunCommand
            );
            assert_eq!(is_administrative(kind), !reads && !uses, "{}", kind.name());
        }
        if matches!(kind.area(), Area::Session | Area::Voice) {
            assert_eq!(
                is_administrative(kind),
                kind == RequestKind::LeaveServer,
                "{}",
                kind.name()
            );
        }
    }
    assert!(served_by_connection(RequestKind::LinkReport));
    assert!(completed_by_connection(RequestKind::FetchServerStats));
    let body = Body::JoinVoice(v2::JoinVoice::default());
    assert_eq!(requirement(&body).kind, RequestKind::JoinVoice);
}

#[test]
fn a_refusal_names_its_rule_and_its_bits() {
    let status = status_of_denied(&Denied::MissingPermissions(Permissions::KICK_MEMBERS));
    assert_eq!(status.code, StatusCode::PermissionDenied as i32);
    assert_eq!(status.missing_permissions, Permissions::KICK_MEMBERS.bits());
    assert_eq!(status.rule, HierarchyRule::Unspecified as i32);

    let status = status_of_denied(&Denied::EqualRank);
    assert_eq!(status.code, StatusCode::PermissionDenied as i32);
    assert_eq!(status.rule, HierarchyRule::H7 as i32);

    let status = status_of_denied(&Denied::PermissionEscalation(Permissions::SPEAK));
    assert_eq!(status.rule, HierarchyRule::H4 as i32);
    assert_eq!(status.missing_permissions, Permissions::SPEAK.bits());

    let status = status_of_denied(&Denied::OverlappingOverwrite(Permissions::SPEAK));
    assert_eq!(status.code, StatusCode::Invalid as i32);
    assert_eq!(status.rule, HierarchyRule::Unspecified as i32);
}

#[test]
fn the_permission_to_publish_depends_on_the_kind_of_track() {
    let publish = |kind: v2::TrackKind| {
        requirement(&Body::PublishTrack(v2::PublishTrack {
            kind: kind as i32,
            ..Default::default()
        }))
    };
    assert_eq!(publish(v2::TrackKind::Voice).all_of, Permissions::EMPTY);
    assert_eq!(
        publish(v2::TrackKind::Screen).all_of,
        Permissions::STREAM_SCREEN
    );
    assert_eq!(
        publish(v2::TrackKind::ScreenAudio).all_of,
        Permissions::STREAM_SCREEN
    );
    assert_eq!(
        publish(v2::TrackKind::Camera).all_of,
        Permissions::STREAM_CAMERA
    );
    assert_eq!(
        publish(v2::TrackKind::AuxAudio).all_of,
        Permissions::USE_AUX_AUDIO
    );
    assert_eq!(publish(v2::TrackKind::Voice).place, Place::VoiceChannel);
}

#[test]
fn a_request_about_oneself_and_one_about_someone_else_need_different_things() {
    let nickname = |user_id| {
        requirement(&Body::SetNickname(v2::SetNickname {
            user_id,
            nickname: "x".to_owned(),
        }))
    };
    assert_eq!(nickname(0).all_of, Permissions::CHANGE_NICKNAME);
    assert_eq!(nickname(0).hierarchy, Hierarchy::None);
    assert_eq!(nickname(7).all_of, Permissions::MANAGE_NICKNAMES);
    assert_eq!(nickname(7).hierarchy, Hierarchy::TargetMember(UserId(7)));

    let ban = |user_id| {
        requirement(&Body::BanMember(v2::BanMember {
            user_id,
            ..Default::default()
        }))
    };
    assert_eq!(ban(7).hierarchy, Hierarchy::TargetMember(UserId(7)));

    let search = |channel_id| {
        requirement(&Body::SearchMessages(v2::SearchMessages {
            channel_id,
            ..Default::default()
        }))
    };
    assert_eq!(search(0).place, Place::Server);
    assert_eq!(search(4).place, Place::Channel(ChannelId(4)));
    assert_eq!(search(4).all_of, READ_CHAT);
}
