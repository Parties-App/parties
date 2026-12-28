//! A key whose answers a test holds back.

use std::collections::VecDeque;
use std::sync::{Arc, Condvar, Mutex};

use parties_ui::live::authenticator::{
    Answer, AskCredential, Authenticator, AuthenticatorError, FakeAuthenticator, KeyTalk, Made,
    NewCredential,
};
use parties_ui::model::KeyStep;

use super::{POLL, STEP};

/// A key that answers when the test says so and hears of no cancel: its
/// answer was on the way as the user pressed it.
#[derive(Clone)]
pub struct DeafKey {
    pub credentials: FakeAuthenticator,
    /// Whether the window says the steps, or a dialog of the system.
    asks_in_window: bool,
    state: Arc<(Mutex<Deaf>, Condvar)>,
}

#[derive(Default)]
struct Deaf {
    calls: usize,
    answers: VecDeque<Result<(), AuthenticatorError>>,
}

impl DeafKey {
    /// The key with these credentials.
    pub fn new(credentials: FakeAuthenticator, asks_in_window: bool) -> Self {
        Self {
            credentials,
            asks_in_window,
            state: Arc::default(),
        }
    }

    /// The key answers the call that is waiting, or the next one.
    pub fn answers(&self, answer: Result<(), AuthenticatorError>) {
        self.state
            .0
            .lock()
            .expect("the key")
            .answers
            .push_back(answer);
        self.state.1.notify_all();
    }

    /// Waits until `calls` calls were made.
    pub async fn called(&self, calls: usize) {
        let deadline = tokio::time::Instant::now() + STEP;
        while self.state.0.lock().expect("the key").calls < calls {
            assert!(tokio::time::Instant::now() < deadline, "no call {calls}");
            tokio::time::sleep(POLL).await;
        }
    }

    fn call<T>(
        &self,
        talk: &KeyTalk,
        answer: impl FnOnce() -> Result<T, AuthenticatorError>,
    ) -> Result<T, AuthenticatorError> {
        if self.asks_in_window {
            talk.tell(KeyStep::Touch { second: false })?;
        }
        let (state, changed) = &*self.state;
        let mut deaf = state.lock().expect("the key");
        deaf.calls += 1;
        let (mut deaf, _) = changed
            .wait_timeout_while(deaf, STEP, |deaf| deaf.answers.is_empty())
            .expect("the key");
        let said = deaf.answers.pop_front().expect("the test answers in time");
        drop(deaf);
        said?;
        answer()
    }
}

impl Authenticator for DeafKey {
    fn make(&self, request: &NewCredential, talk: &KeyTalk) -> Result<Made, AuthenticatorError> {
        self.call(talk, || self.credentials.make(request, talk))
    }

    fn ask(&self, request: &AskCredential, talk: &KeyTalk) -> Result<Answer, AuthenticatorError> {
        self.call(talk, || self.credentials.ask(request, talk))
    }

    fn cancel(&self) {}

    fn asks_in_window(&self) -> bool {
        self.asks_in_window
    }
}
