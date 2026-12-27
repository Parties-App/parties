//! The way to the page of this application in the settings of iOS, where the
//! user changes what it may do, the camera among it.
//!
//! iOS ends an application whose permission is changed there, without a word to
//! it (known of iOS, not tried here). A voice room ends with it, and the server
//! learns of that from the silence; a message that was not sent yet is lost. The
//! settings of the client are in its database by then.

#![allow(unsafe_code)]

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::{MainThreadMarker, class, msg_send};
use objc2_foundation::{NSString, NSURL};
use parties_phone::client::PhoneSettings;

use super::uikit::{application, on_main};

#[link(name = "UIKit", kind = "framework")]
unsafe extern "C" {
    /// The address of the page, an `NSString` (`UIApplication.h`).
    static UIApplicationOpenSettingsURLString: &'static NSString;
}

/// The settings of this phone.
pub(super) struct SettingsPage;

impl PhoneSettings for SettingsPage {
    fn open(&self) {
        on_main(open);
    }
}

fn open(main: MainThreadMarker) {
    // SAFETY: a constant of UIKit, which the program is linked with: the loader
    // has set it before `main`.
    let page = unsafe { UIApplicationOpenSettingsURLString };
    let (Some(application), Some(page)) = (application(main), NSURL::URLWithString(page)) else {
        tracing::warn!("there is no way to the settings of the phone");
        return;
    };
    let opened = RcBlock::new(|opened: Bool| {
        if !opened.as_bool() {
            tracing::warn!("the settings of the phone were not opened");
        }
    });
    // SAFETY: the main thread, as the marker says. By `UIApplication.h` the
    // method takes an address, a dictionary, which is an empty one, and a block
    // with one answer, which it keeps a reference of its own to.
    unsafe {
        let options: Retained<AnyObject> = msg_send![class!(NSDictionary), dictionary];
        let () = msg_send![
            &application,
            openURL: &*page,
            options: &*options,
            completionHandler: &*opened,
        ];
    }
}
