//! What the editor of channels does, behind the window and against the real
//! server.

#![cfg(feature = "live")]

mod live_support;

use live_support::plugins::{member, owner};
use live_support::{Live, real::RealServer, soon, video::failures};
use parties_core::SessionHandle;
use parties_perm::Permissions;
use parties_proto::v2;
use parties_ui::Command;
use parties_ui::commands::AdminCommand;
use parties_ui::model::{PartySettingsPage, ToastKind};

/// Nobody sees a channel who is not given one.
async fn hide_all(owner: &SessionHandle) {
    let state = owner.state();
    let everyone = state.roles.get(state.everyone_role_id).expect("everyone");
    let hide = v2::UpdateRole {
        role_id: everyone.id,
        base_revision: everyone.revision,
        permissions: Some(everyone.permissions & !Permissions::VIEW_CHANNEL.bits()),
        ..v2::UpdateRole::default()
    };
    soon(owner.request(hide)).await.expect("hidden");
}

fn creates(live: &Live, voice: bool, name: &str) {
    live.dispatch(Command::AskCreateChannel { voice });
    live.model.prompt_name_signal().set(name.to_owned());
    live.dispatch(Command::AcceptPrompt);
}

/// Who may make channels and sees none of them: the room is there, and the
/// window does not say that it could not be made.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_room_that_its_maker_may_not_see_was_made() {
    let server = RealServer::start(181);
    let (mila, session) = owner(&server, 182).await;
    hide_all(&session).await;
    let (jonas, _) = member(&server, &session, 183, Permissions::MANAGE_CHANNELS).await;
    for (voice, name, said) in [
        (true, "Attic", "The room was made, but you cannot see it."),
        (
            false,
            "cellar",
            "The channel was made, but you cannot see it.",
        ),
    ] {
        creates(&jonas, voice, name);
        let state = jonas
            .until("word of the channel", |state| {
                let mut toasts = state.toasts.iter();
                toasts.any(|toast| toast.kind == ToastKind::Done && toast.text == said)
            })
            .await;
        assert_eq!(failures(&state), [""; 0]);
        let there = session.state();
        assert!(there.channels.values().any(|row| row.name == name));
    }
    jonas.core.stop().await;
    mila.core.stop().await;
    server.shutdown().await;
}

/// A save is over once the party has it: the fields follow it from then on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_name_of_a_room_is_saved_and_follows_the_party() {
    let server = RealServer::start(184);
    let (mila, session) = owner(&server, 185).await;
    creates(&mila, true, "Attic");
    mila.dispatch(Command::ShowPartySettings(PartySettingsPage::Channels));
    mila.until("the new room in the editor", |state| {
        state.party_admin.channels.name == "Attic"
    })
    .await;
    let name = &mila.model.admin_texts().channel_name;
    name.set("Loft ".to_owned());
    mila.dispatch(Command::Admin(AdminCommand::CommitChannel));
    let id = soon(async {
        loop {
            let state = session.state();
            if let Some(row) = state.channels.values().find(|row| row.name == "Loft") {
                break row.id;
            }
            tokio::time::sleep(live_support::POLL).await;
        }
    })
    .await;
    mila.until("the name as it is kept", |state| {
        state.party_admin.channels.name == "Loft"
    })
    .await;

    let row = session.state().channels.get(id).expect("the room").clone();
    let renamed = v2::UpdateChannel {
        channel_id: id,
        base_revision: row.revision,
        name: Some("Garret".to_owned()),
        ..v2::UpdateChannel::default()
    };
    soon(session.request(renamed)).await.expect("renamed");
    let state = mila
        .until("the name somebody else gave it", |state| {
            state.party_admin.channels.name == "Garret"
        })
        .await;
    assert_eq!(failures(&state), [""; 0]);
    mila.core.stop().await;
    server.shutdown().await;
}
