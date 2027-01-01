//! What a plugin runs in a voice channel, in the windows of two members on the
//! real server: one starts it with the mouse, both read it, and it ends for
//! both.

#![cfg(feature = "live")]

mod common;
mod live_support;

#[path = "../../parties-plugin-host/tests/common/guest.rs"]
mod guest;

use core::time::Duration;
use std::sync::OnceLock;

use common::Harness;
use live_support::plugins::{install, listed, member, owner};
use live_support::real::RealServer;
use live_support::relay::through;
use live_support::video::{failures, host, join};
use live_support::{Live, POLL, Setup, config, soon};
use parties_core::SessionHandle;
use parties_identity::JoinLink;
use parties_perm::Permissions;
use parties_proto::v2::{self, ChannelKind, overwrite};
use parties_testkit::TestPlugin;
use parties_testkit::relay::{ImpairedRelay, LinkImpairment};
use parties_ui::Command;
use parties_ui::commands::ActivityCommand;
use parties_ui::model::{
    ActivityLine, ActivityRow, ActivityStanding, Prompt, RoomId, ShellState, ToastKind,
};

const POKER: &str = "org.example.poker";
const START: &str = "activity-row-org.example.poker-start";
const BUTTON: &str = "room-activities";

/// Nothing arrives.
const CUT: LinkImpairment = LinkImpairment {
    loss: 1.0,
    ..LinkImpairment::NONE
};

/// A plugin with this server part, which does what it is told. What can play
/// sound has to ask for it.
fn plugin(version: &str, name: &str, sound: &str, server: &[u8]) -> TestPlugin {
    TestPlugin::new(POKER, version)
        .asking(&format!("chat-post = true\n{sound}"))
        .with_settings(concat!(
            "[activity]\nchannels = [\"voice\"]\nopens = \"nothing\"\n",
            "[[command]]\nname = \"obey\"\nsummary = \"label\"\n"
        ))
        .with_texts(&format!("name = {name}\nsummary = Cards.\nlabel = Obey\n"))
        .with_server(server)
}

/// One whose activity makes no sound (`plugins/quiet`).
fn quiet(version: &str, name: &str) -> TestPlugin {
    static BUILT: OnceLock<Vec<u8>> = OnceLock::new();
    let server = BUILT.get_or_init(|| guest::building::build("quiet", "wasm32-wasip2"));
    plugin(version, name, "", server)
}

/// One that may play sound (`plugins/escape`).
fn loud() -> TestPlugin {
    let asks = "voice-play = true\nvoice-listen = true";
    plugin("1.0.0", "Poker", asks, guest::escape())
}

/// A server with a plugin that is on everywhere, and its owner in the voice
/// room.
struct Table {
    server: RealServer,
    mila: Live,
    owner: SessionHandle,
    /// The voice room, and the text channel the plugin takes orders in.
    room: RoomId,
    text: u64,
}

impl Table {
    async fn start(seed: u8, plugin: &TestPlugin) -> Self {
        let server = RealServer::start(seed);
        let (mila, owner) = owner(&server, seed + 1).await;
        install(&owner, plugin).await;
        let approve = listed(&owner).await[0].approval();
        soon(owner.request(approve)).await.expect("approved");
        let state = owner.state();
        let of = |kind: ChannelKind| {
            let mut channels = state.channels.values();
            let channel = channels.find(|channel| channel.kind() == kind);
            channel.expect("a new party has one").id
        };
        let (room, text) = (of(ChannelKind::Voice), of(ChannelKind::Text));
        let on = v2::SetPluginChannels {
            plugin_id: POKER.to_owned(),
            channel_ids: vec![room, text],
        };
        soon(owner.request(on)).await.expect("on there");
        let table = Self {
            server,
            mila,
            owner,
            room: RoomId(room),
            text,
        };
        let enable = v2::EnablePlugin {
            plugin_id: POKER.to_owned(),
            enabled: true,
        };
        soon(table.owner.request(enable)).await.expect("turned on");
        table.sits_down(&table.mila).await;
        table
    }

    /// The same with a member who holds `permissions` by a role of their own.
    async fn with_jonas(seed: u8, plugin: &TestPlugin) -> (Self, Live, u64) {
        let table = Self::start(seed, plugin).await;
        let none = Permissions::EMPTY;
        let (jonas, role) = member(&table.server, &table.owner, seed + 2, none).await;
        table.sits_down(&jonas).await;
        (table, jonas, role)
    }

