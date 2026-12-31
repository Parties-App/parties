//! A plugin that runs on the real server (`plugins/escape`), and what a test
//! has it do.

// Every test binary uses a different part of this module.
#![allow(dead_code)]

#[path = "../../../parties-plugin-host/tests/common/guest.rs"]
pub mod guest;

use core::time::Duration;

use parties_core::{
    Connect, Page, PageEvent, PageId, PageState, RequestError, ServerRef, SessionHandle,
    SessionReader,
};
use parties_proto::v2::{self, plugin_text};
use parties_testkit::TestPlugin;

use super::support::{Client, soon, wait_for};

pub const MUSIC: &str = "org.example.music";

/// How long the server may take to compile the plugin and let it run.
pub const RUNS_WITHIN: Duration = Duration::from_secs(60);

pub async fn sign_in(client: &Client, reference: ServerRef) -> SessionHandle {
    let connected = soon(client.engine.connect(reference)).await;
    let Connect::Connected(session) = connected.expect("the server admits it") else {
        panic!("a link vouches for the key");
    };
    client.engine.session(session).expect("the session")
}

/// The plugin of the tests in this version.
fn plugin(version: &str) -> TestPlugin {
    that_obeys(
        version,
        "[activity]\nchannels = [\"text\"]\nopens = \"nothing\"\n",
    )
}

/// The same, with other lines before its command in the manifest.
pub fn that_obeys(version: &str, manifest: &str) -> TestPlugin {
    let command = "[[command]]\nname = \"obey\"\nsummary = \"label\"\n";
    TestPlugin::new(MUSIC, version)
        .asking("voice-play = true\nvoice-listen = true\nchat-post = true")
        .with_settings(&format!("{manifest}{command}"))
        .with_server(guest::escape())
}

/// Turns the plugin of the tests on in a channel, and waits until it runs.
pub async fn plays_in(owner: &SessionHandle, reader: &mut SessionReader, channel: u64) {
    installs(owner, "1.0.0").await;
    turns_on(owner, reader, channel).await;
}

/// The same with the version 1.0.0 that is installed.
pub async fn turns_on(owner: &SessionHandle, reader: &mut SessionReader, channel: u64) {
    let plugin_id = MUSIC.to_owned();
    let approve = v2::ApprovePlugin {
        plugin_id: plugin_id.clone(),
        version: "1.0.0".to_owned(),
        capabilities: ["voice-play", "voice-listen", "chat-post", "commands"]
            .map(str::to_owned)
            .into(),
    };
    soon(owner.request(approve)).await.expect("approved");
    let on = v2::SetPluginChannels {
        plugin_id,
        channel_ids: vec![channel],
    };
    soon(owner.request(on)).await.expect("on there");
    enable(owner, true).await;
    runs(reader, "1.0.0").await;
}

/// Installs the plugin in this version, or updates it to that.
pub async fn installs(owner: &SessionHandle, version: &str) {
    let package = plugin(version).pack().into();
    let installed = soon(owner.install_plugin(package)).await;
    installed.expect("installed");
}

pub async fn enable(owner: &SessionHandle, enabled: bool) {
    let plugin_id = MUSIC.to_owned();
    let enable = v2::EnablePlugin { plugin_id, enabled };
    soon(owner.request(enable)).await.expect("turned on or off");
}

/// Waits until the plugin runs in this version.
pub async fn runs(reader: &mut SessionReader, version: &str) {
    let runs = reader.wait_for(|state| {
        let plugin = state.plugins.running.get(MUSIC);
        plugin.is_some_and(|plugin| plugin.version == version)
    });
    let runs = tokio::time::timeout(RUNS_WITHIN, runs).await;
    runs.expect("it runs in time").expect("the session lives");
}

/// Starts an activity of the plugin in a channel.
pub async fn starts(member: &SessionHandle, channel_id: u64) -> u64 {
    let start = v2::StartActivity {
        plugin_id: MUSIC.to_owned(),
        channel_id,
    };
    let started = soon(member.request(start)).await;
    started.expect("it starts").activity_id
}

/// Has the plugin do something, and gives what it says.
pub async fn obeys(
    member: &SessionHandle,
    channel_id: u64,
    order: &str,
) -> Result<String, RequestError> {
    match answers(member, channel_id, order).await? {
        Some(plugin_text::Kind::Plain(text)) => Ok(text),
        other => panic!("it says {other:?}"),
    }
}

/// The same for one that may not live to say anything.
pub async fn answers(
    member: &SessionHandle,
    channel_id: u64,
    order: &str,
) -> Result<Option<plugin_text::Kind>, RequestError> {
    let run = v2::RunCommand {
        plugin_id: MUSIC.to_owned(),
        channel_id,
        name: "obey".to_owned(),
        arguments: order.to_owned(),
    };
    let done = soon(member.request(run)).await?;
    Ok(done.text.and_then(|text| text.kind))
}

/// Opens a page and waits until it is open.
pub async fn opens(member: &SessionHandle, activity: u64) -> Page {
    let page = soon(member.open_page(activity, "en")).await;
    let mut page = page.expect("a page");
    assert_eq!(next(&mut page).await, PageEvent::Began);
    page
}

/// The next the page hears.
pub async fn next(page: &mut Page) -> PageEvent {
    soon(page.next()).await.expect("the page is not over")
}

/// The next the page hears is that it begins anew, with a plugin that has to be
/// started first.
pub async fn begins_anew(page: &mut Page) {
    let begins = tokio::time::timeout(RUNS_WITHIN, page.next()).await;
    let begins = begins.expect("it runs again in time");
    assert_eq!(begins, Some(PageEvent::Began));
}

/// The next the plugin says.
pub async fn hears(page: &mut Page) -> String {
    loop {
        match next(page).await {
            PageEvent::Message(text) => return String::from_utf8(text.to_vec()).expect("a text"),
            PageEvent::Room => {}
            other => panic!("the plugin says something, and not {other:?}"),
        }
    }
}

/// Says something to the plugin and gives what it answers.
pub async fn asks(page: &mut Page, text: &str) -> String {
    page.send(text.as_bytes()).expect("sent");
    hears(page).await
}

/// Waits until the state of the session has the page so, or has it no more.
/// That may be a moment after the page itself heard of it.
pub async fn stands(member: &SessionHandle, page: PageId, state: Option<PageState>) {
    let mut reader = member.reader();
    wait_for(&mut reader, |session| {
        session.plugins.pages.get(page).map(|row| row.state) == state
    })
    .await;
}
