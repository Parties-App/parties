//! The settings of a plugin, from the fields of the window to the real server
//! and back: typed with keys into the window on the live core.

#![cfg(feature = "live")]

mod common;
mod live_support;

#[path = "../../parties-plugin-host/tests/common/guest.rs"]
mod guest;

use common::Harness;
use common::key::type_text;
use live_support::plugins::{
    MUSIC, approval, channels, chosen, install, listed, open_the_page, owner, owner_by, page, press,
};
use live_support::real::RealServer;
use live_support::relay::through;
use live_support::{Live, POLL, soon, video::failures};
use parties_core::SessionHandle;
use parties_identity::JoinLink;
use parties_plugin_api::manifest::SettingKind;
use parties_proto::v2::{self, ChannelKind, PluginSettingFault, PluginState};
use parties_testkit::TestPlugin;
use parties_testkit::relay::{ImpairedRelay, LinkImpairment};
use parties_ui::Command;
use parties_ui::commands::PluginCommand;
use parties_ui::live::LiveOptions;
use parties_ui::model::{AdminChannel, ChannelId, PluginSettings, SettingRow, ShellState};

const SECRET: &str = "swordfish";

/// Nothing arrives.
const CUT: LinkImpairment = LinkImpairment {
    loss: 1.0,
    ..LinkImpairment::NONE
};

const EVERY_KIND: &str = r#"
[[setting]]
key = "greeting"
kind = "text"
label = "label"
most = 20
default = "hello"
[[setting]]
key = "chips"
kind = "number"
label = "label"
least = 10
most = 1000
step = 10
default = 100
[[setting]]
key = "open"
kind = "toggle"
label = "label"
default = true
[[setting]]
key = "pace"
kind = "choice"
label = "label"
choices = [{ value = "calm", label = "label" }, { value = "quick", label = "name" }]
[[setting]]
key = "dealers"
kind = "roles"
label = "label"
[[setting]]
key = "token"
kind = "secret"
label = "label"
"#;

const GREETING: &str = "plugin-setting-0-input";
const CHIPS: &str = "plugin-setting-1-input";
const SAVE: &str = "plugin-settings-save";

fn quiet(version: &str, settings: &str) -> TestPlugin {
    TestPlugin::new(MUSIC, version)
        .asking("chat-post = true")
        .with_settings(settings)
        .with_texts("name = Music\nsummary = Plays.\nlabel = A setting\n")
}

/// The window of this client, as it is drawn, with room for all settings.
fn window(live: &Live) -> Harness {
    Harness::on_model_in(live.model.clone(), false, (1440, 1200))
}

fn settings(state: &ShellState) -> Option<&PluginSettings> {
    page(state).settings()
}

fn row<'a>(state: &'a ShellState, key: &str) -> Option<&'a SettingRow> {
    settings(state)?.row(key)
}

/// Puts the keyboard into a field and replaces what stands in it.
fn types(window: &mut Harness, field: &str, text: &str) {
    window.pass();
    window.click(field);
    assert_eq!(window.focused().as_deref(), Some(field));
    let apple = cfg!(target_os = "macos");
    let (key, code) = ("a".to_owned(), "KeyA".to_owned());
    (window.tree).key_down_with_meta(key.clone(), code.clone(), false, !apple, false, apple);
    (window.tree).key_up_with_meta(key, code, false, !apple, false, apple);
    window.key("Delete");
    type_text(window, text);
}

fn clicks(window: &mut Harness, id: &str) {
    window.pass();
    window.click(id);
}

/// Waits until nothing is left to save and no save is on its way.
async fn is_saved(live: &Live) -> ShellState {
    live.until("that all is saved", |state| {
        settings(state).is_some_and(|settings| !settings.saving && settings.unsaved().is_none())
    })
    .await
}

/// What the party holds of a setting: whether it has one, and its value.
async fn held(by: &SessionHandle, key: &str) -> (bool, String) {
    let plugins = listed(by).await;
    let mut settings = plugins[0].settings.iter();
    let setting = settings.find(|setting| setting.key == key);
    let setting = setting.expect("the plugin has it");
    (setting.is_set, setting.value.clone())
}

/// Waits until the party holds this greeting, which another connection is told
/// once it is there again.
async fn greets(by: &SessionHandle, text: &str) {
    soon(async {
        loop {
            if let Ok(list) = by.list_plugins("en").await
                && list.plugins[0].settings[0].value == text
            {
                return;
            }
            tokio::time::sleep(POLL).await;
        }
    })
    .await;
}

