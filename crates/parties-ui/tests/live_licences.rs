//! The file with the licences of what others made, in a client whose host
//! hands one over: when it is asked for, and by which thread.

#![cfg(feature = "live")]

mod live_support;

use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use live_support::{Live, Setup, soon};
use parties_ui::Command;
use parties_ui::live::{LiveOptions, ReadLicences};
use parties_ui::model::{LicenceText, Licences, ShellState};

const FILE: &[u8] = br#"{ "own": "the own one", "texts": ["a text"], "parts": [
    { "name": "serde", "version": "1.0.0", "part_of": null, "licence": "MIT",
      "authors": [], "source": null, "texts": [0] } ] }"#;

async fn client(licences: Option<ReadLicences>) -> Live {
    let options = LiveOptions {
        licences,
        ..LiveOptions::default()
    };
    Live::with(Setup {
        options,
        ..Setup::default()
    })
    .await
}

fn is_read(state: &ShellState) -> bool {
    matches!(state.app.licences, Some(Licences::Read(_)))
}

fn has_failed(state: &ShellState) -> bool {
    state.app.licences == Some(Licences::Failed)
}

/// One worker: a host that waited in a thread of the runtime would hold up
/// everything else, and so would one in the thread that dispatches.
#[tokio::test(flavor = "multi_thread", worker_threads = 1)]
async fn the_file_is_asked_for_once_and_nobody_waits_for_it() {
    let asked = Arc::new(AtomicUsize::new(0));
    let (goes_on, waits) = mpsc::channel::<()>();
    let waits = Mutex::new(waits);
    let count = Arc::clone(&asked);
    let live = client(Some(Arc::new(move || {
        count.fetch_add(1, Ordering::AcqRel);
        let waits = waits.lock().expect("the only one who waits");
        waits
            .recv_timeout(Duration::from_secs(20))
            .map_err(io::Error::other)?;
        Ok(FILE.to_vec())
    })))
    .await;
    assert_eq!(live.state().app.licences, Some(Licences::Unread));
    assert_eq!(asked.load(Ordering::Acquire), 0, "the page is not open");

    live.dispatch(Command::ReadLicences);
    live.dispatch(Command::ReadLicences);
    live.until("the reading", |state| {
        state.app.licences == Some(Licences::Reading)
    })
    .await;
    // The client does other things meanwhile.
    let was_open = live.state().members_panel_open;
    live.dispatch(Command::ToggleMembersPanel);
    live.until("the panel", |state| state.members_panel_open != was_open)
        .await;
    let settings = live.store(|store| store.account_settings()).await;
    assert_eq!(settings.expect("the settings").display_name, "Mila");
    assert_eq!(live.state().app.licences, Some(Licences::Reading));

    goes_on.send(()).expect("the host waits");
    let state = live.until("the licences", is_read).await;
    let licences = state.app.licences.unwrap_or_default();
    let book = licences.book().expect("they were read");
    assert_eq!(*book.own, LicenceText::of("the own one"));
    assert_eq!(book.parts[0].name, "serde");
    assert_eq!(*book.parts[0].texts[0], LicenceText::of("a text"));

    live.dispatch(Command::ReadLicences);
    live.settled().await;
    assert_eq!(asked.load(Ordering::Acquire), 1);
    assert!(is_read(&live.state()));
    soon(live.core.stop()).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_file_that_failed_is_asked_for_again() {
    let asked = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&asked);
    let live = client(Some(Arc::new(move || {
        match count.fetch_add(1, Ordering::AcqRel) {
            0 => Err(io::ErrorKind::NotFound.into()),
            1 => Ok(FILE[..FILE.len() / 2].to_vec()),
            2 => panic!("a host that has a fault"),
            _ => Ok(FILE.to_vec()),
        }
    })))
    .await;
    for times in 1..=3 {
        live.dispatch(Command::ReadLicences);
        live.settled().await;
        live.until("the failure", has_failed).await;
        assert_eq!(asked.load(Ordering::Acquire), times);
    }
    live.dispatch(Command::ReadLicences);
    live.until("the licences", is_read).await;
    assert_eq!(asked.load(Ordering::Acquire), 4);
    soon(live.core.stop()).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_client_without_the_file_has_nothing_to_show() {
    let live = client(None).await;
    assert_eq!(live.state().app.licences, None);
    live.dispatch(Command::ReadLicences);
    live.settled().await;
    assert_eq!(live.state().app.licences, None);
    soon(live.core.stop()).await;
}
