//! A client without its window against a real server in this process.

pub mod server;

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parties_core::audio::AudioHost;
use parties_core::video::VideoHost;
use parties_phone::call_watch::CallDisplay;
use parties_phone::client::{Application, Client, Displays, Services};
use parties_phone::notices::{Notice, NoticeDisplay};
use parties_phone::screen::{Screen, ScreenDisplay};
use parties_phone::secrets::{Secrecy, SecretDisplay};
use parties_store::MemoryKeystore;
use parties_ui::Command;
use parties_ui::model::{Onboarding, ShellState};

pub use server::{STEP, server};

/// An application whose system waits for its end as long as Android does.
const APPLICATION: Application = Application {
    version: "0.0.0",
    stop: Duration::from_millis(2_500),
    runtime_shutdown: Duration::from_millis(500),
};

/// A phone whose screen is never told anything: nobody shares here.
struct NoStream;

impl ScreenDisplay for NoStream {
    fn set(&self, screen: Screen) {
        panic!("nobody watches a stream: {screen:?}");
    }
}

/// A phone that shows no notifications and lets pictures be taken.
struct Heedless;

impl NoticeDisplay for Heedless {
    fn show(&self, _notice: &Notice) {}

    fn clear(&self) {}
}

impl SecretDisplay for Heedless {
    fn keep(&self, _secrecy: Secrecy) {}
}

#[track_caller]
pub fn shows(client: &Client, what: &str, wanted: impl Fn(&ShellState) -> bool) -> ShellState {
    let deadline = Instant::now() + STEP;
    loop {
        let state = client.model().snapshot();
        if wanted(&state) {
            return state;
        }
        assert!(Instant::now() < deadline, "the window never showed {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A client with a new identity, signed in to the server of `link`.
pub fn signed_in(
    data: &Path,
    call: Arc<dyn CallDisplay>,
    services: Services,
    link: &str,
) -> Client {
    let client = new_client(data, heedless(call), services);
    create_identity(&client);
    join(&client, link);
    client
}

/// Displays that show nothing but the call.
pub fn heedless(call: Arc<dyn CallDisplay>) -> Displays {
    Displays {
        call,
        screen: Some(Arc::new(NoStream)),
        notices: Some(Arc::new(Heedless)),
        secrets: Some(Arc::new(Heedless)),
    }
}

/// A client on the empty directory `data`, which asks for an identity.
pub fn new_client(data: &Path, displays: Displays, services: Services) -> Client {
    client_on(data, Arc::new(MemoryKeystore::new()), displays, services)
}

/// A client on `data`, whose keys are in `keystore`.
pub fn client_on(
    data: &Path,
    keystore: Arc<MemoryKeystore>,
    displays: Displays,
    services: Services,
) -> Client {
    let (sound, video) = (Arc::new(AudioHost::silent), VideoHost::synthetic());
    Client::start(
        APPLICATION,
        data,
        keystore,
        sound,
        video,
        displays,
        services,
    )
    .expect("the client starts")
}

/// Goes through the first start.
pub fn create_identity(client: &Client) {
    let model = client.model();
    model.onboarding_name_signal().set("Mila".to_owned());
    model.dispatch(Command::CreateIdentity);
    shows(client, "the recovery phrase", |state| {
        matches!(state.onboarding, Some(Onboarding::Backup(_)))
    });
    model.dispatch(Command::SetPhraseWritten(true));
    model.dispatch(Command::FinishBackup);
    shows(client, "Home", |state| state.onboarding.is_none());
}

/// Joins the party of `link` and brings it to the front: what the window
/// shows then.
pub fn join(client: &Client, link: &str) -> ShellState {
    let model = client.model();
    let before = model.snapshot().switcher.view;
    model.dispatch(Command::JoinWithCode);
    model.join_code_dialog_signal().set(link.to_owned());
    model.dispatch(Command::ContinueJoin);
    shows(client, "the voice rooms of the party", |state| {
        state.switcher.view != before && !state.voice_rooms.is_empty()
    })
}

pub fn tempdir() -> tempfile::TempDir {
    tempfile::tempdir().expect("a directory")
}