/// A code for another window of somebody who is in the party already.
async fn again(server: &RealServer, session: &SessionHandle) -> JoinLink {
    let code = session.request(v2::CreateJoinCode::default());
    let code = soon(code).await.expect("a join code").code;
    let code = JoinLink::parse_code(&code).expect("a whole code");
    server.code_with(code.join_code().cloned())
}

fn through_a_relay(server: &RealServer, seed: u64) -> (ImpairedRelay, JoinLink) {
    let relay = ImpairedRelay::start(server.address, seed).expect("a relay");
    let link = through(&server.code_with(server.claim.clone()), &relay);
    (relay, JoinLink::parse(&link).expect("a link"))
}

/// Each kind is changed with its own control, goes in one save, and another
/// window of the party reads it back.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn every_kind_is_saved_and_read_back() {
    let server = RealServer::start(193);
    let (mila, session) = owner(&server, 194).await;
    let role = v2::CreateRole {
        name: "Dealers".to_owned(),
        ..v2::CreateRole::default()
    };
    let role = soon(session.request(role)).await.expect("a role").id;
    install(&session, &quiet("1.0.0", EVERY_KIND)).await;
    open_the_page(&mila, 1).await;
    mila.until("its settings", |state| {
        settings(state).is_some_and(|settings| !settings.rests && settings.rows.len() == 6)
    })
    .await;

    let mut shown = window(&mila);
    types(&mut shown, GREETING, "Good evening");
    types(&mut shown, CHIPS, "250");
    clicks(&mut shown, "plugin-setting-2-switch");
    clicks(&mut shown, "plugin-setting-3-field");
    mila.until("the list of choices", |state| state.open_list.is_some())
        .await;
    clicks(&mut shown, "list-option-1");
    clicks(&mut shown, "plugin-setting-4-choose");
    mila.until("the roles", |state| state.prompt.is_some())
        .await;
    clicks(&mut shown, &format!("pick-row-{role}"));
    clicks(&mut shown, "prompt-accept");
    mila.until("five changes", |state| {
        let roles = row(state, "dealers").map(|row| row.roles.len());
        roles == Some(1) && state.prompt.is_none()
    })
    .await;
    types(&mut shown, "plugin-setting-5-input", SECRET);
    assert_eq!(held(&session, "greeting").await.1, "hello");
    clicks(&mut shown, SAVE);
    let state = is_saved(&mila).await;
    assert_eq!(failures(&state), [""; 0]);

    let roles = role.to_string();
    for (key, value) in [
        ("greeting", "Good evening"),
        ("chips", "250"),
        ("open", "false"),
        ("pace", "quick"),
        ("dealers", roles.as_str()),
        ("token", ""),
    ] {
        assert_eq!(held(&session, key).await, (true, value.to_owned()), "{key}");
    }
    let (other, _) = owner_by(&again(&server, &session).await, 194, LiveOptions::default()).await;
    open_the_page(&other, 1).await;
    let state = is_saved(&other).await;
    for (key, text) in [
        ("greeting", "Good evening"),
        ("chips", "250"),
        ("open", "false"),
        ("pace", "quick"),
        ("token", ""),
    ] {
        assert_eq!(&*row(&state, key).expect("it is there").text, text, "{key}");
    }
    assert_eq!(row(&state, "dealers").unwrap().roles[0].name, "Dealers");
    for window in [mila, other] {
        window.core.stop().await;
    }
    server.shutdown().await;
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

/// Waits until the plugin itself has this token.
async fn has_token(by: &SessionHandle, channel: u64, token: &str) {
    soon(async {
        loop {
            let has = obeys(by, channel, "party setting token").await;
            if has.is_some_and(|has| has.ends_with(token)) {
                return;
            }
            tokio::time::sleep(POLL).await;
        }
    })
    .await;
}

