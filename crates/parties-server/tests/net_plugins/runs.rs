//! Plugins that run in a server: `plugins/escape`, which does what its setting
//! `orders` says and writes what came of it into its log.

use core::time::Duration;

use parties_proto::v2::{PluginCause, PluginLogSource, event};
use parties_server::net::Patience;
use tokio::time::Instant;

use super::guest::escape;
use super::wire::start_with_patience;
use super::*;

/// What a member waits at most for an answer, whatever the plugins do.
const PROMPTLY: Duration = Duration::from_secs(2);

pub const SETTINGS: &str = r#"
[[setting]]
key = "orders"
kind = "text"
label = "label"
most = 1000
[[setting]]
key = "token"
kind = "secret"
label = "label"
required = true
[[setting]]
key = "djs"
kind = "roles"
label = "label"
[[command]]
name = "obey"
summary = "label"
"#;

pub fn obedient(version: &str) -> Vec<u8> {
    obedient_as(MUSIC, version).pack()
}

pub fn obedient_as(id: &str, version: &str) -> TestPlugin {
    TestPlugin::new(id, version)
        .asking("voice-play = true\nvoice-listen = true\nchat-post = true")
        .with_settings(SETTINGS)
        .with_server(escape())
}

fn of(plugin_id: &str, key: &str, value: Value) -> Body {
    Body::ConfigurePlugin(v2::ConfigurePlugin {
        plugin_id: plugin_id.to_owned(),
        changes: vec![v2::PluginSettingChange {
            key: key.to_owned(),
            value: Some(value),
        }],
    })
}

pub fn orders(text: &str) -> Body {
    setting("orders", Value::Text(text.to_owned()))
}

fn token(value: &str) -> Value {
    Value::Secret(v2::PluginSecret {
        value: value.to_owned(),
    })
}

/// The owner approves what the list says the plugin asks for.
pub async fn approve(owner: &mut Raw, plugin_id: &str) {
    let plugins = list_now(owner).await;
    let plugin = plugins.iter().find(|plugin| plugin.info.id == plugin_id);
    let approval = plugin.expect("it is listed").approval();
    owner.ok(Body::ApprovePlugin(approval)).await;
}

pub fn enable(plugin_id: &str, enabled: bool) -> Body {
    Body::EnablePlugin(v2::EnablePlugin {
        plugin_id: plugin_id.to_owned(),
        enabled,
    })
}

/// Installs a plugin and turns it on, with this secret and these orders.
pub async fn turned_on(owner: &mut Raw, id: &str, secret: &str, orders: &str) {
    let plugin = obedient_as(id, "1.0.0");
    installed_and_on(owner, &plugin, id, secret, orders).await;
}

/// The same with this plugin.
pub async fn installed_and_on(
    owner: &mut Raw,
    plugin: &TestPlugin,
    id: &str,
    secret: &str,
    orders: &str,
) {
    let installed = install(owner, &plugin.pack()).await;
    installed.expect("installed");
    approve(owner, id).await;
    owner.ok(of(id, "token", token(secret))).await;
    if !orders.is_empty() {
        let orders = Value::Text(orders.to_owned());
        owner.ok(of(id, "orders", orders)).await;
    }
    owner.ok(enable(id, true)).await;
}

/// Waits until a plugin is in this state.
pub async fn until(by: &mut Raw, id: &str, state: PluginState) -> v2::PluginInfo {
    let begin = Instant::now();
    loop {
        let plugins = list(by).await;
        let plugin = plugins.into_iter().find(|plugin| plugin.info.id == id);
        let info = plugin.expect("it is installed").info;
        if info.state() == state {
            return info;
        }
        assert!(begin.elapsed() < LONG, "{state:?} never came: {info:?}");
        tokio::time::sleep(Duration::from_millis(150)).await;
    }
}

/// What the plugin wrote and what is said about it.
pub async fn log(by: &mut Raw, id: &str) -> Vec<v2::PluginLogLine> {
    let plugin_id = id.to_owned();
    let body = Body::FetchPluginLog(v2::FetchPluginLog { plugin_id });
    match by.ok(body).await {
        Some(Payload::FetchPluginLog(log)) => log.lines,
        other => panic!("not a log: {other:?}"),
    }
}

