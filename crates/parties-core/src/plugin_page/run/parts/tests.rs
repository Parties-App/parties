use core::time::Duration;
use std::sync::atomic::{AtomicU8, AtomicU32, Ordering};

use tokio::runtime::Handle;
use tokio::sync::watch;

use super::super::PluginPages;
use super::super::code::Codes;
use super::super::code::tests::{room_for_one_code, smallest};
use super::super::driver::tests::context;
use super::super::standing::tests::playing;
use super::*;
use crate::engine::SessionId;
use crate::limits::MAX_PAGE_ATTEMPTS;
use crate::parts::{PartKind, PartTicket, Unpacked};
use crate::plugin_page::RunPage;
use crate::plugin_page::board::Board;
use crate::session::SessionHandle;

/// That of [`playing`].
const ACTIVITY: u64 = 5;

/// A page of this session. `ending` is that of its engine.
fn driver(
    session: &SessionHandle,
    pages: &Arc<PluginPages>,
    ending: &watch::Sender<bool>,
) -> Driver {
    let place = pages.place(SessionId(1), |_| true).expect("a place");
    let board = Arc::new(Board::new(context()));
    let (runtime, ending) = (Handle::current(), ending.subscribe());
    let wanted = RunPage {
        activity_id: ACTIVITY,
        context: context(),
        all_the_same: None,
        only: None,
    };
    Driver::new(session.clone(), &runtime, ending, board, &wanted, place)
}

/// How a page ends whose parts are refused so, and how often it asked for its
/// code until then.
async fn refused(error: PartError, has_run: bool) -> (PluginPageEnd, u32) {
    let asks = Arc::new(AtomicU32::new(0));
    let counts = Arc::clone(&asks);
    let gives = move |_| {
        counts.fetch_add(1, Ordering::Relaxed);
        Err(error.clone())
    };
    let (session, _stands) = SessionHandle::that_gives(playing(), gives);
    let pages = Arc::new(PluginPages::with(Codes::new(None, Handle::current())));
    let ending = watch::Sender::new(false);
    let mut driver = driver(&session, &pages, &ending);
    driver.has_run = has_run;
    let board = Arc::clone(&driver.board);
    driver.drive().await;
    let PluginPageState::Over(end) = board.state() else {
        panic!("it is over");
    };
    (end, asks.load(Ordering::Relaxed))
}

/// The plugin was updated between the look at it and the request. The page looks
/// again, as often as it may begin.
#[tokio::test(start_paused = true)]
async fn a_part_that_was_replaced_meanwhile_is_looked_for_anew() {
    for error in [
        PartError::NoSuchPart,
        PartError::NoSuchPlugin,
        PartError::Replaced,
    ] {
        let end = refused(error, false).await;
        assert_eq!(end, (PluginPageEnd::GaveUp, MAX_PAGE_ATTEMPTS));
    }
}

/// The others do not let go of what they have. An update waits for them for five
/// seconds, and a page that never ran for nobody.
#[tokio::test(start_paused = true)]
async fn an_update_without_a_place_is_over_after_five_seconds() {
    let too_many = PluginPageEnd::Part(PartError::TooMany);
    let began = Instant::now();
    assert_eq!(
        refused(PartError::TooMany, false).await,
        (too_many.clone(), 1)
    );
    assert_eq!(began.elapsed().as_millis(), 0);
    let (end, asks) = refused(PartError::TooMany, true).await;
    assert_eq!(end, too_many);
    // The clock of the runtime is as good as a millisecond.
    assert_eq!(began.elapsed().as_secs(), PAGE_PLACE_WITHIN.as_secs());
    let retries = PAGE_PLACE_WITHIN.as_millis() / PAGE_RETRY_MIN.as_millis();
    assert_eq!(u128::from(asks), 1 + retries);
}

/// A part that is there already.
fn there(part: Unpacked) -> PartTicket {
    PartTicket {
        outcome: watch::channel(Some(Ok(part))).1,
        received: Arc::default(),
        size: 1,
    }
}

/// The plugin has another code from here on, with this byte in its hash.
fn updates(stands: &watch::Sender<Arc<SessionState>>, version: u8) {
    stands.send_modify(|state| {
        let state = Arc::make_mut(state);
        let mut running = BTreeMap::clone(&state.plugins.running);
        for plugin in running.values_mut() {
            let code = Arc::make_mut(plugin).code.as_mut();
            code.expect("it has a page").sha512 = vec![version; 64].into();
        }
        state.plugins.running = Arc::new(running);
    });
}

/// The code of an update has no room beside the one it replaces. Both pages let
/// go of that, and then the new one is there. A page that has nothing to let go
/// of is over.
#[tokio::test]
async fn an_update_has_the_room_of_the_code_it_replaces() {
    let component = smallest();
    // The version that runs.
    let turn = Arc::new(AtomicU8::new(1));
    let gives = {
        let turn = Arc::clone(&turn);
        move |kind| {
            Ok(there(match kind {
                PartKind::Code => Unpacked::Code(Arc::new(PluginCode {
                    component: component.clone(),
                    sha512: [turn.load(Ordering::Relaxed); 64],
                })),
                _ => Unpacked::Assets(no_assets()),
            }))
        }
    };
    let (session, stands) = SessionHandle::that_gives(playing(), gives);
    let pages = room_for_one_code();
    let ending = watch::Sender::new(false);
    let mut both = [(); 2].map(|()| driver(&session, &pages, &ending));
    for now in 1..=3 {
        turn.store(now, Ordering::Relaxed);
        updates(&stands, now);
        let [one, other] = &mut both;
        let ready = tokio::join!(is_ready(one), is_ready(other));
        assert_eq!(ready, (Ok(()), Ok(())));
        for page in &both {
            let used = page.used.as_ref().expect("it is ready");
            assert_eq!(used.parts.code, [now; 64]);
        }
    }
    turn.store(4, Ordering::Relaxed);
    updates(&stands, 4);
    let end = is_ready(&mut driver(&session, &pages, &ending)).await;
    assert_eq!(end, Err(PluginPageEnd::Code(CodeFault::NoRoom)));
}

/// Has the page ready for the version that runs, in as many rounds as it takes.
async fn is_ready(page: &mut Driver) -> Result<(), PluginPageEnd> {
    let rounds = async {
        let parts = page.wanted().await?;
        while !page.prepare(&parts).await? {
            sleep(PAGE_RETRY_MIN).await;
        }
        Ok(())
    };
    let ready = timeout(Duration::from_secs(60), rounds).await;
    ready.expect("it does not take long")
}
