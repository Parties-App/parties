//! The Secret Service of a Linux desktop, for real, and what the keystore
//! says where there is none.
//!
//! The tests that need one are ignored by default: they write to the default
//! keyring of whoever runs them, under a service name of their own. On a
//! machine without a desktop:
//!
//! ```text
//! dbus-run-session -- sh -c 'printf x | gnome-keyring-daemon --unlock --components=secrets &&
//!     cargo test -p parties-store --test secret_service --test os_keystore -- --ignored'
//! ```

#![cfg(target_os = "linux")]

mod gnome_keyring;
mod questions;
mod second_process;
mod stand_in;
mod the_end;

use std::collections::HashMap;
use std::process::Command;
use std::time::{Duration, Instant};

use parties_store::{Keystore, KeystoreError, OsKeystore};
use secret_service::EncryptionType;
use secret_service::blocking::SecretService;

use gnome_keyring::GnomeKeyring;
use second_process::{SECOND_PROCESS, again, on_a_bus_of_its_own, passes, test_service};

/// Puts, reads, replaces and removes an entry.
fn round_trip(service: &str) {
    let keystore = OsKeystore::open(service).expect("the keyring of this desktop");
    assert_eq!(keystore.get("an-entry").expect("no entry"), None);
    keystore.remove("an-entry").expect("no entry to remove");
    for secret in [&[0_u8, 1, 254, 255][..], b"another"] {
        keystore.put("an-entry", secret).expect("put");
        let read = keystore.get("an-entry").expect("read").expect("there");
        assert_eq!(read.as_slice(), secret);
    }
    keystore.remove("an-entry").expect("removed");
    assert_eq!(keystore.get("an-entry").expect("no entry"), None);
}

#[test]
#[ignore = "writes to the default keyring of the user who runs it"]
fn the_keystore_works_in_every_thread_of_a_runtime() {
    // As the client does: it opens the keystore in `block_on`, and the
    // engine reads the key from the threads for work that blocks.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .build()
        .expect("a runtime");
    let service = test_service("runtime");
    let in_a_task = service.clone();
    let blocking = service.clone();
    runtime.block_on(async { round_trip(&service) });
    let task = runtime.spawn(async move { round_trip(&in_a_task) });
    runtime.block_on(task).expect("no panic");
    let task = runtime.spawn_blocking(move || round_trip(&blocking));
    runtime.block_on(task).expect("no panic");
}

#[test]
#[ignore = "writes to the default keyring of the user who runs it"]
fn an_entry_is_read_by_the_next_run() {
    if let Ok(service) = std::env::var(SECOND_PROCESS) {
        let keystore = OsKeystore::open(&service).expect("the keyring of this desktop");
        let read = keystore.get("an-entry").expect("read").expect("there");
        assert_eq!(read.as_slice(), b"of the first run");
        return;
    }
    let service = test_service("next-run");
    let keystore = OsKeystore::open(&service).expect("the keyring of this desktop");
    keystore.put("an-entry", b"of the first run").expect("put");
    let next = again("an_entry_is_read_by_the_next_run");
    passes(
        Command::new(&next[0])
            .args(&next[1..])
            .env(SECOND_PROCESS, &service),
    );
    keystore.remove("an-entry").expect("removed");
}

#[test]
#[ignore = "writes to the default keyring of the user who runs it"]
fn what_can_be_read_of_an_item_is_its_names_only() {
    let service = test_service("item");
    let keystore = OsKeystore::open(&service).expect("the keyring of this desktop");
    keystore.put("an-entry", &[0xab, 0x00, 0x0f]).expect("put");

    let keyring = SecretService::connect(EncryptionType::Dh).expect("the same keyring");
    let found = keyring
        .search_items(HashMap::from([("service", service.as_str())]))
        .expect("searched");
    let [item] = found.unlocked.as_slice() else {
        panic!("one item, unlocked");
    };
    let mut attributes = item.get_attributes().expect("read");
    // Of the keyring's own making.
    attributes.remove("xdg:schema");
    let own = [("service", service.as_str()), ("username", "an-entry")];
    assert_eq!(
        attributes,
        own.map(|(name, value)| (name.to_owned(), value.to_owned()))
            .into()
    );
    // Text, for a keyring that keeps nothing else.
    assert_eq!(item.get_secret().expect("read"), b"ab000f");

    // What another program wrote there is no secret of ours.
    item.set_secret(b"something else", "text/plain")
        .expect("written");
    assert_eq!(keystore.get("an-entry"), Err(KeystoreError::Unreadable));
    keystore.remove("an-entry").expect("removed");
}

