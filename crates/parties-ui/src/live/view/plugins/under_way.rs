//! What is under way for the plugins of one party, until it answers.

use std::collections::BTreeSet;

use parties_proto::limits::MAX_PLUGINS;
use parties_proto::v2::PluginInfo;

use crate::live::effect::{NamedPlugin, SaveNumber};

/// What is under way for a plugin: one thing at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginWish {
    Turn(bool),
    Approve,
    Remove,
}

/// What a session was asked for and has not answered, or has answered and no
/// list says so yet: one list, and for each of [`MAX_PLUGINS`] plugins one
/// change, one save of its settings and one wish about its channels. More than
/// that is not begun.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct UnderWay {
    list: Option<ListOnItsWay>,
    changes: Vec<PluginChange>,
    wishes: Vec<ChannelWish>,
    saves: Vec<(String, SaveNumber)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ListOnItsWay {
    number: u64,
    /// The party answered a change since: the list is from before it.
    is_old: bool,
}

/// What was asked for a plugin, until a list says what came of it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct PluginChange {
    plugin: String,
    what: PluginWish,
    /// The party did it. The list that says so is on its way.
    taken: bool,
}

/// Where a plugin is to work, as the switches of the dialog stand. The newest
/// wish is sent when the one before it was answered.
#[derive(Clone, Debug, PartialEq, Eq)]
struct ChannelWish {
    plugin: String,
    channels: BTreeSet<u64>,
    /// The switches as they stood when they were last sent.
    sent: BTreeSet<u64>,
    /// As in [`PluginChange`].
    taken: bool,
}

/// What an answer about the channels of a plugin leaves to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WishAnswered {
    /// The switches say something else by now: this is to be sent.
    Newer(BTreeSet<u64>),
    /// Nothing.
    Over,
    /// Nobody waits for it: the plugin is gone, or the session is.
    Nobodys,
}

impl UnderWay {
    pub(super) fn is_empty(&self) -> bool {
        let nothing_to_do = self.changes.is_empty() && self.wishes.is_empty();
        self.list.is_none() && nothing_to_do && self.saves.is_empty()
    }

    /// Whether a save of the settings of a plugin is on its way.
    pub(super) fn saves(&self, plugin: &str) -> bool {
        self.saves.iter().any(|(of, _)| of == plugin)
    }

    /// Begins a save, unless another of this plugin is on its way.
    pub(super) fn save_begins(&mut self, plugin: &str, save: SaveNumber) -> bool {
        if self.saves(plugin) || self.saves.len() >= MAX_PLUGINS {
            return false;
        }
        self.saves.push((plugin.to_owned(), save));
        true
    }

    /// A save is over. Whether it was on its way.
    pub(super) fn save_ends(&mut self, plugin: &str, save: SaveNumber) -> bool {
        let before = self.saves.len();
        let is_it = |(of, number): &(String, SaveNumber)| of == plugin && *number == save;
        self.saves.retain(|one| !is_it(one));
        self.saves.len() != before
    }

    pub(super) fn waits_for_a_list(&self) -> bool {
        self.list.is_some()
    }

    pub(super) fn list_begins(&mut self, number: u64) {
        self.list = Some(ListOnItsWay {
            number,
            is_old: false,
        });
    }

    /// The list of this number is on its way no more. Whether it says how
    /// things are; `None` when it is not the one that is waited for.
    pub(super) fn list_ends(&mut self, number: u64) -> Option<bool> {
        let list = self.list.take_if(|list| list.number == number)?;
        Some(!list.is_old)
    }

    /// The party answered a change: a list on its way is from before it.
    pub(super) fn hear(&mut self) {
        if let Some(list) = &mut self.list {
            list.is_old = true;
        }
    }

    /// What was taken is not waited for any more: a list says how things are,
    /// or nobody looks at one.
    pub(super) fn told(&mut self) {
        self.changes.retain(|change| !change.taken);
        self.wishes.retain(|wish| !wish.taken);
    }

    pub(super) fn change(&self, plugin: &str) -> Option<PluginWish> {
        let mut changes = self.changes.iter();
        changes.find(|one| one.plugin == plugin).map(|one| one.what)
    }

    /// Begins a change, unless another of this plugin is under way.
    pub(super) fn begin(&mut self, plugin: &str, what: PluginWish) -> bool {
        if self.change(plugin).is_some() || self.changes.len() >= MAX_PLUGINS {
            return false;
        }
        self.changes.push(PluginChange {
            plugin: plugin.to_owned(),
            what,
            taken: false,
        });
        true
    }

    /// A change is over. Whether it was under way.
    pub(super) fn end(&mut self, plugin: &str) -> bool {
        let before = self.changes.len();
        self.changes.retain(|one| one.plugin != plugin);
        self.changes.len() != before
    }

    /// The party did a change, and a list is to say so.
    pub(super) fn taken(&mut self, plugin: &str) -> Option<PluginWish> {
        let mut changes = self.changes.iter_mut();
        let change = changes.find(|one| one.plugin == plugin)?;
        change.taken = true;
        Some(change.what)
    }

    pub(super) fn wished(&self, plugin: &str) -> Option<&BTreeSet<u64>> {
        let mut wishes = self.wishes.iter();
        wishes
            .find(|one| one.plugin == plugin)
            .map(|wish| &wish.channels)
    }

    /// Lets a plugin work in these channels. Gives what is to be sent now.
    pub(super) fn wish(
        &mut self,
        plugin: &NamedPlugin,
        channels: BTreeSet<u64>,
    ) -> Option<BTreeSet<u64>> {
        let mut wishes = self.wishes.iter_mut();
        if let Some(wish) = wishes.find(|one| one.plugin == plugin.id) {
            wish.channels.clone_from(&channels);
            if !wish.taken {
                return None;
            }
            wish.taken = false;
            wish.sent.clone_from(&channels);
            return Some(channels);
        }
        if self.wishes.len() >= MAX_PLUGINS {
            return None;
        }
        self.wishes.push(ChannelWish {
            plugin: plugin.id.clone(),
            channels: channels.clone(),
            sent: channels.clone(),
            taken: false,
        });
        Some(channels)
    }

    /// The party took the channels that were sent, or refused them: then they
    /// are not asked for again. `is_told`: a list is to say so.
    pub(super) fn wish_answered(
        &mut self,
        plugin: &str,
        taken: bool,
        is_told: bool,
    ) -> WishAnswered {
        let Some(place) = self.wishes.iter().position(|one| one.plugin == plugin) else {
            return WishAnswered::Nobodys;
        };
        let wish = &mut self.wishes[place];
        if taken && wish.channels != wish.sent {
            wish.sent.clone_from(&wish.channels);
            return WishAnswered::Newer(wish.channels.clone());
        }
        wish.taken = taken;
        if !taken || !is_told {
            self.wishes.swap_remove(place);
        }
        WishAnswered::Over
    }

    /// The plugin is gone, and what was wished for it with it.
    pub(super) fn without(&mut self, plugin: &str) {
        self.wishes.retain(|wish| wish.plugin != plugin);
    }

    /// As [`without`](Self::without), of every plugin a list does not have.
    pub(super) fn only<'a>(&mut self, there: impl Iterator<Item = &'a PluginInfo> + Clone) {
        self.wishes
            .retain(|wish| there.clone().any(|info| info.id == wish.plugin));
    }
}
