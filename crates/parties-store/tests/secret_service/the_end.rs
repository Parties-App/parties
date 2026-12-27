//! What becomes of the calls of a client that is ending: before it was said
//! ([`stop_asking_the_user`]), while they wait, and after it. Each test runs
//! in a process of its own, because it is said once.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use parties_store::{Keystore as _, KeystoreError, OsKeystore, stop_asking_the_user};
use secret_service::EncryptionType;
use secret_service::blocking::SecretService;

use crate::gnome_keyring::GnomeKeyring;
use crate::questions::{AT_ONCE, asked_until, no_access};
use crate::second_process::{SECOND_PROCESS, on_a_bus_of_its_own, on_a_bus_told};
use crate::stand_in::StandIn;

/// The service name of the entries. Each test has a keyring to itself.
const SERVICE: &str = "parties-store-test";

/// How long a call may take that a stuck keyring holds up.
const HELD_UP: Duration = Duration::from_secs(4);

/// One kind of call. All but one are about the entry "kept", which is there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Call {
    Get,
    PutNew,
    Replace,
    Remove,
}

impl Call {
    pub const ALL: [Self; 4] = [Self::Get, Self::PutNew, Self::Replace, Self::Remove];

    /// In the second process of the test called `name` the call it is for.
    /// In the first it runs a second one for each, and gives none.
    pub fn told(name: &str) -> Option<Self> {
        if let Ok(told) = std::env::var(SECOND_PROCESS) {
            let call = Self::ALL.into_iter().find(|it| format!("{it:?}") == told);
            return Some(call.expect("a call"));
        }
        for call in Self::ALL {
            println!("{call:?}");
            on_a_bus_told(name, &format!("{call:?}"));
        }
        None
    }

    pub fn make(self, keystore: &OsKeystore) -> Result<(), KeystoreError> {
        match self {
            Self::Get => keystore.get("kept").map(|found| {
                assert_eq!(found.expect("there").as_slice(), b"before");
            }),
            Self::PutNew => keystore.put("new", b"after"),
            Self::Replace => keystore.put("kept", b"after"),
            Self::Remove => keystore.remove("kept"),
        }
    }

    /// What is in "kept" and "new" once the call was carried out.
    fn leaves(self) -> [Option<&'static [u8]>; 2] {
        match self {
            Self::Get => UNTOUCHED,
            Self::PutNew => [Some(b"before"), Some(b"after")],
            Self::Replace => [Some(b"after"), None],
            Self::Remove => [None, None],
        }
    }
}

const UNTOUCHED: [Option<&[u8]>; 2] = [Some(b"before"), None];

/// A keystore over `_keyring` with the entry "kept".
fn with_an_entry(_keyring: &GnomeKeyring) -> OsKeystore {
    let keystore = OsKeystore::open(SERVICE).expect("the keyring");
    keystore.put("kept", b"before").expect("put");
    keystore
}

/// Checks what is in "kept" and "new" by way of another connection.
fn assert_holds(expected: [Option<&[u8]>; 2]) {
    let keyring = SecretService::connect(EncryptionType::Dh).expect("the keyring");
    for (entry, expected) in ["kept", "new"].into_iter().zip(expected) {
        let names = HashMap::from([("service", SERVICE), ("username", entry)]);
        let found = keyring.search_items(names).expect("searched");
        assert!(found.locked.is_empty(), "{entry}");
        let secrets: Vec<Vec<u8>> = found
            .unlocked
            .iter()
            .map(|item| item.get_secret().expect("read"))
            .collect();
        let expected: Vec<Vec<u8>> = expected
            .iter()
            .map(|secret| {
                let digits = secret.iter().map(|byte| format!("{byte:02x}"));
                digits.collect::<String>().into_bytes()
            })
            .collect();
        assert_eq!(secrets, expected, "{entry}");
    }
}

fn timed(
    call: impl FnOnce() -> Result<(), KeystoreError>,
) -> (Result<(), KeystoreError>, Duration) {
    let started = Instant::now();
    let outcome = call();
    (outcome, started.elapsed())
}

#[test]
#[ignore = "needs dbus-run-session and GNOME Keyring, which it starts and kills"]
fn after_the_end_every_call_goes_on_in_an_unlocked_keyring() {
    let name = "the_end::after_the_end_every_call_goes_on_in_an_unlocked_keyring";
    let Some(call) = Call::told(name) else {
        return;
    };
    let keyring = GnomeKeyring::start();
    let keystore = with_an_entry(&keyring);
    stop_asking_the_user();
    let (outcome, took) = timed(|| call.make(&keystore));
    assert_eq!(outcome, Ok(()));
    assert!(took < AT_ONCE, "{took:?}");
    assert_holds(call.leaves());
}

