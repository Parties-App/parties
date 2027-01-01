//! What takes its height as it comes or gives it back as it goes: a keyframe
//! needs the height it goes to and from, so only what has a known one can.

use crate::theme::metrics::{
    KEY_REQUEST_GAP, KEY_REQUEST_HEIGHTS, LIST_ROW_SLOTS, TOAST_GAP, TOAST_HEIGHTS,
};

/// The rows that leave a list by giving their place back.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ListRow {
    /// A member under the voice room the user is in, or an activity there.
    RoomMember,
    /// The same under another voice room.
    RoomMemberApart,
    /// A row of the members panel.
    Member,
}

impl ListRow {
    pub(super) const ALL: [Self; 3] = [Self::RoomMember, Self::RoomMemberApart, Self::Member];

    /// What the row takes of its list, the gap that parts it from the
    /// next one included.
    pub const fn slot_height(self) -> f32 {
        LIST_ROW_SLOTS[self as usize]
    }
}

/// How many lines a notice has, which decides its height.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NoticeLines {
    One,
    Two,
    Three,
    /// The banner of a reconnect.
    Banner,
}

impl NoticeLines {
    pub(super) const ALL: [Self; 4] = [Self::One, Self::Two, Self::Three, Self::Banner];

    /// The height of the notice itself.
    pub const fn height(self) -> f32 {
        TOAST_HEIGHTS[self as usize]
    }

    /// The height of the notice with the gap under it: what its place in
    /// the column takes.
    pub const fn slot_height(self) -> f32 {
        self.height() + TOAST_GAP
    }
}

/// How many lines the card that asks for a key has, which decides its height.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum KeyRequestLines {
    /// The title alone.
    One,
    /// The title, and a line under it.
    Two,
}

impl KeyRequestLines {
    pub(super) const ALL: [Self; 2] = [Self::One, Self::Two];

    /// The height of the card itself.
    pub const fn height(self) -> f32 {
        KEY_REQUEST_HEIGHTS[self as usize]
    }

    /// The height of the card with the gap that parts it from the voice block.
    pub const fn slot_height(self) -> f32 {
        self.height() + KEY_REQUEST_GAP
    }
}
