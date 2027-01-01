//! The short notices of the window. Each leaves by itself, but the one about
//! a microphone that is off: that one stays until the microphone is back, the
//! user puts it away or newer ones need its place.
//!
//! On a phone the time of a notice counts only while the window is shown. Who
//! leaves the application for another one reads nothing in it, so a notice waits
//! for them and has its whole time from their return on, whether it came while
//! they were away or was half read when they left.

use super::ViewState;
use crate::live::limits::{MICROPHONE_AWAY_AFTER, TOAST_LIFETIME};
use crate::model::{MAX_TOASTS, Toast, ToastKind};
use crate::msg;

/// A notice and the moment it leaves.
#[derive(Clone, Debug, PartialEq)]
pub struct TimedToast {
    pub toast: Toast,
    /// Milliseconds since the Unix epoch.
    pub expires_ms: i64,
}

/// When a notice leaves that does not leave by itself.
const NEVER: i64 = i64::MAX;

/// What the window has said of a microphone that is off while the speakers
/// play. When both stop, the engine tells of one before the other, so this
/// is said only once it has lasted ([`MICROPHONE_AWAY_AFTER`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MicrophoneAway {
    /// It is not off, or the speakers are too.
    #[default]
    No,
    /// It is, and is said at this time, in milliseconds since the Unix
    /// epoch.
    Due(i64),
    /// It was said, in the notice with this id.
    Said(u32),
}

impl ViewState {
    /// The window is on the screen from now on, or it is not any more. The
    /// notices that waited for that have their time from now on.
    pub fn window_shown(&mut self, shown: bool, now_ms: i64) {
        if shown && self.notices_wait() {
            let leaves = after(now_ms, TOAST_LIFETIME);
            let waited = self.toasts.iter_mut();
            waited
                .filter(|entry| entry.expires_ms != NEVER)
                .for_each(|entry| entry.expires_ms = leaves);
        }
        self.shown = shown;
    }

    /// Whether the notices wait for the user of a phone to be back.
    fn notices_wait(&self) -> bool {
        self.own_camera.phone && !self.shown
    }

    /// Adds a short notice; the oldest one gives way when there are too
    /// many.
    pub fn toast(&mut self, kind: ToastKind, text: impl Into<String>, now_ms: i64) {
        self.toast_until(kind, text, after(now_ms, TOAST_LIFETIME));
    }

    fn toast_until(&mut self, kind: ToastKind, text: impl Into<String>, expires_ms: i64) {
        self.last_toast = self.last_toast.wrapping_add(1);
        self.toasts.push(TimedToast {
            toast: Toast {
                id: self.last_toast,
                kind,
                text: text.into(),
            },
            expires_ms,
        });
        if self.toasts.len() > MAX_TOASTS {
            self.toasts.remove(0);
        }
    }

    /// "Join code copied".
    pub fn done(&mut self, text: impl Into<String>, now_ms: i64) {
        self.toast(ToastKind::Done, text, now_ms);
    }

    /// "Could not reach night.example.org".
    pub fn failed(&mut self, text: impl Into<String>, now_ms: i64) {
        self.toast(ToastKind::Failed, text, now_ms);
    }

    /// Whether the microphone alone is off for now. Said once, for as long
    /// as it lasts.
    pub fn microphone_is_away(&mut self, away: bool, now_ms: i64) {
        match self.microphone_away {
            MicrophoneAway::No if away => {
                self.microphone_away = MicrophoneAway::Due(after(now_ms, MICROPHONE_AWAY_AFTER));
            }
            _ if away => {}
            MicrophoneAway::Said(id) => {
                self.toasts.retain(|entry| entry.toast.id != id);
                self.microphone_away = MicrophoneAway::No;
            }
            _ => self.microphone_away = MicrophoneAway::No,
        }
    }

    /// Takes the notices away whose time is up, and adds the one whose time
    /// has come. Returns whether anything changed.
    pub fn expire_toasts(&mut self, now_ms: i64) -> bool {
        let before = self.toasts.len();
        if !self.notices_wait() {
            self.toasts.retain(|entry| entry.expires_ms > now_ms);
        }
        let left = self.toasts.len() != before;
        if let MicrophoneAway::Due(at) = self.microphone_away
            && at <= now_ms
        {
            self.toast_until(ToastKind::Failed, msg::microphone_paused(), NEVER);
            self.microphone_away = MicrophoneAway::Said(self.last_toast);
            return true;
        }
        left
    }

