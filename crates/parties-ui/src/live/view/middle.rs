//! What the middle of the window shows of the party in front.

use super::ViewState;
use crate::model::{CenterView, Prompt, SettingsPage, View};

impl ViewState {
    /// Whether the window is on this page of Settings.
    pub fn shows_settings(&self, page: SettingsPage) -> bool {
        self.onboarding.is_none() && self.view == View::Settings && self.settings_page == page
    }

    /// What the middle shows for a user who is in a room of the party in
    /// front, or is not: a room is there only while they are in one.
    pub fn middle(&self, in_room: bool) -> CenterView {
        match self.center {
            CenterView::Room if !in_room => self.fallback_center,
            center => center,
        }
    }

    /// The window shows only lists, and from now on also where nothing
    /// else is asked for: a phone has no chat beside its lists that could
    /// be in view when a room is left or another party comes to the front.
    pub fn show_lists(&mut self) {
        self.center = CenterView::Lists;
        self.fallback_center = CenterView::Lists;
    }

    /// The room goes from the middle; what else is there stays.
    pub fn leave_room_view(&mut self) {
        self.center = self.middle(false);
    }

    /// What is about one party is put away: the window turns to another
    /// party, or to none.
    pub fn leave_party_view(&mut self) {
        self.close_menus();
        self.party_settings = None;
        self.center = self.fallback_center;
        self.renaming = None;
        // A party that was being connected comes to the front by itself, at
        // any moment: a question that is not about the party in front stays
        // under the user's hand.
        self.prompt = self.prompt.take().filter(Prompt::stands_alone);
        // The streams on the canvas belong to the room of the party they
        // were watched in, and go with it. One in a window of its own
        // stays: it follows the room the user is in, whichever party is in
        // front.
        self.watched.clear_canvas();
        self.activities.pages.leave_party();
        self.share = None;
        self.camera = None;
        self.leave_chat();
        self.member_search.clear();
        let admin = core::mem::take(&mut self.admin);
        self.admin.pages = admin.pages;
        self.admin.saves = admin.saves;
        self.admin.reports = admin.reports.without_a_party();
        // What a party was asked for goes on, whichever is in front.
        self.admin.plugins = admin.plugins;
        self.admin.plugins.leave_page();
        self.admin.plugins.drop_draft();
    }
}
