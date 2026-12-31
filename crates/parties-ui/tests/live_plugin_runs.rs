//! A plugin that really runs on the server, on the page of its owner: how it
//! starts, what it uses, an update that asks for more, and its files.

#![cfg(feature = "live")]

mod live_support;

#[path = "../../parties-plugin-host/tests/common/guest.rs"]
mod guest;

use live_support::plugins::{
    MUSIC, approval, channels, chosen, install, listed, open_the_page, owner, page, press, stands,
};
use live_support::{Live, POLL, real::RealServer, soon, video::failures};
use parties_core::{SessionHandle, TransferError};
use parties_proto::v2::{self, ChannelKind};
use parties_testkit::TestPlugin;
use parties_ui::Command;
use parties_ui::commands::PluginCommand;
use parties_ui::model::{AbilitySign, PluginDialog, PluginTone, Prompt, ShellState};

/// The plugin that obeys, in this version, asking for what it needs and for
/// `more`.
fn obedient(version: &str, more: &str) -> TestPlugin {
    let needs = "voice-play = true\nvoice-listen = true\nchat-post = true";
    TestPlugin::new(MUSIC, version)
        .asking(&format!("{needs}\n{more}"))
        .with_settings(concat!(
            "[activity]\nchannels = [\"text\"]\nopens = \"nothing\"\n",
            "[[command]]\nname = \"obey\"\nsummary = \"label\"\n"
        ))
        .with_texts("name = Music\nsummary = Plays.\nlabel = A setting\n")
        .with_server(guest::escape())
}

/// Has the plugin do something in a channel, and gives what it says.
async fn obeys(by: &SessionHandle, channel_id: u64, order: &str) -> Option<String> {
    let run = v2::RunCommand {
        plugin_id: MUSIC.to_owned(),
        channel_id,
        name: "obey".to_owned(),
        arguments: order.to_owned(),
    };
    let done = soon(by.request(run)).await.expect("it answers");
    match done.text.and_then(|text| text.kind) {
        Some(v2::plugin_text::Kind::Plain(text)) => Some(text),
        _ => None,
    }
}

/// Approves what stands on the page, turns it on, and waits until it runs.
async fn runs(live: &Live) -> ShellState {
    let state = live
        .until("something to approve", |state| approval(state).is_some())
        .await;
    let approval = approval(&state).expect("it can be approved").clone();
    let turns_on = true;
    press(live, PluginCommand::Approve { approval, turns_on });
    live.until("a plugin that runs", |state| {
        let row = page(state).rows.first();
        stands(state, true) && row.is_some_and(|row| row.stands == "On")
    })
    .await
}

/// Asks about the removal, says what is to become of the files, and removes.
async fn removes(live: &Live, keep_files: bool, files: &str) {
    press(live, PluginCommand::AskRemove(MUSIC.to_owned()));
    live.until("the question with the size of the files", |state| {
        matches!(
            &state.prompt,
            Some(Prompt::Plugin(PluginDialog::Remove(removal)))
                if removal.files.as_deref() == Some(files)
        )
    })
    .await;
    press(live, PluginCommand::KeepFiles(keep_files));
    live.dispatch(Command::AcceptPrompt);
    live.until("a page without it", |state| {
        page(state).rows.is_empty() && state.prompt.is_none()
    })
    .await;
}

/// Installs the plugin, whose files may still be going from before.
async fn installs_again(owner: &SessionHandle, plugin: &TestPlugin) {
    soon(async {
        loop {
            match owner.install_plugin(plugin.pack().into()).await {
                Err(TransferError::Refused(_)) => tokio::time::sleep(POLL).await,
                installed => return installed.expect("installed"),
            }
        }
    })
    .await;
}

/// From a plugin that waits to one that runs, stops, asks for more, and is
/// gone with its files and without.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_runs_and_the_page_says_how() {
    // Built before anything waits for it.
    let first = obedient("1.0.0", "");
    let server = RealServer::start(181);
    let (mila, session) = owner(&server, 182).await;
    install(&session, &first).await;
    let state = open_the_page(&mila, 1).await;
    assert_eq!(page(&state).rows[0].stands, "Off until you approve it");

    // It works in text channels: those are what the dialog offers.
    let channel = session.state().channels_of(ChannelKind::Text)[0].clone();
    press(&mila, PluginCommand::ChooseChannels(MUSIC.to_owned()));
    mila.until("the text channel", |state| {
        channels(state).is_some_and(|all| all == [(&channel.name[..], false)])
    })
    .await;
    let on = PluginCommand::SetChannel {
        channel: parties_ui::model::AdminChannel::Text(parties_ui::model::ChannelId(channel.id)),
        on: true,
    };
    press(&mila, on);
    mila.until("that it is on there", |state| {
        channels(state).is_some_and(|all| all[0].1)
    })
    .await;
    mila.dispatch(Command::CancelPrompt);

    let state = runs(&mila).await;
    assert_eq!(failures(&state), [""; 0]);
    assert!(chosen(&state).notices.is_empty());
    mila.until("what it uses", |state| {
        chosen(state).uses.contains("of memory now")
    })
    .await;
    let written = obeys(&session, channel.id, "file std write a 5000").await;
    assert_eq!(written.as_deref(), Some("ok"));

    // It gives up: the page says that and why, in words of its own.
    let gone = v2::RunCommand {
        plugin_id: MUSIC.to_owned(),
        channel_id: channel.id,
        name: "obey".to_owned(),
        arguments: "give-up the list is empty".to_owned(),
    };
    let _ = soon(session.request(gone)).await;
    mila.until("that it stopped, and why", |state| {
        let row = page(state).rows.first();
        let detail = page(state).chosen.as_ref();
        row.is_some_and(|row| row.tone == PluginTone::Danger)
            && detail.is_some_and(|one| {
                let mut notices = one.notices.iter();
                notices.any(|notice| notice.text.starts_with("The plugin has a fault."))
            })
    })
    .await;
    // It runs again by itself, after five seconds the first time.
    mila.until("that it runs again", |state| {
        page(state)
            .rows
            .first()
            .is_some_and(|row| row.stands == "On")
    })
    .await;

    // An update that wants more is off until the owner says so.
    install(&session, &obedient("1.1.0", "chat-read = true")).await;
    let state = mila
        .until("the update, with what is new", |state| {
            approval(state).is_some_and(|new| new.version == "1.1.0")
        })
        .await;
    let abilities = chosen(&state).abilities.as_ref().expect("it was read");
    let new = abilities.iter().filter(|ability| ability.is_new);
    let new: Vec<_> = new.map(|ability| ability.sign).collect();
    assert_eq!(new, [AbilitySign::Read]);
    runs(&mila).await;
    assert_eq!(listed(&session).await[0].info.version, "1.1.0");

    // Its files stay, and are there for the next one; and then they go.
    removes(&mila, true, "4.9 KB").await;
    installs_again(&session, &first).await;
    mila.until("it again", |state| page(state).rows.len() == 1)
        .await;
    removes(&mila, false, "4.9 KB").await;
    installs_again(&session, &first).await;
    mila.until("it once more, without files", |state| {
        let detail = page(state).chosen.as_ref();
        detail.is_some_and(|one| one.uses.contains("0 B"))
    })
    .await;
    mila.core.stop().await;
    server.shutdown().await;
}
