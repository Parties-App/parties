use std::pin::{Pin, pin};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::task::{Context as TaskContext, Poll, Waker};
use std::time::Duration;

use parties_plugin_api::page::Size;
use wasmtime::component::Linker;

use self::bare::{Bare, CALLS, NOW};
use super::*;
use crate::client::{Context, Member, compile, imports};
use crate::engine::Tasks;
use crate::limits::SLICE;
use crate::meter::{Slice, lock};
use crate::pool::Pool;

#[path = "../../../tests/common/bare.rs"]
mod bare;

fn context() -> Context {
    Context {
        me: Member {
            id: 1,
            name: "Olena".to_owned(),
        },
        place: Size {
            width: 1.0,
            height: 1.0,
        },
        touch: false,
        dark: false,
        still: false,
        seen: true,
        language: "en".to_owned(),
    }
}

/// A page that is not begun, in a host whose clock does not run.
fn running(now: PartyTime) -> Running {
    let shared = Arc::new(Shared::new(context()));
    let calls = Calls::new(
        Arc::clone(&shared),
        (Sending::default(), Sounding::default()),
        now,
        Limiter::new(Arc::new(Memory::new(64 * 1024 * 1024))),
        Arc::default(),
    );
    let engine = engine::start(Tasks::None).expect("it starts");
    Running {
        store: store(&engine, calls),
        shared,
        pages: Pages::new(Instant::now()),
    }
}

#[test]
fn there_are_thirty_pages_a_second() {
    let start = Instant::now();
    let mut pages = Pages::new(start);
    assert!(!pages.begins(start), "nobody wants one");
    pages.are_wanted = true;
    assert!(pages.begins(start));
    // Whatever changes until then is one page.
    pages.are_wanted = true;
    assert_eq!(pages.due_at(), Some(start + PAGE_EVERY));
    assert!(!pages.begins(start + PAGE_EVERY - Duration::from_nanos(1)));
    assert!(pages.begins(start + PAGE_EVERY));
    assert!(!pages.begins(start + 9 * PAGE_EVERY));
    assert!(30 * PAGE_EVERY >= Duration::from_secs(1));
    assert!(29 * PAGE_EVERY < Duration::from_secs(1));
}

#[test]
fn a_page_and_a_tick_come_before_what_waits() {
    let mut running = running(Arc::new(|| 0));
    let now = running.pages.next_at;
    let later = now + PAGE_EVERY;
    running.pages.are_wanted = true;
    running.store.data_mut().wake_at = Some(now);
    assert_eq!(running.next(now), Step::Draw);
    running.pages.are_wanted = true;
    assert_eq!(running.next(now), Step::Hear(Input::Tick));
    assert_eq!(running.next(now), Step::Hear(Input::Context(context())));
    assert_eq!(running.next(now), Step::Wait(Some(later)));
    running.store.data_mut().wake_at = Some(now + PAGE_EVERY / 2);
    assert_eq!(running.next(now), Step::Wait(Some(now + PAGE_EVERY / 2)));
    assert_eq!(running.next(later), Step::Draw);
    assert_eq!(running.next(later), Step::Hear(Input::Tick));
    assert_eq!(running.next(later), Step::Wait(None));
}

#[test]
fn the_tenth_page_that_breaks_a_rule_is_the_last() {
    let mut pages = Pages::new(Instant::now());
    assert_eq!((0..9).filter(|_| pages.is_too_often()).count(), 0);
    assert!(pages.is_too_often());
}

/// The code of a page that calls its client once when it hears a message.
async fn part(running: &mut Running, call: &str) -> ClientPart {
    let code = Bare {
        call,
        times: 1,
        goes_on: false,
        at_the_start: false,
    };
    let code = compiled(running, &code);
    let part = code.part.instantiate_async(&mut running.store).await;
    part.expect("it has all it needs")
}

fn compiled(running: &Running, code: &Bare<'_>) -> PageCode {
    let mut linker = Linker::new(running.store.engine());
    imports::add_to_linker(&mut linker).expect("it has everything");
    let room = Arc::new(Pool::new(u64::MAX));
    compile(&linker, &room, &code.component()).expect("it compiles")
}

/// Lets it go on until it gives the thread back.
fn poll<F: Future>(work: Pin<&mut F>) -> Poll<F::Output> {
    work.poll(&mut TaskContext::from_waker(Waker::noop()))
}

const MESSAGE: Input = Input::Message(Vec::new());

