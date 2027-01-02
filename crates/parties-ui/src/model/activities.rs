//! What the plugins of the party in front run in its voice channels: the
//! lines in the list of channels, the menu "Activities" in the head of the
//! channel the user is in, and the page of one of them.
//!
//! What an activity is called and what it says of itself are words of its
//! plugin. They are one line without control characters here, and nothing
//! chooses by them.

use super::{PartyId, Picture, RoomId};

mod page;

pub use self::page::{ActivityPage, PageNotice, PageNumber, PageOffer, PageStands};

/// An activity, in whichever party: what is done to it is done to it and to
/// no other, whatever is in front by then.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ActivityRef {
    pub party: PartyId,
    /// The id the party gave it.
    pub id: u64,
}

/// What runs in the party in front, and the menus of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Activities {
    /// The voice channels where something runs, also those the user is not in.
    pub rooms: Vec<RoomActivities>,
    /// The head of the channel the user is in has the button "Activities":
    /// something can be started there or runs there.
    pub offered: bool,
    /// The menu of that button, while it is open. Never together with another
    /// menu.
    pub menu: Option<ActivityMenu>,
    /// The activity whose line has its menu open. Never together with another
    /// menu.
    pub line_menu: Option<ActivityRef>,
    /// The menu in the bar of that page is open, which a narrow one has.
    pub page_menu: bool,
    /// The page the user has open, whichever party is in front.
    pub page: Option<ActivityPage>,
}

/// What runs in one voice channel.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomActivities {
    pub room: RoomId,
    /// The name of the channel.
    pub name: String,
    /// In the order they were started.
    pub lines: Vec<ActivityLine>,
}

/// The line of an activity under its channel.
#[derive(Clone, Debug, PartialEq)]
pub struct ActivityLine {
    pub activity: ActivityRef,
    /// The picture of its plugin, once it is here.
    pub picture: Option<Picture>,
    /// What it says of itself, or its name while it says nothing.
    pub text: String,
    /// The user may end it for everybody.
    pub can_end: bool,
    /// Its page can be opened, by way of its channel.
    pub can_open: bool,
    /// Its page is open.
    pub is_open: bool,
}

/// The menu "Activities" of a voice channel.
#[derive(Clone, Debug, PartialEq)]
pub struct ActivityMenu {
    pub party: PartyId,
    pub room: RoomId,
    /// The name of the channel.
    pub name: String,
    /// What runs, then what can be started, each by name.
    pub rows: Vec<ActivityRow>,
}

/// A row of that menu: an activity that runs, or a plugin that has one.
#[derive(Clone, Debug, PartialEq)]
pub struct ActivityRow {
    /// The plugin, by its id.
    pub plugin: String,
    /// The one that runs, by the id the party gave it.
    pub activity: Option<u64>,
    pub name: String,
    pub picture: Option<Picture>,
    /// The line under the name, which says how it stands.
    pub line: String,
    pub standing: ActivityStanding,
    /// It runs, and its page can be opened.
    pub can_open: bool,
}

/// How a row of the menu stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActivityStanding {
    Runs,
    CanStart,
    /// The party was asked for it.
    Starting,
    /// It was asked for and did not start; it can be asked for again.
    Failed,
    /// Not by this user, or not now.
    CannotStart,
}

impl ActivityStanding {
    /// Whether the row has the button "Start".
    pub const fn starts(self) -> bool {
        matches!(self, Self::CanStart | Self::Failed)
    }
}

impl Activities {
    /// The page that has the whole screen.
    pub fn page_on_screen(&self) -> Option<&ActivityPage> {
        self.page.as_ref().filter(|page| page.full_screen)
    }

    /// What runs in a voice channel.
    pub fn in_room(&self, room: RoomId) -> Option<&RoomActivities> {
        self.rooms.iter().find(|entry| entry.room == room)
    }

    /// The line of an activity, and the channel it is in.
    pub fn line(&self, activity: ActivityRef) -> Option<(&RoomActivities, &ActivityLine)> {
        self.rooms.iter().find_map(|room| {
            let mut lines = room.lines.iter();
            let line = lines.find(|line| line.activity == activity)?;
            Some((room, line))
        })
    }
}