#[test]
#[ignore = "needs dbus-run-session and GNOME Keyring, which it starts and kills"]
fn after_the_end_a_keyring_that_started_again_is_used_again() {
    let name = "the_end::after_the_end_a_keyring_that_started_again_is_used_again";
    let Some(call) = Call::told(name) else {
        return;
    };
    let first = GnomeKeyring::start();
    let keystore = with_an_entry(&first);
    drop(first);
    let _second = GnomeKeyring::start();
    stop_asking_the_user();
    assert_eq!(call.make(&keystore), Ok(()));
    assert_holds(call.leaves());
}

#[test]
#[ignore = "needs dbus-run-session and GNOME Keyring, which it starts and kills"]
fn after_the_end_a_locked_keyring_refuses_and_is_left_as_it_was() {
    if std::env::var_os(SECOND_PROCESS).is_none() {
        return on_a_bus_of_its_own(
            "the_end::after_the_end_a_locked_keyring_refuses_and_is_left_as_it_was",
        );
    }
    let keyring = GnomeKeyring::start();
    let keystore = with_an_entry(&keyring);
    let other = SecretService::connect(EncryptionType::Dh).expect("the same keyring");
    let default = other.get_default_collection().expect("the default one");
    default.lock().expect("locked");
    stop_asking_the_user();
    for call in Call::ALL {
        let (outcome, took) = timed(|| call.make(&keystore));
        assert_eq!(outcome, Err(no_access("the client is ending")), "{call:?}");
        assert!(took < AT_ONCE, "{call:?}: {took:?}");
    }
    // It is unlocked when it starts.
    drop(keyring);
    let _unlocked = GnomeKeyring::start();
    assert_holds(UNTOUCHED);
}

#[test]
#[ignore = "needs dbus-run-session, for a session bus of its own"]
fn after_the_end_no_question_is_shown() {
    if std::env::var_os(SECOND_PROCESS).is_none() {
        return on_a_bus_of_its_own("the_end::after_the_end_no_question_is_shown");
    }
    let keyring = StandIn::start();
    let keystore = OsKeystore::open(SERVICE).expect("the stand-in");
    stop_asking_the_user();
    let refused = Err(no_access("the client is ending"));
    for call in Call::ALL {
        assert_eq!(call.make(&keystore), refused, "{call:?}");
    }
    assert_eq!((keyring.questions(), keyring.writes()), (0, 0));
    // Unlocked, it asks about removals only.
    keyring.unlock();
    assert_eq!(Call::PutNew.make(&keystore), Ok(()));
    assert_eq!(Call::Replace.make(&keystore), Ok(()));
    assert_eq!(Call::Remove.make(&keystore), refused);
    assert_eq!((keyring.questions(), keyring.writes()), (0, 2));
    assert_eq!(keyring.removals(), 0);
}

#[test]
#[ignore = "needs dbus-run-session and GNOME Keyring, which it starts and kills"]
fn after_the_end_a_keyring_that_is_gone_is_an_error_at_once() {
    if std::env::var_os(SECOND_PROCESS).is_none() {
        return on_a_bus_of_its_own(
            "the_end::after_the_end_a_keyring_that_is_gone_is_an_error_at_once",
        );
    }
    let keyring = GnomeKeyring::start();
    let keystore = with_an_entry(&keyring);
    drop(keyring);
    stop_asking_the_user();
    for call in Call::ALL {
        let (outcome, took) = timed(|| call.make(&keystore));
        assert!(
            matches!(outcome, Err(KeystoreError::NoService(_))),
            "{call:?}: {outcome:?}"
        );
        assert!(took < AT_ONCE, "{call:?}: {took:?}");
    }
}

/// Makes `call` in a keyring that is frozen, says that the client is ending,
/// and does `then` a little later. Gives the outcome, and how long it took
/// from the end on.
fn frozen_at_the_end(
    call: Call,
    keystore: &OsKeystore,
    keyring: &GnomeKeyring,
    then: impl FnOnce(),
) -> (Result<(), KeystoreError>, Duration) {
    const A_LITTLE: Duration = Duration::from_millis(200);
    keyring.freeze();
    std::thread::scope(|scope| {
        let called = scope.spawn(|| call.make(keystore));
        std::thread::sleep(A_LITTLE);
        assert!(!called.is_finished(), "nothing answers");
        let ended = Instant::now();
        stop_asking_the_user();
        std::thread::sleep(A_LITTLE);
        then();
        let outcome = called.join().expect("no panic");
        (outcome, ended.elapsed())
    })
}

