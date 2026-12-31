//! The order and the times of what happens to a plugin, with a clock of the
//! test and nothing that really runs.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use parties_plugin_host::{Failure, Usage};
use parties_proto::limits::CONTENT_HASH_LEN;
use tokio::sync::Notify;
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep, timeout};

use super::*;
use crate::plugins::{Ear, FailedBecause, Gauge};

mod mark;

const MUSIC: &str = "org.example.music";
const POKER: &str = "org.example.poker";
/// How long the plugins here take to end.
const ENDING: Duration = Duration::from_secs(5);

/// What happened, a word for what, the plugin and, for a run, its number.
type Happened = Arc<Mutex<Vec<(String, Instant)>>>;

#[derive(Default)]
struct Fake {
    happened: Happened,
    /// Ends the run that is there as a trap would.
    trap: Arc<Notify>,
    /// Makes the next compilations fail for good.
    broken: Arc<Mutex<bool>>,
    /// How long one compiles.
    compiles: Duration,
    /// How often nothing can be written from now on: neither the notes nor, by
    /// the world, that files are gone.
    unwritable: Arc<Mutex<usize>>,
    /// How long it takes until something is written, or cannot be.
    writes_for: Duration,
    /// What the world was told of runs, and when they were let ask it.
    asking: Happened,
    /// What is told to the plugin while it is started.
    told_at_start: Option<(watch::Sender<Order>, Order)>,
}

impl Fake {
    fn writes(&self) -> bool {
        let mut left = self.unwritable.lock().expect("a number");
        let writes = *left == 0;
        *left = left.saturating_sub(1);
        writes
    }
}

fn note(happened: &Happened, what: String) {
    let mut all = happened.lock().expect("the list");
    all.push((what, Instant::now()));
}

struct FakeRun {
    name: String,
    happened: Happened,
    asking: Happened,
    trap: Arc<Notify>,
    stop: Arc<Notify>,
}

impl Running for FakeRun {
    async fn ended(&mut self) -> End {
        tokio::select! {
            () = self.trap.notified() => End::Failed(Failure::Trap("password".to_owned())),
            () = self.stop.notified() => {
                sleep(ENDING).await;
                note(&self.happened, format!("ended {}", self.name));
                End::Finished
            }
        }
    }

    fn stop(&self) {
        self.stop.notify_one();
    }

    fn configured(&self) {
        note(&self.happened, format!("configured {}", self.name));
    }

    fn state(&self) -> RunState {
        RunState::Running {
            gauge: Gauge::new(|| -> Usage { unreachable!("nobody asks") }),
            ear: Ear::new(|_| unreachable!("nobody speaks")),
        }
    }

    fn let_ask(&self) {
        note(&self.asking, "asks".to_owned());
    }
}

impl Machine for Fake {
    type Code = ();
    type Run = FakeRun;

    async fn prepare(&self, plugin: &PluginId, _: &WantedRun) -> Result<(), Fault> {
        note(&self.happened, format!("compiled {plugin}"));
        sleep(self.compiles).await;
        if *self.broken.lock().expect("a flag") {
            return Err(Fault {
                reason: "no code".to_owned(),
                because: FailedBecause::Plugin,
                again: false,
            });
        }
        Ok(())
    }

    fn start(&self, plugin: &PluginId, wanted: &WantedRun, (): &()) -> Result<FakeRun, Fault> {
        let name = format!("{plugin} {}", wanted.id.0);
        note(&self.happened, format!("started {name}"));
        if let Some((orders, order)) = &self.told_at_start {
            orders.send_replace(order.clone());
        }
        Ok(FakeRun {
            name,
            happened: Arc::clone(&self.happened),
            asking: Arc::clone(&self.asking),
            trap: Arc::clone(&self.trap),
            stop: Arc::new(Notify::new()),
        })
    }

    async fn report(&self, plugin: &PluginId, _: RunId, state: RunState) {
        if matches!(state, RunState::Running { .. }) {
            // The world has more to do.
            tokio::task::yield_now().await;
            note(&self.asking, "runs".to_owned());
        }
        if let RunState::Failed {
            reason, retry_at, ..
        } = state
        {
            let again = if retry_at.is_some() { "again" } else { "never" };
            note(&self.happened, format!("failed {plugin} {again}: {reason}"));
        }
    }

