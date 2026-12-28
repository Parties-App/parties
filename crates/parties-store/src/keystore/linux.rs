//! The credential store of a Linux desktop: the Secret Service, which GNOME
//! Keyring and KDE Wallet offer over D-Bus.
//!
//! The service is a program of its own. It may end and start again while the
//! client runs, and a locked one asks the user for a password in a window of
//! its own. So:
//!
//! - **One thread** makes all calls, whoever asks, in a runtime of its own:
//!   the client calls the keystore from the threads of another runtime, and
//!   a runtime cannot be waited for in those.
//! - **A session that is gone** (`service::Session`) is opened again, and
//!   the call made once more ([`at_most_twice`]). What the user answered is
//!   an answer: nobody is asked twice.
//! - **A question to the user** has no limit in time, since they may be
//!   typing. The wait ends when the service does, and when the client does
//!   ([`stop_asking_the_user`]).
//! - **An end that is near** is no reason to refuse a call: a keyring that
//!   is unlocked answers at once. But it has only [`LAST_LIMIT`] for that,
//!   so that the client does not wait for one that is stuck.
//! - **A call that was given up** is a future that was dropped: it sends
//!   nothing more, so a secret that was put in vain is not sent after one
//!   that was put later. A request the service already has it may still
//!   carry out. Whoever asked is told which it is: with [`is_unknown`] it
//!   may have been done, with [`is_ending`] it was not. If another program
//!   made several items of one name, a removal says that of the item it had
//!   come to: those before it are gone.
//!
//! The crate of the keyring project for this service is not used: it hides
//! its connection and waits for the user without a way out.

use std::sync::LazyLock;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::watch;
use zeroize::Zeroizing;

use super::KeystoreError;

mod question;
mod service;

use service::Session;

/// How long opening a session may take. The bus starts the service for that
/// if it does not run yet; nobody is asked for a password.
const OPEN_LIMIT: Duration = Duration::from_secs(30);

/// How long a call may still take when the client is ending. The first that
/// takes longer is the last one: after it the keystore answers nothing, so a
/// service that is stuck holds the client up once.
const LAST_LIMIT: Duration = Duration::from_secs(2);

/// Whether the client is ending ([`stop_asking_the_user`]).
static ENDING: LazyLock<watch::Sender<bool>> = LazyLock::new(|| watch::Sender::new(false));

/// The client is ending: every keystore of this process stops waiting for
/// the user, now and from now on. A call that needs their password fails
/// with [`KeystoreError::NoAccess`], and no new question is shown; one that
/// is open stays on the screen. All other calls go on, in a keyring that
/// answers within two seconds. In that time a keyring that wants a new item
/// confirmed can still show its question: the library asks that one by
/// itself.
///
/// Without this a client whose window is gone would wait for as long as a
/// question of the keyring stands on the screen.
pub fn stop_asking_the_user() {
    ENDING.send_replace(true);
}

/// Ends when the client does.
async fn ending() {
    // The sender is never dropped, so this is no error.
    let _ = ENDING.subscribe().wait_for(|ending| *ending).await;
}

/// Ends `limit` after the client began to end, or after this call if that
/// was before.
async fn after_the_end(limit: Duration) {
    ending().await;
    tokio::time::sleep(limit).await;
}

fn has_ended() -> bool {
    *ENDING.borrow()
}

/// The call was not carried out, because the client is ending.
fn is_ending() -> KeystoreError {
    KeystoreError::NoAccess("the client is ending".to_owned())
}

/// The client ended before the service said what became of the call.
fn is_unknown() -> KeystoreError {
    KeystoreError::Platform(
        "the client ended before the keyring answered, which may have done it".to_owned(),
    )
}

/// What the keystore is asked for, about one entry.
struct Request {
    entry: String,
    what: What,
}

enum What {
    /// The secret as text ([`to_text`]).
    Put(Zeroizing<String>),
    Get,
    Remove,
}

/// What [`What::Get`] found, as it is stored; nothing for the others.
type Answer = Result<Option<Zeroizing<Vec<u8>>>, KeystoreError>;

pub(super) struct Inner {
    /// Whoever asks waits for the answer, so no more wait here than threads
    /// ask.
    requests: UnboundedSender<(Request, mpsc::Sender<Answer>)>,
}

