//! The title of the window of a stream: whose stream it is, in the words its
//! tile has in the strip. The taskbar shows it, and tells the windows apart by
//! it.

use parties_proto::{limits::MAX_DISPLAY_NAME_CHARS, text::is_forbidden_in_names};

use super::super::stream_tile::stream_words;
#[cfg(feature = "window")]
use crate::model::ShellState;
use crate::{
    model::{StreamName, UserId, VoiceRoom},
    msg,
};

/// The title of the window of `stream` in `state`, for a window that opens.
#[cfg(feature = "window")]
pub(crate) fn title_in(state: &ShellState, stream: StreamName) -> String {
    let elsewhere = state.voice_elsewhere.as_ref();
    let room = state.me.room_of_voice(&state.voice_rooms, elsewhere);
    title(room, state.me.voice_user, stream)
}

/// The title of the window of `stream`, which is shared into `room`. `me` is
/// the user as the party of that room knows them.
pub(super) fn title(room: Option<&VoiceRoom>, me: UserId, (owner, source): StreamName) -> String {
    let members = room.map_or(&[][..], |room| &room.members);
    let member = members.iter().find(|member| member.user == owner);
    let name = member.map(|member| shown(&member.name)).unwrap_or_default();
    if name.is_empty() && owner != me {
        return msg::pop_out_title().to_owned();
    }
    stream_words(&name, source, owner == me)
}

/// A name for the system to show. It is what a member calls themself: it has
/// none of the characters a name may not have, those that turn the line around
/// among them, and is no longer than one may be.
fn shown(name: &str) -> String {
    let characters = name.chars().filter(|it| !is_forbidden_in_names(*it));
    let name: String = characters.take(MAX_DISPLAY_NAME_CHARS).collect();
    name.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_shown_without_what_nobody_sees_and_no_longer_than_one_may_be() {
        assert_eq!(shown("Ivan"), "Ivan");
        assert_eq!(shown(" Iv\u{0}an\r\n\u{202e}\t"), "Ivan");
        assert_eq!(shown("\u{200b}\u{7}\n"), "");
        let long = "ж".repeat(10_000);
        assert_eq!(shown(&long).chars().count(), MAX_DISPLAY_NAME_CHARS);
    }
}
