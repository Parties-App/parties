//! A hardware key at a party that was away while it was added. The next run
//! does not have the secret of the key, so the party gets it with one touch
//! (`docs/architecture/13-profiles-access-and-hardware-keys.md`, section 6.4).

#![cfg(feature = "live")]

mod live_support;

use std::path::PathBuf;
use std::sync::Arc;

use live_support::real::TempDir;
use live_support::{Live, POLL, Peer, STEP, Setup, TestServer, snapshot};
use parties_proto::codes::CloseCode;
use parties_proto::v2::client_frame::Body;
use parties_proto::v2::{IdentityKey, StatusCode};
use parties_store::MemoryKeystore;
use parties_ui::Command;
use parties_ui::live::LiveOptions;
use parties_ui::live::authenticator::{AuthenticatorError, FakeAuthenticator, FakeCall};
use parties_ui::model::{KeyAsker, KeyDialog, PartyId, ShellState, TouchPhase, View};

const NIGHT_SHIFT: &str = "Night Shift";
const RAIDERS: &str = "Raiders";

/// A device, on which the client is started one time after the other.
struct Device {
    files: TempDir,
    keystore: Arc<MemoryKeystore>,
    key: FakeAuthenticator,
}

impl Device {
    fn new(name: &str) -> Self {
        Self {
            files: TempDir::new(name),
            keystore: Arc::new(MemoryKeystore::new()),
            key: FakeAuthenticator::new(),
        }
    }

    fn database(&self) -> PathBuf {
        self.files.file("client.db")
    }

    fn setup(&self) -> Setup {
        Setup {
            options: LiveOptions {
                authenticator: Some(Arc::new(self.key.clone())),
                ..LiveOptions::default()
            },
            device: Some((self.database(), Arc::clone(&self.keystore))),
            ..Setup::default()
        }
    }

    /// The first run: the hardware key is added, and every server it joined
    /// refuses it, as if the party had been away.
    async fn add_a_key(&self, servers: &mut [&mut TestServer]) -> IdentityKey {
        let live = Live::with(self.setup()).await;
        let mut peers = Vec::new();
        for server in servers {
            live.join(server).await;
            peers.push(server.peer().await);
        }
        live.dispatch(Command::AddHardwareKey);
        let mut added = None;
        for peer in &mut peers {
            let (link, key) = peer.expect(linking).await;
            peer.refuse(link, StatusCode::Internal).await;
            added = Some(key);
        }
        live.settled().await;
        // The party refused the key: this run does not ask for it.
        live.dispatch(Command::KeyDialogCancel);
        assert_eq!(live.state().key_request, None);
        live.core.stop().await;
        self.keystore.forget_held();
        added.expect("a server")
    }

    /// The next run, with the parties in view one after the other: each is
    /// connected then.
    async fn next_run(&self, servers: &mut [&mut TestServer]) -> (Live, Vec<Peer>) {
        let live = Live::with(Setup {
            identity: None,
            ..self.setup()
        })
        .await;
        let mut peers = Vec::new();
        for (index, server) in servers.iter_mut().enumerate() {
            let party = live.state().home.parties[index].id;
            live.dispatch(Command::ShowView(View::Party(party)));
            peers.push(server.peer().await);
        }
        (live, peers)
    }

    /// How often the key was asked for its secret.
    fn asked(&self) -> usize {
        let calls = self.key.calls();
        let asked = |call: &&FakeCall| matches!(call, FakeCall::Ask(_));
        calls.iter().filter(asked).count()
    }
}

fn linking(body: Body) -> Option<IdentityKey> {
    match body {
        Body::LinkKey(link) => link.key,
        _ => None,
    }
}

async fn card(live: &Live) -> ShellState {
    live.until("the card", |state| state.key_request.is_some())
        .await
}

fn show(live: &Live, name: &str) -> PartyId {
    let state = live.state();
    let party = state.home.parties.iter().find(|party| party.name == name);
    let party = party.expect("a party of that name").id;
    live.dispatch(Command::ShowView(View::Party(party)));
    party
}

async fn until_said(live: &Live, text: &str) {
    live.until(text, |state| {
        state.toasts.iter().any(|toast| toast.text == text)
    })
    .await;
}

