//! The menus of the user's own controls: at most one of them is open.

use lurq::core::Signal;

use super::{ShellModel, set_if_changed};
use crate::model::VoiceBlockMenu;

const ALL: [VoiceBlockMenu; 3] = [
    VoiceBlockMenu::Stream,
    VoiceBlockMenu::Presence,
    VoiceBlockMenu::Sound,
];

/// Whether each of them is open. The toolkit closes one by writing `false`.
pub(super) struct VoiceMenus {
    stream: Signal<bool>,
    presence: Signal<bool>,
    sound: Signal<bool>,
}

impl VoiceMenus {
    pub(super) fn new(open: Option<VoiceBlockMenu>) -> Self {
        let is_open = |menu| Signal::new(open == Some(menu));
        Self {
            stream: is_open(VoiceBlockMenu::Stream),
            presence: is_open(VoiceBlockMenu::Presence),
            sound: is_open(VoiceBlockMenu::Sound),
        }
    }

    pub(super) const fn signal(&self, menu: VoiceBlockMenu) -> &Signal<bool> {
        match menu {
            VoiceBlockMenu::Stream => &self.stream,
            VoiceBlockMenu::Presence => &self.presence,
            VoiceBlockMenu::Sound => &self.sound,
        }
    }

    /// The one that is open. A render that asks follows all of them.
    fn open(&self) -> Option<VoiceBlockMenu> {
        let open = ALL.map(|menu| self.signal(menu).get());
        ALL.into_iter()
            .zip(open)
            .find_map(|(menu, is_open)| is_open.then_some(menu))
    }

    /// The same for who does not follow it.
    pub(super) fn open_now(&self) -> Option<VoiceBlockMenu> {
        let is_open = |menu: &VoiceBlockMenu| self.signal(*menu).get_untracked();
        ALL.into_iter().find(is_open)
    }

    /// Opens what the state says is open, and closes the rest.
    pub(super) fn follow(&self, open: Option<VoiceBlockMenu>) {
        self.follow_over(open, None);
    }

    /// [`Self::follow`] of a state that was made from one with `base` open: a
    /// menu that is the same in both is the toolkit's.
    pub(super) fn follow_changed(
        &self,
        open: Option<VoiceBlockMenu>,
        base: Option<VoiceBlockMenu>,
    ) {
        self.follow_over(open, Some(base));
    }

    fn follow_over(&self, open: Option<VoiceBlockMenu>, base: Option<Option<VoiceBlockMenu>>) {
        let follow = |menu| {
            let is_open = open == Some(menu);
            let is_kept = base.is_some_and(|base| (base == Some(menu)) == is_open);
            if !is_kept {
                set_if_changed(self.signal(menu), is_open);
            }
        };
        // Close before opening, so that two are never open together, not even
        // between two signal writes.
        ALL.into_iter()
            .filter(|menu| open != Some(*menu))
            .for_each(follow);
        open.into_iter().for_each(follow);
    }
}

impl ShellModel {
    pub fn open_menu(&self) -> Option<VoiceBlockMenu> {
        self.inner.signals.voice_menus.open()
    }

    /// Whether the Stream menu is open. lurq closes a popup by writing
    /// `false` here when the user presses outside it or presses Escape.
    pub fn stream_menu_signal(&self) -> Signal<bool> {
        self.inner.signals.voice_menus.stream.clone()
    }

    /// Whether the presence menu is open; see [`Self::stream_menu_signal`].
    pub fn presence_menu_signal(&self) -> Signal<bool> {
        self.inner.signals.voice_menus.presence.clone()
    }

    /// Whether the menu of the ways a phone is heard by is open; see
    /// [`Self::stream_menu_signal`].
    pub fn sound_menu_signal(&self) -> Signal<bool> {
        self.inner.signals.voice_menus.sound.clone()
    }
}
