//! What the owner of a party does with its plugins, and somebody else who
//! manages it, behind the window and against the real server.

#![cfg(feature = "live")]

mod live_support;

use live_support::plugins::{
    MUSIC, approval, channels, chosen, head, install, listed, member, open_the_page, owner, page,
    press, stands,
};
use live_support::{Live, POLL, real::RealServer, soon, video::failures};
use parties_core::SessionHandle;
use parties_perm::Permissions;
use parties_proto::v2::{self, ChannelKind, PluginCause, PluginState, overwrite::Target};
use parties_testkit::TestPlugin;
use parties_ui::Command;
use parties_ui::commands::PluginCommand;
use parties_ui::model::{
    AdminChannel, PartySettingsPage, PluginDialog, PluginHead, PluginsOffer, Prompt, RoomId,
    ShellState,
};

const OTHER: &str = "org.example.other";

/// A plugin that asks for nothing but to write into its channels.
fn quiet(version: &str) -> TestPlugin {
    TestPlugin::new(MUSIC, version)
        .asking("chat-post = true")
        .with_texts("name = Music\nsummary = Plays.\nlabel = A setting\n")
}

fn turn(on: bool) -> PluginCommand {
    let plugin = MUSIC.to_owned();
    PluginCommand::Turn { plugin, on }
}

/// Approves what stands on the page of `state`.
fn approve(state: &ShellState, turns_on: bool) -> PluginCommand {
    let approval = approval(state).expect("it can be approved").clone();
    PluginCommand::Approve { approval, turns_on }
}

/// A voice channel, which everybody sees or nobody but who manages all.
async fn new_channel(owner: &SessionHandle, name: &str, is_seen: bool) -> u64 {
    let hidden = v2::Overwrite {
        deny: Permissions::VIEW_CHANNEL.bits(),
        target: Some(Target::RoleId(owner.state().everyone_role_id)),
        ..v2::Overwrite::default()
    };
    let channel = v2::CreateChannel {
        kind: ChannelKind::Voice as i32,
        name: name.to_owned(),
        overwrites: if is_seen { Vec::new() } else { vec![hidden] },
        ..v2::CreateChannel::default()
    };
    soon(owner.request(channel))
        .await
        .expect("a channel")
        .expect("seen")
        .id
}

/// Opens the dialog about the channels of the plugin.
async fn choose_channels(live: &Live, what: &str, count: usize) -> ShellState {
    press(live, PluginCommand::ChooseChannels(MUSIC.to_owned()));
    live.until(what, |state| {
        channels(state).is_some_and(|all| all.len() == count)
    })
    .await
}

fn set_channel(live: &Live, channel: u64, on: bool) {
    let channel = AdminChannel::Voice(RoomId(channel));
    press(live, PluginCommand::SetChannel { channel, on });
}

/// Approved without being turned on, then on, then off: each shows at once
/// where it goes, and the party has it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_is_approved_and_turned_on_and_off() {
    let server = RealServer::start(161);
    let (mila, session) = owner(&server, 162).await;
    open_the_page(&mila, 0).await;
    // It stands there although nobody told the window of it.
    install(&session, &quiet("1.0.0")).await;
    let state = mila
        .until("a plugin that waits", |state| approval(state).is_some())
        .await;
    assert_eq!(page(&state).rows[0].name, "Music");
    let shown = chosen(&state);
    assert_eq!(shown.summary, "Plays.");
    assert_eq!(shown.version, "Version 1.0.0, made by The tests.");
    let abilities = chosen(&state).abilities.as_ref().expect("it was read");
    assert_eq!(abilities.len(), 1);

    press(&mila, approve(&state, false));
    let state = mila
        .until("that it is approved and off", |state| stands(state, false))
        .await;
    assert_eq!(failures(&state), [""; 0]);
    let there = &listed(&session).await[0].info;
    assert_eq!((there.state(), there.enabled), (PluginState::Off, false));
    assert!(there.abilities.iter().all(|ability| ability.approved));

    for on in [true, false] {
        // The second press finds the first under way.
        press(&mila, turn(on));
        press(&mila, turn(on));
        let what = "the switch where it was put";
        let state = mila.until(what, |state| stands(state, on)).await;
        assert_eq!(failures(&state), [""; 0]);
        assert_eq!(listed(&session).await[0].info.enabled, on);
    }
    mila.core.stop().await;
    server.shutdown().await;
}