/// The parties are asked to take the key only after the press, one touch does
/// for both, and what is linked is the key on record.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn one_touch_links_the_key_to_every_party_that_lacks_it() {
    let mut first = TestServer::start(1, snapshot(NIGHT_SHIFT));
    let mut second = TestServer::start(2, snapshot(RAIDERS));
    let device = Device::new("key-touch");
    let added = device.add_a_key(&mut [&mut first, &mut second]).await;
    // Another credential is on the key, which the user would be offered first
    // if the request named none.
    let _other = device.key.clone().with_credential(b"other", 9, true);
    device.key.choose(b"other");
    let before = device.asked();
    let (live, mut peers) = device.next_run(&mut [&mut first, &mut second]).await;
    live.until("both parties on the card", |state| {
        let card = state.key_request.as_ref();
        card.is_some_and(|card| card.more.len() == 1)
    })
    .await;
    show(&live, NIGHT_SHIFT);
    let state = live
        .until("the card of the party", |state| {
            let card = state.key_request.as_ref();
            card.is_some_and(|card| card.party == NIGHT_SHIFT)
        })
        .await;
    let card = state.key_request.expect("the card");
    assert_eq!(card.more, [RAIDERS]);
    assert_eq!(device.asked(), before, "nothing is asked before the press");

    live.dispatch(Command::LinkKey(card.key));
    for peer in &mut peers {
        let (link, key) = peer.expect(linking).await;
        assert_eq!(key, added);
        let waits = live.state().key_request.expect("the card waits");
        assert_eq!(waits.touch.phase, TouchPhase::Answered(KeyAsker::System));
        peer.ok(link, None).await;
    }
    let name = &card.name;
    let said = format!("\u{201c}{name}\u{201d} is linked to Night Shift and Raiders.");
    until_said(&live, &said).await;
    assert_eq!(device.asked(), before + 1);
    let state = live.state();
    assert_eq!((state.key_request, state.key_dialog), (None, None));
    assert!(state.keys.keys.iter().all(|key| key.missing.is_none()));
    live.core.stop().await;
}

/// "Cancel" ends the dialog of the system and leaves the card as it was; the
/// answer of the system to that changes nothing. "Later" holds when the
/// connection is a new one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_cancel_leaves_the_card_and_later_takes_it_away() {
    let mut server = TestServer::start(1, snapshot(NIGHT_SHIFT));
    let device = Device::new("key-touch-cancel");
    device.add_a_key(&mut [&mut server]).await;
    let (live, mut peers) = device.next_run(&mut [&mut server]).await;
    let before = card(&live).await.key_request;
    let key = before.as_ref().expect("the card").key;

    device.key.set_waits(true);
    live.dispatch(Command::LinkKey(key));
    live.until("the key that is asked for", |state| {
        let card = state.key_request.as_ref();
        card.is_some_and(|card| card.touch.phase == TouchPhase::Asked(KeyAsker::System))
    })
    .await;
    let deadline = tokio::time::Instant::now() + STEP;
    while !device.key.is_waiting() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "the key never waits"
        );
        tokio::time::sleep(POLL).await;
    }
    live.dispatch(Command::KeyDialogCancel);
    while device.key.is_waiting() {
        assert!(
            tokio::time::Instant::now() < deadline,
            "the key waits still"
        );
        tokio::time::sleep(POLL).await;
    }
    live.settled().await;
    let state = live.state();
    assert_eq!((state.key_request, state.toasts.len()), (before, 0));
    device.key.set_waits(false);

    live.dispatch(Command::PutOffKeyLink);
    live.until("no card", |state| state.key_request.is_none())
        .await;
    peers.remove(0).close(CloseCode::ServerShutdown);
    live.until("the banner", |state| state.reconnecting.is_some())
        .await;
    let _peer = server.peer().await;
    live.until("the connection", |state| state.reconnecting.is_none())
        .await;
    live.settled().await;
    let state = live.state();
    assert_eq!(state.key_request, None);
    let row = &state.keys.keys[0];
    let missing = row.missing.as_ref().expect("the row still offers it");
    assert!(missing.has_button());
    live.core.stop().await;
}

/// Another security key does not have the credential: nothing is linked, and
/// the card says that the try came to nothing. The party refuses the key of
/// the next one, and says why.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_wrong_key_links_nothing_and_a_refusal_is_said() {
    let mut server = TestServer::start(1, snapshot(NIGHT_SHIFT));
    let device = Device::new("key-touch-refused");
    device.add_a_key(&mut [&mut server]).await;
    let (live, mut peers) = device.next_run(&mut [&mut server]).await;
    let key = card(&live).await.key_request.expect("the card").key;

    device.key.fail_next(AuthenticatorError::NoCredential);
    live.dispatch(Command::LinkKey(key));
    let state = live
        .until("the failed try", |state| {
            let card = state.key_request.as_ref();
            card.is_some_and(|card| card.touch.failed)
        })
        .await;
    assert!(!matches!(state.key_dialog, Some(KeyDialog::Problem(_))));
    assert!(state.toasts.is_empty());

    live.dispatch(Command::LinkKey(key));
    // The first thing the party hears of the key at all.
    let (link, _) = peers[0].expect(linking).await;
    peers[0].refuse(link, StatusCode::LimitExceeded).await;
    let state = live
        .until("the refusal", |state| !state.toasts.is_empty())
        .await;
    let said = &state.toasts[0].text;
    assert!(
        said.starts_with("Could not link the key to Night Shift."),
        "{said}"
    );
    live.until("no card", |state| state.key_request.is_none())
        .await;
    live.core.stop().await;
}
