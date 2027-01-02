//! Activities and commands of a plugin that runs, as several clients get them
//! over the network.

use parties_perm::Permissions;
use parties_proto::limits::{RateClass, RateLimit};
use parties_proto::v2::plugin_text::Kind as TextKind;
use parties_proto::v2::server_frame::Kind as Frame;
use parties_proto::v2::{PluginCommandOutcome as Outcome, event};
use parties_server::net::limits::NetLimits;

use super::runs::{SETTINGS, enable, installed_and_on, obedient_as, until};
use super::*;

/// Where it can be, and the commands it has beside `obey`: it answers `where`,
/// and never `hush`.
const PLAYS: &str = r#"
[[command]]
name = "where"
summary = "label"
[[command]]
name = "hush"
summary = "label"
[activity]
channels = ["voice", "text"]
per-channel = 4
opens = "nothing"
"#;
pub const NO_ANSWER: (Outcome, String) = (Outcome::NoAnswer, String::new());

pub fn player(version: &str) -> TestPlugin {
    player_as(MUSIC, version)
}

fn player_as(id: &str, version: &str) -> TestPlugin {
    obedient_as(id, version).with_settings(&format!("{SETTINGS}{PLAYS}"))
}

/// The limits, but for how often one starts activities, opens their pages and
/// gives commands.
pub fn as_fast_as_it_goes() -> NetLimits {
    let any = RateLimit::per_second(1000, 1000);
    let limits = test_limits();
    let rate_budgets = limits.rate_budgets.clone();
    let rate_budgets = rate_budgets.with(RateClass::Activity, any);
    let rate_budgets = rate_budgets.with(RateClass::OpenPage, any);
    NetLimits {
        rate_budgets: rate_budgets.with(RateClass::Command, any),
        ..limits
    }
}

/// The plugin runs in these channels.
pub async fn plays(owner: &mut Raw, channel_ids: &[u64]) {
    plays_as(owner, MUSIC, channel_ids).await;
}

pub async fn plays_as(owner: &mut Raw, id: &str, channel_ids: &[u64]) {
    installed_and_on(owner, &player_as(id, "1.0.0"), id, "hush", "").await;
    let channels = v2::SetPluginChannels {
        plugin_id: id.to_owned(),
        channel_ids: channel_ids.into(),
    };
    owner.ok(Body::SetPluginChannels(channels)).await;
    until(owner, id, PluginState::Running).await;
}

fn start_in(channel_id: u64) -> Body {
    start_of(MUSIC, channel_id)
}

fn start_of(id: &str, channel_id: u64) -> Body {
    Body::StartActivity(v2::StartActivity {
        plugin_id: id.to_owned(),
        channel_id,
    })
}

pub fn end(activity_id: u64) -> Body {
    Body::EndActivity(v2::EndActivity { activity_id })
}

pub fn command(channel_id: u64, name: &str, arguments: &str) -> Body {
    Body::RunCommand(v2::RunCommand {
        plugin_id: MUSIC.to_owned(),
        channel_id,
        name: name.to_owned(),
        arguments: arguments.to_owned(),
    })
}

pub async fn started(by: &mut Raw, channel: u64) -> u64 {
    started_as(by, MUSIC, channel).await
}

pub async fn started_as(by: &mut Raw, id: &str, channel: u64) -> u64 {
    match by.ok(start_of(id, channel)).await {
        Some(Payload::StartActivity(started)) => started.activity_id,
        other => panic!("it starts: {other:?}"),
    }
}

fn words(text: Option<v2::PluginText>) -> String {
    match text.map(|text| text.kind) {
        None => String::new(),
        Some(Some(TextKind::Plain(text))) => text,
        other => panic!("{other:?}"),
    }
}

pub fn result(payload: Option<Payload>) -> (Outcome, String) {
    let Some(Payload::RunCommand(result)) = payload else {
        panic!("what became of a command: {payload:?}");
    };
    (result.outcome(), words(result.text))
}

/// The plugin does this at once and says what came of it.
pub async fn obeys(by: &mut Raw, channel: u64, order: &str) -> String {
    let done = by.ok(command(channel, "obey", order)).await;
    let (outcome, text) = result(done);
    assert_eq!(outcome, Outcome::Answered);
    text
}

