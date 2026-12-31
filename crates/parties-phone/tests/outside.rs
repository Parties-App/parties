//! What reaches the client from outside its window and what it tells the phone
//! back: links, the clipboard, files and the time zone, and that no code of a
//! plugin gets in.
#![cfg(not(target_os = "android"))]

#[path = "common/chat.rs"]
mod chat;
mod common;
#[path = "outside/plugin_page.rs"]
mod plugin_page;

use std::path::PathBuf;
use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::time::{Duration, Instant};

use chat::{AnyCall, in_a_chat, messages, soon};
use common::{STEP, create_identity, heedless, new_client, server, shows, tempdir};
use parties_phone::client::{Client, PhoneSettings, Services};
use parties_phone::clipboard::ClipboardOfPhone;
use parties_phone::files::{FileService, Words};
use parties_phone::links::Links;
use parties_phone::zone::{Zone, ZoneOfPhone};
use parties_ui::Command;
use parties_ui::live::{FileRequest, NoPhoto, ReadLicences};
use parties_ui::model::{Delivery, LicenceText, Licences, OwnPictureMenu};
use tokio::runtime::Runtime;

/// A link that started the application waits for the end of the first start,
/// and then opens the dialog: on the thread of the window, which this test is.
#[test]
fn a_link_that_came_first_opens_the_dialog_after_the_first_start() {
    const LINK: &str = "parties://127.0.0.1:1#h=AAAAAAAAAAAAAAAAAAAAAA";
    let data = tempdir();
    let links = Arc::new(Links::default());
    links.arrived(LINK);
    let services = Services {
        links: Arc::clone(&links),
        ..Services::default()
    };
    let client = new_client(data.path(), heedless(Arc::new(AnyCall)), services);
    let (wakes, woken) = mpsc::channel();
    links.window_opens(move || {
        // The window is gone at the end of the test.
        let _ = wakes.send(());
    });
    let opens = client.opens_links();
    woken.recv_timeout(STEP).expect("the link is told at once");
    opens();
    let state = client.model().snapshot();
    assert!(state.join.is_none() && state.onboarding.is_some());

    create_identity(&client);
    let dialog = soon("the dialog", || {
        while woken.try_recv().is_ok() {
            opens();
        }
        client.model().snapshot().join
    });
    assert_eq!(dialog.code, LINK);

    // One that comes while the client runs takes its place.
    let second = LINK.replace(":1#", ":2#");
    links.arrived(&second);
    let code = || client.model().join_code_dialog_signal().get();
    soon("the second link", || {
        while woken.try_recv().is_ok() {
            opens();
        }
        (code() == second).then_some(())
    });
    client.stop();
    // The window may be told once more after the client: nothing happens.
    links.arrived(LINK);
    opens();
}

/// The clipboard of a phone.
#[derive(Default)]
struct Copied(Mutex<Vec<String>>);

impl ClipboardOfPhone for Copied {
    fn put(&self, text: &str) -> bool {
        self.0.lock().expect("no test panics").push(text.to_owned());
        true
    }

    fn take(&self, _most: usize) -> Option<String> {
        panic!("nobody pastes");
    }
}

#[test]
fn what_is_copied_is_on_the_clipboard_of_the_phone() {
    let data = tempdir();
    let copied = Arc::new(Copied::default());
    let services = Services {
        clipboard: Some(copied.clone()),
        ..Services::default()
    };
    let client = new_client(data.path(), heedless(Arc::new(AnyCall)), services);
    assert!(client.model().copies_texts());
    create_identity(&client);
    client.model().dispatch(Command::CopyFingerprint);
    let copied = soon("the fingerprint", || {
        copied.0.lock().expect("no test panics").pop()
    });
    // The window shows the beginning of what is copied.
    let shown = client.model().snapshot().home.identity.fingerprint;
    assert!(!shown.is_empty() && copied.len() > shown.len());
    assert!(copied.to_uppercase().starts_with(&shown), "{copied}");
    client.stop();
}

/// The settings of a phone, which counts how often they were shown.
#[derive(Default)]
struct Opened(AtomicUsize);

impl PhoneSettings for Opened {
    fn open(&self) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
}

#[test]
fn the_settings_of_the_phone_open_when_the_user_asks_for_them() {
    let data = tempdir();
    let settings = Arc::new(Opened::default());
    let services = Services {
        settings: Some(settings.clone()),
        sends_camera: true,
        ..Services::default()
    };
    let client = new_client(data.path(), heedless(Arc::new(AnyCall)), services);
    assert!(client.model().sends_camera());
    create_identity(&client);
    assert_eq!(settings.0.load(Ordering::Relaxed), 0);
    client.model().dispatch(Command::OpenPhoneSettings);
    assert_eq!(settings.0.load(Ordering::Relaxed), 1);
    client.stop();
}

/// Sends a message, which the party has then.
fn says_something(client: &Client) {
    let model = client.model();
    model.draft_signal().set("hello".to_owned());
    soon("the message", || {
        model.dispatch(Command::SendDraft);
        let chat = model.snapshot().chat;
        let sent = messages(&chat).any(|message| message.delivery == Delivery::Sent);
        sent.then_some(())
    });
}

