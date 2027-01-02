use core::time::Duration;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use tokio::sync::mpsc::unbounded_channel;
use tokio::time::{sleep, timeout};
use wit_component::{ComponentEncoder, StringEncoding, dummy_module, embed_component_metadata};
use wit_parser::{ManglingAndAbi, Resolve};

use super::super::PluginPages;
use super::super::notes::tests::{CODE, Folder, ends_with, hangs};
use super::*;

const BYTES: Bytes = Bytes::from_static(b"no code");

/// Whose host says no, after it did this.
fn refused(folder: &Folder, does: impl Fn() + Send + Sync + 'static) -> Arc<Codes> {
    let host = move || {
        does();
        Err(HostError::NoCompiler)
    };
    let makes = Makes {
        host: Arc::new(host),
        ..Makes::default()
    };
    let codes = Codes::with(Some(folder.notes()), Handle::current(), makes);
    Arc::new(codes)
}

/// The smallest component that has all of a page: it does nothing.
pub fn smallest() -> Bytes {
    let mut resolve = Resolve::default();
    let (package, _) = resolve
        .push_dir("../parties-plugin-api/wit")
        .expect("it is read");
    let world = resolve.select_world(&[package], Some("client-part"));
    let world = world.expect("it is there");
    let mut module = dummy_module(&resolve, world, ManglingAndAbi::Standard32);
    embed_component_metadata(&mut module, &resolve, world, StringEncoding::UTF8).expect("it fits");
    let component = ComponentEncoder::default()
        .module(&module)
        .and_then(|mut encoder| encoder.encode());
    component.expect("a component").into()
}

/// What pages share whose host has room for one compiled code. The rest of it is
/// the real one.
pub fn room_for_one_code() -> Arc<PluginPages> {
    let made = Arc::new(OnceLock::<Weak<Codes>>::new());
    let codes = Arc::clone(&made);
    let is_full = move || {
        let codes = codes.get().and_then(Weak::upgrade).expect("it is asked");
        let used = lock(&codes.used);
        let mut used = used.values().filter_map(Weak::upgrade);
        used.any(|ready| matches!(ready.came.get(), Some(Ok(_))))
    };
    let real = Makes::default();
    let compile = Arc::clone(&real.code);
    let code = move |host, code, waits| -> CodeMade {
        if is_full() {
            return Box::pin(async { Err(LoadError::NoRoom) });
        }
        compile(host, code, waits)
    };
    let makes = Makes {
        code: Arc::new(code),
        ..real
    };
    let pages = PluginPages::with(Codes::with(None, Handle::current(), makes));
    made.set(Arc::downgrade(&pages.codes)).expect("once");
    Arc::new(pages)
}

/// The host runs machine code as it is made, and may end Parties with it.
#[tokio::test]
async fn a_computer_that_runs_no_code_is_told_after_the_note_was_written() {
    let folder = Arc::new(Folder::new());
    let notes = Arc::new(AtomicUsize::new(0));
    let does = {
        let (folder, notes) = (Arc::clone(&folder), Arc::clone(&notes));
        move || notes.store(folder.files().len(), Ordering::Relaxed)
    };
    let codes = refused(&folder, does);
    let end = codes.load(CODE, BYTES, |_| ()).await.err();
    assert_eq!(end, Some(PluginPageEnd::NotOnThisComputer));
    assert_eq!(notes.load(Ordering::Relaxed), 1);
    // Nothing of it stays.
    assert_eq!(folder.files().len(), 0);
}

/// Who waits for one code hears its one end, and who comes later has it tried
/// again.
#[tokio::test]
async fn whoever_waits_for_a_code_hears_the_same_of_it() {
    let folder = Folder::new();
    let tries = Arc::new(AtomicUsize::new(0));
    let counts = Arc::clone(&tries);
    let codes = refused(&folder, move || {
        counts.fetch_add(1, Ordering::Relaxed);
    });
    let load = || codes.load(CODE, BYTES, |_| ());
    let ends = tokio::join!(load(), load(), load());
    for end in [ends.0, ends.1, ends.2] {
        assert_eq!(end.err(), Some(PluginPageEnd::NotOnThisComputer));
    }
    assert_eq!(tries.load(Ordering::Relaxed), 1);
    assert!(load().await.is_err());
    assert_eq!(tries.load(Ordering::Relaxed), 2);
    // One that cannot be compiled is not kept either.
    let codes = Arc::new(Codes::new(None, Handle::current()));
    for _ in 0..2 {
        let end = codes.load(CODE, BYTES, |_| ()).await.err();
        assert!(matches!(end, Some(PluginPageEnd::Code(_))), "{end:?}");
        let used = lock(&codes.used);
        assert!(used.values().all(|ready| ready.strong_count() == 0));
    }
}

