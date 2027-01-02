//! How far a page is, on a clock that stands where the test puts it.

use parties_core::PartError;

use super::*;

const HERE: Party = Party {
    number: 7,
    is_there: true,
    prepares: false,
};
const GONE: Party = Party {
    number: 7,
    is_there: false,
    prepares: false,
};
const BACK: Party = Party {
    number: 8,
    is_there: true,
    prepares: false,
};

/// A course and its clock, which goes on by what is given.
struct Going {
    course: Course,
    now: Instant,
}

impl Going {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            course: Course::new(now),
            now,
        }
    }

    fn after(&mut self, time: Duration, state: &PluginPageState, party: Party) -> Stands {
        self.now += time;
        self.course.goes(state, party, self.now)
    }

    /// The stage at once.
    fn at(&mut self, state: &PluginPageState, party: Party) -> PageStage {
        self.after(Duration::ZERO, state, party).0
    }

    /// A page that was drawn over the connection [`HERE`].
    fn drawn() -> Self {
        let mut going = Self::new();
        assert_eq!(going.at(&PluginPageState::Open, HERE), PageStage::Open);
        going
    }

    /// What is asked again when nothing else happens, until nothing is.
    fn runs_out(&mut self, state: &PluginPageState, party: Party) -> PageStage {
        loop {
            match self.course.goes(state, party, self.now) {
                (stage, Some(again)) => {
                    assert!(again > self.now, "it turns on the spot at {stage:?}");
                    self.now = again;
                }
                (stage, None) => return stage,
            }
        }
    }
}

fn silent() -> PageStage {
    PageStage::Over(PageEnd::Page(PluginPageEnd::NoAnswer))
}

const fn fetching(received: u64) -> PluginPageState {
    PluginPageState::Fetching {
        received,
        size: 1000,
    }
}

fn done(stage: &PageStage) -> u8 {
    match stage {
        PageStage::GettingReady { done, .. } => *done,
        other => panic!("it is not getting ready: {other:?}"),
    }
}

#[test]
fn nothing_is_said_of_a_page_that_is_there_soon() {
    let mut going = Going::new();
    let (stage, again) = going.after(Duration::ZERO, &PluginPageState::Preparing, HERE);
    assert_eq!(stage, PageStage::Opening);
    assert_eq!(again, Some(going.now + QUIET));
    let (stage, _) = going.after(QUIET - Duration::from_millis(1), &fetching(1000), HERE);
    assert_eq!(stage, PageStage::Opening);
    let (stage, _) = going.after(Duration::from_millis(1), &PluginPageState::Preparing, HERE);
    assert!(done(&stage) > 0);
}

#[test]
fn the_bar_is_never_empty_and_never_goes_back() {
    let mut going = Going::new();
    let mut last = done(&going.after(QUIET, &fetching(0), HERE).0);
    assert!(last > 0, "something is in it from the first");
    let states = [
        fetching(500),
        fetching(1000),
        PluginPageState::Waiting,
        PluginPageState::Preparing,
        PluginPageState::Preparing,
        PluginPageState::Connecting,
        // It was updated meanwhile, and starts anew.
        fetching(0),
        PluginPageState::Preparing,
        PluginPageState::Connecting,
    ];
    for (at, state) in states.iter().enumerate() {
        let now = done(&going.after(Duration::from_secs(2), state, HERE).0);
        assert!(now >= last, "{at}: {last} then {now}");
        last = now;
    }
    assert!(last < 100, "it is not there yet");
    // However long it takes, it moves and never says that it is done.
    let (before, ticks) = (done(&going.at(&PluginPageState::Preparing, HERE)), 400);
    for _ in 0..ticks {
        last = done(&going.after(TICK, &PluginPageState::Preparing, HERE).0);
    }
    assert!((before..100).contains(&last));
}

#[test]
fn it_says_when_another_is_made_ready_first() {
    let mut going = Going::new();
    let (stage, _) = going.after(QUIET, &PluginPageState::Waiting, HERE);
    assert!(matches!(stage, PageStage::GettingReady { waits: true, .. }));
    let stage = going.at(&PluginPageState::Preparing, HERE);
    assert!(matches!(
        stage,
        PageStage::GettingReady { waits: false, .. }
    ));
}

#[test]
fn a_plugin_that_never_draws_is_given_up() {
    let mut going = Going::new();
    let began = going.now;
    assert_eq!(going.runs_out(&PluginPageState::Connecting, HERE), silent());
    assert_eq!(going.now - began, ANSWERS_WITHIN);
}

/// The party starts the plugin again, for an update or after a fault: however long
/// that takes, it is no silence of the plugin. Then the plugin has its time.
#[test]
fn a_plugin_the_party_starts_again_is_waited_for() {
    const STARTS: Party = Party {
        prepares: true,
        ..HERE
    };
    for was_drawn in [false, true] {
        let mut going = if was_drawn {
            Going::drawn()
        } else {
            Going::new()
        };
        // Whoever had it open is told of no bar and no first time.
        let gets_ready = |stage: &PageStage| match stage {
            PageStage::GettingReady { .. } => !was_drawn,
            stage => was_drawn && *stage == PageStage::StartingAgain,
        };
        // The page breaks off before the party says why.
        let first = going.at(&PluginPageState::Connecting, HERE);
        assert_eq!(first == PageStage::Away, was_drawn);
        for _ in 0..3 {
            let (stage, _) = going.after(ANSWERS_WITHIN, &PluginPageState::Connecting, STARTS);
            assert!(gets_ready(&stage), "{stage:?}");
        }
        // What was drawn does not come back for the moment until it draws anew.
        let half = ANSWERS_WITHIN / 2;
        let (stage, _) = going.after(half, &PluginPageState::Connecting, HERE);
        assert!(gets_ready(&stage), "{stage:?}");
        let (stage, _) = going.after(half, &PluginPageState::Open, HERE);
        assert_eq!(stage, PageStage::Open);
        // That is over with it.
        let away = going.after(AGAIN_WITHIN, &PluginPageState::Connecting, HERE);
        assert_eq!(away.0, PageStage::Away);
        assert_eq!(going.runs_out(&PluginPageState::Connecting, HERE), silent());
    }
}

