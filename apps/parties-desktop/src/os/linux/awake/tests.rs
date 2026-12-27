//! Who is asked for what, over connections of their own to each test, and
//! what happens when the client is killed, on a bus of its own.

use std::cell::RefCell;
use std::os::unix::net::UnixStream;
use std::process::{Command, Stdio};
use std::sync::mpsc::Sender;
use std::time::Instant;

use futures_util::StreamExt as _;
use zbus::MessageStream;
use zbus::connection::Builder;
use zbus::zvariant::{OwnedFd as Descriptor, OwnedValue};

use super::super::tests::{both_ends, on_a_bus};
use super::*;

/// A limit no test waits for.
const LONG: Duration = Duration::from_secs(30);

/// How the desktop answers one that asks.
#[derive(Clone, Copy, PartialEq)]
enum Answers {
    Yes,
    No,
    Never,
    /// It does not run.
    Absent,
}
use Answers::{Absent, Never, No, Yes};

/// Plays all of them on `bus`: `answers` are those of the portal, of the
/// screen saver, of the power manager and of logind, and `asked` gets who was asked for what, and of
/// logind the other end of what it gave.
async fn play(bus: Connection, answers: [Answers; 4], asked: impl Fn(&str, Option<UnixStream>)) {
    let mut calls = MessageStream::from(&bus);
    while let Some(Ok(message)) = calls.next().await {
        let call = message.header();
        let Some(interface) = call.interface() else {
            continue;
        };
        let body = message.body();
        let (what, answer) = match interface.as_str() {
            "org.freedesktop.portal.Inhibit" => {
                let (window, flags, options): (String, u32, HashMap<String, OwnedValue>) =
                    body.deserialize().expect("as the interface has it");
                assert_eq!(window, "");
                assert_eq!(
                    options.get("reason").map(|it| it.to_string()).as_deref(),
                    Some("\"In a voice room\"")
                );
                (format!("portal {flags}"), answers[0])
            }
            "org.freedesktop.ScreenSaver" => {
                let who: (String, String) = body.deserialize().expect("as the interface has it");
                assert_eq!(who, ("Parties".to_owned(), "In a voice room".to_owned()));
                ("screen saver".to_owned(), answers[1])
            }
            "org.freedesktop.PowerManagement.Inhibit" => {
                let who: (String, String) = body.deserialize().expect("as the interface has it");
                assert_eq!(who, ("Parties".to_owned(), "In a voice room".to_owned()));
                ("power manager".to_owned(), answers[2])
            }
            // Asked of the bus, which this plays where there is none.
            "org.freedesktop.DBus"
                if call.member().is_some_and(|member| member == "NameHasOwner") =>
            {
                let runs = answers[2] != Absent;
                bus.reply(&call, &runs).await.expect("sent");
                continue;
            }
            "org.freedesktop.login1.Manager" => {
                let (what, _, _, mode): (String, String, String, String) =
                    body.deserialize().expect("as the interface has it");
                (format!("logind {what} {mode}"), answers[3])
            }
            // What the bus itself says.
            _ => continue,
        };
        let mut other_end = None;
        if what.starts_with("logind") && answer == Yes {
            let (given, kept) = UnixStream::pair().expect("a pair");
            other_end = Some(kept);
            let given = Descriptor::from(std::os::fd::OwnedFd::from(given));
            bus.reply(&call, &given).await.expect("sent");
        }
        asked(&what, other_end);
        match (interface.as_str(), answer) {
            (_, Never | Absent) | ("org.freedesktop.login1.Manager", Yes) => {}
            (_, No) => bus
                .reply_error(&call, "org.example.Refused", &"no")
                .await
                .expect("sent"),
            ("org.freedesktop.portal.Inhibit", Yes) => {
                let handle = zbus::zvariant::ObjectPath::from_static_str_unchecked("/a/request");
                bus.reply(&call, &handle).await.expect("sent");
            }
            (_, Yes) => bus.reply(&call, &7_u32).await.expect("sent"),
        }
    }
}

/// Asks a desktop that `answers`, and gives whom it asked and what came of
/// it.
fn asked(
    screen: bool,
    answers: [Answers; 4],
    limit: Duration,
) -> (Vec<String>, Result<Held, ServiceError>) {
    let whom = RefCell::new(Vec::new());
    let outcome = wait_for(async {
        let (session, desktop) = both_ends().await;
        let (system, logind) = both_ends().await;
        let note = |what: &str, _: Option<UnixStream>| whom.borrow_mut().push(what.to_owned());
        tokio::select! {
            held = Held::ask(Ok(session), async || Ok(system), screen, limit) => held,
            () = play(desktop, answers, note) => panic!("the desktop ended"),
            () = play(logind, answers, note) => panic!("logind ended"),
        }
    });
    (whom.into_inner(), outcome.expect("a runtime"))
}

