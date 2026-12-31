//! Plugins in the chat and what the Storage page says is kept, for `--open`.

use parties_ui::{
    Command, ShellModel,
    fixtures::{
        self,
        plugins::{MESSAGE_PLUGIN, glass_plugin_chat},
    },
};

/// Opens what `name` says about plugins. Whether there is such a thing.
pub fn open(model: &ShellModel, name: &str) -> bool {
    if let Some(storage) = name
        .strip_prefix("storage-")
        .and_then(fixtures::glass_storage)
    {
        let mut state = model.snapshot();
        state.storage = storage;
        model.apply(state);
        return true;
    }
    let and_then = match name {
        "plugin-chat" => None,
        "plugin-pinned" => Some(Command::TogglePinned),
        "plugin-reply" => Some(Command::ReplyTo(MESSAGE_PLUGIN)),
        "plugin-menu" => Some(Command::OpenMessageMenu(MESSAGE_PLUGIN)),
        _ => return false,
    };
    model.apply(glass_plugin_chat(&super::pictures()));
    if let Some(command) = and_then {
        model.dispatch(command);
    }
    true
}