/// A fault is one while the party starts the plugin again too: the party does not
/// say which of the two it is, and the second within a minute is not waited for.
#[test]
fn a_second_start_within_a_minute_is_not_waited_for() {
    let starts = Party {
        prepares: true,
        ..HERE
    };
    let mut going = Going::drawn();
    going.at(&PluginPageState::Connecting, starts);
    let (_, again) = going.after(Duration::ZERO, &PluginPageState::Connecting, starts);
    assert!(again.is_some(), "it is looked at again");
    going.after(Duration::from_secs(5), &PluginPageState::Open, HERE);
    going.at(&PluginPageState::Connecting, starts);
    assert_eq!(
        going.runs_out(&PluginPageState::Connecting, starts),
        silent()
    );
}

/// The time the party is away is not the plugin's.
#[test]
fn a_party_that_is_away_is_waited_for() {
    let mut going = Going::new();
    going.at(&PluginPageState::Connecting, HERE);
    going.after(ANSWERS_WITHIN / 2, &PluginPageState::Connecting, GONE);
    let (stage, _) = going.after(ANSWERS_WITHIN * 10, &PluginPageState::Connecting, GONE);
    assert!(matches!(stage, PageStage::GettingReady { .. }));
    let (stage, _) = going.after(ANSWERS_WITHIN / 2, &PluginPageState::Connecting, BACK);
    assert!(matches!(stage, PageStage::GettingReady { .. }));
    assert_eq!(going.runs_out(&PluginPageState::Connecting, BACK), silent());
}

#[test]
fn it_comes_back_by_itself_once_and_the_second_time_within_a_minute_it_is_over() {
    for (between, ends) in [
        (AGAIN_WITHIN - Duration::from_secs(1), true),
        (AGAIN_WITHIN, false),
    ] {
        let mut going = Going::drawn();
        let away = going.at(&PluginPageState::Connecting, HERE);
        assert_eq!(away, PageStage::Away, "what was drawn stays");
        let moment = Duration::from_millis(10);
        let (stage, _) = going.after(moment, &PluginPageState::Open, HERE);
        assert_eq!(stage, PageStage::Open);
        going.after(between - moment, &PluginPageState::Connecting, HERE);
        let (stage, _) = going.after(moment, &PluginPageState::Open, HERE);
        assert_eq!(stage == silent(), ends, "{between:?}");
    }
}

/// The one that takes long the second time does not need to come back for it.
#[test]
fn a_second_fault_is_known_before_it_is_back() {
    let mut going = Going::drawn();
    going.at(&PluginPageState::Connecting, HERE);
    going.at(&PluginPageState::Open, HERE);
    let (stage, again) = going.after(Duration::from_secs(5), &PluginPageState::Connecting, HERE);
    assert_eq!(stage, PageStage::Away);
    assert_eq!(again, Some(going.now + CONNECTION_SAYS_SO));
    assert_eq!(going.runs_out(&PluginPageState::Connecting, HERE), silent());
}

/// As often as the connection is lost: the page is not at fault.
#[test]
fn a_lost_connection_is_no_fault_of_the_page() {
    let mut going = Going::drawn();
    for number in 8..20 {
        let party = |is_there| Party {
            number,
            is_there,
            ..HERE
        };
        let second = Duration::from_secs(1);
        assert_eq!(
            going
                .after(second, &PluginPageState::Connecting, party(false))
                .0,
            PageStage::Away
        );
        // The session is back before its page is, and nobody hears a press yet.
        let (stage, _) = going.after(second * 5, &PluginPageState::Connecting, party(true));
        assert_eq!(stage, PageStage::Away);
        assert_eq!(
            going.after(second, &PluginPageState::Open, party(true)).0,
            PageStage::Open
        );
    }
}

/// The page hears that it broke off before the session hears of the connection.
#[test]
fn the_word_of_the_connection_may_come_later() {
    let mut going = Going::drawn();
    for number in 8..11 {
        going.at(
            &PluginPageState::Connecting,
            Party {
                number: number - 1,
                ..HERE
            },
        );
        going.after(CONNECTION_SAYS_SO / 2, &PluginPageState::Connecting, GONE);
        let back = Party { number, ..HERE };
        assert_eq!(going.at(&PluginPageState::Open, back), PageStage::Open);
    }
}

#[test]
fn what_ended_it_is_said_as_it_is() {
    let end = PluginPageEnd::Part(PartError::Ended);
    let over = PluginPageState::Over(end.clone());
    assert_eq!(
        Going::drawn().at(&over, GONE),
        PageStage::Over(PageEnd::Page(end))
    );
}