/// The page approves what it shows. Another package of the same version is
/// not that: the person is told, sees it, and can approve it then.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_is_not_on_the_page_is_not_approved_from_it() {
    let server = RealServer::start(163);
    let (mila, session) = owner(&server, 164).await;
    install(&session, &quiet("1.0.0")).await;
    let shown = open_the_page(&mila, 1).await;
    let old = approval(&shown).expect("it can be approved").sha512.clone();

    let another = quiet("1.0.0").with_file("l10n/de.ftl", b"name = Musik\n".to_vec());
    install(&session, &another).await;
    // What was shown, whether or not the page has the new list by now.
    press(&mila, approve(&shown, true));
    let state = mila
        .until("the other package, and that it was refused", |state| {
            let new = approval(state).is_some_and(|now| now.sha512 != old);
            new && !failures(state).is_empty()
        })
        .await;
    let failed = failures(&state);
    assert_eq!(failed.len(), 1);
    assert!(
        failed[0].starts_with("Could not approve Music."),
        "{failed:?}"
    );
    let there = &listed(&session).await[0].info;
    assert_eq!(there.state(), PluginState::NeedsApproval);
    assert!(!there.enabled, "it was not turned on either");

    press(&mila, approve(&state, true));
    mila.until("that it is on", |state| stands(state, true))
        .await;
    assert!(listed(&session).await[0].info.enabled);
    mila.core.stop().await;
    server.shutdown().await;
}

/// Three switches one after another, none waiting for the one before: the
/// party ends up with all of them. A channel that comes and goes meanwhile
/// comes and goes in the dialog.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn quick_switches_of_channels_all_count() {
    let server = RealServer::start(165);
    let (mila, session) = owner(&server, 166).await;
    let mut rooms = Vec::new();
    for name in ["One", "Two"] {
        rooms.push(new_channel(&session, name, true).await);
    }
    let voice = "[activity]\nchannels = [\"voice\"]\nopens = \"nothing\"\n";
    install(&session, &quiet("1.0.0").with_settings(voice)).await;
    open_the_page(&mila, 1).await;
    // Those two, and the one a new server has: a new plugin is on in all.
    let state = choose_channels(&mila, "three channels", 3).await;
    let first = channels(&state).expect("the dialog");
    assert!(first.iter().all(|one| one.1), "{first:?}");
    let lobby = first.iter().map(|one| one.0);
    let lobby = lobby
        .filter(|name| !["One", "Two"].contains(name))
        .collect::<String>();
    rooms.push(new_channel(&session, "Three", true).await);
    mila.until("a fourth, in which it is off", |state| {
        channels(state).is_some_and(|all| all.len() == 4 && all.contains(&("Three", false)))
    })
    .await;

    set_channel(&mila, rooms[0], false);
    set_channel(&mila, rooms[1], false);
    set_channel(&mila, rooms[2], true);
    set_channel(&mila, rooms[0], true);
    let is_as_put =
        |there: &[u64]| there.len() == 3 && there.contains(&rooms[0]) && there.contains(&rooms[2]);
    soon(async {
        while !is_as_put(&listed(&session).await[0].info.channel_ids) {
            tokio::time::sleep(POLL).await;
        }
    })
    .await;
    let named = format!("{lobby}, One and Three");
    let state = mila
        .until("the switches where they were put", |state| {
            page(state)
                .chosen
                .as_ref()
                .is_some_and(|one| one.channels == named)
        })
        .await;
    let on: Vec<_> = channels(&state).expect("the dialog");
    let on: Vec<_> = on.iter().filter(|one| one.1).map(|one| one.0).collect();
    assert_eq!(on, [&lobby[..], "One", "Three"]);
    assert_eq!(failures(&state), [""; 0]);

    let gone = v2::DeleteChannel {
        channel_id: rooms[0],
    };
    soon(session.request(gone)).await.expect("deleted");
    mila.until("three channels again", |state| {
        channels(state).is_some_and(|all| all.len() == 3 && all.iter().all(|one| one.0 != "One"))
    })
    .await;
    mila.core.stop().await;
    server.shutdown().await;
}

