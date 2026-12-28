//! What a server of notifications gets, over a connection of its own to each
//! test. The one test that needs a bus brings that too.

use std::cell::{Cell, RefCell};
use std::time::Instant;

use futures_util::StreamExt as _;
use zbus::connection::Builder;
use zbus::{MessageStream, OwnedVariant};

use super::super::tests::{both_ends, on_a_bus};
use super::*;

/// A limit no test waits for.
const LONG: Duration = Duration::from_secs(30);

/// One notification as it comes over the bus.
type Sent = (
    String,
    u32,
    String,
    String,
    String,
    Vec<String>,
    HashMap<String, OwnedVariant>,
    i32,
);

/// The error of a server of notifications that shows none.
const REFUSED: &str = "org.example.Refused";

/// How a server answers `Notify`.
#[derive(Clone, Copy, PartialEq)]
enum Answers {
    Well,
    /// With the error of this name.
    WithAnError(&'static str),
    Never,
}

fn told(title: &str, body: &str) -> Notification {
    Notification {
        title: title.to_owned(),
        body: body.to_owned(),
    }
}

/// Plays the server on `bus`: says that it can do `capabilities`, and hands
/// each notification to `got`.
async fn serve_as(bus: Connection, capabilities: &[&str], answers: Answers, got: impl Fn(Sent)) {
    let mut calls = MessageStream::from(&bus);
    while let Some(Ok(message)) = calls.next().await {
        let call = message.header();
        match call.member().expect("a call").as_str() {
            "GetCapabilities" => bus.reply(&call, &capabilities).await.expect("sent"),
            "Notify" => {
                got(message
                    .body()
                    .deserialize()
                    .expect("as the interface has it"));
                match answers {
                    Answers::Well => bus.reply(&call, &1_u32).await.expect("sent"),
                    Answers::WithAnError(name) => bus
                        .reply_error(&call, name, &"it said Mila")
                        .await
                        .expect("sent"),
                    Answers::Never => {}
                }
            }
            other => panic!("{other} was called"),
        }
    }
}

/// Shows `notification` at a server, and gives what that got, and what came
/// of it within `limit`.
fn shown(
    notification: &Notification,
    capabilities: &[&str],
    answers: Answers,
    limit: Duration,
) -> (Vec<Sent>, Result<(), ServiceError>) {
    let got = RefCell::new(Vec::new());
    let outcome = wait_for(async {
        let (client, server) = both_ends().await;
        tokio::select! {
            outcome = within(limit, show(&client, notification)) => outcome,
            () = serve_as(server, capabilities, answers, |sent| got.borrow_mut().push(sent)) => {
                panic!("the server ended")
            }
        }
    });
    (got.into_inner(), outcome.expect("a runtime"))
}

const HOSTILE: &str = "<a href=\"x\">Mila</a> & <img src='y'/>\njoined\r\u{2028}&lt;Lobby\0";

/// [`HOSTILE`] for a server that reads markup.
const HOSTILE_ESCAPED: &str =
    "&lt;a href=\"x\"&gt;Mila&lt;/a&gt; &amp; &lt;img src='y'/&gt; joined  &amp;lt;Lobby ";

#[test]
fn a_server_that_reads_markup_gets_text() {
    for (capabilities, body) in [
        (&["actions", "body", "body-markup"][..], HOSTILE_ESCAPED),
        // One that reads none would show the escapes.
        (
            &["body"][..],
            "<a href=\"x\">Mila</a> & <img src='y'/> joined  &lt;Lobby ",
        ),
    ] {
        let notification = told("<b>Night & \nshift</b>", HOSTILE);
        let (got, outcome) = shown(&notification, capabilities, Answers::Well, LONG);
        assert_eq!(outcome, Ok(()));
        let [(app, replaces, icon, title, text, buttons, hints, expires)] = &got[..] else {
            panic!("one notification: {got:?}");
        };
        assert_eq!(
            (&**app, *replaces, &**icon, *expires),
            ("Parties", 0, "", -1)
        );
        assert_eq!(title, "<b>Night &  shift</b>");
        assert_eq!(text, body);
        assert!(buttons.is_empty());
        // The client plays its own sounds.
        assert_eq!(
            hints.get("suppress-sound"),
            Some(&OwnedVariant::from(true)),
            "{hints:?}"
        );
        // And its icon goes along: 48 pixels wide and high, in RGBA.
        let picture = hints.get("image-data").expect("a picture");
        let (width, height, row, has_alpha, bits, channels, pixels) =
            <(i32, i32, i32, bool, i32, i32, Vec<u8>)>::try_from(picture.clone())
                .expect("as the interface has it");
        assert_eq!((width, height, row), (48, 48, 192));
        assert_eq!((has_alpha, bits, channels), (true, 8, 4));
        assert_eq!(pixels.len(), 48 * 48 * 4);
        assert_eq!(hints.len(), 2);
    }
}

#[test]
fn a_text_without_an_end_is_cut() {
    let endless = told("party", &"&".repeat(100_000));
    let (got, outcome) = shown(&endless, &["body-markup"], Answers::Well, LONG);
    assert_eq!(outcome, Ok(()));
    assert_eq!(got[0].4, "&amp;".repeat(MAX_CHARS));
}

#[test]
fn a_server_that_hangs_is_given_up_and_one_that_refuses_is_not_quoted() {
    let notification = told("Night shift", "Mila joined Lobby");
    let started = Instant::now();
    let limit = Duration::from_millis(100);
    let (got, outcome) = shown(&notification, &[], Answers::Never, limit);
    assert_eq!(got.len(), 1);
    assert_eq!(
        outcome,
        Err(ServiceError::failed("no answer in 0.1 seconds"))
    );
    assert!(started.elapsed() < Duration::from_secs(10));

    // The second name is one that D-Bus itself defines.
    for name in [REFUSED, "org.freedesktop.DBus.Error.InvalidArgs"] {
        let (_, outcome) = shown(&notification, &[], Answers::WithAnError(name), LONG);
        assert_eq!(outcome, Err(ServiceError::failed(name)));
    }
}

#[test]
fn the_connection_is_kept_until_a_notification_fails() {
    let (bodies, connections) = (RefCell::new(Vec::new()), Cell::new(0));
    wait_for(async {
        let (waiting, received) = channel(WAITING);
        for body in ["one", "two", "three", "four"] {
            waiting.try_send(told("", body)).expect("there is room");
        }
        drop(waiting);
        let mut servers = futures_util::stream::FuturesUnordered::new();
        let (made, mut new) = tokio::sync::mpsc::unbounded_channel();
        let connect = async || {
            connections.set(connections.get() + 1);
            // The first two are of a server that refuses everything.
            if connections.get() == 1 {
                return Err(zbus::Error::Failure("no bus".to_owned()));
            }
            let (client, server) = both_ends().await;
            made.send(server).expect("taken");
            Ok(client)
        };
        let serving = serve(received, connect, LONG);
        tokio::pin!(serving);
        loop {
            tokio::select! {
                () = &mut serving => break,
                Some(server) = new.recv() => servers.push(serve_as(
                    server,
                    &[],
                    if connections.get() == 2 { Answers::WithAnError(REFUSED) } else { Answers::Well },
                    |sent: Sent| bodies.borrow_mut().push(sent.4),
                )),
                Some(()) = servers.next() => {}
            }
        }
    })
    .expect("a runtime");
    // The first found no bus, the second was refused, the others share one.
    assert_eq!(bodies.into_inner(), ["two", "three", "four"]);
    assert_eq!(connections.get(), 3);
}

#[test]
fn a_notification_too_many_is_refused_at_once() {
    let (waiting, _received) = channel(WAITING);
    let notifier = DesktopNotifier { waiting };
    for number in 0..WAITING {
        assert_eq!(notifier.notify(&told("", "")), Ok(()), "{number}");
    }
    assert!(notifier.notify(&told("", "")).is_err());
}

#[test]
#[ignore = "needs dbus-run-session, for a session bus of its own"]
fn the_client_finds_the_server_on_the_bus_of_the_session() {
    let name = "os::linux::notifications::tests::\
                the_client_finds_the_server_on_the_bus_of_the_session";
    on_a_bus(name, || {
        let (got, bodies) = std::sync::mpsc::channel();
        let (runs, running) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            wait_for(async {
                let bus = Builder::session().name(NAME).build().await?;
                runs.send(()).expect("somebody waits");
                serve_as(bus, &[BODY_MARKUP], Answers::Well, |sent| {
                    got.send(sent.4).expect("somebody waits");
                })
                .await;
                zbus::Result::Ok(())
            })
        });
        running.recv_timeout(LONG).expect("the server runs");
        let notifier = DesktopNotifier::start().expect("a thread");
        notifier.notify(&told("", HOSTILE)).expect("there is room");
        assert_eq!(bodies.recv_timeout(LONG).as_deref(), Ok(HOSTILE_ESCAPED));
        assert_eq!(show_once(&told("", "two")), Ok(()));
        assert_eq!(bodies.recv_timeout(LONG).as_deref(), Ok("two"));
    });
}