/// The licences are in the package of the application: the window is offered
/// them only where the phone hands them over.
#[test]
fn the_licences_of_the_package_reach_the_window() {
    let read: ReadLicences =
        Arc::new(|| Ok(br#"{ "own": "ours", "parts": [], "texts": [] }"#.to_vec()));
    for licences in [None, Some(read)] {
        let data = tempdir();
        let has_some = licences.is_some();
        let services = Services {
            licences,
            ..Services::default()
        };
        let client = new_client(data.path(), heedless(Arc::new(AnyCall)), services);
        let shown = || client.model().snapshot().app.licences;
        assert_eq!(shown(), has_some.then_some(Licences::Unread));
        client.model().dispatch(Command::ReadLicences);
        if has_some {
            let book = soon("the licences", || shown()?.book().cloned());
            assert_eq!(*book.own, LicenceText::of("ours"));
        }
        client.stop();
    }
}

/// A phone so many seconds ahead of UTC.
struct Clock(AtomicI32);

impl ZoneOfPhone for Clock {
    fn offset_seconds(&self, _unix_ms: i64) -> Option<i32> {
        Some(self.0.load(Ordering::Relaxed))
    }
}

#[test]
fn the_times_in_the_window_follow_the_zone_of_the_phone() {
    let runtime = Runtime::new().expect("a runtime");
    let (data, server_data) = (tempdir(), tempdir());
    let (server, link) = server(&runtime, server_data.path(), 200);
    let clock = Arc::new(Clock(AtomicI32::new(0)));
    let zone = Arc::new(Zone::new(clock.clone()));
    let services = Services {
        zone: Some(Arc::clone(&zone)),
        ..Services::default()
    };
    let client = in_a_chat(data.path(), services, &link);
    says_something(&client);
    // The minute of the day of the message.
    let sent = || {
        let state = client.model().snapshot();
        let message = messages(&state.chat).next().expect("it is sent");
        let (hour, minute) = message.time.split_once(':').expect("a time of day");
        let number = |text: &str| text.parse::<i32>().expect("a number");
        number(hour) * 60 + number(minute)
    };
    let in_utc = sent();
    let ahead = 5 * 60 + 30;
    clock.0.store(ahead * 60, Ordering::Relaxed);
    zone.changed();
    let wanted = (in_utc + ahead) % (24 * 60);
    soon("the time in India", || (sent() == wanted).then_some(()));
    client.stop();
    runtime.block_on(server.shutdown()).expect("it stops");
}

/// An application whose user says a word and never chooses.
#[derive(Default)]
struct Undecided {
    ended: Mutex<bool>,
    changed: Condvar,
}

impl FileService for Undecided {
    fn paths(&self, _request: &FileRequest, words: &Words, _chosen: &dyn Fn()) -> Vec<PathBuf> {
        words.say(true, "Take your time".to_owned());
        let ended = self.ended.lock().expect("no test panics");
        drop(self.changed.wait_while(ended, |ended| !*ended));
        Vec::new()
    }

    fn end(&self) {
        *self.ended.lock().expect("no test panics") = true;
        self.changed.notify_all();
    }
}

#[test]
fn who_waits_for_a_file_is_heard_and_released_when_the_client_stops() {
    let runtime = Runtime::new().expect("a runtime");
    let (data, server_data) = (tempdir(), tempdir());
    let (server, link) = server(&runtime, server_data.path(), 200);
    let services = Services {
        files: Some(Arc::new(Undecided::default())),
        ..Services::default()
    };
    let client = in_a_chat(data.path(), services, &link);
    client.model().dispatch(Command::AttachFile);
    shows(&client, "the word", |state| {
        let mut toasts = state.toasts.iter();
        toasts.any(|toast| toast.text == "Take your time")
    });
    let stopping = Instant::now();
    client.stop();
    assert!(stopping.elapsed() < Duration::from_secs(2));
    runtime.block_on(server.shutdown()).expect("it stops");
}

/// A phone with a camera, whose user does not let anybody use it.
struct Unseen;

impl FileService for Unseen {
    fn paths(&self, request: &FileRequest, _words: &Words, _chosen: &dyn Fn()) -> Vec<PathBuf> {
        panic!("nobody asks for {request:?}");
    }

    fn takes_photos(&self) -> bool {
        true
    }

    fn photo(&self) -> Result<Option<PathBuf>, NoPhoto> {
        Err(NoPhoto::NotAllowed)
    }

    fn end(&self) {}
}

#[test]
fn a_photo_is_asked_of_the_phone_that_takes_them_and_the_window_hears_why_there_is_none() {
    let data = tempdir();
    let services = Services {
        files: Some(Arc::new(Unseen)),
        ..Services::default()
    };
    let client = new_client(data.path(), heedless(Arc::new(AnyCall)), services);
    assert!(client.model().takes_photos());
    client.model().dispatch(Command::TakePicture);
    shows(&client, "why there is none", |state| {
        state.profile.picture_menu == Some(OwnPictureMenu::CameraRefused)
    });
    client.stop();
}
