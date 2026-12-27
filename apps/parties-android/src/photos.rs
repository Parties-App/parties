//! A photo of themselves that the user takes with the camera application of the
//! phone.
//!
//! That application is another one's. It is shown a new file in a directory of
//! our cache, by an address that nobody else may use, and writes the photo
//! there: no gallery has it. The one who asked reads the file and deletes it
//! ([`FileRequest::Photo`](parties_ui::live::FileRequest::Photo)); where there
//! is no photo it is deleted here, and what an earlier run left when the client
//! starts ([`Photos::empty`]).
//!
//! Because the client may use the camera itself, Android lets it start the
//! camera application only once the user has allowed the camera (`Photo.java`).
//! So the user is asked for that first.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use std::{fs, io, thread};

use parties_phone::choices::Choices;
use parties_ui::live::NoPhoto;

use crate::copies::remove;

/// How often the answer to the question for the camera is looked for, and
/// whether the client ends.
const LOOK: Duration = Duration::from_millis(100);

/// Whether the client may use the camera.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MayUseCamera {
    Yes,
    /// The user has not answered yet, or is not back at the window since.
    Asked,
    /// The user has just said no, or nobody asks them any more.
    No,
    /// The user has said no before, and the system does not ask them again.
    NotAskedAgain,
}

/// The camera application of the phone, and the question before it.
pub trait CameraApplication: Send + Sync {
    /// Whether the client may use the camera, or what the user said to that
    /// since [`Self::ask`]. `None` when the system does not say.
    fn may_use_camera(&self) -> Option<MayUseCamera>;

    /// Has the system ask the user, also when they have answered before. Never
    /// waits.
    fn ask(&self);

    /// Nobody waits for the answer any more.
    fn forget(&self);

    /// Has the camera application take a photo into the file at `photo`, which
    /// is not there yet. The answer comes to the [`Choices`] under `number`:
    /// something when a photo was taken, nothing when the user went back, and
    /// none when nothing opened. Whether it was asked to; never waits.
    fn take(&self, number: i32, photo: &Path) -> bool;
}

/// The photos of one run of the client.
pub struct Photos {
    application: Arc<dyn CameraApplication>,
    directory: PathBuf,
    next: AtomicU32,
}

impl Photos {
    /// The photos in `directory`, which is theirs alone; none on a phone that
    /// can take no photo. What an earlier run left there is deleted on every
    /// phone: the user may have removed the camera application since.
    #[must_use]
    pub fn empty(
        application: Option<Arc<dyn CameraApplication>>,
        directory: PathBuf,
    ) -> Option<Self> {
        remove(&directory);
        Some(Self {
            application: application?,
            directory,
            next: AtomicU32::new(0),
        })
    }

    /// Has the user take a photo, and waits until they are back. Another
    /// question to them is not asked meanwhile, and none is while one of
    /// `choices` is open.
    ///
    /// # Errors
    ///
    /// Why no photo could be taken.
    pub fn take(&self, choices: &Choices) -> Result<Option<PathBuf>, NoPhoto> {
        let number = self.next.fetch_add(1, Ordering::Relaxed);
        let photo = self.directory.join(format!("{number}.jpg"));
        // What came before the camera application, where that was all.
        let before = Cell::new(Err(NoPhoto::NotOpened));
        let ask = |number| match self.is_allowed(choices) {
            Ok(true) => self.opens(number, &photo),
            Ok(false) => {
                before.set(Ok(None));
                false
            }
            Err(why) => {
                before.set(Err(why));
                false
            }
        };
        match choices.ask(ask, &|| {}) {
            Some(answer) if !answer.is_empty() => return Ok(Some(photo)),
            Some(_) => before.set(Ok(None)),
            None => {}
        }
        remove_file(&photo);
        before.into_inner()
    }

    /// Whether the client may use the camera, which it asks the user where they
    /// have not said. Waits for the answer, or for the end of the client.
    fn is_allowed(&self, choices: &Choices) -> Result<bool, NoPhoto> {
        let mut is_asked = false;
        while !choices.has_ended() {
            match self.application.may_use_camera() {
                Some(MayUseCamera::Yes) => return Ok(true),
                None => return Err(NoPhoto::NotOpened),
                // What was said before now does not count.
                Some(_) if !is_asked => {
                    self.application.ask();
                    is_asked = true;
                }
                Some(MayUseCamera::Asked) => thread::sleep(LOOK),
                Some(MayUseCamera::No) => return Ok(false),
                Some(MayUseCamera::NotAskedAgain) => return Err(NoPhoto::NotAllowed),
            }
        }
        self.application.forget();
        Ok(false)
    }

    fn opens(&self, number: i32, photo: &Path) -> bool {
        if let Err(error) = fs::create_dir_all(&self.directory) {
            tracing::warn!(kind = ?error.kind(), "there is no place for a photo");
            return false;
        }
        self.application.take(number, photo)
    }
}

/// Deletes what the camera application may have written.
fn remove_file(photo: &Path) {
    match fs::remove_file(photo) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            tracing::warn!(kind = ?error.kind(), "a photo that nobody wants was left");
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests;