/// Opens the keystore where no keyring is, in a runtime as the client does.
fn no_keystore_runs() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .build()
        .expect("a runtime");
    let started = Instant::now();
    let opened = runtime.block_on(async { OsKeystore::open("parties-store-test") });
    let took = started.elapsed();
    println!("answered in {took:?}");
    let error = opened.expect_err("nothing keeps a key here");
    assert!(matches!(error, KeystoreError::NoService(_)), "{error:?}");
    assert!(error.to_string().contains("GNOME Keyring"), "{error}");
    assert!(took < Duration::from_secs(10), "{took:?}");
}

#[test]
fn without_a_session_bus_no_keystore_runs() {
    if std::env::var_os(SECOND_PROCESS).is_some() {
        return no_keystore_runs();
    }
    let empty = tempfile::tempdir().expect("a directory");
    let own = again("without_a_session_bus_no_keystore_runs");
    let no_bus = format!("unix:path={}", empty.path().join("bus").display());
    for bus in [None, Some(no_bus)] {
        let mut command = Command::new(&own[0]);
        command
            .args(&own[1..])
            .env(SECOND_PROCESS, "none")
            .env("XDG_RUNTIME_DIR", empty.path())
            .env_remove("DBUS_SESSION_BUS_ADDRESS");
        if let Some(bus) = bus {
            command.env("DBUS_SESSION_BUS_ADDRESS", bus);
        }
        passes(&mut command);
    }
}

#[test]
#[ignore = "needs dbus-run-session, for a session bus of its own"]
fn on_a_bus_without_a_keyring_no_keystore_runs() {
    if std::env::var_os(SECOND_PROCESS).is_some() {
        return no_keystore_runs();
    }
    on_a_bus_of_its_own("on_a_bus_without_a_keyring_no_keystore_runs");
}

#[test]
#[ignore = "needs dbus-run-session and GNOME Keyring, which it starts and kills"]
fn a_keyring_that_starts_again_is_used_again() {
    if std::env::var_os(SECOND_PROCESS).is_none() {
        return on_a_bus_of_its_own("a_keyring_that_starts_again_is_used_again");
    }
    let first = GnomeKeyring::start();
    let keystore = OsKeystore::open("parties-store-test").expect("the keyring");
    keystore.put("kept", b"before").expect("put");
    drop(first);
    // Without a service there is an error, which passes.
    let nothing_runs = keystore.get("kept");
    assert!(
        matches!(nothing_runs, Err(KeystoreError::NoService(_))),
        "{nothing_runs:?}"
    );
    let read = |entry: &str| keystore.get(entry).map(|found| found.map(|it| it.to_vec()));
    let second = Some(GnomeKeyring::start());
    assert_eq!(read("kept"), Ok(Some(b"before".to_vec())));

    // Nothing was asked for in between: the session is the one of a service
    // that is gone. Each kind of call finds that out by itself.
    let mut runs = second;
    let mut again = || {
        runs = None;
        runs = Some(GnomeKeyring::start());
    };
    again();
    keystore.put("new", b"after").expect("put");
    again();
    assert_eq!(read("new"), Ok(Some(b"after".to_vec())));
    again();
    keystore.put("kept", b"replaced").expect("put");
    again();
    keystore.remove("new").expect("removed");
    again();
    assert_eq!(read("new"), Ok(None));
    assert_eq!(read("kept"), Ok(Some(b"replaced".to_vec())));
}
