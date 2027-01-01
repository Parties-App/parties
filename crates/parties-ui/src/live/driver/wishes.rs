//! What the window wants of the tasks of the driver: the newest wish wins.

use tokio::sync::watch;

/// Says what is wanted now. Nobody is woken when that is what was wanted.
pub(super) fn want<Wish: PartialEq>(asked: &watch::Sender<Wish>, wish: Wish) {
    asked.send_if_modified(|asked| {
        let changed = *asked != wish;
        if changed {
            *asked = wish;
        }
        changed
    });
}