    /// Goes into the voice room, and waits until it offers the plugin.
    async fn sits_down(&self, live: &Live) {
        live.dispatch(Command::JoinRoom(self.room));
        live.dispatch(Command::ShowRoom);
        live.until("the room with what it offers", |state| {
            state
                .me
                .room
                .as_ref()
                .is_some_and(|own| own.id == self.room)
                && state.activities.offered
        })
        .await;
    }

    async fn obeys(&self, order: &str) {
        let run = v2::RunCommand {
            plugin_id: POKER.to_owned(),
            channel_id: self.text,
            name: "obey".to_owned(),
            arguments: order.to_owned(),
        };
        soon(self.owner.request(run)).await.expect("it answers");
    }

    /// Jonas behind a relay, with a connection that is given up soon.
    async fn jonas_behind_a_relay(&self, seed: u8) -> (ImpairedRelay, Live) {
        let relay = ImpairedRelay::start(self.server.address, u64::from(seed)).expect("a relay");
        let code = soon(self.owner.request(v2::CreateJoinCode::default())).await;
        let code = JoinLink::parse_code(&code.expect("a join code").code).expect("a whole code");
        let link = self.server.code_with(code.join_code().cloned());
        let link = through(&link, &relay);
        let mut config = config();
        config.transport.profile.idle_timeout = Duration::from_secs(2);
        config.transport.keep_alive_interval = Duration::from_millis(500);
        let jonas = Live::with(Setup {
            identity: Some(seed),
            name: "Jonas",
            video: Some(host()),
            config,
            ..Setup::default()
        })
        .await;
        join(&jonas, &JoinLink::parse(&link).expect("a link")).await;
        self.sits_down(&jonas).await;
        (relay, jonas)
    }

    async fn stop(self, jonas: Live) {
        self.mila.core.stop().await;
        jonas.core.stop().await;
        self.server.shutdown().await;
    }
}

fn window(live: &Live) -> Harness {
    Harness::on_model_in(live.model.clone(), false, (1440, 900))
}

/// What runs in the rooms of the party, in the order of the list.
fn lines(state: &ShellState) -> Vec<&ActivityLine> {
    let rooms = state.activities.rooms.iter();
    rooms.flat_map(|room| &room.lines).collect()
}

async fn reads(live: &Live, what: &str) -> ActivityLine {
    let state = live
        .until(
            what,
            |state| matches!(lines(state)[..], [line] if line.text == what),
        )
        .await;
    lines(&state)[0].clone()
}

async fn sees_nothing_run(live: &Live) -> ShellState {
    live.until("nothing that runs", |state| lines(state).is_empty())
        .await
}

/// The one row of the menu, while it is open.
fn row(state: &ShellState) -> Option<&ActivityRow> {
    state.activities.menu.as_ref()?.rows.first()
}

async fn stands(live: &Live, standing: ActivityStanding) -> ActivityRow {
    let what = format!("a row that stands {standing:?}");
    let is = |state: &ShellState| row(state).is_some_and(|row| row.standing == standing);
    let state = live.until(&what, is).await;
    row(&state).expect("it stands there").clone()
}

fn opens_menu(window: &mut Harness) {
    window.pass();
    window.click(BUTTON);
    window.pass();
}

/// Presses "Start" in the menu.
fn presses_start(window: &mut Harness) {
    window.pass();
    window.click(START);
}

/// Opens the menu of the line of the activity and presses its one row.
fn ends(window: &mut Harness, line: &ActivityLine) {
    window.pass();
    window.right_click(&format!("activity-{}", line.activity.id));
    window.pass();
    window.click("activity-end");
}

fn told(state: &ShellState) -> Vec<&str> {
    let toasts = state.toasts.iter();
    let of_members = toasts.filter(|toast| matches!(toast.kind, ToastKind::Member(_)));
    of_members.map(|toast| &toast.text[..]).collect()
}

/// Gives a role the right to take part in the voice room, or takes it.
async fn may_take_part(table: &Table, role: u64, may: bool) {
    let channel_id = table.room.0;
    let right = Permissions::USE_ACTIVITIES.bits();
    let channels = &table.owner.state().channels;
    let overwrite = v2::SetOverwrite {
        channel_id,
        base_revision: channels.get(channel_id).expect("the room").revision,
        overwrite: Some(v2::Overwrite {
            target: Some(overwrite::Target::RoleId(role)),
            allow: if may { right } else { 0 },
            deny: if may { 0 } else { right },
        }),
    };
    soon(table.owner.request(overwrite)).await.expect("set");
}

