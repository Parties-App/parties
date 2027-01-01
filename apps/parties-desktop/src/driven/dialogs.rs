//! The names of the file dialogs in the tools.

/// The file dialogs of the client, as `system_answer_dialog` names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialog {
    /// A key file to restore from.
    OpenKeyFile,
    /// Where the recovery phrase is saved.
    SaveRecoveryPhrase,
    /// A picture for the profile or a party.
    OpenPicture,
    /// Files to attach to a message.
    OpenAttachments,
    /// The file of a plugin, to add it to a party.
    OpenPlugin,
    /// Where a download is saved.
    SaveDownload,
}

impl Dialog {
    /// Every dialog.
    pub const ALL: [Self; 6] = [
        Self::OpenKeyFile,
        Self::SaveRecoveryPhrase,
        Self::OpenPicture,
        Self::OpenAttachments,
        Self::OpenPlugin,
        Self::SaveDownload,
    ];

    /// Its name in the tools.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::OpenKeyFile => "open_key_file",
            Self::SaveRecoveryPhrase => "save_recovery_phrase",
            Self::OpenPicture => "open_picture",
            Self::OpenAttachments => "open_attachments",
            Self::OpenPlugin => "open_plugin",
            Self::SaveDownload => "save_download",
        }
    }

    pub(super) fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|dialog| dialog.name() == name)
    }
}
