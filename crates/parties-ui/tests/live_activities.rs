//! What a plugin runs in a voice channel, in the windows of two members on the
//! real server: one starts it with the mouse, both read it, and it ends for
//! both.

#![cfg(feature = "live")]

mod common;
mod live_support;

#[path = "../../parties-plugin-host/tests/common/guest.rs"]
mod guest;

use std::sync::{Arc, Mutex, OnceLock};

use common::Harness;
use live_support::plugins::install;
use live_support::table::{CUT, POKER, Table, goes_into, has_right, lines};
use live_support::video::{failures, join};
use live_support::{Live, POLL, Setup, soon};
use parties_identity::JoinLink;
use parties_perm::Permissions;
use parties_proto::v2::{self, ChannelKind};
use parties_testkit::TestPlugin;
use parties_ui::commands::ActivityCommand;
use parties_ui::live::{LiveOptions, Wake};
use parties_ui::model::{
    ActivityLine, ActivityRow, ActivityStanding, Prompt, RoomId, ShellState, ToastKind,
};
use parties_ui::{Command, ShellModel};

const START: &str = "activity-row-org.example.poker-start";
const BUTTON: &str = "room-activities";

/// How often the order of an answer and what came before it is looked at.
const STARTS: usize = 3;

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

fn window(live: &Live) -> Harness {
    Harness::on_model_in(live.model.clone(), false, (1440, 900))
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
    has_right(table, role, table.room.0, Permissions::USE_ACTIVITIES, may).await;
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

/// While a member does not see a channel, a plugin is turned off in it. Nobody
/// tells them, neither then nor when they see it again: the window has to know
/// by itself that nothing works there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_was_turned_off_out_of_sight_is_not_offered_when_the_channel_is_back() {
    let (table, jonas, role) = Table::with_jonas(235, &quiet("1.0.0", "Poker")).await;
    let studio = v2::CreateChannel {
        kind: ChannelKind::Voice as i32,
        name: "Studio".to_owned(),
        ..v2::CreateChannel::default()
    };
    let studio = soon(table.owner.request(studio)).await.expect("an answer");
    let studio = RoomId(studio.expect("a channel").id);
    let everywhere = [table.room.0, table.text, studio.0];
    table.works_in(&everywhere).await;
    goes_into(&jonas, studio).await;
    let offered = |state: &ShellState| state.activities.offered;
    jonas.until("what Studio offers", offered).await;

    let sees = async |sees: bool| {
        has_right(&table, role, studio.0, Permissions::VIEW_CHANNEL, sees).await;
        let is_there = |state: &ShellState| {
            let mut rooms = state.voice_rooms.iter();
            rooms.any(|room| room.id == studio) == sees
        };
        jonas.until("Studio, or a list without it", is_there).await;
    };
    sees(false).await;
    table.works_in(&everywhere[..2]).await;
    sees(true).await;
    goes_into(&jonas, studio).await;
    let mut his = window(&jonas);
    his.pass();
    assert!(!offered(&jonas.state()) && !his.exists(BUTTON));

    table.works_in(&everywhere).await;
    jonas.until("what Studio offers again", offered).await;
    table.stop(jonas).await;
}

/// The party tells of an activity before it answers the start, and the turn of
/// the answer looks at what it told: no turn says that it can be started again,
/// which a second press would do.
#[tokio::test]
async fn no_turn_between_the_start_and_its_activity_offers_another() {
    let model: Arc<OnceLock<ShellModel>> = Arc::default();
    let turns: Arc<Mutex<Vec<ActivityStanding>>> = Arc::default();
    let wake: Wake = {
        let (model, turns) = (Arc::clone(&model), Arc::clone(&turns));
        Arc::new(move || {
            let state = model.get().map(ShellModel::snapshot);
            let standing = state.and_then(|state| row(&state).map(|row| row.standing));
            turns.lock().expect("the turns").extend(standing);
        })
    };
    let table = Table::start(238, &quiet("1.0.0", "Poker")).await;
    let code = soon(table.owner.request(v2::CreateJoinCode::default())).await;
    let code = JoinLink::parse_code(&code.expect("a join code").code).expect("a whole code");
    let jonas = Live::with(Setup {
        identity: Some(240),
        name: "Jonas",
        options: LiveOptions {
            wake: Some(wake),
            ..LiveOptions::default()
        },
        ..Setup::default()
    })
    .await;
    let link = table.server.code_with(code.join_code().cloned());
    join(&jonas, &link).await;
    assert!(model.set(jonas.model.clone()).is_ok());
    table.sits_down(&jonas).await;
    let mut his = window(&jonas);
    opens_menu(&mut his);
    for _ in 0..STARTS {
        stands(&jonas, ActivityStanding::CanStart).await;
        turns.lock().expect("the turns").clear();
        presses_start(&mut his);
        let id = stands(&jonas, ActivityStanding::Runs).await.activity;
        jonas.settled().await;
        let mut seen = core::mem::take(&mut *turns.lock().expect("the turns"));
        seen.dedup();
        assert_eq!(seen, [ActivityStanding::Starting, ActivityStanding::Runs]);
        let id = id.expect("it runs");
        table.obeys(&format!("end {id}")).await;
    }
    table.stop(jonas).await;
}