impl Inner {
    pub(super) fn open(service: &str) -> Result<Self, KeystoreError> {
        let service = service.to_owned();
        let (requests, received) = unbounded_channel();
        let (opened, outcome) = mpsc::channel();
        thread::Builder::new()
            .name("parties-keystore".to_owned())
            .spawn(move || serve(&service, &opened, received))
            .map_err(|error| KeystoreError::Platform(error.to_string()))?;
        outcome.recv().map_err(|_| ended())??;
        Ok(Self { requests })
    }

    pub(super) fn put(&self, entry: &str, secret: &[u8]) -> Result<(), KeystoreError> {
        self.ask(entry, What::Put(to_text(secret))).map(drop)
    }

    pub(super) fn get(&self, entry: &str) -> Result<Option<Zeroizing<Vec<u8>>>, KeystoreError> {
        self.ask(entry, What::Get)?
            .map(|text| from_text(&text).ok_or(KeystoreError::Unreadable))
            .transpose()
    }

    pub(super) fn remove(&self, entry: &str) -> Result<(), KeystoreError> {
        self.ask(entry, What::Remove).map(drop)
    }

    fn ask(&self, entry: &str, what: What) -> Answer {
        let request = Request {
            entry: entry.to_owned(),
            what,
        };
        let (done, answer) = mpsc::channel();
        self.requests.send((request, done)).map_err(|_| ended())?;
        answer.recv().map_err(|_| ended())?
    }
}

/// The thread of a keystore panicked.
fn ended() -> KeystoreError {
    KeystoreError::Platform("the thread of the keystore ended".to_owned())
}

/// The thread of a keystore: opens a session, says how that went, and
/// answers one request after the other until the keystore is dropped.
fn serve(
    service: &str,
    opened: &mpsc::Sender<Result<(), KeystoreError>>,
    mut requests: UnboundedReceiver<(Request, mpsc::Sender<Answer>)>,
) {
    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(runtime) => runtime,
        Err(error) => {
            let _ = opened.send(Err(KeystoreError::Platform(error.to_string())));
            return;
        }
    };
    let open = async || within(OPEN_LIMIT, Session::open(service)).await;
    runtime.block_on(async {
        let mut session = match open().await {
            Ok(session) => Some(session),
            Err(error) => {
                let _ = opened.send(Err(error));
                return;
            }
        };
        let _ = opened.send(Ok(()));
        let mut is_stuck = false;
        while let Some((request, done)) = requests.recv().await {
            if is_stuck {
                let _ = done.send(Err(is_ending()));
                continue;
            }
            let call = at_most_twice(&mut session, &open, async |session: &Session| {
                session.answer(&request).await
            });
            let answer = tokio::select! {
                biased;
                answer = call => answer,
                () = after_the_end(LAST_LIMIT) => {
                    // Closes the connection too.
                    session = None;
                    is_stuck = true;
                    Err(is_unknown())
                }
            };
            let _ = done.send(answer);
        }
    });
}

/// Waits for `opening`, which says why it failed, for `limit` at most.
async fn within<S>(
    limit: Duration,
    opening: impl Future<Output = Result<S, String>>,
) -> Result<S, KeystoreError> {
    tokio::time::timeout(limit, opening)
        .await
        .unwrap_or_else(|_| {
            Err(format!(
                "it did not answer in {} seconds",
                limit.as_secs_f32()
            ))
        })
        .map_err(KeystoreError::NoService)
}

/// Why a session did not do what was asked.
enum Failure {
    /// The session is gone, or the service it was with. In a new one the
    /// same call may work.
    Gone(KeystoreError),
    /// Another try would end the same way, or ask the user again.
    Final(KeystoreError),
}

/// Calls `act` with `session`; if that is gone, once more with a new one.
///
/// To make a call twice is safe: each writes the whole secret, or removes
/// what is there. The old session closes before the new one is opened.
async fn at_most_twice<S, T>(
    session: &mut Option<S>,
    open: impl AsyncFn() -> Result<S, KeystoreError>,
    act: impl AsyncFn(&S) -> Result<T, Failure>,
) -> Result<T, KeystoreError> {
    if let Some(open) = session {
        match act(open).await {
            Ok(done) => return Ok(done),
            Err(Failure::Final(error)) => return Err(error),
            Err(Failure::Gone(_)) => {}
        }
    }
    *session = None;
    let new = session.insert(open().await?);
    act(new).await.map_err(|failure| match failure {
        Failure::Gone(error) | Failure::Final(error) => error,
    })
}