    async fn remove(&self, plugin: &PluginId, keep_files: bool) -> bool {
        note(&self.happened, format!("deleted {plugin} {keep_files}"));
        true
    }

    async fn removed(&self, plugin: &PluginId) -> bool {
        note(&self.happened, format!("removed {plugin}"));
        self.writes()
    }

    async fn note_running(&self, running: bool) -> Result<(), Fault> {
        note(&self.happened, format!("running {running}"));
        sleep(self.writes_for).await;
        self.writes().then_some(()).ok_or_else(Fault::not_noted)
    }

    async fn note_settled(&self) -> bool {
        note(&self.happened, "settled".to_owned());
        sleep(self.writes_for).await;
        self.writes()
    }

    async fn note_stopping(&self, settled: bool) {
        let settled = if settled { " settled" } else { "" };
        note(&self.happened, format!("stopping{settled}"));
    }
}

struct Stage {
    happened: Happened,
    trap: Arc<Notify>,
    wanted: watch::Sender<PluginRuns>,
    stop: Option<oneshot::Sender<()>>,
    keeper: JoinHandle<()>,
}

fn id(name: &str) -> PluginId {
    PluginId::parse(name).expect("an id")
}

fn runs(wanted: &[(&str, u64, u64)]) -> PluginRuns {
    let run = |(name, run, configuration): &(&str, u64, u64)| {
        let run = WantedRun {
            id: RunId(*run),
            sha512: [0; CONTENT_HASH_LEN],
            configuration: *configuration,
            log: Arc::default(),
            deeds: Arc::default(),
        };
        (id(name), run)
    };
    PluginRuns {
        wanted: wanted.iter().map(run).collect(),
        gone: BTreeMap::new(),
        settled: false,
    }
}

/// The removal of a plugin with this number, and nothing else.
fn removal(name: &str, number: u64, keep_files: bool) -> PluginRuns {
    PluginRuns {
        gone: [(id(name), Removal { number, keep_files })].into(),
        ..runs(&[])
    }
}

impl Stage {
    fn of(fake: Fake) -> Self {
        let (wanted, heard) = watch::channel(PluginRuns::default());
        let (stop, stopped) = oneshot::channel();
        Self {
            happened: Arc::clone(&fake.happened),
            trap: Arc::clone(&fake.trap),
            wanted,
            stop: Some(stop),
            keeper: tokio::spawn(keep(Arc::new(fake), heard, stopped)),
        }
    }

    /// Says who is to run, and lets it happen.
    async fn want(&self, runs: PluginRuns) {
        self.wanted.send_replace(runs);
        moment().await;
    }

    async fn trap(&self) {
        self.trap.notify_one();
        moment().await;
    }

    /// What happened since the last time.
    fn since(&self) -> Vec<String> {
        let mut all = self.happened.lock().expect("the list");
        all.drain(..).map(|(what, _)| what).collect()
    }

    async fn stop(mut self) -> Vec<String> {
        drop(self.stop.take());
        (&mut self.keeper).await.expect("it ends");
        self.since()
    }
}

/// Everything that can happen without waiting happens.
async fn moment() {
    sleep(Duration::from_millis(1)).await;
}

#[tokio::test(start_paused = true)]
async fn a_plugin_that_fails_is_started_again_later_each_time() {
    let stage = Stage::of(Fake::default());
    stage.want(runs(&[(MUSIC, 1, 0)])).await;
    let start = ["running true", "compiled org.example.music"];
    assert_eq!(stage.since()[..2], start);
    for delay in [5, 30, 300, 300] {
        stage.trap().await;
        let said = "failed org.example.music again: the plugin broke off, and its log says why";
        assert_eq!(stage.since(), [said], "in our words, not in its own");
        sleep(Duration::from_secs(delay - 1)).await;
        assert!(stage.since().is_empty(), "not before {delay} s");
        sleep(Duration::from_secs(1)).await;
        assert_eq!(stage.since(), ["started org.example.music 1"]);
    }
    stage.stop().await;
}

