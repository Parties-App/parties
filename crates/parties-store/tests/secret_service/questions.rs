//! What becomes of a call whose question to the user is open.

use std::time::{Duration, Instant};

use parties_store::{Keystore as _, KeystoreError, OsKeystore};

use crate::second_process::{SECOND_PROCESS, on_a_bus_of_its_own};
use crate::stand_in::StandIn;
use crate::the_end::Call;

/// How soon a call has to end that nothing keeps.
pub const AT_ONCE: Duration = Duration::from_secs(1);

/// Makes `call`, which has a locked keyring put a question to the user, and
/// does `end` once the question is there. Gives why the call failed and how
/// long that took from then on.
pub fn asked_until(
    keyring: &StandIn,
    call: impl FnOnce() -> Result<(), KeystoreError> + Send,
    end: impl FnOnce(),
) -> (KeystoreError, Duration) {
    std::thread::scope(|scope| {
        let call = scope.spawn(call);
        keyring.until_asked();
        assert!(!call.is_finished(), "it waits for the user");
        let ended = Instant::now();
        end();
        while !call.is_finished() {
            if ended.elapsed() > 10 * AT_ONCE {
                // A panic would wait for the call as well.
                println!("the call never ended");
                std::process::exit(1);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        let outcome = call.join().expect("no panic");
        (outcome.expect_err("not unlocked"), ended.elapsed())
    })
}

pub fn no_access(why: &str) -> KeystoreError {
    KeystoreError::NoAccess(why.to_owned())
}

#[test]
#[ignore = "needs dbus-run-session, for a session bus of its own"]
fn a_question_is_put_to_the_user_once() {
    if std::env::var_os(SECOND_PROCESS).is_none() {
        return on_a_bus_of_its_own("questions::a_question_is_put_to_the_user_once");
    }
    let keyring = StandIn::start();
    let keystore = OsKeystore::open("parties-store-test").expect("the stand-in");
    let put = || keystore.put("an-entry", b"a secret");
    let (error, took) = asked_until(&keyring, put, || keyring.dismiss());
    assert_eq!(
        error,
        no_access("the question of the keyring was dismissed")
    );
    assert!(took < AT_ONCE, "{took:?}");
    assert_eq!((keyring.questions(), keyring.writes()), (1, 0));
}

#[test]
#[ignore = "needs dbus-run-session, for a session bus of its own"]
fn a_locked_keyring_is_unlocked_for_every_kind_of_call() {
    let name = "questions::a_locked_keyring_is_unlocked_for_every_kind_of_call";
    let Some(call) = Call::told(name) else {
        return;
    };
    let keyring = StandIn::start();
    let keystore = OsKeystore::open("parties-store-test").expect("the stand-in");
    std::thread::scope(|scope| {
        let called = scope.spawn(|| call.make(&keystore));
        keyring.until_asked();
        keyring.unlock();
        if call == Call::Remove {
            // The stand-in wants every removal confirmed.
            keyring.until_asked();
            assert_eq!(keyring.removals(), 0);
            keyring.confirm();
        }
        let outcome = called.join().expect("no panic");
        if call == Call::Get {
            // The stand-in was asked, and knows no secret to give.
            assert!(
                matches!(&outcome, Err(KeystoreError::Platform(why)) if why.contains("GetSecret")),
                "{outcome:?}"
            );
        } else {
            assert_eq!(outcome, Ok(()));
        }
    });
    assert_eq!(keyring.questions(), 1 + usize::from(call == Call::Remove));
    let writes = usize::from(matches!(call, Call::PutNew | Call::Replace));
    let removals = usize::from(call == Call::Remove);
    assert_eq!((keyring.writes(), keyring.removals()), (writes, removals));
}

#[test]
#[ignore = "needs dbus-run-session, for a session bus of its own"]
fn a_keyring_that_ends_while_it_asks_ends_the_call_for_good() {
    if std::env::var_os(SECOND_PROCESS).is_none() {
        return on_a_bus_of_its_own(
            "questions::a_keyring_that_ends_while_it_asks_ends_the_call_for_good",
        );
    }
    let keyring = StandIn::start();
    let keystore = OsKeystore::open("parties-store-test").expect("the stand-in");
    let old = || keystore.put("an-entry", b"the old secret");
    let (error, took) = asked_until(&keyring, old, || keyring.end());
    println!("answered in {took:?}");
    assert_eq!(
        error,
        no_access("the keyring ended before its question was answered")
    );
    assert!(took < AT_ONCE, "{took:?}");

    // The next keyring asks with a question of the same name. Its answer is
    // for the later call alone: the one that was given up writes nothing.
    let keyring = StandIn::start();
    std::thread::scope(|scope| {
        let new = scope.spawn(|| keystore.put("an-entry", b"the new secret"));
        keyring.until_asked();
        keyring.unlock();
        assert_eq!(new.join().expect("no panic"), Ok(()));
    });
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!((keyring.questions(), keyring.writes()), (1, 1));
}

#[test]
#[ignore = "needs dbus-run-session, for a session bus of its own"]
fn a_removal_whose_keyring_ends_before_the_answer_may_have_been_done() {
    if std::env::var_os(SECOND_PROCESS).is_none() {
        return on_a_bus_of_its_own(
            "questions::a_removal_whose_keyring_ends_before_the_answer_may_have_been_done",
        );
    }
    let keyring = StandIn::start();
    let keystore = OsKeystore::open("parties-store-test").expect("the stand-in");
    let remove = || keystore.remove("an-entry");
    let (error, took) = asked_until(&keyring, remove, || {
        keyring.unlock();
        // Whether the item is to go.
        keyring.until_asked();
        keyring.end();
    });
    assert!(
        matches!(&error, KeystoreError::Platform(why) if why.contains("whether the item was removed")),
        "{error:?}"
    );
    assert!(took < AT_ONCE, "{took:?}");
    assert_eq!((keyring.questions(), keyring.removals()), (2, 0));
}
