//! The way to the page of the application in the settings of the phone, where
//! the user changes what it may do: `MainActivity.openSettings`.

use jni::{jni_sig, jni_str};
use parties_phone::client::PhoneSettings;

use crate::java::{Activity, with_java};

/// The settings of this phone.
pub struct SettingsPage(pub Activity);

impl PhoneSettings for SettingsPage {
    fn open(&self) {
        let told = with_java(|env| {
            env.call_method(
                self.0.object(),
                jni_str!("openSettings"),
                jni_sig!("()V"),
                &[],
            )?
            .v()
        });
        if let Err(error) = told {
            tracing::warn!(%error, "the settings of the phone were not opened");
        }
    }
}