/// It is compiled once, whoever of those who wait goes first. With the last of
/// them nothing is left that waits for the compiler.
#[tokio::test]
async fn whoever_goes_takes_a_code_from_nobody() {
    let folder = Folder::new();
    let tries = Arc::new(AtomicUsize::new(0));
    let (lets_go, is_let_go) = mpsc::channel::<()>();
    let (counts, is_let_go) = (Arc::clone(&tries), Mutex::new(is_let_go));
    let codes = refused(&folder, move || {
        counts.fetch_add(1, Ordering::Relaxed);
        let _ = lock(&is_let_go).recv();
    });
    let begins = |tried: usize| {
        let tries = &tries;
        async move {
            while tries.load(Ordering::Relaxed) < tried {
                sleep(Duration::from_millis(1)).await;
            }
        }
    };
    let load = || Box::pin(codes.load(CODE, BYTES, |_| ()));
    let (mut first, mut other) = (load(), load());
    // The first is the one that hears of the compiler.
    tokio::select! {
        biased;
        _ = &mut first => panic!("nothing came of it"),
        _ = &mut other => panic!("nothing came of it"),
        () = begins(1) => {}
    }
    drop(first);
    // Time enough for whoever would begin anew.
    let waits = timeout(Duration::from_millis(100), &mut other).await;
    assert!(waits.is_err());
    assert_eq!(tries.load(Ordering::Relaxed), 1);
    assert_eq!(folder.files().len(), 1);
    lets_go.send(()).expect("somebody waits");
    let end = other.await.err();
    assert_eq!(end, Some(PluginPageEnd::NotOnThisComputer));
    assert_eq!(tries.load(Ordering::Relaxed), 1);
    folder.empties().await;

    let mut last = load();
    tokio::select! {
        _ = &mut last => panic!("nothing came of it"),
        () = begins(2) => {}
    }
    assert_eq!(folder.files().len(), 1);
    drop(last);
    folder.empties().await;
    assert_eq!(Arc::strong_count(&codes), 1);
}

/// Everybody who waits for a code hears that another one is made ready first,
/// and that it is over.
#[tokio::test]
async fn whoever_waits_hears_that_another_code_comes_first() {
    let (is_given, mut given) = unbounded_channel();
    let code = move |_, _: Noted, waits: Waits| -> CodeMade {
        is_given.send(waits).expect("the test has it");
        Box::pin(core::future::pending())
    };
    let makes = Makes {
        code: Arc::new(code),
        ..Makes::default()
    };
    let codes = Arc::new(Codes::with(None, Handle::current(), makes));
    let (says, mut heard) = unbounded_channel();
    let load = |who: u8| {
        let (codes, says) = (Arc::clone(&codes), says.clone());
        tokio::spawn(async move {
            let says = |waits| says.send((who, waits)).expect("the test hears");
            codes.load(CODE, BYTES, says).await.err()
        })
    };
    let pages = [load(0), load(1)];
    let waits = given.recv().await.expect("it is given");
    while waits.receiver_count() < 3 {
        sleep(Duration::from_millis(1)).await;
    }
    for is_so in [true, false] {
        waits.send_replace(is_so);
        let mut told = [heard.recv().await, heard.recv().await];
        told.sort_unstable();
        assert_eq!(told, [Some((0, is_so)), Some((1, is_so))]);
    }
    pages.iter().for_each(tokio::task::JoinHandle::abort);
}

/// The compiler cannot be told to stop: what it does with a code may still end
/// Parties after the last page that waited for it was closed. The host lets go of
/// the code when it is done, and the note goes with that.
#[tokio::test]
async fn the_note_stays_until_the_compiler_is_done() {
    let folder = Folder::new();
    let (is_given, mut given) = unbounded_channel();
    // Here the test is the compiler, and nothing comes of what it was given.
    let code = move |_, code: Noted, _| -> CodeMade {
        is_given.send(code).expect("the test has it");
        Box::pin(core::future::pending())
    };
    let makes = Makes {
        code: Arc::new(code),
        ..Makes::default()
    };
    let codes = Codes::with(Some(folder.notes()), Handle::current(), makes);
    let codes = Arc::new(codes);
    let mut page = Box::pin(codes.load(CODE, BYTES, |_| ()));
    let compiler = tokio::select! {
        _ = &mut page => panic!("nothing came of it"),
        code = given.recv() => code.expect("it is given"),
    };
    assert_eq!(compiler.as_ref(), BYTES);
    drop(page);
    // Its task goes, and with it all but the compiler that has the note.
    let ends = async {
        while Arc::strong_count(&codes) > 1 {
            sleep(Duration::from_millis(1)).await;
        }
    };
    let ended = timeout(Duration::from_secs(10), ends).await;
    ended.expect("nobody waits for the compiler");
    // Time enough for whoever would take the note away.
    sleep(Duration::from_millis(100)).await;
    assert_eq!(folder.files().len(), 1);
    drop(compiler);
    folder.empties().await;
}

