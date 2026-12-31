//! What becomes of a command while the session is not connected.

use super::{Idle, SessionTask};
use crate::error::RequestError;
use crate::session::Command;
use crate::session::requests::Asked;

impl SessionTask {
    /// Answers a command while the session is not connected.
    pub(super) fn offline(&mut self, command: Command) -> Option<Idle> {
        match command {
            Command::Request(Asked { reply, .. }) | Command::Bulk { reply, .. } => {
                let _ = reply.send(Err(RequestError::NotConnected));
                None
            }
            Command::ChangeRoom {
                to,
                pressed,
                decode_codecs,
                reply,
            } => {
                self.change_room_offline(to, pressed, decode_codecs, reply);
                None
            }
            // The chat goes on without a connection as far as it can: a
            // chat opens empty, a read marker moves and is sent later, a
            // message fails.
            Command::Chat(command) => {
                self.chat_command(None, command);
                None
            }
            Command::Transfer(command) => {
                self.transfer_command(command);
                None
            }
            // Nothing is shared or watched without a connection.
            Command::Video(command) => {
                self.video_command(None, command);
                None
            }
            Command::PluginPackage(package) => {
                self.send_plugin(None, package);
                None
            }
            Command::Page(command) => {
                self.page_command(command);
                None
            }
            Command::Part(ask) => {
                self.part_asked(ask);
                None
            }
            Command::FetchPicture(hash) => {
                self.picture_wanted(hash);
                None
            }
            // Kept for the next connection.
            Command::FetchInline(wanted) => {
                self.inline_wanted(wanted);
                None
            }
            Command::OwnPicture { picture, reply } => {
                self.own_picture(None, picture, reply);
                None
            }
            Command::ServerPicture { picture, reply } => {
                self.server_picture(None, picture, reply);
                None
            }
            Command::VoiceFlags(press) => {
                self.change_flags_offline(press);
                None
            }
            Command::Reconnect => Some(Idle::Reconnect),
            Command::Close { done } => Some(Idle::Shutdown(Some(done))),
        }
    }
}