#[test]
fn a_call_asks_logind_unless_a_power_manager_says_yes_whatever_the_portal_says() {
    let (portal, power, logind) = ("portal 4", "power manager", "logind idle block");
    for (answers, whom, held) in [
        ([Yes, Yes, Yes, Yes], &[portal, power][..], true),
        ([No, Yes, Yes, Yes], &[portal, power], true),
        ([Yes, Yes, No, Yes], &[portal, power, logind], true),
        ([No, Yes, No, No], &[portal, power, logind], false),
        ([Yes, Yes, Absent, Yes], &[portal, logind], true),
        ([Yes, Yes, Absent, No], &[portal, logind], true),
        ([No, Yes, Absent, Yes], &[portal, logind], true),
        ([No, Yes, Absent, No], &[portal, logind], false),
    ] {
        let (asked, outcome) = asked(false, answers, LONG);
        assert_eq!(asked, whom);
        assert_eq!(outcome.is_ok(), held);
    }

    let hangs = [Yes, Yes, Never, Yes];
    let (asked, outcome) = asked(false, hangs, Duration::from_secs(1));
    assert_eq!(asked, [portal, power, logind]);
    assert!(outcome.expect("logind does it")._logind.is_some());
}

#[test]
fn a_stream_asks_for_the_screen_as_well() {
    let (portal, saver, power) = ("portal 12", "screen saver", "power manager");
    let all = [portal, saver, power, "logind idle block"];
    for (answers, session, descriptor) in [
        ([Yes, Yes, Yes, Yes], true, true),
        ([Yes, No, No, No], true, false),
        ([No, Yes, No, No], true, false),
        ([No, No, Yes, Yes], true, true),
        ([No, No, No, Yes], false, true),
    ] {
        let (asked, outcome) = asked(true, answers, LONG);
        assert_eq!(asked, all);
        let held = outcome.expect("somebody does it");
        assert_eq!(held._session.is_some(), session);
        assert_eq!(held._logind.is_some(), descriptor);
    }
}

#[test]
fn a_desktop_that_hangs_or_refuses_is_given_up_with_the_reasons() {
    let started = Instant::now();
    let (asked_one, outcome) = asked(true, [Never, No, Absent, Never], Duration::from_millis(100));
    assert_eq!(asked_one.len(), 3);
    let error = outcome.err().expect("nobody does it").to_string();
    assert_eq!(
        error,
        "portal: no answer in 0.1 seconds, screen saver: org.example.Refused, \
         power manager: not there, logind: no answer in 0.1 seconds"
    );
    assert!(started.elapsed() < Duration::from_secs(10));

    // Without a session bus logind is left.
    let outcome = wait_for(async {
        let (system, logind) = both_ends().await;
        let no_bus = Err(ServiceError::failed("no bus"));
        tokio::select! {
            held = Held::ask(no_bus, async || Ok(system), false, LONG) => held,
            () = play(logind, [No, No, No, Yes], |_, _| {}) => panic!("logind ended"),
        }
    });
    assert!(outcome.expect("a runtime").is_ok());
}

/// Set in the process that is killed, to what it asks for.
const TO_BE_KILLED: &str = "PARTIES_TEST_TO_BE_KILLED";

/// What the desktop of the test tells it.
enum Told {
    Asked(String),
    /// logind was asked, and this end is closed when the other is.
    Gave(UnixStream),
    /// A program left the bus.
    Left,
}

