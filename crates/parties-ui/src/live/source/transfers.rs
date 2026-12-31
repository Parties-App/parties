//! A file on its way, as the window shows it.

use parties_core::{Transfer, TransferKind, TransferStatus};

/// An upload or a download of a session, as the window shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TransferData {
    /// The number of the transfer in its session.
    pub id: u64,
    pub kind: TransferKind,
    /// The name of the file. Data, not a path.
    pub name: String,
    /// The length of the file in bytes; 0 while an upload has not been
    /// read.
    pub size: u64,
    pub transferred: u64,
    pub status: TransferStatus,
    /// What the party found the file to be (`type/subtype`), once it has
    /// all of an upload; empty until then, and for a download. A word of
    /// the party: it chooses the sign of the file and nothing else.
    pub media_type: String,
}

impl TransferData {
    /// The parts of a transfer the window shows.
    pub fn of(transfer: &Transfer) -> Self {
        Self {
            id: transfer.id.get(),
            kind: transfer.kind,
            name: transfer.name.clone(),
            size: transfer.size,
            transferred: transfer.transferred,
            status: transfer.status.clone(),
            media_type: transfer
                .attachment
                .as_ref()
                .map(|attachment| attachment.media_type.clone())
                .unwrap_or_default(),
        }
    }

    /// How far the transfer is, in percent.
    pub fn percent(&self) -> u8 {
        if self.size == 0 {
            return 0;
        }
        let done = u128::from(self.transferred.min(self.size)) * 100 / u128::from(self.size);
        u8::try_from(done).unwrap_or(100)
    }
}