fn is_about_activities(event: &v2::Event) -> bool {
    use event::Body::{ActivityEnded, ActivityStarted, ActivityUpdated};
    matches!(
        event.body,
        Some(ActivityStarted(_) | ActivityUpdated(_) | ActivityEnded(_))
    )
}

async fn next_of(by: &mut Raw) -> event::Body {
    let event = by.event(is_about_activities).await;
    event.body.expect("it has a body")
}

/// A text channel that only the owner and this member see.
pub async fn hidden_channel(owner: &mut Raw, member: u64) -> u64 {
    let target = |target, allow: Permissions, deny: Permissions| v2::Overwrite {
        allow: allow.bits(),
        deny: deny.bits(),
        target: Some(target),
    };
    let (none, view) = (Permissions::EMPTY, Permissions::VIEW_CHANNEL);
    let everyone = owner.session.ready.everyone_role_id;
    let request = v2::CreateChannel {
        kind: v2::ChannelKind::Text.into(),
        name: "hidden".to_owned(),
        ..Default::default()
    };
    let created = owner.ok(Body::CreateChannel(request)).await;
    let Some(Payload::CreateChannel(created)) = created else {
        panic!("a channel");
    };
    let mut channel = created.channel.expect("a channel");
    for overwrite in [
        target(v2::overwrite::Target::RoleId(everyone), none, view),
        target(v2::overwrite::Target::UserId(member), view, none),
    ] {
        let set = Body::SetOverwrite(v2::SetOverwrite {
            channel_id: channel.id,
            base_revision: channel.revision,
            overwrite: Some(overwrite),
        });
        let Some(Payload::SetOverwrite(set)) = owner.ok(set).await else {
            panic!("the channel");
        };
        channel = set.channel.expect("the channel");
    }
    channel.id
}

