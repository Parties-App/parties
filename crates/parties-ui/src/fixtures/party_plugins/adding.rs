//! A plugin that is added from a file, for the page of the plugins.

use super::{POKER, QUIZ_NIGHT, ability, edit, glass_plugins, plugin};
use crate::{
    fixtures::Pictures,
    model::{
        AbilitySign, AddNext, AddNumber, PluginDialog, PluginNotAdded, PluginOffered,
        PluginOnItsWay, PluginStep, Press, Prompt, ShellState,
    },
    msg,
};

const NUMBER: AddNumber = AddNumber(1);

/// A file that is read, or a plugin that is sent.
pub fn glass_plugin_on_its_way(pictures: &Pictures, step: PluginStep) -> ShellState {
    let mut state = glass_plugins(pictures, POKER);
    let name = match step {
        PluginStep::Reading => "sketch-together-1.0.0.pplug",
        PluginStep::Sending(_) | PluginStep::Checking => "Sketch Together",
    };
    edit(&mut state, |page| {
        page.adds = Press::Waits;
        page.on_its_way = Some(PluginOnItsWay {
            number: NUMBER,
            name: name.to_owned(),
            step,
        });
    });
    state
}

/// The question before a new plugin is sent, or the update of one.
pub fn glass_plugin_offered(pictures: &Pictures, is_update: bool) -> ShellState {
    let mut state = glass_plugins(pictures, if is_update { QUIZ_NIGHT } else { POKER });
    edit(&mut state, |page| page.adds = Press::Waits);
    state.prompt = Some(Prompt::Plugin(PluginDialog::Add(offered(is_update))));
    state
}

/// What the question says.
pub fn offered(is_update: bool) -> PluginOffered {
    let plays = ability(
        AbilitySign::Play,
        msg::plugins_may_play().to_owned(),
        msg::plugins_may_play_hint(),
    );
    let new = PluginOffered {
        number: NUMBER,
        name: "Sketch Together".to_owned(),
        is_update,
        about: msg::plugins_add_text("1.0.0", "Harbour Works"),
        abilities: vec![plays],
        approves: true,
    };
    let Some(quiz) = plugin(QUIZ_NIGHT).filter(|_| is_update) else {
        return new;
    };
    PluginOffered {
        name: quiz.name,
        about: msg::plugins_update_text_file("2.0.0", "1.4.0", "Harbour Works"),
        abilities: quiz.abilities.unwrap_or_default(),
        ..new
    }
}

/// A file that is no plugin.
pub fn glass_plugin_not_added(pictures: &Pictures) -> ShellState {
    let mut state = glass_plugins(pictures, POKER);
    edit(&mut state, |page| page.adds = Press::Waits);
    state.prompt = Some(Prompt::Plugin(PluginDialog::NotAdded(PluginNotAdded {
        number: NUMBER,
        title: msg::plugins_file_refused().to_owned(),
        text: msg::plugins_file_none("holiday-2026.zip"),
        next: AddNext::AnotherFile,
    })));
    state
}