#[tokio::test(start_paused = true)]
async fn one_that_was_turned_off_meanwhile_is_not_started_again() {
    let stage = Stage::of(Fake::default());
    stage.want(runs(&[(MUSIC, 1, 0)])).await;
    stage.trap().await;
    stage.since();
    stage.want(runs(&[])).await;
    sleep(Duration::from_secs(3600)).await;
    assert_eq!(stage.since(), ["running false"]);
    // Turned on again, it does not wait for what is left of the delay.
    stage.want(runs(&[(MUSIC, 2, 0)])).await;
    assert!(
        stage
            .since()
            .contains(&"started org.example.music 2".to_owned())
    );
    stage.stop().await;
}

#[tokio::test(start_paused = true)]
async fn one_that_cannot_be_compiled_is_not_tried_again_until_it_is_wanted_anew() {
    let fake = Fake::default();
    let broken = Arc::clone(&fake.broken);
    *broken.lock().expect("a flag") = true;
    let stage = Stage::of(fake);
    stage.want(runs(&[(MUSIC, 1, 0)])).await;
    sleep(Duration::from_secs(3600)).await;
    let happened = stage.since();
    assert_eq!(
        happened[1..],
        [
            "compiled org.example.music",
            "failed org.example.music never: no code",
        ]
    );
    *broken.lock().expect("a flag") = false;
    stage.want(runs(&[(MUSIC, 2, 0)])).await;
    let again = ["compiled org.example.music", "started org.example.music 2"];
    assert_eq!(stage.since(), again);
    stage.stop().await;
}

#[tokio::test(start_paused = true)]
async fn another_run_begins_when_the_one_before_has_ended() {
    let stage = Stage::of(Fake::default());
    stage.want(runs(&[(MUSIC, 1, 0)])).await;
    stage.since();
    stage.want(runs(&[(MUSIC, 2, 0)])).await;
    assert!(stage.since().is_empty(), "the first is still ending");
    // Off and on once more while it ends: only the last counts.
    stage.want(runs(&[])).await;
    stage.want(runs(&[(MUSIC, 3, 0)])).await;
    sleep(ENDING).await;
    let mut happened = stage.since();
    happened.retain(|what| what.contains(MUSIC));
    let order = [
        "ended org.example.music 1",
        "compiled org.example.music",
        "started org.example.music 3",
    ];
    assert_eq!(happened, order);
    stage.stop().await;
}

#[tokio::test(start_paused = true)]
async fn the_files_of_a_removed_plugin_go_when_it_has_ended() {
    let stage = Stage::of(Fake::default());
    stage.want(runs(&[(MUSIC, 1, 0)])).await;
    stage.since();
    let gone = removal(MUSIC, 2, true);
    stage.want(gone.clone()).await;
    assert!(stage.since().is_empty(), "until it has ended it runs");
    sleep(ENDING).await;
    let order = [
        "ended org.example.music 1",
        "deleted org.example.music true",
        "removed org.example.music",
        "running false",
    ];
    assert_eq!(stage.since(), order);
    // Something about another plugin, before the world has heard of it.
    let other = PluginRuns {
        gone: gone.gone.clone(),
        ..runs(&[(POKER, 3, 0)])
    };
    stage.want(other).await;
    let happened = stage.since();
    assert!(
        !happened.iter().any(|what| what.contains(MUSIC)),
        "{happened:?}"
    );
    // The world heard of it, and the id is installed again.
    stage.want(runs(&[(MUSIC, 2, 0)])).await;
    assert!(
        stage
            .since()
            .contains(&"started org.example.music 2".to_owned())
    );
    stage.stop().await;
}

/// The world could not write down that they are gone: it names the plugin still,
/// and has to hear of it once more.
#[tokio::test(start_paused = true)]
async fn a_removal_the_world_could_not_keep_is_told_again() {
    let fake = Fake::default();
    *fake.unwritable.lock().expect("a number") = 1;
    let stage = Stage::of(fake);
    let gone = removal(MUSIC, 1, false);
    let removed = [
        "deleted org.example.music false",
        "removed org.example.music",
    ];
    for expected in [&removed[..], &removed, &[]] {
        stage.want(gone.clone()).await;
        assert_eq!(stage.since(), expected);
    }
    stage.stop().await;
}

