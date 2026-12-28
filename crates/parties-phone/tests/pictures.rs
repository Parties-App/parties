//! The pictures a client keeps for its next start: in the folder the phone
//! names, and nowhere without one.
#![cfg(not(target_os = "android"))]

#[path = "common/chat.rs"]
mod chat;
mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use chat::{AnyCall, in_a_chat, messages, open_the_chat, soon};
use common::{client_on, create_identity, heedless, join, server, shows, tempdir};
use parties_phone::client::{Client, Services};
use parties_phone::files::{FileService, Words};
use parties_server::net::Server;
use parties_store::MemoryKeystore;
use parties_ui::Command;
use parties_ui::live::FileRequest;
use parties_ui::model::{Attachment, SettingsPage, ShellState, StorageSettings, Transfer, View};
use tokio::runtime::Runtime;

/// Two pictures of the fixtures of the window.
const FIRST: &str = "sample-picture.png";
const SECOND: &str = "still-9x16.png";

/// A phone whose user chooses the picture that was named last.
#[derive(Default)]
struct Photos(Mutex<Option<&'static str>>);

impl FileService for Photos {
    fn paths(&self, _request: &FileRequest, _words: &Words, _chosen: &dyn Fn()) -> Vec<PathBuf> {
        let chosen = self.0.lock().expect("no test panics").take();
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../parties-ui/src/fixtures");
        chosen.map(|name| fixtures.join(name)).into_iter().collect()
    }

    fn end(&self) {}
}

fn services(photos: &Arc<Photos>, pictures: Option<&Path>) -> Services {
    Services {
        files: Some(photos.clone()),
        pictures: pictures.map(Path::to_owned),
        ..Services::default()
    }
}

/// Whether the window draws the picture of the file `name` in a message.
fn draws(state: &ShellState, name: &str) -> bool {
    let mut attachments = messages(&state.chat).flat_map(|message| &message.attachments);
    attachments.any(|attachment| {
        matches!(attachment, Attachment::Image { name: named, picture: Some(_), .. } if *named == name)
    })
}

/// Sends the picture `name`, and waits until the window draws it from the
/// message.
fn sends(client: &Client, photos: &Photos, name: &'static str) {
    let model = client.model();
    *photos.0.lock().expect("no test panics") = Some(name);
    model.dispatch(Command::AttachFile);
    shows(client, "the upload", |state| {
        let mut uploads = state.chat.uploads.iter();
        uploads.any(|upload| upload.name == name && upload.state == Transfer::Done)
    });
    soon("the picture in its message", || {
        model.dispatch(Command::SendDraft);
        draws(&model.snapshot(), name).then_some(())
    });
}

/// Goes to the Storage page and waits until it says that a picture is kept.
/// The file is written after the window drew the picture, and the window hears
/// of it only while that page is in view.
fn says_a_picture_is_kept(client: &Client) {
    let model = client.model();
    model.dispatch(Command::ShowView(View::Settings));
    model.dispatch(Command::ShowSettingsPage(SettingsPage::Storage));
    shows(client, "a kept picture", |state| state.storage.can_clear);
}

/// How many files the server was sent and has sent.
fn transfers(server: &Server) -> u64 {
    let metrics = server.metrics_text();
    let count = metrics
        .lines()
        .find_map(|line| line.strip_prefix("parties_transfers_total{result=\"started\"} "));
    count
        .and_then(|count| count.trim().parse().ok())
        .expect("the count of the transfers")
}

/// The pictures in `folder`: its files but the marks of the servers.
fn pictures_in(folder: &Path) -> usize {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .map(|entry| match entry.path() {
            path if path.is_dir() => pictures_in(&path),
            path => usize::from(!path.ends_with("key-check")),
        })
        .sum()
}

/// What stays on a phone between two runs of the client.
struct Kept {
    data: tempfile::TempDir,
    keystore: Arc<MemoryKeystore>,
    /// The folder of the pictures, below one the system names.
    pictures: PathBuf,
}

impl Kept {
    fn new() -> Self {
        let data = tempdir();
        Self {
            keystore: Arc::new(MemoryKeystore::new()),
            pictures: data.path().join("Caches").join("pictures"),
            data,
        }
    }

    fn start(&self, photos: &Arc<Photos>) -> Client {
        client_on(
            self.data.path(),
            Arc::clone(&self.keystore),
            heedless(Arc::new(AnyCall)),
            services(photos, Some(&self.pictures)),
        )
    }

    /// The first run: a new identity, in the chat of the party of `link`.
    fn first_run(&self, photos: &Arc<Photos>, link: &str) -> (Client, View) {
        let client = self.start(photos);
        create_identity(&client);
        let party = join(&client, link).switcher.view;
        open_the_chat(&client);
        (client, party)
    }

    /// The next run, in the same chat.
    fn next_run(&self, party: View) -> Client {
        let client = self.start(&Arc::default());
        client.model().dispatch(Command::ShowView(party));
        shows(&client, "the party again", |state| {
            state.switcher.view == party && !state.text_channels.is_empty()
        });
        open_the_chat(&client);
        client
    }
}

#[test]
fn a_picture_is_on_the_phone_at_the_next_start() {
    let runtime = Runtime::new().expect("a runtime");
    let (phone, server_data) = (Kept::new(), tempdir());
    let (server, link) = server(&runtime, server_data.path(), 200);
    let photos = Arc::<Photos>::default();

    let (client, party) = phone.first_run(&photos, &link);
    let storage = client.model().snapshot().storage;
    assert!(storage.keeps_pictures && !storage.can_clear);
    assert_eq!(storage.pictures_kept, StorageSettings::nothing_kept());
    // Neither the phone nor the client makes a folder for nothing.
    assert!(!phone.pictures.parent().expect("it has one").exists());

    sends(&client, &photos, FIRST);
    says_a_picture_is_kept(&client);
    assert_eq!(pictures_in(&phone.pictures), 1);
    client.stop();

    let sent = transfers(&server);
    let client = phone.next_run(party);
    shows(&client, "the picture", |state| draws(state, FIRST));
    assert_eq!(transfers(&server), sent, "it was fetched again");
    client.stop();
    runtime.block_on(server.shutdown()).expect("it stops");
}

/// The whole folder goes while the client runs, for example by "Clear cache" on
/// Android. Nothing is being written at that moment here.
#[test]
fn a_folder_the_phone_deletes_under_the_client_is_filled_again() {
    let runtime = Runtime::new().expect("a runtime");
    let (phone, server_data) = (Kept::new(), tempdir());
    let (server, link) = server(&runtime, server_data.path(), 200);
    let photos = Arc::<Photos>::default();

    let (client, party) = phone.first_run(&photos, &link);
    sends(&client, &photos, FIRST);
    says_a_picture_is_kept(&client);
    fs::remove_dir_all(phone.pictures.parent().expect("it has one")).expect("it goes");

    client.model().dispatch(Command::ShowView(party));
    open_the_chat(&client);
    sends(&client, &photos, SECOND);
    soon("the second picture in the folder", || {
        (pictures_in(&phone.pictures) == 1).then_some(())
    });
    let state = client.model().snapshot();
    assert!(draws(&state, FIRST), "it is still in memory");
    assert!(state.toasts.is_empty(), "{:?}", state.toasts);
    client.stop();

    // The next start has the second, and fetches the first again.
    let sent = transfers(&server);
    let client = phone.next_run(party);
    shows(&client, "both pictures", |state| {
        draws(state, FIRST) && draws(state, SECOND)
    });
    assert_eq!(transfers(&server), sent + 1);
    soon("both pictures in the folder", || {
        (pictures_in(&phone.pictures) == 2).then_some(())
    });
    client.stop();
    runtime.block_on(server.shutdown()).expect("it stops");
}

#[test]
fn without_a_folder_the_window_says_that_no_picture_is_kept() {
    let runtime = Runtime::new().expect("a runtime");
    let (data, server_data) = (tempdir(), tempdir());
    let (server, link) = server(&runtime, server_data.path(), 200);
    let photos = Arc::<Photos>::default();
    let client = in_a_chat(data.path(), services(&photos, None), &link);
    sends(&client, &photos, FIRST);
    let storage = client.model().snapshot().storage;
    assert!(!storage.keeps_pictures && !storage.can_clear);
    assert_eq!(storage.pictures_kept, StorageSettings::not_kept());
    client.stop();
    runtime.block_on(server.shutdown()).expect("it stops");
}