/// The bytes of a secret as lower-case hexadecimal digits: KDE Wallet is
/// said to keep text only.
fn to_text(secret: &[u8]) -> Zeroizing<String> {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    // Never grows, so that no copy of a part of it is left behind.
    let mut text = Zeroizing::new(String::with_capacity(secret.len() * 2));
    for byte in secret {
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 0xf)]));
    }
    text
}

/// The bytes [`to_text`] made a text of; `None` for any other text.
fn from_text(text: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
    let digit = |byte: u8| match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    };
    if text.is_empty() || !text.len().is_multiple_of(2) {
        return None;
    }
    let mut secret = Zeroizing::new(Vec::with_capacity(text.len() / 2));
    for pair in text.chunks_exact(2) {
        secret.push(digit(pair[0])? << 4 | digit(pair[1])?);
    }
    Some(secret)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::future::pending;
    use std::time::Instant;

    use super::*;

    fn wait<T>(what: impl Future<Output = T>) -> T {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime")
            .block_on(what)
    }

    fn error(why: &str) -> KeystoreError {
        KeystoreError::Platform(why.to_owned())
    }

    #[test]
    fn every_byte_reads_back_from_text_and_nothing_else_does() {
        let secret: Vec<u8> = (0..=255).collect();
        let text = to_text(&secret);
        assert!(text.starts_with("000102") && text.ends_with("fdfeff"));
        assert_eq!(text.len(), 512);
        assert_eq!(from_text(text.as_bytes()).unwrap().as_slice(), secret);
        for other in ["", "0", "000", "0G", "FF", "zz", "0x00", "\u{e4}"] {
            assert_eq!(from_text(other.as_bytes()), None, "{other:?}");
        }
    }

    /// Calls with the session 1 and has 2, 3 and so on opened. `act` says
    /// what becomes of a call with each. Gives the outcome, the sessions that
    /// were called and the one that is left.
    fn called(
        act: impl Fn(u32) -> Result<(), Failure>,
        opens: bool,
    ) -> (Result<(), KeystoreError>, Vec<u32>, Option<u32>) {
        let mut session = Some(1);
        let opened = Cell::new(1);
        let calls = std::cell::RefCell::new(Vec::new());
        let outcome = wait(at_most_twice(
            &mut session,
            async || {
                opened.set(opened.get() + 1);
                opens
                    .then(|| opened.get())
                    .ok_or_else(|| error("not opened"))
            },
            async |session: &u32| {
                calls.borrow_mut().push(*session);
                act(*session)
            },
        ));
        (outcome, calls.into_inner(), session)
    }

    #[test]
    fn a_session_that_is_gone_is_opened_again_once() {
        let gone = || Err(Failure::Gone(error("gone")));
        let first_gone = |session| if session == 1 { gone() } else { Ok(()) };
        assert_eq!(called(|_| Ok(()), true), (Ok(()), vec![1], Some(1)));
        assert_eq!(called(first_gone, true), (Ok(()), vec![1, 2], Some(2)));
        let both_gone = called(|_| gone(), true);
        assert_eq!(both_gone, (Err(error("gone")), vec![1, 2], Some(2)));
        // Nothing opens: the next call tries again.
        let unopened = called(|_| gone(), false);
        assert_eq!(unopened, (Err(error("not opened")), vec![1], None));
    }

    #[test]
    fn what_the_user_answered_is_not_asked_again() {
        let dismissed = |_| Err(Failure::Final(error("dismissed")));
        assert_eq!(
            called(dismissed, true),
            (Err(error("dismissed")), vec![1], Some(1))
        );
    }

    #[test]
    fn an_opening_that_fails_or_never_ends_says_that_no_keystore_runs() {
        let started = Instant::now();
        let limit = Duration::from_millis(50);
        let never = wait(within(limit, pending::<Result<(), String>>()));
        assert!(matches!(never, Err(KeystoreError::NoService(_))));
        assert!(started.elapsed() < Duration::from_secs(10));
        let fails = wait(within(limit, async { Err::<(), _>("why".to_owned()) }));
        assert_eq!(fails, Err(KeystoreError::NoService("why".to_owned())));
    }

    #[test]
    fn a_thread_that_is_gone_is_an_error_for_whoever_asks() {
        let (requests, _) = unbounded_channel();
        let keystore = Inner { requests };
        assert_eq!(keystore.get("an-entry"), Err(ended()));
        assert_eq!(keystore.put("an-entry", b"x"), Err(ended()));
    }
}
