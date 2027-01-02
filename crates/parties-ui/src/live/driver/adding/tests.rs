//! The bounds and the ends of a step, without a window.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use parties_core::PluginFile;

use super::*;

const NUMBER: AddNumber = AddNumber(7);

/// Dialogs that stay open until the test lets them go, and how many came.
struct Dialogs {
    ask: ChooseFiles,
    came: Arc<AtomicUsize>,
    close: mpsc::Sender<()>,
}

impl Dialogs {
    fn new() -> Self {
        let came = Arc::new(AtomicUsize::new(0));
        let (close, closed) = mpsc::channel();
        let closed = std::sync::Mutex::new(closed);
        let counted = Arc::clone(&came);
        Self {
            ask: Arc::new(move |_: &FileRequest, _: &dyn Fn()| {
                counted.fetch_add(1, Ordering::SeqCst);
                let _ = closed.lock().unwrap().recv();
                Ok(vec![PathBuf::from("chosen.pplug")])
            }),
            came,
            close,
        }
    }

    async fn came(&self, count: usize) {
        until(|| self.came.load(Ordering::SeqCst) >= count).await;
    }
}

async fn until(is_so: impl Fn() -> bool) {
    let waits = async {
        while !is_so() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    };
    soon(waits).await;
}

/// A test that waits for what does not come fails, and does not hang.
async fn soon<T>(comes: impl Future<Output = T>) -> T {
    let waited = tokio::time::timeout(Duration::from_secs(10), comes).await;
    waited.expect("it comes to that")
}

/// One more dialog than there may be is not opened, also when nobody waits for
/// the others any more: they are on the screen until somebody closes them.
#[tokio::test]
async fn no_more_dialogs_are_open_than_there_may_be() {
    let places = Adding::default().choices;
    let dialogs = Dialogs::new();
    for count in 1..=MAX_PLUGIN_FILE_DIALOGS {
        let (ask, places) = (dialogs.ask.clone(), places.clone());
        let waits = tokio::spawn(async move { choose(Some(ask), &places).await });
        dialogs.came(count).await;
        waits.abort();
        assert!(waits.await.expect_err("it was let go").is_cancelled());
    }
    let another = soon(choose(Some(dialogs.ask.clone()), &places)).await;
    assert_eq!(another, None);
    assert_eq!(dialogs.came.load(Ordering::SeqCst), MAX_PLUGIN_FILE_DIALOGS);

    dialogs.close.send(()).expect("a dialog is open");
    until(|| places.available_permits() > 0).await;
    let ask = dialogs.ask.clone();
    let chosen = tokio::spawn(async move { choose(Some(ask), &places).await });
    dialogs.came(MAX_PLUGIN_FILE_DIALOGS + 1).await;
    drop(dialogs.close);
    assert!(soon(chosen).await.expect("no panic").is_some());
}

#[test]
fn a_percent_is_told_once() {
    let mut told = Told::default();
    let sending = |sent| AddStep::Sending { sent, of: 1000 };
    let steps = [
        sending(0),
        sending(9),
        sending(10),
        sending(19),
        sending(700),
        AddStep::Checking,
        AddStep::Approving,
    ];
    let news: Vec<_> = steps.into_iter().map(|step| told.news(step)).collect();
    let sent = |percent| Some(AddingDone::Sent(percent));
    let arrived = Some(AddingDone::Arrived);
    assert_eq!(
        news,
        [sent(0), None, sent(1), None, sent(70), arrived, None]
    );
}

/// What the window holds, and whether the core stopped.
fn ends() -> (Ends, watch::Sender<Vec<AddNumber>>, watch::Sender<bool>) {
    let (holds, wanted) = watch::channel(vec![NUMBER]);
    let (stop, stopped) = watch::channel(false);
    let number = NUMBER;
    let ends = Ends {
        number,
        wanted,
        stopped,
    };
    (ends, holds, stop)
}

/// Work that never ends, and says when it is over all the same.
fn endless() -> (
    impl Future<Output = AddingDone> + Send + 'static,
    tokio::sync::oneshot::Receiver<()>,
) {
    let (alive, over) = tokio::sync::oneshot::channel::<()>();
    let work = async move {
        let _alive = alive;
        std::future::pending().await
    };
    (work, over)
}

/// The work is let go when the window does not hold the file any more, and
/// when the core stops.
#[tokio::test]
async fn a_step_ends_with_its_file_and_with_the_core() {
    for by_the_core in [false, true] {
        let (ends, holds, stop) = ends();
        let (work, over) = endless();
        let step = tokio::spawn(ends.first(work, AddingDone::Chosen(None)));
        // Another file goes, and this one stays.
        holds.send_replace(vec![AddNumber(3), NUMBER]);
        holds.send_replace(vec![NUMBER]);
        tokio::task::yield_now().await;
        assert!(!step.is_finished());
        if by_the_core {
            stop.send_replace(true);
        } else {
            holds.send_replace(vec![AddNumber(3)]);
        }
        assert_eq!(soon(step).await.expect("no panic"), None);
        soon(over).await.expect_err("nothing is left of it");
    }
}

/// Whatever step it was, somebody hears that it is over.
#[tokio::test]
async fn a_step_that_panics_says_that_it_did_not_work() {
    let file = Arc::new(PluginFile {
        id: "org.example.sketch".to_owned(),
        name: "Sketch".to_owned(),
        version: "1.0.0".to_owned(),
        publisher: String::new(),
        abilities: Vec::new(),
        installed: None,
        path: Some(PathBuf::new()),
        sha512: [0; 64],
        size: 1,
    });
    let io = ErrorKind::Other;
    for (call, said) in [
        (AddingCall::Choose, AddingDone::Chosen(None)),
        (
            AddingCall::Read(PathBuf::new()),
            AddingDone::Read(Err(PluginFileError::Io(io))),
        ),
        (
            AddingCall::Send {
                file,
                turns_on: true,
            },
            not_sent(AddPluginError::Failed(TransferError::Io(io))),
        ),
    ] {
        let (ends, _holds, _stop) = ends();
        let broke = async { panic!("the step of this test breaks") };
        assert_eq!(soon(ends.first(broke, broken(&call))).await, Some(said));
    }
}
