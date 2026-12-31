//! Internals for the harnesses of `parties-fuzz`.

use std::sync::LazyLock;

use parties_identity::SigningKey;
use parties_plugin_api::Face;
use parties_proto::bytes::Bytes;
use parties_proto::prost::Message as _;
use parties_proto::v2;
use parties_proto::v2::PictureFormat;

use crate::cache::entry::Kind;
use crate::cache::seal::{CacheSecret, FileName, NONCE_LEN, ServerFolder, ServerKeys};
use crate::chat::validate::{self, Reader};
use crate::parts::PluginFace;
use crate::pictures::{self, PictureHash};

/// Opens `file` as a file of the picture cache, under keys that never
/// change. `None` for anything the cache did not seal.
#[must_use]
pub fn open_cached(file: &[u8]) -> Option<Vec<u8>> {
    let keys = keys()?;
    keys.open(
        &keys.entry(Kind::Picture, &PictureHash::of(b"entry")),
        file.to_vec(),
    )
}

/// Seals `content` the way [`open_cached`] opens it.
#[must_use]
pub fn seal_cached(content: &[u8]) -> Option<Vec<u8>> {
    let keys = keys()?;
    let entry = keys.entry(Kind::Picture, &PictureHash::of(b"entry"));
    keys.seal(&entry, [3; NONCE_LEN], content)
}

fn keys() -> Option<&'static ServerKeys> {
    static KEYS: LazyLock<Option<ServerKeys>> = LazyLock::new(|| {
        let server = SigningKey::from_seed(&[5; 32]).public_key();
        ServerKeys::derive(&CacheSecret::from_slice(&[9; 32])?, &server)
    });
    KEYS.as_ref()
}

/// Reads `name` as the name of a folder or of a file of the picture cache,
/// and gives back the name the cache would write for it.
#[must_use]
pub fn cache_name(name: &str) -> Option<String> {
    ServerFolder::from_name(name)
        .map(|folder| folder.name())
        .or_else(|| FileName::from_name(name).map(|file| file.name()))
}

/// What the client shows of a message of a plugin: the line of an activity, and
/// the answer to a command.
#[must_use]
pub fn plugin_says(face: Face, message: v2::PluginMessage) -> Option<[String; 2]> {
    let face = PluginFace::new(face, [0; 64]);
    let kind = Some(v2::plugin_text::Kind::Message(message));
    let text = v2::PluginText { kind };
    let member = |id: u64| format!("member {id}");
    let moment = |moment: &v2::PluginMoment| format!("at {}", moment.at_ms);
    let line = face.line("en", &text, member, moment)?;
    Some([line, face.answer("en", &text, member, moment)?])
}

/// The format and the size of a picture the client would keep.
#[must_use]
pub fn kept_picture(bytes: &[u8]) -> Option<(PictureFormat, u32, u32)> {
    pictures::from_kept(Bytes::copy_from_slice(bytes))?;
    pictures::inspect(bytes)
}

/// Whether the client shows `wire`, a message of a chat page or an event.
#[must_use]
pub fn shows_message(wire: v2::Message) -> bool {
    let reader = Reader {
        user_id: 7,
        everyone_role_id: 1,
        role_ids: vec![2, 3],
    };
    validate::message(wire, None, &reader).is_ok()
}

/// Whether `bytes` are a message on the wire that the client shows.
#[must_use]
pub fn shows_message_bytes(bytes: &[u8]) -> bool {
    v2::Message::decode(bytes).is_ok_and(shows_message)
}