/// Waits until a line of the log has this in it, and gives all of the log.
pub async fn until_logged(by: &mut Raw, id: &str, text: &str) -> Vec<v2::PluginLogLine> {
    let begin = Instant::now();
    loop {
        let log = log(by, id).await;
        if log.iter().any(|line| line.text.contains(text)) {
            return log;
        }
        assert!(begin.elapsed() < LONG, "{text} never came: {log:?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Everything from the installation to the removal, with a restart in every
/// state.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_runs_asks_is_updated_turned_off_and_removed() {
    let dir = TempDir::new("plugin-runs");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let first = obedient("1.0.0");
    install(&mut owner, &first).await.expect("installed");
    until(&mut owner, MUSIC, PluginState::NeedsApproval).await;
    approve(&mut owner, MUSIC).await;
    let (server, mut owner) = restarted(server, &dir).await;
    owner.ok(enable(MUSIC, true)).await;
    let info = until(&mut owner, MUSIC, PluginState::NeedsSettings).await;
    assert!(info.reason.contains("token"));

    let (server, mut owner) = restarted(server, &dir).await;
    owner.ok(setting("token", token("hush"))).await;
    let info = until(&mut owner, MUSIC, PluginState::Running).await;
    let usage = info.usage.expect("what it takes");
    assert!(usage.memory > 0 && usage.memory <= usage.memory_limit);
    let started = |event: &v2::Event| {
        matches!(&event.body, Some(event::Body::PluginChanged(changed))
            if changed.plugin.as_ref().is_some_and(|plugin| plugin.version == "1.0.0"))
    };
    owner.event(started).await;

    let (server, mut owner) = restarted(server, &dir).await;
    until(&mut owner, MUSIC, PluginState::Running).await;
    let late = sign_in(&server, OWNER, None).await.expect("a member");
    assert_eq!(late.session.ready.plugins[0].id, MUSIC);
    drop(late);

    // What it learns, of the channel it is on for and of no other.
    let (on, off) = (owner.channel("general"), owner.channel("General"));
    owner
        .ok(Body::SetPluginChannels(v2::SetPluginChannels {
            plugin_id: MUSIC.to_owned(),
            channel_ids: vec![on],
        }))
        .await;
    let everyone = owner.session.ready.everyone_role_id.to_string();
    owner.ok(setting("djs", Value::Text(everyone))).await;
    let me = owner.me();
    let questions = [
        (format!("party members {me} 4242"), format!("User {OWNER}")),
        ("party channels".to_owned(), "general".to_owned()),
        (format!("party allowed {me} {on}"), "true".to_owned()),
        (format!("party allowed {me} {off}"), "false".to_owned()),
        (
            format!("party has-role-of {me} djs"),
            "RoleAnswer::Yes".to_owned(),
        ),
        ("party setting token".to_owned(), "text hush".to_owned()),
        // Activities come with a later step.
        (
            format!("party start {on} {me}"),
            "refused no-such-channel".to_owned(),
        ),
    ];
    let asked: Vec<&str> = questions.iter().map(|(order, _)| &order[..]).collect();
    owner.ok(orders(&asked.join(";"))).await;
    let last = &questions.last().expect("a question").0;
    let log = until_logged(&mut owner, MUSIC, last).await;
    for (order, answer) in &questions {
        let line = format!("{order}: {answer}");
        let mut lines = log.iter();
        let found = lines.find(|found| found.text == line);
        let found = found.unwrap_or_else(|| panic!("{line} is not in {log:?}"));
        assert_eq!(found.source(), PluginLogSource::Output);
    }

    install(&mut owner, &obedient("2.0.0"))
        .await
        .expect("updated");
    let info = until(&mut owner, MUSIC, PluginState::Running).await;
    assert_eq!(info.version, "2.0.0");
    assert!(
        place(&dir).join("files").join("stopped").is_file(),
        "the first was told that it ends"
    );
    let (server, mut owner) = restarted(server, &dir).await;
    until(&mut owner, MUSIC, PluginState::Running).await;

    owner.ok(enable(MUSIC, false)).await;
    until(&mut owner, MUSIC, PluginState::Off).await;
    let ended = |event: &v2::Event| matches!(event.body, Some(event::Body::PluginRemoved(_)));
    owner.event(ended).await;
    let (server, mut owner) = restarted(server, &dir).await;
    assert_eq!(list(&mut owner).await[0].info.state(), PluginState::Off);

    owner.ok(enable(MUSIC, true)).await;
    until(&mut owner, MUSIC, PluginState::Running).await;
    owner.ok(remove(false)).await;
    let begin = Instant::now();
    while place(&dir).exists() {
        assert!(begin.elapsed() < LONG, "its files are still there");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let (server, mut owner) = restarted(server, &dir).await;
    assert!(list(&mut owner).await.is_empty());
    assert!(on_disk(&dir).iter().eq(&NOTHING));
    soon(server.server.shutdown()).await.expect("stopped");
}

/// What the plugin says itself is in its log, and in no reason: that is read by
/// more people than the owner, and a secret may be in it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_that_fails_is_listed_with_a_reason_and_tried_again() {
    let dir = TempDir::new("plugin-faults");
    let server = start(dir.path(), test_limits());
    drop(claim(&server, OWNER).await);
    soon(server.server.shutdown()).await.expect("stopped");
    let patience = Patience {
        hanging: Duration::from_secs(1),
        ..Patience::default()
    };
    let server = start_with_patience(dir.path(), patience);
    let mut owner = sign_in(&server, OWNER, None).await.expect("a member");
    turned_on(&mut owner, MUSIC, "hush", "trap").await;
    let faults = [
        ("trap", "broke off", "it was told to", PluginCause::Fault),
        (
            "give-up-after setting token",
            "gave up",
            "text hush",
            PluginCause::Fault,
        ),
        (
            "strain memory 512;trap",
            "more memory than it may",
            "MiB of memory",
            PluginCause::Memory,
        ),
        (
            "strain loop",
            "does not answer",
            "does not answer",
            PluginCause::NoAnswer,
        ),
    ];
    for (order, reason, logged, cause) in faults {
        owner.ok(orders(order)).await;
        // The settings may come to a run that is failing already.
        owner.ok(enable(MUSIC, false)).await;
        owner.ok(enable(MUSIC, true)).await;
        let info = until(&mut owner, MUSIC, PluginState::Failed).await;
        assert!(info.reason.contains(reason), "{order}: {}", info.reason);
        assert!(!info.reason.contains("hush"), "{}", info.reason);
        assert!((1..=5000).contains(&info.retry_in_ms), "{info:?}");
        assert!(info.usage.is_none());
        assert_eq!(info.cause(), cause, "{order}");
        until_logged(&mut owner, MUSIC, logged).await;
    }
    // Nobody turns it on again: it comes back by itself.
    owner.ok(orders("say hello")).await;
    until(&mut owner, MUSIC, PluginState::Running).await;
    soon(server.server.shutdown()).await.expect("stopped");
}

/// The members are served while one plugin takes the processor for itself and
/// another is compiled.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn nobody_waits_for_a_plugin() {
    let dir = TempDir::new("plugin-busy");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let code = wire::code(&owner.create_code().await);
    turned_on(&mut owner, MUSIC, "hush", "say ready;strain loop").await;
    until_logged(&mut owner, MUSIC, "say ready").await;
    turned_on(&mut owner, "org.example.other", "hush", "").await;
    let other = |plugin: &ListedPlugin| {
        plugin.info.id == "org.example.other" && plugin.info.state() == PluginState::Preparing
    };
    assert!(list_now(&mut owner).await.iter().any(other));

    let begin = Instant::now();
    let mut bob = sign_in(&server, 2, Some(code)).await.expect("a member");
    let connected = begin.elapsed();
    let (text, room) = (bob.channel("general"), bob.channel("General"));
    bob.ok(Body::JoinVoice(v2::JoinVoice {
        channel_id: room,
        ..v2::JoinVoice::default()
    }))
    .await;
    let spoke = begin.elapsed();
    bob.ok(Body::SendMessage(v2::SendMessage {
        channel_id: text,
        text: "hello".to_owned(),
        ..v2::SendMessage::default()
    }))
    .await;
    let wrote = begin.elapsed();
    let heard = |event: &v2::Event| matches!(event.body, Some(event::Body::MessageCreated(_)));
    owner.event(heard).await;
    assert!(
        begin.elapsed() < PROMPTLY,
        "{connected:?} {spoke:?} {wrote:?} {:?}",
        begin.elapsed()
    );
    assert!(
        list_now(&mut owner).await.iter().any(other),
        "all of it was while the other was compiled"
    );
    soon(server.server.shutdown()).await.expect("stopped");
}

/// However many ignore that they are told to end, the server waits for them
/// once, and then has nothing of them open.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn plugins_that_do_not_end_hold_a_server_up_once_and_leave_nothing_open() {
    const STOPPING: Duration = Duration::from_secs(3);
    let dir = TempDir::new("plugin-stubborn");
    let server = start(dir.path(), test_limits());
    drop(claim(&server, OWNER).await);
    soon(server.server.shutdown()).await.expect("stopped");
    let patience = Patience {
        stopping: STOPPING,
        ..Patience::default()
    };
    let server = start_with_patience(dir.path(), patience);
    let mut owner = sign_in(&server, OWNER, None).await.expect("a member");
    let ids = [MUSIC, "org.example.second", "org.example.third"];
    for id in ids {
        turned_on(&mut owner, id, "hush", "stubborn").await;
    }
    for id in ids {
        until_logged(&mut owner, id, "stubborn: ok").await;
    }
    let begin = Instant::now();
    soon(server.server.shutdown()).await.expect("stopped");
    let took = begin.elapsed();
    assert!(took >= STOPPING, "{took:?}: they had their time");
    assert!(took < 2 * STOPPING, "{took:?}: all of them at once");
    // Windows removes no folder with an open file in it.
    std::fs::remove_dir_all(dir.path().join("plugins")).expect("nothing is open");
}
