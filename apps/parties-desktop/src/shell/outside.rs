//! What the window's core hands to the system through the shell: a text for
//! the clipboard, an address for the browser, a question for a file, a stream
//! for the whole screen.

use std::sync::Arc;

use parties_ui::live::{self, FileRequest};

use super::Inner;
use crate::services::{Browser, Clipboard, FileDialogs};

/// Fills the screen with the main window, or ends that.
pub(super) fn fills(inner: &Arc<Inner>) -> live::FullScreen {
    // Weak: the live core holds this, and the shell holds the live core.
    let inner = Arc::downgrade(inner);
    Arc::new(move |on: bool| {
        if let Some(inner) = inner.upgrade() {
            inner.set_full_screen(on);
        }
    })
}

/// Puts the texts the user copies on `clipboard`.
pub(super) fn copies(clipboard: Arc<dyn Clipboard>) -> live::Clipboard {
    Arc::new(move |text: &str| {
        if let Err(error) = clipboard.set_text(text) {
            tracing::warn!(%error, "the clipboard did not take a text");
        }
    })
}

/// Asks for files in `dialogs`. Called on the blocking pool: a dialog may stay
/// open.
pub(super) fn chooses(dialogs: Arc<dyn FileDialogs>) -> live::ChooseFiles {
    Arc::new(move |request: &FileRequest, _: &dyn Fn()| {
        Ok(match request {
            FileRequest::Attach { .. } => dialogs.open_attachments(),
            FileRequest::Picture => dialogs.open_picture().into_iter().collect(),
            // A computer takes no photos, and never said that it does.
            FileRequest::Photo => Vec::new(),
            FileRequest::Plugin => dialogs.open_plugin().into_iter().collect(),
            FileRequest::Save { name, .. } => Vec::from_iter(dialogs.save_download(name)),
        })
    })
}

/// Opens the links of messages in `browser`. The log says why one did not
/// open and never which: it is text of a chat.
pub(super) fn opens(browser: Arc<dyn Browser>) -> live::OpenLink {
    Arc::new(move |address: &str| match browser.open(address) {
        Ok(()) => true,
        Err(error) => {
            tracing::warn!(%error, "a link could not be opened");
            false
        }
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::services::fake::FakeDialogs;

    /// "Add from a file" opens the dialog for plugins and no other.
    #[test]
    fn a_plugin_is_asked_for_in_its_own_dialog() {
        let dialogs = Arc::new(FakeDialogs::default());
        let file = PathBuf::from("poker.pplug");
        *dialogs.plugin_file.lock().unwrap() = Some(file.clone());
        let choose = chooses(Arc::clone(&dialogs) as Arc<dyn FileDialogs>);
        let ask = || choose(&FileRequest::Plugin, &|| {}).unwrap();
        assert_eq!(ask(), [file]);
        // The user closes the second one.
        assert!(ask().is_empty());
        assert_eq!(dialogs.asked(), ["plugin", "plugin"]);
    }
}