    /// When time next changes what is on show: a notice leaves or comes, a
    /// move takes so long that it is said, no key is seen, a camera that is
    /// to be off is not, a start that failed can be tried again, or the plugins
    /// have something to do or to say. A notice that waits for the user leaves
    /// at no time, and so begins no turn.
    pub fn next_expiry(&self) -> Option<i64> {
        let due = match self.microphone_away {
            MicrophoneAway::Due(at) => Some(at),
            _ => None,
        };
        let toasts = self.toasts.iter().filter(|_| !self.notices_wait());
        toasts
            .map(|entry| entry.expires_ms)
            .filter(|&at| at != NEVER)
            .chain(due)
            .chain(self.moving.next_due())
            .chain(self.keys.next_due())
            .chain(self.own_camera.again_at)
            .chain(self.admin.plugins.next_due())
            .chain(self.activities.next_due())
            .min()
    }
}

fn after(now_ms: i64, time: core::time::Duration) -> i64 {
    now_ms.saturating_add(i64::try_from(time.as_millis()).unwrap_or(i64::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIFETIME: i64 = TOAST_LIFETIME.as_millis() as i64;
    const AWAY: i64 = 60_000;

    fn phone() -> ViewState {
        let mut view = ViewState::new(true, "Mila");
        view.own_camera.phone = true;
        view
    }

    fn texts(view: &ViewState) -> Vec<&str> {
        let toasts = view.toasts.iter();
        toasts.map(|entry| entry.toast.text.as_str()).collect()
    }

    #[test]
    fn the_oldest_notice_gives_way() {
        let mut view = ViewState::new(true, "Mila");
        for n in 0..5 {
            view.done(format!("notice {n}"), 1000);
        }
        let shown: Vec<_> = view.toasts.iter().map(|entry| entry.toast.id).collect();
        assert_eq!(shown, [3, 4, 5]);
    }

    #[test]
    fn a_notice_leaves_when_its_time_is_up() {
        let mut view = ViewState::new(true, "Mila");
        view.done("first", 1000);
        view.failed("second", 3000);
        let first = view.next_expiry().expect("a notice is on show");
        assert!(!view.expire_toasts(first - 1));
        assert!(view.expire_toasts(first));
        assert_eq!(view.toasts.len(), 1);
        assert_eq!(view.toasts[0].toast.text, "second");
    }

    /// What was left of its time when the user went is not kept: it has its
    /// whole time again.
    #[test]
    fn a_notice_waits_for_the_user_of_a_phone_and_has_its_whole_time_then() {
        let mut view = phone();
        view.done("half read", 0);
        view.window_shown(false, LIFETIME / 2);
        view.failed("unseen", LIFETIME);
        // Nothing wakes the loop meanwhile, and a turn takes none away.
        assert_eq!(view.next_expiry(), None);
        assert!(!view.expire_toasts(AWAY));
        assert_eq!(texts(&view), ["half read", "unseen"]);

        view.window_shown(true, AWAY);
        // Said again, it does not begin their time anew.
        view.window_shown(true, AWAY + LIFETIME / 2);
        assert_eq!(view.next_expiry(), Some(AWAY + LIFETIME));
        assert!(!view.expire_toasts(AWAY + LIFETIME - 1));
        assert_eq!(texts(&view), ["half read", "unseen"]);
        assert!(view.expire_toasts(AWAY + LIFETIME));
        assert!(view.toasts.is_empty());
        assert_eq!(view.next_expiry(), None);
    }

    #[test]
    fn of_many_that_wait_the_newest_are_kept_in_their_order() {
        let mut view = phone();
        view.window_shown(false, 0);
        for n in 0..5_i64 {
            view.done(format!("notice {n}"), n * LIFETIME);
        }
        view.window_shown(true, AWAY);
        assert_eq!(texts(&view), ["notice 2", "notice 3", "notice 4"]);
    }

    #[test]
    fn the_notice_of_the_microphone_comes_while_nobody_looks_and_stays() {
        let mut view = phone();
        view.window_shown(false, 0);
        view.microphone_is_away(true, 0);
        let due = view.next_expiry().expect("it is said once");
        assert!(view.expire_toasts(due));
        assert_eq!(view.next_expiry(), None);
        view.window_shown(true, AWAY);
        assert_eq!(view.next_expiry(), None);
        assert!(!view.expire_toasts(AWAY + LIFETIME));
        assert_eq!(texts(&view), [msg::microphone_paused()]);
    }

    #[test]
    fn a_notice_of_a_computer_leaves_in_its_time_behind_the_window_too() {
        let mut view = ViewState::new(true, "Mila");
        view.done("saved", 0);
        view.window_shown(false, 0);
        assert_eq!(view.next_expiry(), Some(LIFETIME));
        view.window_shown(true, LIFETIME / 2);
        assert_eq!(view.next_expiry(), Some(LIFETIME));
        view.window_shown(false, LIFETIME / 2);
        assert!(view.expire_toasts(LIFETIME));
    }
}