/// From the press on "Start" to the line in both windows, its status, and the
/// end by somebody else, in one press for what may play sound.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_member_starts_it_and_another_ends_it_for_both() {
    let (table, jonas, _) = Table::with_jonas(215, &loud()).await;
    let (mut his, mut hers) = (window(&jonas), window(&table.mila));
    opens_menu(&mut his);
    assert_eq!(
        stands(&jonas, ActivityStanding::CanStart).await.line,
        "Cards."
    );
    presses_start(&mut his);
    let row = stands(&jonas, ActivityStanding::Runs).await;
    assert_eq!(row.line, "Started by Jonas");
    let line = reads(&table.mila, "Poker").await;
    let id = line.activity.id;
    assert!(reads(&jonas, "Poker").await.can_end, "it is his");

    table.obeys(&format!("party status {id} Nadia")).await;
    for live in [&jonas, &table.mila] {
        reads(live, "Nadia").await;
    }
    let row = stands(&jonas, ActivityStanding::Runs).await;
    assert_eq!(row.line, "Started by Jonas, Nadia");
    his.pass();
    assert_eq!(
        his.text(&format!("activity-row-{id}-line")),
        "Started by Jonas, Nadia"
    );

    ends(&mut hers, &line);
    sees_nothing_run(&table.mila).await;
    sees_nothing_run(&jonas).await;
    let state = jonas
        .until("who ended it", |state| !told(state).is_empty())
        .await;
    let [said] = told(&state)[..] else {
        panic!("once, and not {:?}", told(&state));
    };
    assert!(said.starts_with("Mila ended Poker."), "{said}");
    table.mila.settled().await;
    assert_eq!(table.mila.state().toasts, []);

    // The next one ends by itself, which nobody is told of.
    opens_menu(&mut hers);
    stands(&table.mila, ActivityStanding::CanStart).await;
    presses_start(&mut hers);
    let id = reads(&jonas, "Poker").await.activity.id;
    table.obeys(&format!("party end {id}")).await;
    sees_nothing_run(&table.mila).await;
    sees_nothing_run(&jonas).await;
    assert_eq!(told(&jonas.state()).len(), 1);
    assert_eq!(table.mila.state().toasts, []);
    table.stop(jonas).await;
}

/// Without the right there is nothing to press, and a right that went before
/// the window heard of it ends nothing at the party either.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn who_may_not_end_it_does_not() {
    let table = Table::start(218, &quiet("1.0.0", "Poker")).await;
    let (relay, jonas) = table.jonas_behind_a_relay(220).await;
    let role = v2::CreateRole {
        name: "Managers".to_owned(),
        permissions: Permissions::MANAGE_CHANNELS.bits(),
        ..v2::CreateRole::default()
    };
    let role_id = soon(table.owner.request(role)).await.expect("a role").id;
    let mut hers = window(&table.mila);
    opens_menu(&mut hers);
    stands(&table.mila, ActivityStanding::CanStart).await;
    presses_start(&mut hers);
    let line = reads(&jonas, "Poker").await;
    assert!(!line.can_end);
    jonas.dispatch(Command::Activities(ActivityCommand::End(line.activity)));
    jonas.settled().await;
    assert!(jonas.state().prompt.is_none());

    let user_id = jonas.state().me.user.0;
    let give = v2::AssignRole { user_id, role_id };
    soon(table.owner.request(give)).await.expect("given");
    jonas
        .until("the right", |state| lines(state)[0].can_end)
        .await;
    jonas.dispatch(Command::Activities(ActivityCommand::End(line.activity)));
    jonas
        .until("the question", |state| state.prompt.is_some())
        .await;
    relay.set_downlink(CUT);
    let take = v2::DeleteRole { role_id };
    soon(table.owner.request(take)).await.expect("taken");
    jonas.dispatch(Command::AcceptPrompt);
    // The window decided, and waits for the party: it can hear of it now.
    while jonas.core.is_idle() {
        tokio::time::sleep(POLL).await;
    }
    relay.clear();
    let state = jonas
        .until("the refusal", |state| !failures(state).is_empty())
        .await;
    assert_eq!(
        failures(&state),
        ["Could not end Poker. You need the permission \"Manage channels\" for that."]
    );
    assert_eq!(
        lines(&table.mila.state()),
        [&reads(&table.mila, "Poker").await]
    );
    jonas
        .until("no right", |state| !lines(state)[0].can_end)
        .await;
    table.stop(jonas).await;
}