/// A server with its owner and two members.
pub async fn three(server: &TestServer) -> [Raw; 3] {
    let mut owner = claim(server, OWNER).await;
    let code = owner.create_code().await;
    let member = |seed| sign_in(server, seed, Some(wire::code(&code)));
    let bob = member(2).await.expect("a member");
    let cleo = member(3).await.expect("a member");
    [owner, bob, cleo]
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_sees_the_channel_sees_an_activity_from_its_start_to_its_end_and_nobody_else() {
    let dir = TempDir::new("plugin-activity");
    let server = start(dir.path(), as_fast_as_it_goes());
    let [mut owner, mut bob, mut cleo] = three(&server).await;
    let general = owner.channel("general");
    let me = bob.me();
    let channel = hidden_channel(&mut owner, me).await;
    plays(&mut owner, &[channel]).await;

    let id = started(&mut bob, channel).await;
    let activity = v2::Activity {
        id,
        plugin_id: MUSIC.to_owned(),
        channel_id: channel,
        started_by: bob.me(),
        status: None,
    };
    let mut began = 0;
    for client in [&mut owner, &mut bob] {
        let event::Body::ActivityStarted(started) = next_of(client).await else {
            panic!("it starts first");
        };
        assert_eq!(started.activity.as_ref(), Some(&activity));
        began = started.party_time_ms;
    }

    let status = format!("party status {id} a-song");
    assert_eq!(obeys(&mut bob, channel, &status).await, "ok");
    for client in [&mut owner, &mut bob] {
        let event::Body::ActivityUpdated(updated) = next_of(client).await else {
            panic!("then it has a line");
        };
        assert_eq!(updated.activity_id, id);
        assert!(updated.party_time_ms >= began);
        assert_eq!(words(updated.status.and_then(|line| line.text)), "a-song");
    }

    // One clock for the plugin and for whoever comes later.
    let now: u64 = {
        let now = obeys(&mut bob, channel, "party now").await;
        now.parse().expect("a time")
    };
    let late = sign_in(&server, 2, None).await.expect("a member");
    let ready = &late.session.ready;
    assert!(began <= now && now <= ready.party_time_ms);
    let [there] = &ready.activities[..] else {
        panic!("one: {:?}", ready.activities);
    };
    let line = there.status.clone().and_then(|line| line.text);
    assert_eq!((there.id, words(line)), (id, "a-song".to_owned()));

    // What she asks about it is answered as if it were not there.
    for (hidden, unknown) in [
        (start_in(channel), start_in(4242)),
        (end(id), end(4242)),
        (command(channel, "where", ""), command(4242, "where", "")),
    ] {
        let hidden = cleo.request(hidden).await.status.expect("refused");
        let unknown = cleo.request(unknown).await.status.expect("refused");
        assert_eq!(hidden.code(), StatusCode::NotFound);
        assert_eq!(hidden, unknown);
    }
    let again = sign_in(&server, 3, None).await.expect("a member");
    assert!(again.session.ready.activities.is_empty());

    owner.ok(end(id)).await;
    for client in [&mut owner, &mut bob] {
        let event::Body::ActivityEnded(ended) = next_of(client).await else {
            panic!("and it ends");
        };
        assert_eq!(ended.activity_id, id);
    }
    let heard = obeys(&mut bob, channel, "heard").await;
    let at = |word: String| heard.find(&word).expect("it heard of it");
    assert!(at(format!("started-{id}")) < at(format!("ended-{id}")));

    let word = v2::SendMessage {
        channel_id: general,
        text: "a word".to_owned(),
        ..Default::default()
    };
    owner.ok(Body::SendMessage(word)).await;
    let is_word = |event: &v2::Event| matches!(event.body, Some(event::Body::MessageCreated(_)));
    cleo.event(is_word).await;
    assert!(!cleo.events.iter().any(is_about_activities));
    soon(server.server.shutdown()).await.expect("stopped");
}

/// What one that signs in is told of the activities: with every event after
/// the snapshot it has what everybody has.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_signs_in_while_activities_come_and_go_misses_none_and_has_none_twice() {
    const ROUNDS: usize = 12;
    let dir = TempDir::new("plugin-sign-in");
    let server = start(dir.path(), as_fast_as_it_goes());
    let [mut owner, mut bob, _] = three(&server).await;
    let general = owner.channel("general");
    plays(&mut owner, &[general]).await;
    for _ in 0..ROUNDS {
        let playing = async {
            for _ in 0..3 {
                let id = started(&mut bob, general).await;
                bob.ok(end(id)).await;
            }
        };
        let (coming, ()) = tokio::join!(sign_in(&server, 3, None), playing);
        let mut client = coming.expect("a member");
        let ready = &client.session.ready;
        let mut there: Vec<u64> = ready.activities.iter().map(|one| one.id).collect();
        let mut seq = ready.seq;
        // Whatever it has to hear comes before this.
        let mark = started(&mut owner, general).await;
        loop {
            let event = client.event(|_| true).await;
            assert!(event.seq > seq, "in order, and after the snapshot");
            seq = event.seq;
            match event.body.expect("a body") {
                event::Body::ActivityStarted(started) => {
                    let id = started.activity.expect("an activity").id;
                    assert!(!there.contains(&id), "{id} was there already");
                    there.push(id);
                    if id == mark {
                        break;
                    }
                }
                event::Body::ActivityEnded(ended) => {
                    let known = there.iter().position(|id| *id == ended.activity_id);
                    there.remove(known.expect("it knows what ends"));
                }
                _ => {}
            }
        }
        assert_eq!(there, [mark]);
        owner.ok(end(mark)).await;
    }
    soon(server.server.shutdown()).await.expect("stopped");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_activity_comes_back_with_its_plugin_after_whatever_ended_it() {
    let dir = TempDir::new("plugin-resumed");
    let server = start(dir.path(), as_fast_as_it_goes());
    let mut owner = claim(&server, OWNER).await;
    let general = owner.channel("general");
    plays(&mut owner, &[general]).await;
    let id = started(&mut owner, general).await;
    obeys(&mut owner, general, &format!("party status {id} a-song")).await;

    let there = |by: &Raw| {
        let activities = by.session.ready.activities.iter();
        activities
            .map(|one| (one.id, one.status.is_some()))
            .collect::<Vec<_>>()
    };
    let resumed = format!("resumed-{id}");
    let (server, mut owner) = restarted(server, &dir).await;
    assert_eq!(
        there(&owner),
        [(id, false)],
        "its line went with the plugin"
    );
    until(&mut owner, MUSIC, PluginState::Running).await;
    assert!(obeys(&mut owner, general, "heard").await.contains(&resumed));

    obeys(&mut owner, general, &format!("party status {id} b-song")).await;
    // Whoever has it trap is told that no answer comes.
    let trapped = owner.ok(command(general, "obey", "trap")).await;
    assert_eq!(result(trapped), NO_ANSWER);
    // The answer comes before the server knows that the run is over.
    until(&mut owner, MUSIC, PluginState::Failed).await;
    until(&mut owner, MUSIC, PluginState::Running).await;
    assert!(obeys(&mut owner, general, "heard").await.contains(&resumed));

    let newer = player("1.1.0").pack();
    install(&mut owner, &newer).await.expect("updated");
    let info = until(&mut owner, MUSIC, PluginState::Running).await;
    assert_eq!(info.version, "1.1.0");
    assert!(obeys(&mut owner, general, "heard").await.contains(&resumed));
    let again = sign_in(&server, OWNER, None).await.expect("a member");
    assert_eq!(there(&again), [(id, true)]);

    owner.ok(enable(MUSIC, false)).await;
    let is_end = |event: &v2::Event| {
        let ended = v2::ActivityEnded {
            activity_id: id,
            ended_by: 0,
        };
        event.body == Some(event::Body::ActivityEnded(ended))
    };
    owner.event(is_end).await;
    let (server, owner) = restarted(server, &dir).await;
    assert!(there(&owner).is_empty());
    soon(server.server.shutdown()).await.expect("stopped");
}

/// Gives a command and does not wait for what comes of it.
pub async fn give(by: &mut Raw, request_id: u32, body: Body) {
    let frame = v2::ClientFrame {
        request_id,
        reason: String::new(),
        body: Some(body),
    };
    let sent = soon(by.session.control_tx.send(&frame)).await;
    sent.expect("sent");
}

/// The next answer, whatever it is to.
pub async fn answer(by: &mut Raw) -> v2::Response {
    let begin = Instant::now();
    loop {
        assert!(begin.elapsed() < LONG, "no answer");
        let frame = tokio::time::timeout(LONG, by.session.control_rx.next()).await;
        let frame = frame.expect("in time").expect("a frame");
        if let Some(Frame::Response(response)) = frame.expect("it is open").kind {
            return response;
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_command_is_answered_once_by_the_plugin_or_for_it() {
    let dir = TempDir::new("plugin-command");
    let server = start(dir.path(), as_fast_as_it_goes());
    let [mut owner, mut bob, mut cleo] = three(&server).await;
    let general = owner.channel("general");
    plays(&mut owner, &[general]).await;
    let id = started(&mut bob, general).await;
    let place = bob.ok(command(general, "where", "")).await;
    let expected = format!("{} in {general} room none activity {id}", bob.me());
    assert_eq!(result(place), (Outcome::Answered, expected));

    // One that is never answered is, after ten seconds. Everything else goes
    // on in the meantime.
    let begin = Instant::now();
    give(&mut bob, 1001, command(general, "hush", "")).await;
    assert_eq!(obeys(&mut cleo, general, "say hello").await, "say hello");
    give(&mut bob, 1002, command(general, "obey", "say it")).await;
    let first = answer(&mut bob).await;
    assert_eq!(first.request_id, 1002);
    let last = answer(&mut bob).await;
    assert_eq!((last.request_id, result(last.payload)), (1001, NO_ANSWER));
    assert!(begin.elapsed() >= Duration::from_secs(9));

    // Two at a time, and one that is gone gets nothing.
    give(&mut bob, 1003, command(general, "hush", "")).await;
    give(&mut bob, 1004, command(general, "hush", "")).await;
    give(&mut bob, 1005, command(general, "hush", "")).await;
    let third = answer(&mut bob).await;
    let code = third.status.as_ref().map(v2::Status::code);
    assert_eq!(
        (third.request_id, code),
        (1005, Some(StatusCode::LimitExceeded))
    );
    drop(bob);
    give(&mut cleo, 2001, command(general, "hush", "")).await;
    // By now the plugin has the other one.
    assert_eq!(obeys(&mut cleo, general, "say hello").await, "say hello");
    let begin = Instant::now();
    owner.ok(enable(MUSIC, false)).await;
    let last = answer(&mut cleo).await;
    assert_eq!((last.request_id, result(last.payload)), (2001, NO_ANSWER));
    assert!(begin.elapsed() < Duration::from_secs(9), "at once");
    soon(server.server.shutdown()).await.expect("stopped");
}
