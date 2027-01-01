//! What is typed into a field of the party settings just before somebody else
//! changes the same thing, behind the window and against the real server.
//!
//! Typing starts no turn of the driver: here the news of the change is the
//! first one that sees what was typed. Each test types a space after the name
//! on show, which is no change, and then saves something else: the name that
//! somebody else gave meanwhile stays.

#![cfg(feature = "live")]

mod live_support;

use live_support::plugins::owner;
use live_support::{Live, POLL, real::RealServer, soon, video::failures};
use parties_core::{SessionHandle, SessionState};
use parties_proto::v2;
use parties_ui::Command;
use parties_ui::commands::AdminCommand;
use parties_ui::model::{AdminChannel, PartySettingsPage, RoleId, RoomId, ShellState};

/// The party as it is once it has what was saved.
async fn until_it_has(session: &SessionHandle, saved: impl Fn(&SessionState) -> bool) {
    soon(async {
        while !saved(&session.state()) {
            tokio::time::sleep(POLL).await;
        }
    })
    .await;
}

/// Opens the page, and waits until the name stands in its field and the window
/// has nothing left to do.
async fn opens(live: &Live, page: PartySettingsPage, has_name: impl Fn(&ShellState) -> bool) {
    live.dispatch(Command::ShowPartySettings(page));
    live.until("the name in its field", has_name).await;
    live.settled().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_new_topic_takes_no_name_of_a_room_back() {
    let server = RealServer::start(186);
    let (mila, session) = owner(&server, 187).await;
    let attic = v2::CreateChannel {
        name: "Attic".to_owned(),
        kind: v2::ChannelKind::Voice.into(),
        ..v2::CreateChannel::default()
    };
    let made = soon(session.request(attic)).await.expect("an answer");
    let id = made.expect("a room").id;
    mila.until("the room", |state| {
        state.voice_rooms.iter().any(|room| room.id == RoomId(id))
    })
    .await;
    let attic = AdminChannel::Voice(RoomId(id));
    mila.dispatch(Command::Admin(AdminCommand::SelectAdminChannel(attic)));
    opens(&mila, PartySettingsPage::Channels, |state| {
        state.party_admin.channels.name == "Attic"
    })
    .await;

    mila.model
        .admin_texts()
        .channel_name
        .set("Attic ".to_owned());
    let row = session.state().channels.get(id).expect("the room").clone();
    let renamed = v2::UpdateChannel {
        channel_id: id,
        base_revision: row.revision,
        name: Some("Garret".to_owned()),
        ..v2::UpdateChannel::default()
    };
    soon(session.request(renamed)).await.expect("renamed");
    mila.until("the name somebody else gave it", |state| {
        state.party_admin.channels.name == "Garret"
    })
    .await;

    let texts = mila.model.admin_texts();
    texts.channel_topic.set("Under the roof".to_owned());
    mila.dispatch(Command::Admin(AdminCommand::CommitChannel));
    let row = |state: &SessionState| state.channels.get(id).expect("the room").clone();
    until_it_has(&session, |state| row(state).topic == "Under the roof").await;
    assert_eq!(row(&session.state()).name, "Garret");
    assert_eq!(failures(&mila.state()), [""; 0]);
    mila.core.stop().await;
    server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_new_description_takes_no_name_of_the_party_back() {
    let server = RealServer::start(188);
    let (mila, session) = owner(&server, 189).await;
    let name = session.state().settings.name.clone();
    opens(&mila, PartySettingsPage::Overview, |state| {
        state.party_admin.name == name
    })
    .await;

    mila.model.admin_texts().name.set(format!("{name} "));
    let renamed = v2::UpdateServerSettings {
        base_revision: session.state().settings.revision,
        name: Some("Garden".to_owned()),
        ..v2::UpdateServerSettings::default()
    };
    soon(session.request(renamed)).await.expect("renamed");
    let state = mila
        .until("the name somebody else gave it", |state| {
            state.party_admin.name == "Garden"
        })
        .await;
    assert_eq!(state.party_admin.profile_change(), None);

    let texts = mila.model.admin_texts();
    texts.description.set("Roses".to_owned());
    mila.dispatch(Command::Admin(AdminCommand::CommitPartyProfile));
    until_it_has(&session, |state| state.settings.description == "Roses").await;
    assert_eq!(session.state().settings.name, "Garden");
    assert_eq!(failures(&mila.state()), [""; 0]);
    mila.core.stop().await;
    server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_switch_takes_no_name_of_a_role_back() {
    let server = RealServer::start(190);
    let (mila, session) = owner(&server, 191).await;
    let helper = v2::CreateRole {
        name: "Helper".to_owned(),
        ..v2::CreateRole::default()
    };
    let id = soon(session.request(helper)).await.expect("a role").id;
    mila.until("the role", |state| {
        let mut roles = state.party_admin.roles.list.iter();
        roles.any(|role| role.id == RoleId(id))
    })
    .await;
    mila.dispatch(Command::Admin(AdminCommand::SelectRole(RoleId(id))));
    opens(&mila, PartySettingsPage::Roles, |state| {
        state.party_admin.roles.draft.name == "Helper"
    })
    .await;

    mila.model.admin_texts().role_name.set("Helper ".to_owned());
    let row = session.state().roles.get(id).expect("the role").clone();
    let renamed = v2::UpdateRole {
        role_id: id,
        base_revision: row.revision,
        name: Some("Guardian".to_owned()),
        ..v2::UpdateRole::default()
    };
    soon(session.request(renamed)).await.expect("renamed");
    let state = mila
        .until("the name somebody else gave it", |state| {
            state.party_admin.roles.draft.name == "Guardian"
        })
        .await;
    assert!(!state.party_admin.roles.unsaved());

    mila.dispatch(Command::Admin(AdminCommand::SetRoleHoisted(true)));
    mila.dispatch(Command::Admin(AdminCommand::SaveRole));
    let row = |state: &SessionState| state.roles.get(id).expect("the role").clone();
    until_it_has(&session, |state| row(state).hoisted).await;
    assert_eq!(row(&session.state()).name, "Guardian");
    assert_eq!(failures(&mila.state()), [""; 0]);
    mila.core.stop().await;
    server.shutdown().await;
}