/// A plugin that cannot start without its secret starts by itself once it has
/// it. The plugin is given the secret and the one that replaces it, and no
/// window is told either.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_missing_secret_is_given_and_replaced_and_never_read_back() {
    let needs = "voice-play = true\nvoice-listen = true\nchat-post = true";
    let plugin = TestPlugin::new(MUSIC, "1.0.0")
        .asking(needs)
        .with_settings(concat!(
            "[activity]\nchannels = [\"text\"]\nopens = \"nothing\"\n",
            "[[command]]\nname = \"obey\"\nsummary = \"label\"\n",
            "[[setting]]\nkey = \"token\"\nkind = \"secret\"\nlabel = \"label\"\n",
            "required = true\n",
        ))
        .with_texts("name = Music\nsummary = Plays.\nlabel = A setting\n")
        .with_server(guest::escape());
    let server = RealServer::start(195);
    let (mila, session) = owner(&server, 196).await;
    install(&session, &plugin).await;
    open_the_page(&mila, 1).await;
    let channel = session.state().channels_of(ChannelKind::Text)[0].id;
    press(&mila, PluginCommand::ChooseChannels(MUSIC.to_owned()));
    mila.until("its channel", |state| channels(state).is_some())
        .await;
    let to = AdminChannel::Text(ChannelId(channel));
    press(
        &mila,
        PluginCommand::SetChannel {
            channel: to,
            on: true,
        },
    );
    mila.until("that it is on there", |state| {
        channels(state).is_some_and(|all| all[0].1)
    })
    .await;
    mila.dispatch(Command::CancelPrompt);
    let state = mila
        .until("something to approve", |state| approval(state).is_some())
        .await;
    let approval = approval(&state).expect("it can be approved").clone();
    press(
        &mila,
        PluginCommand::Approve {
            approval,
            turns_on: true,
        },
    );
    let state = mila
        .until("that a setting is missing", |state| {
            row(state, "token").is_some_and(|row| row.is_missing)
        })
        .await;
    assert_eq!(
        listed(&session).await[0].info.state(),
        PluginState::NeedsSettings
    );
    assert!(!chosen(&state).notices.is_empty());

    let mut shown = window(&mila);
    let needed = shown.text("plugin-setting-0-needed");
    assert_eq!(needed, "It cannot start without this.");
    let input = "plugin-setting-0-input";
    for (secret, before) in [(SECRET, None), ("marlin", Some(SECRET))] {
        if let Some(before) = before {
            has_token(&session, channel, before).await;
            clicks(&mut shown, "plugin-setting-0-replace");
            mila.until("the field", |state| {
                row(state, "token").is_some_and(|row| row.is_replaced)
            })
            .await;
        }
        types(&mut shown, input, secret);
        clicks(&mut shown, SAVE);
        is_saved(&mila).await;
        mila.until("that it runs", |state| {
            let first = page(state).rows.first();
            first.is_some_and(|row| row.stands == "On")
        })
        .await;
        assert_eq!(held(&session, "token").await, (true, String::new()));
        shown.pass();
        assert_eq!(shown.text("plugin-setting-0-set"), "There is one");
        assert!(!shown.exists(input) && !shown.exists("plugin-setting-0-needed"));
        let state = mila.state();
        assert!(row(&state, "token").unwrap().text.is_empty());
        assert!(!format!("{state:?}").contains(secret));
    }
    has_token(&session, channel, "marlin").await;
    assert_eq!(failures(&mila.state()), [""; 0]);
    mila.core.stop().await;
    server.shutdown().await;
}

fn of_length(most: u32) -> String {
    format!("[[setting]]\nkey = \"greeting\"\nkind = \"text\"\nlabel = \"label\"\nmost = {most}\n")
}

/// An update the window has not heard of takes less than the old version: the
/// party says no to what the window let through, and the field says why.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_the_party_refuses_is_said_at_the_field() {
    let server = RealServer::start(197);
    let (relay, slowly) = through_a_relay(&server, 5);
    let (mila, session) = owner_by(&slowly, 198, LiveOptions::default()).await;
    let (_other, direct) =
        owner_by(&again(&server, &session).await, 198, LiveOptions::default()).await;
    install(&direct, &quiet("1.0.0", &of_length(20))).await;
    open_the_page(&mila, 1).await;
    is_saved(&mila).await;
    let mut shown = window(&mila);
    relay.set_downlink(CUT);
    install(&direct, &quiet("1.1.0", &of_length(5))).await;
    types(&mut shown, GREETING, "Good evening");
    clicks(&mut shown, SAVE);
    mila.until("the save on its way", |state| {
        settings(state).is_some_and(|settings| settings.saving)
    })
    .await;
    relay.clear();
    let state = mila
        .until("why not", |state| {
            let row = row(state, "greeting");
            row.and_then(|row| row.refused.as_ref())
                .is_some_and(|refused| refused.fault == PluginSettingFault::TooLong)
        })
        .await;
    assert_eq!(&*row(&state, "greeting").unwrap().text, "Good evening");
    assert_eq!(failures(&state), [""; 0]);
    mila.until("the new bounds", |state| {
        let kind = row(state, "greeting").map(|row| &row.kind);
        matches!(kind, Some(SettingKind::Text { most: 5, .. }))
    })
    .await;
    shown.pass();
    assert_eq!(
        shown.text("plugin-setting-0-wrong"),
        "5 characters at most."
    );
    assert_eq!(shown.focused().as_deref(), Some(GREETING));
    assert!(!shown.exists(SAVE));

    types(&mut shown, GREETING, "Hi");
    clicks(&mut shown, SAVE);
    is_saved(&mila).await;
    assert_eq!(held(&direct, "greeting").await.1, "Hi");
    mila.core.stop().await;
    server.shutdown().await;
}

