//! What the plugins of a party run in its voice channels: the lines in the
//! list of channels ([`RoomActivities`]), and the button and the menu
//! "Activities" in the head of a channel ([`ActivitiesButton`]).
//!
//! Nothing here opens the page of an activity: a line takes no press and a
//! row that runs has no button until there is a page to open.

mod lines;
mod menu;

pub(super) use self::lines::{RoomActivities, RoomActivitiesProps};
pub(super) use self::menu::{ActivitiesButton, ActivitiesButtonProps};
