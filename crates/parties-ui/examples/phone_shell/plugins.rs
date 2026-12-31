//! The views with messages of plugins, and what the page "Storage" says is
//! kept.

use parties_ui::{
    Command,
    fixtures::{
        self, Pictures,
        plugins::{MESSAGE_PLUGIN, MESSAGE_PLUGIN_LONG, glass_plugin_chat},
    },
    model::ShellState,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plugins {
    Chat,
    /// An answer to the plugin with the long name.
    Answer,
    Sheet,
    Stored,
    StoredNothing,
    StoredNowhere,
}

impl Plugins {
    pub const ALL: [Self; 6] = [
        Self::Chat,
        Self::Answer,
        Self::Sheet,
        Self::Stored,
        Self::StoredNothing,
        Self::StoredNowhere,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Chat => "plugin-chat",
            Self::Answer => "plugin-answer",
            Self::Sheet => "plugin-sheet",
            Self::Stored => "storage",
            Self::StoredNothing => "storage-nothing",
            Self::StoredNowhere => "storage-no-place",
        }
    }

    pub fn state(self, pictures: &Pictures) -> ShellState {
        let kept = match self {
            Self::Chat | Self::Answer | Self::Sheet => {
                return glass_plugin_chat(pictures);
            }
            Self::Stored => "both",
            Self::StoredNothing => "nothing",
            Self::StoredNowhere => "no-place",
        };
        let mut state = fixtures::glass_shell(pictures);
        if let Some(storage) = fixtures::glass_storage(kept) {
            state.storage = storage;
        }
        state
    }

    pub const fn presses(self) -> &'static [&'static str] {
        match self {
            Self::Chat | Self::Answer | Self::Sheet => &["phone-tab-chat", "phone-chat-2"],
            _ => &["phone-tab-you", "phone-tab-you", "phone-you-storage"],
        }
    }

    pub fn sends(self) -> Option<Command> {
        match self {
            Self::Answer => Some(Command::ReplyTo(MESSAGE_PLUGIN_LONG)),
            Self::Sheet => Some(Command::OpenMessageMenu(MESSAGE_PLUGIN)),
            _ => None,
        }
    }

    pub const fn shows(self) -> &'static str {
        match self {
            Self::Chat => "phone-messages",
            Self::Answer => "phone-reply",
            Self::Sheet => "phone-message-author",
            _ => "phone-storage-kept",
        }
    }
}
