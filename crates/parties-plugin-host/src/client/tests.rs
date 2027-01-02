//! Loading client parts.

use std::sync::Mutex;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use wit_component::{ComponentEncoder, StringEncoding, dummy_module, embed_component_metadata};
use wit_parser::{ManglingAndAbi, Resolve};

use super::*;
use crate::limits::{PAGE_PROCESSOR_PERCENT, SLICE};
use crate::meter::{Metered, lock};
use crate::processor::{Processor, Turn};

/// The smallest component with everything the interface has: it does nothing.
fn smallest() -> Vec<u8> {
    let mut resolve = Resolve::default();
    let (package, _) = resolve
        .push_dir("../parties-plugin-api/wit")
        .expect("it is read");
    let world = resolve
        .select_world(&[package], Some("client-part"))
        .expect("it is there");
    let mut module = dummy_module(&resolve, world, ManglingAndAbi::Standard32);
    embed_component_metadata(&mut module, &resolve, world, StringEncoding::UTF8).expect("it fits");
    ComponentEncoder::default()
        .module(&module)
        .and_then(|mut encoder| encoder.encode())
        .expect("a component")
}

fn linker() -> Linker<Calls> {
    let engine = engine::start(Tasks::None).expect("it starts");
    let mut linker = Linker::new(&engine);
    imports::add_to_linker(&mut linker).expect("it has everything");
    linker
}

#[test]
fn compiled_code_has_only_so_much_room() {
    let linker = linker();
    let code = smallest();
    let compile = |room: &Arc<Pool>| super::compile(&linker, room, &code);
    let enough = Arc::new(Pool::new(1 << 30));
    let first = compile(&enough).expect("there is room");
    let len = (1 << 30) - enough.free();
    assert!(len > 0);

    let tight = Arc::new(Pool::new(2 * len - 1));
    let kept = compile(&tight).expect("there is room for one");
    // Pages of one plugin share the code.
    let again = kept.clone();
    assert_eq!(compile(&tight).err(), Some(LoadError::NoRoom));
    drop(kept);
    assert_eq!(compile(&tight).err(), Some(LoadError::NoRoom));
    drop(again);
    compile(&tight).expect("there is room again");
    drop(first);
    assert_eq!(enough.free(), 1 << 30);
}

#[test]
fn all_hosts_of_a_process_compile_one_at_a_time() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .expect("it starts");
    let host = PageHost::new(PageHostOptions::default()).expect("it starts");
    let mut load = Box::pin(host.load(Vec::new()));
    let turn = lock(&COMPILING);
    // It would be refused at once. What holds it is a lock, so that no length
    // of time makes this fail.
    let soon = Duration::from_millis(200);
    let early = runtime.block_on(async { timeout(soon, &mut load).await });
    assert!(early.is_err(), "it has no turn");
    drop(turn);
    let refused = runtime.block_on(load).expect_err("it is no component");
    assert!(matches!(refused, LoadError::Refused(_)), "{refused}");
}

/// The clock is stopped and moves by itself as soon as everybody waits, so that
/// twenty seconds are over at once, and no machine is too slow for that.
#[tokio::test]
async fn whoever_waits_for_the_compiler_is_told_after_a_while() {
    let (enter, entered) = channel();
    let (leave, left) = channel::<()>();
    let held = move |code: &[u8]| {
        if code == [1] {
            enter.send(()).expect("somebody waits");
            left.recv().expect("somebody lets it go");
        }
        Ok(())
    };
    let processor = Arc::new(Mutex::new(Processor::new(100, Instant::now())));
    let compiler = Arc::new(Compiler::start(held, processor, Turns::default()).expect("a thread"));
    let compile = |code: u8| {
        let compiler = Arc::clone(&compiler);
        async move { in_time(&compiler, vec![code], &watch::Sender::new(false)).await }
    };
    let first = tokio::spawn(compile(1));
    let begun = tokio::task::spawn_blocking(move || entered.recv());
    begun.await.expect("no panic").expect("it is compiled");
    tokio::time::pause();
    let start = tokio::time::Instant::now();
    let first = first.await.expect("no panic");
    assert_eq!(first, Err(LoadError::TooSlow));
    assert!(start.elapsed().as_secs() <= COMPILING_CLIENT.as_secs());
    // It is still at work, and the next one hears that.
    let start = tokio::time::Instant::now();
    assert_eq!(compile(2).await, Err(LoadError::Busy));
    assert_eq!(start.elapsed().as_secs(), COMPILING_CLIENT.as_secs());
    leave.send(()).expect("it waits");
    tokio::time::resume();
    assert_eq!(compile(3).await, Ok(()));
}