#[test]
#[ignore = "needs dbus-run-session and GNOME Keyring, which it starts and kills"]
fn a_call_under_way_at_the_end_is_waited_for() {
    let Some(call) = Call::told("the_end::a_call_under_way_at_the_end_is_waited_for") else {
        return;
    };
    let keyring = GnomeKeyring::start();
    let keystore = with_an_entry(&keyring);
    let (outcome, _) = frozen_at_the_end(call, &keystore, &keyring, || keyring.go_on());
    assert_eq!(outcome, Ok(()));
    assert_holds(call.leaves());
}

#[test]
#[ignore = "needs dbus-run-session and GNOME Keyring, which it starts and kills"]
fn a_stuck_keyring_holds_the_end_up_once_and_not_for_long() {
    let name = "the_end::a_stuck_keyring_holds_the_end_up_once_and_not_for_long";
    let Some(call) = Call::told(name) else {
        return;
    };
    let keyring = GnomeKeyring::start();
    let keystore = with_an_entry(&keyring);
    let (outcome, took) = frozen_at_the_end(call, &keystore, &keyring, || {});
    println!("answered in {took:?}");
    // Not that it was not done: nobody knows.
    assert!(
        matches!(&outcome, Err(KeystoreError::Platform(why)) if why.contains("may have done it")),
        "{outcome:?}"
    );
    assert!(took < HELD_UP, "{took:?}");
    let (next, took) = timed(|| call.make(&keystore));
    assert_eq!(next, Err(no_access("the client is ending")));
    assert!(took < AT_ONCE, "{took:?}");

    // What was not sent by then is not sent later.
    keyring.go_on();
    std::thread::sleep(Duration::from_millis(500));
    assert_holds(UNTOUCHED);
}

#[test]
#[ignore = "needs dbus-run-session and GNOME Keyring, which it starts and kills"]
fn a_keyring_that_dies_at_the_end_is_an_error_at_once() {
    let Some(call) = Call::told("the_end::a_keyring_that_dies_at_the_end_is_an_error_at_once")
    else {
        return;
    };
    let keyring = GnomeKeyring::start();
    let keystore = with_an_entry(&keyring);
    let (outcome, took) = frozen_at_the_end(call, &keystore, &keyring, || keyring.kill());
    println!("answered in {took:?}");
    assert!(
        matches!(outcome, Err(KeystoreError::NoService(_))),
        "{outcome:?}"
    );
    assert!(took < AT_ONCE, "{took:?}");
}

#[test]
#[ignore = "needs dbus-run-session, for a session bus of its own"]
fn an_open_question_is_left_at_the_end() {
    let Some(call) = Call::told("the_end::an_open_question_is_left_at_the_end") else {
        return;
    };
    let keyring = StandIn::start();
    let keystore = OsKeystore::open(SERVICE).expect("the stand-in");
    let make = || call.make(&keystore);
    let (error, took) = asked_until(&keyring, make, stop_asking_the_user);
    println!("answered in {took:?}");
    assert_eq!(error, no_access("the client is ending"));
    assert!(took < AT_ONCE, "{took:?}");
    assert_eq!((keyring.questions(), keyring.taken_back()), (1, 0));

    // An answer that comes later unlocks the keyring, and the call is not
    // made up for.
    keyring.unlock();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!((keyring.writes(), keyring.removals()), (0, 0));
}

#[test]
#[ignore = "needs dbus-run-session, for a session bus of its own"]
fn a_removal_that_may_still_be_confirmed_is_not_called_undone() {
    if std::env::var_os(SECOND_PROCESS).is_none() {
        return on_a_bus_of_its_own(
            "the_end::a_removal_that_may_still_be_confirmed_is_not_called_undone",
        );
    }
    let keyring = StandIn::start();
    keyring.unlock();
    let keystore = OsKeystore::open(SERVICE).expect("the stand-in");
    let remove = || Call::Remove.make(&keystore);
    let (error, took) = asked_until(&keyring, remove, stop_asking_the_user);
    assert!(
        matches!(&error, KeystoreError::Platform(why) if why.contains("may have done it")),
        "{error:?}"
    );
    assert!(took < AT_ONCE, "{took:?}");
    keyring.confirm();
    assert_eq!(keyring.removals(), 1);
}