/// Asked, pressed twice, and gone once: a second removal would be of a plugin
/// that is not there, and refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_is_removed_once() {
    let server = RealServer::start(167);
    let (mila, session) = owner(&server, 168).await;
    install(&session, &quiet("1.0.0")).await;
    install(&session, &TestPlugin::new(OTHER, "1.0.0")).await;
    open_the_page(&mila, 2).await;
    press(&mila, PluginCommand::Select(MUSIC.to_owned()));
    press(&mila, PluginCommand::AskRemove(MUSIC.to_owned()));
    let asks = |state: &ShellState| match &state.prompt {
        Some(Prompt::Plugin(PluginDialog::Remove(removal))) => Some(removal.keep_files),
        _ => None,
    };
    mila.until("the question", |state| asks(state) == Some(true))
        .await;
    press(&mila, PluginCommand::KeepFiles(false));
    mila.dispatch(Command::AcceptPrompt);
    mila.dispatch(Command::AcceptPrompt);
    let state = mila
        .until("the other one alone", |state| {
            asks(state).is_none() && page(state).rows.len() == 1
        })
        .await;
    assert_eq!(chosen(&state).id, OTHER);
    assert_eq!(failures(&state), [""; 0]);
    assert_eq!(listed(&session).await.len(), 1);
    mila.core.stop().await;
    server.shutdown().await;
}

/// Somebody else was faster: the window says what did not work, and stops
/// showing what is gone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refusal_is_said_and_the_page_shows_what_is_there() {
    let server = RealServer::start(169);
    let (mila, session) = owner(&server, 170).await;
    open_the_page(&mila, 0).await;
    // A list that came between the removal and the press already lacks the
    // plugin, and then nothing is asked for: it is tried again.
    soon(async {
        loop {
            install(&session, &quiet("1.0.0")).await;
            let what = "a plugin that waits";
            let shown = mila.until(what, |state| approval(state).is_some()).await;
            let gone = v2::RemovePlugin {
                plugin_id: MUSIC.to_owned(),
                keep_files: false,
            };
            soon(session.request(gone)).await.expect("removed");
            press(&mila, approve(&shown, true));
            let without = |state: &ShellState| page(state).rows.is_empty();
            let state = mila.until("a page without it", without).await;
            assert!(head(&state).is_none());
            if let Some(failed) = failures(&state).first() {
                assert!(failed.starts_with("Could not approve Music."), "{failed}");
                break;
            }
        }
    })
    .await;
    mila.core.stop().await;
    server.shutdown().await;
}

/// The server ended often and turned all plugins off. One is turned on again
/// by hand, the rest left off with one press, which settles them for the
/// party too.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_rest_of_what_the_server_turned_off_is_left_off() {
    let server = RealServer::start(171);
    let (mila, session) = owner(&server, 172).await;
    for id in [MUSIC, OTHER] {
        install(&session, &TestPlugin::new(id, "1.0.0")).await;
    }
    for plugin in listed(&session).await {
        soon(session.request(plugin.approval()))
            .await
            .expect("approved");
        let on = v2::EnablePlugin {
            plugin_id: plugin.info.id.clone(),
            enabled: true,
        };
        soon(session.request(on)).await.expect("on");
    }
    // What the server writes down when it ended three times in a row.
    let server = server
        .restart_having(171, |dir| {
            let file = dir.join("plugins").join("notes");
            let notes = std::fs::read_to_string(&file).expect("the server wrote it");
            let ended = notes.replace("\"ended_often\":false", "\"ended_often\":true");
            assert_ne!(ended, notes);
            std::fs::write(file, ended).expect("written");
        })
        .await;
    open_the_page(&mila, 2).await;
    mila.until("that the server turned all off", |state| {
        page(state).all_off == PluginsOffer::Offered
    })
    .await;
    press(&mila, PluginCommand::LeaveRestOff);
    press(&mila, PluginCommand::LeaveRestOff);
    let state = mila
        .until("that nothing is left to say", |state| {
            page(state).all_off == PluginsOffer::None
        })
        .await;
    assert_eq!(failures(&state), [""; 0]);
    for plugin in listed(&session).await {
        let state = (plugin.info.enabled, plugin.info.cause());
        assert_eq!(state, (false, PluginCause::TurnedOff), "{}", plugin.info.id);
    }
    mila.core.stop().await;
    server.shutdown().await;
}

