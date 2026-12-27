//! The bridge to `Photo.java`: the camera application of the phone, and the
//! question whether the camera may be used.

use std::path::Path;

use jni::{JValue, jni_sig, jni_str};

use crate::java::{Activity, JavaError, Object, with_java};
use crate::java_numbers;
use crate::photos::{CameraApplication, MayUseCamera};

/// The object of `Photo.java` that belongs to the activity.
pub struct PhonePhotos(Object);

impl PhonePhotos {
    /// The one of this activity; none on a phone that can take no photo.
    pub fn of(activity: &Activity) -> Option<Self> {
        let found = activity
            .owned(jni_str!("photo"), jni_sig!("()Lapp/parties/client/Photo;"))
            .map(Self)
            .and_then(|photos| Ok(photos.can_be_taken()?.then_some(photos)));
        found.unwrap_or_else(|error| {
            tracing::warn!(%error, "whether the phone takes photos is not known");
            None
        })
    }

    fn can_be_taken(&self) -> Result<bool, JavaError> {
        with_java(|env| {
            env.call_method(&*self.0, jni_str!("canBeTaken"), jni_sig!("()Z"), &[])?
                .z()
        })
    }
}

impl CameraApplication for PhonePhotos {
    fn may_use_camera(&self) -> Option<MayUseCamera> {
        let said = with_java(|env| {
            env.call_method(&*self.0, jni_str!("mayUseCamera"), jni_sig!("()I"), &[])?
                .i()
        });
        match said {
            Ok(number) => java_numbers::may_use_camera(number),
            Err(error) => {
                tracing::warn!(%error, "whether the camera may be used is not known");
                None
            }
        }
    }

    fn ask(&self) {
        let asked = with_java(|env| {
            env.call_method(&*self.0, jni_str!("askForCamera"), jni_sig!("()V"), &[])?
                .v()
        });
        if let Err(error) = asked {
            tracing::warn!(%error, "the user was not asked for the camera");
        }
    }

    fn forget(&self) {
        let forgot = with_java(|env| {
            env.call_method(&*self.0, jni_str!("forgetQuestion"), jni_sig!("()V"), &[])?
                .v()
        });
        if let Err(error) = forgot {
            tracing::warn!(%error, "a question for the camera is still open");
        }
    }

    fn take(&self, number: i32, photo: &Path) -> bool {
        let Some(photo) = photo.to_str() else {
            return false;
        };
        let asked = with_java(|env| {
            let photo = env.new_string(photo)?;
            env.call_method(
                &*self.0,
                jni_str!("take"),
                jni_sig!("(ILjava/lang/String;)V"),
                &[JValue::Int(number), JValue::Object(&photo)],
            )?
            .v()
        });
        if let Err(error) = &asked {
            tracing::warn!(%error, "the camera application was not opened");
        }
        asked.is_ok()
    }
}