/// Plays the desktop on the bus of the session, with a portal that says yes or
/// refuses, and with a power manager or without. What it gives ends it.
fn desktop(portal: Answers, power_manager: Answers, told: &Sender<Told>) -> impl FnOnce() {
    let (runs, running) = std::sync::mpsc::channel();
    let (end, ends) = tokio::sync::oneshot::channel();
    let told = told.clone();
    let thread = std::thread::spawn(move || {
        wait_for(async {
            let bus = Builder::session()?
                .name("org.freedesktop.portal.Desktop")?
                .name("org.freedesktop.ScreenSaver")?
                .name("org.freedesktop.login1")?
                .build()
                .await?;
            if power_manager != Absent {
                bus.request_name("org.freedesktop.PowerManagement").await?;
            }
            let names = zbus::fdo::DBusProxy::new(&bus).await?;
            let mut changes = names.receive_name_owner_changed().await?;
            runs.send(()).expect("somebody waits");
            let leaving = async {
                while let Some(change) = changes.next().await {
                    let change = change.args()?;
                    if change.new_owner().is_none() && change.name().starts_with(':') {
                        let _ = told.send(Told::Left);
                    }
                }
                zbus::Result::Ok(())
            };
            let answers = [portal, No, power_manager, Yes];
            let playing = play(bus.clone(), answers, |what, end| {
                let _ = told.send(Told::Asked(what.to_owned()));
                if let Some(end) = end {
                    let _ = told.send(Told::Gave(end));
                }
            });
            tokio::select! {
                done = leaving => return done,
                () = playing => return Ok(()),
                _ = ends => {}
            }
            // The next desktop is not to find a power manager of this one.
            bus.release_name("org.freedesktop.PowerManagement").await?;
            Ok(())
        })
    });
    running.recv_timeout(LONG).expect("the desktop runs");
    move || {
        end.send(()).expect("it runs");
        let ended = thread.join().expect("no panic");
        ended.expect("a runtime").expect("no error");
    }
}

#[test]
#[ignore = "needs dbus-run-session, for a bus of its own"]
fn a_wish_ends_with_the_next_and_with_a_client_that_is_killed() {
    let name = "os::linux::awake::tests::\
                a_wish_ends_with_the_next_and_with_a_client_that_is_killed";
    on_a_bus(name, || {
        if std::env::var_os(TO_BE_KILLED).is_some() {
            let client = DesktopWakefulness::start().expect("a thread");
            client.stay(Awake::System).expect("taken");
            std::thread::sleep(LONG);
            return;
        }
        for (portal, power_manager) in [(Yes, Yes), (Yes, Absent), (No, Absent)] {
            let (tell, told) = std::sync::mpsc::channel();
            let end = desktop(portal, power_manager, &tell);
            let next = || told.recv_timeout(LONG).expect("the desktop is told");
            let asked = |what: &str| {
                assert!(
                    matches!(next(), Told::Asked(asked) if asked == what),
                    "{what}"
                );
            };
            let left = || assert!(matches!(next(), Told::Left));
            // Whom else a call asks, and whom a stream. Gives what logind
            // waits for the end of, if it was asked.
            let rest = |stream: bool| {
                if power_manager != Absent {
                    asked("power manager");
                    if !stream {
                        return None;
                    }
                }
                asked("logind idle block");
                let Told::Gave(end) = next() else {
                    panic!("a descriptor")
                };
                // The connection to logind was for asking alone, and so is
                // the other when all of the session refuse.
                left();
                if portal == No {
                    left();
                }
                Some(end)
            };
            let ended = |given: Option<UnixStream>| {
                if let Some(mut given) = given {
                    // What waits at the other end is its end.
                    given.set_read_timeout(Some(LONG)).expect("set");
                    let read = std::io::Read::read(&mut given, &mut [0]);
                    assert!(matches!(read, Ok(0)), "{read:?}");
                }
                if portal == Yes {
                    left();
                }
            };

            let client = DesktopWakefulness::start().expect("a thread");
            client.stay(Awake::System).expect("taken");
            asked("portal 4");
            let first = rest(false);
            client.stay(Awake::Screen).expect("taken");
            // The new one is asked for before the old one ends.
            asked("portal 12");
            asked("screen saver");
            let second = rest(true);
            ended(first);
            client.stay(Awake::No).expect("taken");
            ended(second);
            client.stay(Awake::System).expect("taken");
            asked("portal 4");
            let third = rest(false);
            drop(client);
            ended(third);

            let mut killed = Command::new(std::env::current_exe().expect("this program"))
                .args(["--exact", name, "--include-ignored"])
                .env(TO_BE_KILLED, "1")
                .stdout(Stdio::null())
                .spawn()
                .expect("started");
            asked("portal 4");
            let last = rest(false);
            killed.kill().expect("killed");
            ended(last);
            killed.wait().expect("waited for");
            break_off(&told);
            end();
        }
    });
}

/// Nothing more was said.
fn break_off(told: &std::sync::mpsc::Receiver<Told>) {
    assert!(told.recv_timeout(Duration::from_millis(300)).is_err());
}
