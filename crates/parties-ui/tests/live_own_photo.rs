//! The user takes a photo of themselves: what the core asks of the shell for it,
//! what becomes of the file, and what the window says when there is none.

#![cfg(feature = "live")]

mod live_support;

use std::io::Cursor;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use live_support::real::TempDir;
use live_support::{Live, Setup};
use parties_ui::Command;
use parties_ui::live::{ChooseFiles, FileRequest, LiveOptions, NoPhoto};
use parties_ui::model::OwnPictureMenu;

type Answer = Result<Vec<PathBuf>, NoPhoto>;

/// What the shell was asked.
type Asked = Arc<Mutex<Vec<FileRequest>>>;

/// A client whose shell answers every question with `answer`.
async fn client(answer: Answer, takes_photos: bool) -> (Live, Asked) {
    let asked = Asked::default();
    let files: ChooseFiles = {
        let asked = Arc::clone(&asked);
        Arc::new(move |request: &FileRequest, _: &dyn Fn()| {
            asked.lock().unwrap().push(request.clone());
            answer.clone()
        })
    };
    let live = Live::with(Setup {
        options: LiveOptions {
            files: Some(files),
            takes_photos,
            ..LiveOptions::default()
        },
        ..Setup::default()
    })
    .await;
    (live, asked)
}

fn jpeg() -> Vec<u8> {
    let mut jpeg = Vec::new();
    image::DynamicImage::new_rgb8(64, 48)
        .write_to(&mut Cursor::new(&mut jpeg), image::ImageFormat::Jpeg)
        .expect("a JPEG");
    jpeg
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_photo_is_adjusted_and_its_file_is_gone() {
    let dir = TempDir::new("own-photo");
    let path = dir.file("0.jpg");
    std::fs::write(&path, jpeg()).expect("the photo is written");
    let (live, asked) = client(Ok(vec![path.clone()]), true).await;
    assert!(live.model.takes_photos());
    live.dispatch(Command::TakePicture);
    let state = live.until("the photo", |state| state.crop.is_some()).await;
    let crop = state.crop.expect("it is there");
    assert_eq!((crop.width, crop.height), (64, 48));
    assert_eq!(*asked.lock().unwrap(), [FileRequest::Photo]);
    assert!(!path.exists(), "the window has it in memory");
}

/// A camera application may say that it took one and write nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_photo_that_cannot_be_read_is_said_and_its_file_is_gone() {
    let dir = TempDir::new("own-photo-empty");
    let (empty, missing) = (dir.file("0.jpg"), dir.file("1.jpg"));
    std::fs::write(&empty, "").expect("the file is written");
    for path in [empty, missing] {
        let (live, _) = client(Ok(vec![path.clone()]), true).await;
        live.dispatch(Command::TakePicture);
        let state = live
            .until("the notice", |state| !state.toasts.is_empty())
            .await;
        assert_eq!((state.toasts.len(), state.crop), (1, None));
        assert!(!path.exists());
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_window_says_why_there_is_no_photo_only_where_that_helps() {
    let (live, asked) = client(Ok(Vec::new()), true).await;
    live.dispatch(Command::TakePicture);
    live.settled().await;
    let state = live.state();
    assert_eq!(asked.lock().unwrap().len(), 1);
    assert_eq!((state.profile.picture_menu, state.crop), (None, None));
    assert!(state.toasts.is_empty(), "the user went back");

    let (live, _) = client(Err(NoPhoto::NotAllowed), true).await;
    live.dispatch(Command::TakePicture);
    let refused = Some(OwnPictureMenu::CameraRefused);
    let says_why = live.until("why", |state| state.profile.picture_menu == refused);
    assert!(says_why.await.toasts.is_empty());

    let (live, _) = client(Err(NoPhoto::NotOpened), true).await;
    live.dispatch(Command::TakePicture);
    let state = live
        .until("the notice", |state| !state.toasts.is_empty())
        .await;
    assert_eq!(state.profile.picture_menu, None);
}

/// A chosen file is the user's own, and stays where it is.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn only_a_photo_that_was_taken_for_the_window_is_deleted() {
    let dir = TempDir::new("own-photo-chosen");
    let path = dir.file("me.jpg");
    std::fs::write(&path, jpeg()).expect("the picture is written");
    let (live, asked) = client(Ok(vec![path.clone()]), true).await;
    live.dispatch(Command::ChangePicture);
    live.until("the picture", |state| state.crop.is_some())
        .await;
    assert_eq!(*asked.lock().unwrap(), [FileRequest::Picture]);
    assert!(path.exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_shell_that_takes_no_photos_is_asked_for_none() {
    let (live, asked) = client(Err(NoPhoto::NotOpened), false).await;
    assert!(live.model.picks_files() && !live.model.takes_photos());
    live.dispatch(Command::TakePicture);
    live.settled().await;
    assert!(asked.lock().unwrap().is_empty());
    assert!(live.state().toasts.is_empty());

    // Whoever hands over no files hands over no photos.
    let live = Live::with(Setup {
        options: LiveOptions {
            takes_photos: true,
            ..LiveOptions::default()
        },
        ..Setup::default()
    })
    .await;
    assert!(!live.model.takes_photos());
}