/// The clock does not run here, so whatever wasmtime looks at says that there
/// is time. Only what the host looks at says something else.
#[tokio::test]
async fn whatever_a_page_calls_ends_a_slice_that_is_over() {
    for call in CALLS {
        let mut running = running(Arc::new(|| 0));
        let part = part(&mut running, call).await;
        let slice = Arc::clone(&running.store.data().slice);
        let message = given::input(MESSAGE);
        running.store.data_mut().time = CallTime::of(SLICE);
        slice.end();
        {
            let mut update = pin!(part.call_update(&mut running.store, &message));
            assert!(poll(update.as_mut()).is_pending(), "{call} goes on");
            slice.begin();
            let answer = poll(update.as_mut());
            assert!(
                matches!(answer, Poll::Ready(Ok(false))),
                "{call}: {answer:?}"
            );
        }
        // That was the last one it had.
        slice.end();
        let update = part.call_update(&mut running.store, &message).await;
        let error = update.expect_err("it has no time left");
        assert!(error.is::<TooLong>(), "{call}: {error:?}");
    }
}

/// What it did before it called the client, and what wasmtime did to read its
/// arguments, comes before what it called for.
#[tokio::test]
async fn a_slice_that_is_over_ends_before_the_client_does_anything() {
    let asked = Arc::new(AtomicU32::new(0));
    let counted = Arc::clone(&asked);
    let mut running = running(Arc::new(move || {
        counted.fetch_add(1, Ordering::Relaxed);
        0
    }));
    let part = part(&mut running, NOW).await;
    running.store.data().slice.end();
    let message = given::input(MESSAGE);
    let mut update = pin!(part.call_update(&mut running.store, &message));
    assert!(poll(update.as_mut()).is_pending());
    assert_eq!(asked.load(Ordering::Relaxed), 0);
}

/// The clock ticks once, while the client says what time it is. That is one
/// slice, and is not counted again where wasmtime looks next.
#[tokio::test]
async fn a_slice_that_ends_within_a_call_of_the_client_is_counted_there_and_once() {
    let clock = Arc::new(Mutex::new(None::<(Engine, Arc<Slice>)>));
    let ticks = Arc::clone(&clock);
    let mut running = running(Arc::new(move || {
        if let Some((engine, slice)) = lock(&ticks).take() {
            engine.increment_epoch();
            slice.end();
        }
        0
    }));
    let part = part(&mut running, NOW).await;
    let slice = Arc::clone(&running.store.data().slice);
    let engine = running.store.engine().clone();
    *lock(&clock) = Some((engine, Arc::clone(&slice)));
    running.store.data_mut().time = CallTime::of(SLICE);
    let message = given::input(MESSAGE);
    {
        let mut update = pin!(part.call_update(&mut running.store, &message));
        assert!(poll(update.as_mut()).is_pending());
        slice.begin();
        assert!(poll(update.as_mut()).is_ready());
    }
    let again = poll(pin!(part.call_update(&mut running.store, &message)));
    assert!(matches!(again, Poll::Ready(Ok(false))), "{again:?}");
}

#[tokio::test]
async fn to_take_the_page_from_the_code_is_time_of_the_page() {
    let mut running = running(Arc::new(|| 0));
    let part = part(&mut running, NOW).await;
    let slice = Arc::clone(&running.store.data().slice);
    slice.end();
    assert!(poll(pin!(running.draw(&part))).is_pending());
    slice.begin();
    assert!(poll(pin!(running.draw(&part))).is_ready());
}

/// Each word it hears takes it a slice or two, and all of them together many
/// more than the start and one call have.
#[tokio::test]
async fn each_word_a_page_hears_has_the_time_of_a_call() {
    const WORDS: u32 = 300;
    let slice = Arc::new(OnceLock::<Arc<Slice>>::new());
    let ends = Arc::clone(&slice);
    let (heard, mut hears) = tokio::sync::mpsc::unbounded_channel();
    let running = running(Arc::new(move || {
        ends.get().expect("it is known").end();
        heard.send(()).expect("somebody counts");
        0
    }));
    assert!(slice.set(Arc::clone(&running.store.data().slice)).is_ok());
    let code = Bare {
        call: NOW,
        times: 1,
        goes_on: false,
        at_the_start: false,
    };
    let code = compiled(&running, &code);
    let shared = Arc::clone(&running.shared);
    let talk = async {
        for _ in 0..WORDS {
            shared
                .tell(|desk| desk.message(&[]))
                .expect("there is room");
            hears.recv().await.expect("it goes on");
        }
    };
    tokio::select! {
        end = running.run(code) => panic!("it ended: {end:?}"),
        () = talk => {}
    }
}

/// What was left of the time of the word before is not its time.
#[tokio::test]
async fn a_page_is_drawn_in_the_time_of_a_call() {
    let mut running = running(Arc::new(|| 0));
    let part = part(&mut running, NOW).await;
    running.store.data_mut().time = CallTime::of(Duration::ZERO);
    running.store.data().slice.end();
    let drawn = running.draw(&part).await;
    assert!(matches!(drawn, Ok(None)), "{drawn:?}");
    // One slice is over, and those of a call were there.
    let calls = running.store.data_mut();
    let left = (0..1000)
        .take_while(|_| calls.count_slice().is_ok())
        .count();
    assert_eq!(left as u128, PAGE_CALL.as_nanos() / SLICE.as_nanos() - 1);
}
