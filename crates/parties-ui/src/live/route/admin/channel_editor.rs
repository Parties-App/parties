//! Which channel the editor of the Channels page is about.

use crate::live::project::plugins::channel_id;
use crate::live::project::{admin_channel, channel_row, overrides};
use crate::live::route::front;
use crate::live::source::{PartyData, Sources};
use crate::live::view::ViewState;
use crate::model::{AdminChannel, ListField, PartySettingsPage, PickPurpose, Prompt, RoleId};

#[cfg(test)]
mod tests;

/// The channel in the editor, for what is done to it. `None` when the one
/// that was chosen went since the window was drawn: what was pressed for it
/// is meant for no other.
pub(in crate::live) fn edited_channel(data: &PartyData, view: &ViewState) -> Option<AdminChannel> {
    let chosen = view.admin.channel;
    let is_there = chosen.is_none_or(|channel| channel_row(data, channel).is_some());
    admin_channel(data, view).filter(|_| is_there)
}

/// Puts the name and the topic of the channel in the editor into their
/// fields.
pub(in crate::live::route) fn fill_channel_fields(view: &mut ViewState, data: &PartyData) {
    let row = admin_channel(data, view).and_then(|channel| channel_row(data, channel));
    view.admin.channel_name = row.map(|row| row.name.clone()).unwrap_or_default();
    view.admin.channel_topic = row.map(|row| row.topic.clone()).unwrap_or_default();
}

/// Puts a channel into the editor of the Channels page.
pub(in crate::live::route) fn select_channel(
    view: &mut ViewState,
    data: &PartyData,
    channel: AdminChannel,
) {
    if channel_row(data, channel).is_none() {
        return;
    }
    // The fields keep what the user typed for the channel they are on.
    if view.admin.channel != Some(channel) {
        show_channel(view, data, channel);
    }
}

/// Puts a channel into the editor, with its own texts in the fields.
fn show_channel(view: &mut ViewState, data: &PartyData, channel: AdminChannel) {
    view.admin.channel = Some(channel);
    view.admin.override_target = None;
    view.admin.extra_overrides.clear();
    fill_channel_fields(view, data);
}

/// The channel on show stays while the party has it, wherever the others
/// move. When it goes, the first is on show, with its own texts in the
/// fields: what was typed went with the channel it was typed for.
pub(in crate::live::route) fn channel_upkeep(view: &mut ViewState, sources: &Sources) {
    let Some((_, session)) = front(view, sources) else {
        return;
    };
    let data = &session.data;
    // Every party has `everyone`: what this one has is not here yet.
    if data.roles.is_empty() {
        return;
    }
    let before = core::mem::replace(&mut view.admin.channels_before, data.channels.clone());
    // One that the user just made is not gone: the party tells of it yet.
    let is_gone = |channel: &AdminChannel| {
        channel_row(data, *channel).is_none() && before.contains(channel_id(*channel))
    };
    if view
        .admin
        .channel
        .take_if(|channel| is_gone(channel))
        .is_some()
    {
        view.prompt.take_if(|prompt| adds_an_override(prompt));
        let of_it = |list: &mut ListField| *list == ListField::ChannelUserLimit;
        view.open_list.take_if(of_it);
    }
    let is_open = view.party_settings == Some(PartySettingsPage::Channels);
    if is_open
        && view.admin.channel.is_none()
        && let Some(first) = admin_channel(data, view)
    {
        show_channel(view, data, first);
    }
    // Once its overrides are gone, those of `everyone` are on show.
    let row = view.admin.channel.and_then(|it| channel_row(data, it));
    if let Some(row) = row {
        let list = overrides(data, row, &view.admin.extra_overrides);
        let is_gone = |target: &mut RoleId| list.iter().all(|entry| entry.role != *target);
        view.admin.override_target.take_if(is_gone);
    }
}

/// Whether a dialog asks for a role to add to the channel in the editor.
fn adds_an_override(prompt: &Prompt) -> bool {
    let Prompt::Pick(picker) = prompt else {
        return false;
    };
    matches!(picker.purpose, PickPurpose::OverrideRole { .. })
}
