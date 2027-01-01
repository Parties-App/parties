//! The editor of the Channels page: which channel it is about, and what is
//! changed of it.

use parties_proto::v2::{self, delete_overwrite, overwrite::Target};

use crate::live::effect::{Effect, PartyRequest, SettingsSave, Then};
use crate::live::project::{admin_channel, channel_row, overrides};
use crate::live::route::{ask, front};
use crate::live::source::{PartyData, SessionSource, Sources};
use crate::live::view::{ChannelDraft, ViewState};
use crate::model::{
    AdminChannel, ChannelOverride, ListField, PartySettingsPage, PickPurpose, Prompt, RoleId,
    channel_name_kept, topic_kept,
};
use crate::msg;

#[cfg(test)]
mod tests;

/// The channel in the editor, for what is done to it there. `None` while the
/// party does not have the one that is on show: it went in this very turn, or
/// the channels are not here yet.
pub(in crate::live) fn edited_channel(data: &PartyData, view: &ViewState) -> Option<AdminChannel> {
    let chosen = view.admin.channel;
    let is_there = chosen.is_none_or(|channel| channel_row(data, channel).is_some());
    admin_channel(data, view).filter(|_| is_there)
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
    view.admin.awaited_channel.forget();
    // The fields keep what the user typed for the channel they are on.
    if view.admin.channel != Some(channel) {
        show_channel(view, channel);
    }
}

/// Puts a channel into the editor, with its own texts in the fields. What was
/// open for the one before closes.
fn show_channel(view: &mut ViewState, channel: AdminChannel) {
    close_what_is_open(view);
    view.admin.channel = Some(channel);
    view.admin.override_target = None;
    view.admin.extra_overrides.clear();
    view.admin.channel_texts = ChannelDraft::default();
}

fn close_what_is_open(view: &mut ViewState) {
    view.prompt.take_if(|prompt| adds_an_override(prompt));
    let of_it = |list: &mut ListField| *list == ListField::ChannelUserLimit;
    view.open_list.take_if(of_it);
}

/// The channel on show stays while the party has it, wherever the others
/// move. When it goes, the first is on show, with its own texts in the
/// fields: what was typed went with the channel it was typed for. One that
/// the user just made is on show once the party tells of it.
pub(in crate::live::route) fn channel_upkeep(view: &mut ViewState, sources: &Sources) {
    let Some((party, session)) = front(view, sources) else {
        return;
    };
    let data = &session.data;
    // Every party has `everyone`: what this one has is not here yet.
    if data.roles.is_empty() {
        return;
    }
    let is_open = view.party_settings == Some(PartySettingsPage::Channels);
    let is_there = |channel: &AdminChannel| channel_row(data, *channel).is_some();
    if let Some(made) = view.admin.awaited_channel.arrived(is_open, is_there) {
        show_channel(view, made);
    }
    let gone = view.admin.channel.take_if(|channel| !is_there(channel));
    if gone.is_some() {
        close_what_is_open(view);
    }
    if is_open
        && view.admin.channel.is_none()
        && let Some(first) = admin_channel(data, view)
    {
        show_channel(view, first);
    }
    let row = view.admin.channel.and_then(|it| channel_row(data, it));
    if let Some(row) = row {
        let is_saving = view.admin.saves.of_the_channel(party, row.id);
        view.admin.channel_texts.follow(row, is_saving);
        // Once its overrides are gone, those of `everyone` are on show.
        let list = overrides(data, row, &view.admin.extra_overrides);
        let is_gone = |target: &mut RoleId| list.iter().all(|entry| entry.role != *target);
        view.admin.override_target.take_if(is_gone);
    }
}

/// Takes what was typed into the name and topic fields as the channel's. Only
/// what was changed is sent, and not what is on its way already: a field that
/// was not touched takes nothing back that somebody else changed. An empty
/// name gets the name back.
pub(super) fn commit_channel(
    view: &mut ViewState,
    (party, session): (u64, &SessionSource),
) -> Vec<Effect> {
    let data = &session.data;
    let Some(row) = edited_channel(data, view).and_then(|channel| channel_row(data, channel))
    else {
        return Vec::new();
    };
    let texts = &mut view.admin.channel_texts;
    texts.follow(row, view.admin.saves.of_the_channel(party, row.id));
    let name = texts.name.wanted(channel_name_kept);
    let name = name.filter(|name| !name.trim().is_empty());
    let topic = texts.topic.wanted(topic_kept);
    // The fields show the texts as the party will keep them.
    texts.name.send(name.clone(), &row.name);
    texts.topic.send(topic.clone(), &row.topic);
    if name.is_none() && topic.is_none() {
        return Vec::new();
    }
    let save = SettingsSave::Channel(row.id);
    view.admin.saves.begin(party, save);
    let update = v2::UpdateChannel {
        channel_id: row.id,
        base_revision: row.revision,
        name,
        topic,
        ..v2::UpdateChannel::default()
    };
    vec![ask(
        party,
        session,
        PartyRequest::UpdateChannel(update),
        msg::failed_save_channel(),
        Then::Saved(save),
    )]
}

/// Allows or denies a permission for a role in a channel, or leaves it to the
/// role: the ones the press was drawn for, and nothing when one of them is
/// gone. Each change is sent at once: the page has no "save".
pub(super) fn set_override(
    view: &mut ViewState,
    (party, session): (u64, &SessionSource),
    (channel, role): (AdminChannel, RoleId),
    change: impl FnOnce(&mut ChannelOverride),
) -> Vec<Effect> {
    let data = &session.data;
    let Some(row) = channel_row(data, channel) else {
        return Vec::new();
    };
    let list = overrides(data, row, &[role]);
    let Some(mut entry) = list.into_iter().find(|entry| entry.role == role) else {
        return Vec::new();
    };
    let before = entry;
    change(&mut entry);
    if entry == before {
        return Vec::new();
    }
    let ChannelOverride { role, allow, deny } = entry;
    // The role stays in the list when its last override is taken away.
    let extra = &mut view.admin.extra_overrides;
    if view.admin.channel == Some(channel) && !extra.contains(&role) {
        extra.push(role);
    }
    let request = if allow.is_empty() && deny.is_empty() {
        PartyRequest::DeleteOverwrite(v2::DeleteOverwrite {
            channel_id: row.id,
            base_revision: row.revision,
            target: Some(delete_overwrite::Target::RoleId(role.0)),
        })
    } else {
        PartyRequest::SetOverwrite(v2::SetOverwrite {
            channel_id: row.id,
            base_revision: row.revision,
            overwrite: Some(v2::Overwrite {
                target: Some(Target::RoleId(role.0)),
                allow: allow.bits(),
                deny: deny.bits(),
            }),
        })
    };
    vec![ask(
        party,
        session,
        request,
        msg::failed_save_overrides(),
        Then::Nothing,
    )]
}

/// Whether a dialog asks for a role to add to the channel in the editor.
fn adds_an_override(prompt: &Prompt) -> bool {
    let Prompt::Pick(picker) = prompt else {
        return false;
    };
    matches!(picker.purpose, PickPurpose::OverrideRole { .. })
}
