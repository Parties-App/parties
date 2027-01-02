//! The server around the plugin, in its sandbox. In a test there is
//! `testing/party.rs` in its place.

use super::{Channel, PictureError, PostError, Right, RoleAnswer, StartError, Value};
use crate::text::Text;
use crate::wit::server::parties::plugin::activities::{self, Status};
use crate::wit::server::parties::plugin::{chat, commands, party, settings, time, views};
use crate::wit::server::wasi::random::random::get_random_bytes;
use crate::{ActivityId, ChannelId, Member, MemberId, ViewId};

/// The most random bytes the system is asked for at once.
const MAX_RANDOM_LEN: usize = 1024 * 1024;

pub(crate) struct Outside;

impl Outside {
    pub(crate) fn now(&self) -> u64 {
        time::now()
    }

    pub(crate) fn log(&self, line: &str) {
        eprintln!("{line}");
    }

    pub(crate) fn folder(&self) -> &str {
        "/"
    }

    pub(crate) fn fill_random(&self, bytes: &mut [u8]) {
        let mut rest = bytes;
        while !rest.is_empty() {
            let some = get_random_bytes(rest.len().min(MAX_RANDOM_LEN) as u64);
            let (filled, left) = rest.split_at_mut(some.len().min(rest.len()));
            filled.copy_from_slice(&some[..filled.len()]);
            rest = left;
        }
    }

    pub(crate) fn send(&self, view: ViewId, data: &[u8]) -> Result<(), views::SendError> {
        views::send(view, data)
    }

    pub(crate) fn send_all(
        &self,
        activity: ActivityId,
        data: &[u8],
    ) -> Result<(), views::SendError> {
        views::send_all(activity, data)
    }

    pub(crate) fn set_picture(
        &self,
        activity: ActivityId,
        name: &str,
        data: &[u8],
    ) -> Result<(), PictureError> {
        views::set_picture(activity, name, data)
    }

    pub(crate) fn start_activity(
        &self,
        channel: ChannelId,
        by: MemberId,
    ) -> Result<ActivityId, StartError> {
        activities::start(channel, by)
    }

    pub(crate) fn end_activity(&self, activity: ActivityId) {
        activities::end(activity);
    }

    pub(crate) fn set_status(&self, activity: ActivityId, status: Option<&Status>) {
        activities::set_status(activity, status);
    }

    pub(crate) fn members(&self, ids: &[MemberId]) -> Vec<Member> {
        party::members(ids)
    }

    pub(crate) fn channels(&self) -> Vec<Channel> {
        party::channels()
    }

    pub(crate) fn in_voice(&self, channel: ChannelId) -> Vec<Member> {
        party::in_voice(channel)
    }

    pub(crate) fn allowed(&self, member: MemberId, channel: ChannelId, right: Right) -> bool {
        party::allowed(member, channel, right)
    }

    pub(crate) fn has_role_of(&self, member: MemberId, setting: &str) -> RoleAnswer {
        party::has_role_of(member, setting)
    }

    pub(crate) fn setting(&self, key: &str) -> Option<Value> {
        settings::get(key)
    }

    pub(crate) fn answer(&self, command: u64, answer: Result<Text, Text>) -> bool {
        commands::answer(command, answer.as_ref())
    }

    pub(crate) async fn post(&self, channel: ChannelId, text: &str) -> Result<u64, PostError> {
        chat::post(channel, text.to_owned()).await
    }

    pub(crate) async fn delete(&self, message: u64) -> Result<(), PostError> {
        chat::delete(message).await
    }
}
