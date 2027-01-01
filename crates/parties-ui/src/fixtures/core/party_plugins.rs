//! The plugins in the fixture core: what is asked for is done at once, in
//! memory.

mod settings;

pub(super) use self::settings::{choose, take_roles};
use crate::{
    commands::PluginCommand,
    fixtures::party_plugins::{channels, edit, plugin, removal},
    l10n::list,
    model::{
        PluginDialog, PluginHead, PluginTone, PluginsOffer, PluginsState, Press, Prompt, ShellState,
    },
    msg,
};

pub(super) fn handle(state: &mut ShellState, command: PluginCommand) {
    match command {
        PluginCommand::Load => edit(state, |page| page.state = PluginsState::Ready),
        PluginCommand::Select(id) => select(state, &id),
        PluginCommand::Turn { plugin, on } => turn(state, &plugin, on),
        PluginCommand::Approve { approval, turns_on } => turn(state, &approval.plugin, turns_on),
        PluginCommand::ChooseChannels(_) => state.prompt = channels(state).map(Prompt::Plugin),
        PluginCommand::SetChannel { channel, on } => {
            let Some(Prompt::Plugin(PluginDialog::Channels(dialog))) = &mut state.prompt else {
                return;
            };
            for row in &mut dialog.channels {
                if row.channel == channel {
                    row.on = on;
                }
            }
            let on = dialog.channels.iter().filter(|row| row.on);
            let names: Vec<String> = on.map(|row| row.name.clone()).collect();
            edit(state, |page| {
                if let Some(chosen) = &mut page.chosen {
                    chosen.channels = list(&names);
                }
            });
        }
        PluginCommand::TurnSetting { .. }
        | PluginCommand::OpenChoices(_)
        | PluginCommand::ChooseRoles(_)
        | PluginCommand::ReplaceSecret(_)
        | PluginCommand::LeaveSetting(_)
        | PluginCommand::SaveSettings(_)
        | PluginCommand::ResetSettings(_) => settings::handle(state, command),
        PluginCommand::AskRemove(_) => state.prompt = removal(state).map(Prompt::Plugin),
        PluginCommand::KeepFiles(keep) => {
            if let Some(Prompt::Plugin(PluginDialog::Remove(removal))) = &mut state.prompt {
                removal.keep_files = keep;
            }
        }
        PluginCommand::LeaveRestOff => edit(state, |page| page.all_off = PluginsOffer::None),
        PluginCommand::AllowEverybody => edit(state, |page| page.nobody_may = PluginsOffer::None),
        // There is no file to choose here, and none to send.
        PluginCommand::AddFromFile
        | PluginCommand::ApproveFile(_)
        | PluginCommand::StopAdding(_)
        | PluginCommand::AddAgain(_)
        | PluginCommand::ChooseAnotherFile(_) => end_adding(state),
    }
}

/// Nothing of a file is on its way any more.
fn end_adding(state: &mut ShellState) {
    if let Some(Prompt::Plugin(PluginDialog::Add(_) | PluginDialog::NotAdded(_))) = state.prompt {
        state.prompt = None;
    }
    edit(state, |page| {
        page.adds = Press::Acts;
        page.on_its_way = None;
    });
}

/// Shows a plugin of the list, on or off as its row says.
fn select(state: &mut ShellState, id: &str) {
    edit(state, |page| {
        let Some(row) = page.rows.iter().find(|row| row.id == id) else {
            return;
        };
        let turned = [(msg::plugins_is_on(), true), (msg::plugins_is_off(), false)];
        let turned = turned.into_iter().find(|(stands, _)| row.stands == *stands);
        if let Some(mut chosen) = plugin(id) {
            if let Some((_, on)) = turned {
                stands_turned(&mut chosen, on);
            }
            page.chosen = Some(chosen);
        }
    });
}

fn stands_turned(chosen: &mut crate::model::PluginDetail, on: bool) {
    chosen.head = PluginHead::Switch {
        on,
        press: Press::Acts,
    };
    chosen.notices.clear();
}

fn turn(state: &mut ShellState, id: &str, on: bool) {
    edit(state, |page| {
        if let Some(row) = page.rows.iter_mut().find(|row| row.id == id) {
            let stands = if on {
                msg::plugins_is_on()
            } else {
                msg::plugins_is_off()
            };
            stands.clone_into(&mut row.stands);
            row.tone = PluginTone::Muted;
        }
        if let Some(chosen) = page.chosen.as_mut().filter(|chosen| chosen.id == id) {
            stands_turned(chosen, on);
        }
    });
}

/// "Remove" in its dialog: the plugin goes, and the next is on show.
pub(super) fn remove(state: &mut ShellState, dialog: &PluginDialog) {
    let PluginDialog::Remove(removal) = dialog else {
        return;
    };
    let id = removal.plugin.clone();
    edit(state, |page| {
        let place = page.rows.iter().position(|row| row.id == id);
        page.rows.retain(|row| row.id != id);
        let next = place.and_then(|place| page.rows.get(place).or(page.rows.last()));
        page.chosen = next.and_then(|row| plugin(&row.id));
    });
}