/// Whoever asks is told that the compiler works on something else, for as long
/// as it does and no longer, and not when it is their turn at once.
#[tokio::test]
async fn whoever_waits_behind_another_is_told_so() {
    let (enter, entered) = channel();
    let (leave, left) = channel::<()>();
    let held = move |_: &[u8]| {
        enter.send(()).expect("somebody waits");
        left.recv().expect("somebody lets it go");
        Ok(())
    };
    let processor = Arc::new(Mutex::new(Processor::new(100, Instant::now())));
    let compiler = Arc::new(Compiler::start(held, processor, Turns::default()).expect("a thread"));
    let compile = || {
        let (compiler, waits) = (Arc::clone(&compiler), watch::Sender::new(false));
        let told = waits.subscribe();
        let work = async move { in_time(&compiler, vec![0], &waits).await };
        (tokio::spawn(work), told)
    };
    let (first, told_first) = compile();
    let entered = tokio::task::spawn_blocking(move || {
        entered.recv().expect("it is compiled");
        entered
    });
    let entered = entered.await.expect("no panic");
    let (second, mut told_second) = compile();
    let waits = told_second.wait_for(|waits| *waits).await;
    assert!(*waits.expect("it goes on"));
    leave.send(()).expect("it waits");
    let works = told_second.wait_for(|waits| !*waits).await;
    assert!(!*works.expect("it goes on"));
    entered.recv().expect("it is compiled");
    leave.send(()).expect("it waits");
    assert_eq!(first.await.expect("no panic"), Ok(()));
    assert_eq!(second.await.expect("no panic"), Ok(()));
    // Nobody was before the first.
    assert!(!told_first.has_changed().unwrap_or(false));
}

/// Whoever holds something with the code knows by it how long the compiler is at
/// work, also when nobody waits any more.
#[tokio::test]
async fn the_code_is_let_go_of_when_the_compiler_is_done_with_it() {
    let (enter, entered) = channel();
    let (leave, left) = channel::<()>();
    let held = move |_: &[u8]| {
        enter.send(()).expect("somebody waits");
        left.recv().expect("somebody lets it go");
        Ok(())
    };
    let processor = Arc::new(Mutex::new(Processor::new(100, Instant::now())));
    let compiler =
        Compiler::<(), CompileError>::start(held, processor, Turns::default()).expect("a thread");
    let code: Arc<[u8]> = Arc::new([1]);
    let given = Given(Arc::clone(&code));
    let compiling = compiler.begin(given).await.expect("it begins");
    entered.recv().expect("it works");
    drop(compiling);
    assert_eq!(Arc::strong_count(&code), 2);
    leave.send(()).expect("it waits");
    // The next one is begun after the end of the first.
    let second = compiler.begin(Given(Arc::clone(&code))).await;
    let second = second.expect("it begins");
    assert_eq!(Arc::strong_count(&code), 2);
    leave.send(()).expect("it waits");
    assert_eq!(second.result().await, Ok(()));
    assert_eq!(Arc::strong_count(&code), 1);
}

struct Given(Arc<[u8]>);

impl AsRef<[u8]> for Given {
    fn as_ref(&self) -> &[u8] {
        &self.0
    }
}

#[tokio::test]
async fn what_a_host_compiled_stays_within_the_room_of_all() {
    let host = PageHost::new(PageHostOptions::default()).expect("it starts");
    let first = host.load(smallest()).await.expect("there is room");
    let left = first._room.left();
    let len = MAX_CLIENTS_COMPILED_LEN as u64 - left;
    assert!(len > 0);
    let _second = host.load(smallest()).await.expect("there is room");
    assert_eq!(first._room.left(), left - len);
}

#[test]
fn a_client_gives_its_pages_half_of_its_cores_and_sixteen_places() {
    let options = PageHostOptions::default();
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    assert_eq!(options.processor_percent as usize, cores * 50);
    assert_eq!(options.pages, 16);
}

/// In a time that only counts here, so that it takes none.
#[tokio::test]
async fn the_pages_of_a_host_have_together_what_it_was_given() {
    let options = PageHostOptions {
        processor_percent: 50,
        pages: 1,
    };
    let host = PageHost::new(options).expect("it starts");
    assert_eq!(host.pages.free(), 1);
    let processor = host.machine.processor();
    let mut processor = lock(&processor);
    let start = Instant::now();
    let pages = [(); 4].map(|()| processor.join(PAGE_PROCESSOR_PERCENT, start));
    let mut ran = Duration::ZERO;
    for step in 0..1000 {
        let now = start + step * SLICE;
        for page in pages {
            if processor.ask(page, now) == Turn::Now {
                processor.ran(page, SLICE, now);
                ran += SLICE;
            }
        }
    }
    // Half of ten seconds, and what half a core saves up. One page alone would
    // have three and a half.
    let all = Duration::from_millis(5500);
    assert!(ran <= all + 4 * SLICE && ran > all / 2, "{ran:?}");
}

/// Or each call of the client would cost whoever came later a slice.
#[tokio::test]
async fn whoever_is_given_the_thread_has_a_new_slice() {
    let host = PageHost::new(PageHostOptions::default()).expect("it starts");
    let share = host.machine.share(PAGE_PROCESSOR_PERCENT);
    let slice = share.slice();
    slice.end();
    assert!(slice.is_over());
    // The clock may end the new one before anybody looks, but not every time.
    let work = async {
        while slice.is_over() {
            tokio::task::yield_now().await;
        }
    };
    let worked = timeout(Duration::from_secs(10), Metered::new(work, share)).await;
    assert!(worked.is_ok());
}