/// It was installed again in between, and nobody looked: its package is there.
#[tokio::test(start_paused = true)]
async fn a_second_removal_of_a_plugin_is_carried_out_too() {
    let stage = Stage::of(Fake::default());
    for number in [1, 2] {
        let removed = [
            "deleted org.example.music false",
            "removed org.example.music",
        ];
        stage.want(removal(MUSIC, number, false)).await;
        assert_eq!(stage.since(), removed);
    }
    stage.stop().await;
}

/// An end of the server would not count: it could end again and again.
#[tokio::test(start_paused = true)]
async fn no_run_begins_before_it_is_written_down_that_plugins_run() {
    let fake = Fake::default();
    let unwritable = Arc::clone(&fake.unwritable);
    *unwritable.lock().expect("a number") = 2;
    let stage = Stage::of(fake);
    stage.want(runs(&[(MUSIC, 1, 0)])).await;
    let refused = [
        "running true",
        "failed org.example.music again: the server cannot write to the folder of the plugins",
    ];
    assert_eq!(stage.since(), refused);
    sleep(Duration::from_secs(5)).await;
    assert_eq!(stage.since(), refused);
    // It can be written again, and nobody has to do anything for it.
    sleep(Duration::from_secs(30)).await;
    let begun = [
        "running true",
        "compiled org.example.music",
        "started org.example.music 1",
    ];
    assert_eq!(stage.since(), begun);
    // It stands there for all of them, also when nothing can be written.
    *unwritable.lock().expect("a number") = 1;
    stage.want(runs(&[(MUSIC, 1, 0), (POKER, 2, 0)])).await;
    let other = ["compiled org.example.poker", "started org.example.poker 2"];
    assert_eq!(stage.since(), other);
    stage.stop().await;
}

#[tokio::test(start_paused = true)]
async fn that_no_plugin_runs_any_more_is_noted_again_until_it_is_written() {
    let fake = Fake::default();
    let unwritable = Arc::clone(&fake.unwritable);
    let stage = Stage::of(fake);
    stage.want(runs(&[(MUSIC, 1, 0)])).await;
    stage.since();
    *unwritable.lock().expect("a number") = 2;
    stage.want(runs(&[])).await;
    sleep(Duration::from_secs(600)).await;
    let mut happened = stage.since();
    happened.retain(|what| what.starts_with("running"));
    assert_eq!(happened, ["running false"; 3]);
    stage.stop().await;
}

/// The next start would turn off what somebody has turned on since.
#[tokio::test(start_paused = true)]
async fn what_the_start_found_is_settled_once_the_database_has_it() {
    let settled = |wanted: &[(&str, u64, u64)]| PluginRuns {
        settled: true,
        ..runs(wanted)
    };
    let fake = Fake::default();
    *fake.unwritable.lock().expect("a number") = 1;
    let stage = Stage::of(fake);
    stage.want(runs(&[])).await;
    sleep(Duration::from_secs(600)).await;
    assert!(stage.since().is_empty(), "the database does not have it");
    stage.want(settled(&[])).await;
    assert_eq!(stage.since(), ["settled"]);
    sleep(Duration::from_secs(600)).await;
    assert_eq!(stage.since(), ["settled"], "until it is written");
    assert_eq!(stage.stop().await, ["stopping settled"]);

    let stage = Stage::of(Fake::default());
    stage.want(settled(&[(MUSIC, 1, 0)])).await;
    let order = [
        "settled",
        "running true",
        "compiled org.example.music",
        "started org.example.music 1",
    ];
    assert_eq!(stage.since(), order, "before anything of it runs");
    stage.stop().await;
}

/// The world answers its members until the last plugin has ended.
#[tokio::test(start_paused = true)]
async fn what_is_settled_while_the_server_stops_is_noted_too() {
    let mut stage = Stage::of(Fake::default());
    stage.want(runs(&[(MUSIC, 1, 0)])).await;
    stage.since();
    drop(stage.stop.take());
    moment().await;
    stage
        .want(PluginRuns {
            settled: true,
            ..runs(&[])
        })
        .await;
    let order = ["stopping", "ended org.example.music 1", "stopping settled"];
    assert_eq!(stage.stop().await, order);
}