/// The word of the person is about one code, and holds for as long as the
/// engine is there, whatever becomes of the notes.
#[tokio::test]
async fn nobody_is_asked_twice_about_the_same_code() {
    let folder = Folder::new();
    let before = folder.client(env!("CARGO_PKG_VERSION"));
    let left = before.write(&CODE).expect("written");
    ends_with(&left);
    let codes = Codes::new(Some(folder.notes()), Handle::current());
    let ready = Some(CodeStage::GettingReady);
    assert_eq!(codes.ended_with(CODE).await, ready);
    codes.want([8; 64]);
    assert_eq!(codes.ended_with(CODE).await, ready);
    codes.want(CODE);
    // It could not write its own yet, so that of the client before stays.
    assert_eq!(codes.ended_with(CODE).await, None);
    assert_eq!(folder.files().len(), 1);
    // As soon as there is one the other goes.
    let own = codes.write(CODE).await.expect("written");
    assert_eq!(folder.files().len(), 1);
    ends_with(&own);
    assert_eq!(codes.ended_with(CODE).await, None);
    let next = Codes::new(Some(folder.notes()), Handle::current());
    assert_eq!(next.ended_with(CODE).await, ready);

    // So many are remembered, and for one more the oldest is not.
    for other in 0..u8::try_from(MAX_WANTED_PAGE_CODES).expect("a few") {
        codes.want([100 + other; 64]);
        assert_eq!(
            codes.is_wanted(&CODE),
            usize::from(other) + 1 < MAX_WANTED_PAGE_CODES
        );
    }
    assert_eq!(lock(&codes.wanted).len(), MAX_WANTED_PAGE_CODES);
}

/// Whoever ends Parties waits for the disk, and not for ever. Nothing is written
/// after that.
#[tokio::test]
async fn an_end_waits_for_the_disk_for_five_seconds() {
    let folder = Folder::new();
    let codes = Codes::new(Some(folder.notes()), Handle::current());
    let note = codes.write(CODE).await.expect("written");
    let stuck = hangs(&note);
    let began = Instant::now();
    codes.end();
    let waited = began.elapsed();
    assert!(
        waited >= PAGE_NOTES_TIMEOUT && waited < 2 * PAGE_NOTES_TIMEOUT,
        "{waited:?}"
    );
    assert_eq!(folder.files().len(), 1);
    assert!(codes.write([8; 64]).await.is_none());
    // It is taken away as soon as the disk answers.
    drop(stuck);
    folder.empties().await;
}

/// The end can begin long before anybody waits for it, and who waits then waits
/// for the notes, whoever began.
#[tokio::test]
async fn an_end_begins_without_the_disk_and_is_waited_for_later() {
    let folder = Folder::new();
    let codes = Codes::new(Some(folder.notes()), Handle::current());
    let note = codes.write(CODE).await.expect("written");
    let stuck = hangs(&note);
    let began = Instant::now();
    codes.will_end();
    codes.will_end();
    assert!(began.elapsed() < PAGE_NOTES_TIMEOUT / 5);
    assert!(codes.write([8; 64]).await.is_none());
    std::thread::scope(|scope| {
        let waits = scope.spawn(|| codes.end());
        std::thread::sleep(Duration::from_millis(200));
        assert!(!waits.is_finished());
        assert_eq!(folder.files().len(), 1);
        drop(stuck);
        waits.join().expect("no panic");
        assert_eq!(folder.files().len(), 0);
    });
    assert!(began.elapsed() < PAGE_NOTES_TIMEOUT);
}

/// Which of them the user may try again is for whoever draws to say, so none
/// may be taken for another.
#[test]
fn every_fault_of_a_code_is_told_apart() {
    let faults = [
        (LoadError::TooLarge, CodeFault::Refused),
        (LoadError::TooSlow, CodeFault::TooSlow),
        (LoadError::Busy, CodeFault::Busy),
        (LoadError::NoRoom, CodeFault::NoRoom),
    ];
    for (error, fault) in faults {
        assert_eq!(fault_of(&error), fault);
    }
}

#[test]
fn the_words_of_a_plugin_are_cut_and_show_what_they_hide() {
    assert_eq!(words(&"a\nb\u{202e}c"), "a\\nb\\u{202e}c");
    assert_eq!(words(&"x".repeat(1000)).len(), 200);
}