/// Nobody but administrators may use activities, until everybody may.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn everybody_is_allowed_to_use_activities() {
    let server = RealServer::start(173);
    let (mila, session) = owner(&server, 174).await;
    let everybody = || {
        let state = session.state();
        let mut roles = state.roles.values();
        let role = roles.find(|role| role.id == state.everyone_role_id);
        role.expect("the role of everybody").clone()
    };
    let before = everybody();
    let may = Permissions::USE_ACTIVITIES.bits();
    assert_ne!(before.permissions & may, 0, "a new server allows them");
    let taken = v2::UpdateRole {
        role_id: before.id,
        base_revision: before.revision,
        permissions: Some(before.permissions & !may),
        ..v2::UpdateRole::default()
    };
    soon(session.request(taken)).await.expect("taken away");
    install(&session, &quiet("1.0.0")).await;
    open_the_page(&mila, 1).await;
    mila.until("that nobody may", |state| {
        page(state).nobody_may == PluginsOffer::Offered
    })
    .await;
    press(&mila, PluginCommand::AllowEverybody);
    press(&mila, PluginCommand::AllowEverybody);
    let state = mila
        .until("that they may", |state| {
            page(state).nobody_may == PluginsOffer::None
        })
        .await;
    assert_eq!(failures(&state), [""; 0]);
    // That, and nothing else of the role.
    soon(async {
        while everybody().permissions != before.permissions {
            tokio::time::sleep(POLL).await;
        }
    })
    .await;
    mila.core.stop().await;
    server.shutdown().await;
}

/// Somebody who manages the party and does not own it: they turn on and off
/// and choose channels, and what works in channels they do not see stays.
/// Without the permission the page is gone.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_manages_the_party_does_what_is_not_the_owners() {
    let server = RealServer::start(175);
    let (mila, session) = owner(&server, 176).await;
    let secret = new_channel(&session, "Board", false).await;
    let open = new_channel(&session, "Open", true).await;
    let voice = "[activity]\nchannels = [\"voice\"]\nopens = \"nothing\"\n";
    install(&session, &quiet("1.0.0").with_settings(voice)).await;
    let set = v2::SetPluginChannels {
        plugin_id: MUSIC.to_owned(),
        channel_ids: vec![secret],
    };
    soon(session.request(set)).await.expect("works there");

    let (jonas, role) = member(&server, &session, 177, Permissions::MANAGE_SERVER).await;
    let state = open_the_page(&jonas, 1).await;
    assert!(!page(&state).is_owner);
    assert_eq!(
        chosen(&state).head,
        PluginHead::Nothing,
        "it waits for the owner"
    );
    assert_eq!(chosen(&state).removes, None);
    let plugin = &listed(&session).await[0];
    soon(session.request(plugin.approval()))
        .await
        .expect("approved");
    jonas
        .until("a plugin that can be turned on", |state| {
            stands(state, false)
        })
        .await;
    press(&jonas, turn(true));
    jonas
        .until("that it is on", |state| stands(state, true))
        .await;
    assert!(listed(&session).await[0].info.enabled);

    let state = choose_channels(&jonas, "what they see", 2).await;
    let Some(Prompt::Plugin(PluginDialog::Channels(dialog))) = &state.prompt else {
        panic!("another dialog");
    };
    assert!(dialog.elsewhere, "it works where they do not see it");
    set_channel(&jonas, open, true);
    jonas
        .until("the channel", |state| {
            channels(state).is_some_and(|all| all.contains(&("Open", true)))
                && page(state)
                    .chosen
                    .as_ref()
                    .is_some_and(|one| one.channels.contains("Open"))
        })
        .await;
    let mut there = listed(&session).await.remove(0).info.channel_ids;
    there.sort_unstable();
    assert_eq!(there, [secret, open]);

    let revision = session.state().roles.get(role).expect("the role").revision;
    let taken = v2::UpdateRole {
        role_id: role,
        base_revision: revision,
        permissions: Some(0),
        ..v2::UpdateRole::default()
    };
    soon(session.request(taken)).await.expect("taken away");
    let state = jonas
        .until("no page and no entry", |state| {
            let pages = &state.party.access.pages;
            state.party_settings != Some(PartySettingsPage::Plugins)
                && !pages.contains(&PartySettingsPage::Plugins)
        })
        .await;
    assert_eq!(state.prompt, None, "the dialog went with it");
    jonas.core.stop().await;
    mila.core.stop().await;
    server.shutdown().await;
}