/// The thread of the plugin may have read the old ones by then.
#[tokio::test(start_paused = true)]
async fn settings_that_change_while_a_plugin_is_started_are_told() {
    let order = |configuration| {
        let mut wanted = runs(&[(MUSIC, 1, configuration)]).wanted;
        Order::Run(wanted.remove(&id(MUSIC)).expect("it is wanted"))
    };
    let (orders, heard) = watch::channel(order(0));
    let fake = Fake {
        told_at_start: Some((orders.clone(), order(1))),
        ..Fake::default()
    };
    let happened = Arc::clone(&fake.happened);
    let mark = Arc::default();
    let life = tokio::spawn(life::live(Arc::new(fake), id(MUSIC), heard, mark));
    moment().await;
    let last = happened.lock().expect("the list").last().cloned();
    assert_eq!(last.expect("it began").0, "configured org.example.music 1");
    life.abort();
}

/// Else it could learn who is in a room and never hear that somebody left. One
/// that is not wanted any more must not wait for that: it has to end.
#[tokio::test(start_paused = true)]
async fn a_plugin_may_ask_once_the_world_knows_of_it_or_is_to_forget_it() {
    let wanted = runs(&[(MUSIC, 1, 0)]).wanted.remove(&id(MUSIC));
    let (orders, heard) = watch::channel(Order::Run(wanted.expect("it is wanted")));
    for (told_at_start, expected) in [
        (None, vec!["runs", "asks"]),
        (Some((orders.clone(), Order::Rest)), vec!["asks"]),
    ] {
        let fake = Fake {
            told_at_start,
            ..Fake::default()
        };
        let asking = Arc::clone(&fake.asking);
        let life = life::live(Arc::new(fake), id(MUSIC), heard.clone(), Arc::default());
        let life = tokio::spawn(life);
        moment().await;
        let asking = asking.lock().expect("the list");
        let asking: Vec<_> = asking.iter().map(|(what, _)| &what[..]).collect();
        assert_eq!(asking, expected);
        life.abort();
    }
}

#[tokio::test(start_paused = true)]
async fn a_running_plugin_is_told_of_its_new_settings_and_goes_on() {
    let stage = Stage::of(Fake::default());
    stage.want(runs(&[(MUSIC, 1, 0)])).await;
    stage.since();
    stage.want(runs(&[(MUSIC, 1, 1)])).await;
    assert_eq!(stage.since(), ["configured org.example.music 1"]);
    // Something about another plugin is nothing to this one.
    stage.want(runs(&[(MUSIC, 1, 1), (POKER, 2, 0)])).await;
    let other = ["compiled org.example.poker", "started org.example.poker 2"];
    assert_eq!(stage.since(), other);
    stage.stop().await;
}

/// However many there are, and whether they run, compile or wait to be started
/// again.
#[tokio::test(start_paused = true)]
async fn all_end_at_the_same_time_when_the_server_does() {
    let many: Vec<String> = (0..32).map(|n| format!("org.example.a{n}")).collect();
    let stage = Stage::of(Fake::default());
    let wanted: Vec<_> = many.iter().map(|name| (&name[..], 1, 0)).collect();
    stage.want(runs(&wanted)).await;
    stage.trap().await;
    stage.since();
    let begin = Instant::now();
    let happened = stage.stop().await;
    assert_eq!(begin.elapsed(), ENDING);
    assert_eq!(happened[0], "stopping", "it is written down first");
    assert_eq!(happened.len(), 1 + 31, "one was not running");
}

#[tokio::test(start_paused = true)]
async fn a_plugin_that_is_compiled_does_not_hold_up_the_end() {
    let stage = Stage::of(Fake {
        compiles: Duration::from_secs(1000),
        ..Fake::default()
    });
    stage.want(runs(&[(MUSIC, 1, 0)])).await;
    let end = timeout(Duration::from_secs(1), stage.stop());
    let happened = end.await.expect("it ends at once");
    assert_eq!(happened.last().map(String::as_str), Some("stopping"));
}