/// What makes no sound is ended after a question with the number of people.
/// The question goes when the activity ends under it, and nobody is told that
/// somebody did that.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_question_says_how_many_it_stops_for_and_goes_with_the_activity() {
    let (table, jonas, _) = Table::with_jonas(223, &quiet("1.0.0", "Poker")).await;
    let (mut his, mut hers) = (window(&jonas), window(&table.mila));
    let has_question = |state: &ShellState| state.prompt.is_some();
    opens_menu(&mut his);
    for accepts in [true, false] {
        stands(&jonas, ActivityStanding::CanStart).await;
        presses_start(&mut his);
        let line = reads(&table.mila, "Poker").await;
        ends(&mut hers, &line);
        let state = table.mila.until("the question", has_question).await;
        let Some(Prompt::Confirm(question)) = state.prompt else {
            panic!("another question");
        };
        assert_eq!(question.title, "End Poker for everybody?");
        assert!(question.body.contains("all 2 people"), "{}", question.body);
        assert_eq!(lines(&jonas.state()).len(), 1, "nobody ended it yet");
        if accepts {
            table.mila.dispatch(Command::AcceptPrompt);
        } else {
            table.obeys(&format!("end {}", line.activity.id)).await;
        }
        let state = sees_nothing_run(&table.mila).await;
        assert!(!has_question(&state));
        sees_nothing_run(&jonas).await;
    }
    assert_eq!(told(&jonas.state()).len(), 1, "of the first");
    assert_eq!(table.mila.state().toasts, []);
    table.stop(jonas).await;
}

/// The menu is open while the right goes, and a new version of the plugin
/// comes: the row says each.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_open_menu_follows_the_rights_and_the_plugin() {
    let (table, jonas, role) = Table::with_jonas(227, &quiet("1.0.0", "Poker")).await;
    let mut his = window(&jonas);
    opens_menu(&mut his);
    stands(&jonas, ActivityStanding::CanStart).await;
    may_take_part(&table, role, false).await;
    let row = stands(&jonas, ActivityStanding::CannotStart).await;
    assert_eq!(row.line, "You may not use activities here");
    his.pass();
    assert!(!his.exists(START));
    let party = jonas.state().activities.menu.expect("open").party;
    jonas.dispatch(Command::Activities(ActivityCommand::Start {
        party,
        room: table.room,
        plugin: POKER.to_owned(),
    }));
    jonas.settled().await;
    assert_eq!(lines(&table.mila.state()), [] as [&ActivityLine; 0]);

    may_take_part(&table, role, true).await;
    stands(&jonas, ActivityStanding::CanStart).await;
    presses_start(&mut his);
    reads(&table.mila, "Poker").await;
    install(&table.owner, &quiet("1.1.0", "Hold them")).await;
    for live in [&jonas, &table.mila] {
        reads(live, "Hold them").await;
    }
    table.stop(jonas).await;
}

/// The connection goes right after the press: the party never heard of it, or
/// only its answer is lost. "Starting" goes in both, and when the session is
/// back the window has what the party has.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_start_does_not_outlive_its_connection() {
    let table = Table::start(231, &quiet("1.0.0", "Poker")).await;
    let (relay, jonas) = table.jonas_behind_a_relay(233).await;
    let mut his = window(&jonas);
    opens_menu(&mut his);
    for arrives in [false, true] {
        stands(&jonas, ActivityStanding::CanStart).await;
        if arrives {
            relay.set_downlink(CUT);
        } else {
            relay.set_uplink(CUT);
        }
        presses_start(&mut his);
        stands(&jonas, ActivityStanding::Starting).await;
        if arrives {
            reads(&table.mila, "Poker").await;
        }
        jonas
            .until("an end of the start", |state| {
                row(state).is_none_or(|row| row.standing != ActivityStanding::Starting)
            })
            .await;
        relay.clear();
        jonas
            .until("the session again", |state| {
                state.home.parties[0].link.is_connected() && state.activities.offered
            })
            .await;
        if jonas.state().activities.menu.is_none() {
            opens_menu(&mut his);
        }
        if !arrives {
            // Nothing began, and it can be asked for again.
            jonas
                .until("the button", |state| {
                    row(state).is_some_and(|row| row.standing.starts())
                })
                .await;
            assert_eq!(lines(&table.mila.state()), [] as [&ActivityLine; 0]);
            his.key("Escape");
            opens_menu(&mut his);
            continue;
        }
        let row = stands(&jonas, ActivityStanding::Runs).await;
        assert_eq!(row.line, "Started by Jonas");
        assert!(reads(&jonas, "Poker").await.can_end);
    }
    table.stop(jonas).await;
}