/// What one window saves comes into the other while somebody types there, and
/// neither takes back what the other saved.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_windows_change_two_settings_of_one_plugin() {
    let server = RealServer::start(202);
    let (mila, session) = owner(&server, 203).await;
    let (other, _) = owner_by(&again(&server, &session).await, 203, LiveOptions::default()).await;
    install(&session, &quiet("1.0.0", EVERY_KIND)).await;
    for live in [&mila, &other] {
        open_the_page(live, 1).await;
        is_saved(live).await;
    }
    let (mut here, mut there) = (window(&mila), window(&other));
    types(&mut here, GREETING, "Good ");
    types(&mut there, CHIPS, "250");
    clicks(&mut there, SAVE);
    is_saved(&other).await;
    mila.until("what the other saved", |state| {
        row(state, "chips").is_some_and(|row| &*row.text == "250")
    })
    .await;
    here.pass();
    assert_eq!(here.focused().as_deref(), Some(GREETING));
    type_text(&mut here, "evening");
    clicks(&mut here, SAVE);
    let state = is_saved(&mila).await;
    assert_eq!(failures(&state), [""; 0]);
    assert_eq!(held(&session, "greeting").await.1, "Good evening");
    assert_eq!(held(&session, "chips").await.1, "250");
    other
        .until("what this one saved", |state| {
            row(state, "greeting").is_some_and(|row| &*row.text == "Good evening")
        })
        .await;
    for window in [mila, other] {
        window.core.stop().await;
    }
    server.shutdown().await;
}

/// The connection goes while a save is on its way: it never arrived, or only
/// its answer is lost. What was typed stands there after both, the bar says
/// what the party does not have, and pressing again is right.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_connection_that_is_lost_loses_nothing_that_was_typed() {
    let mut server = RealServer::start(204);
    let (relay, slowly) = through_a_relay(&server, 6);
    let (mila, session) = owner_by(&slowly, 205, LiveOptions::default()).await;
    let (other, direct) =
        owner_by(&again(&server, &session).await, 205, LiveOptions::default()).await;
    install(&direct, &quiet("1.0.0", EVERY_KIND)).await;
    open_the_page(&mila, 1).await;
    is_saved(&mila).await;
    let mut shown = window(&mila);
    for (text, arrives) in [("It never came", false), ("It did come", true)] {
        let before = held(&direct, "greeting").await.1;
        types(&mut shown, GREETING, text);
        if arrives {
            relay.set_downlink(CUT);
        } else {
            relay.set_uplink(CUT);
        }
        clicks(&mut shown, SAVE);
        mila.until("the save on its way", |state| {
            settings(state).is_some_and(|settings| settings.saving)
        })
        .await;
        if arrives {
            greets(&direct, text).await;
        }
        server = server.restart_having(204, |_| relay.clear()).await;
        let state = mila
            .until("the party again, and what was typed", |state| {
                settings(state).is_some_and(|settings| {
                    !settings.saving && !settings.rests && settings.unsaved().is_none() == arrives
                }) && !failures(state).is_empty()
            })
            .await;
        assert_eq!(&*row(&state, "greeting").unwrap().text, text);
        let now = if arrives { text } else { &before };
        greets(&direct, now).await;
        if !arrives {
            clicks(&mut shown, SAVE);
            is_saved(&mila).await;
            greets(&direct, text).await;
        }
    }
    for window in [mila, other] {
        window.core.stop().await;
    }
    server.shutdown().await;
}
