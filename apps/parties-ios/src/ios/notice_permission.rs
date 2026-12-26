//! The permission to show notifications, which iOS asks the user for
//! ([`NoticeQuestion`] says when).

use std::sync::{Arc, Mutex, PoisonError};

use block2::RcBlock;
use objc2::rc::autoreleasepool;
use objc2::runtime::Bool;
use objc2_foundation::NSError;
use objc2_user_notifications::{UNAuthorizationOptions, UNUserNotificationCenter};

use super::notifications::{Notice, on_notice};
use crate::permission::NoticeQuestion;

/// Hears of the settings and of the application, on whatever thread each is
/// told.
#[derive(Default)]
pub(super) struct NoticePermission(Mutex<NoticeQuestion>);

impl NoticePermission {
    /// One that listens to the application from now on. Made once, and before
    /// the application comes to the front.
    pub(super) fn awaited() -> Arc<Self> {
        let this = Arc::new(Self::default());
        on_notice(Notice::Active, {
            let this = Arc::clone(&this);
            move |_| this.hears(NoticeQuestion::came_to_the_front)
        });
        on_notice(Notice::Leaves, {
            let this = Arc::clone(&this);
            move |_| {
                this.hears(|question| {
                    question.left_the_front();
                    false
                });
            }
        });
        this
    }

    /// The settings want notifications from now on, or none any more.
    pub(super) fn wanted(&self, any: bool) {
        self.hears(|question| question.wanted(any));
    }

    /// Asks if `what` says so. iOS is asked without the lock.
    fn hears(&self, what: impl FnOnce(&mut NoticeQuestion) -> bool) {
        let asks = what(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner));
        if asks {
            ask();
        }
    }
}

/// Has iOS ask the user, unless they have answered in an earlier run: then it
/// answers for them. The centre may be asked from any thread.
fn ask() {
    let answered = RcBlock::new(|allowed: Bool, _: *mut NSError| {
        tracing::info!(allowed = allowed.as_bool(), "notifications");
    });
    autoreleasepool(|_| {
        UNUserNotificationCenter::currentNotificationCenter()
            .requestAuthorizationWithOptions_completionHandler(
                UNAuthorizationOptions::Alert | UNAuthorizationOptions::Sound,
                &answered,
            );
    });
}
