//! What a server part in a test asks and does, and what the server answers.

use std::collections::BTreeSet;

use parties_proto::limits::{MAX_PAGE_PICTURES, MAX_PAGE_PICTURES_LEN};
use parties_proto::plugins::page::{check_picture_name, is_picture};
use parties_proto::plugins::{check_answer_text, check_status};
use parties_proto::text::{max_message_chars, message};
use parties_proto::v2::ActivityStatus;

use super::{Answer, Post, TestParty};
use crate::server::{Channel, PictureError, PostError, Right, RoleAnswer, StartError, Value};
use crate::testing::node;
use crate::wit::server::parties::plugin::activities::Status;
use crate::wit::server::parties::plugin::views::SendError;
use crate::{ActivityId, ChannelId, Member, MemberId, ViewId};

/// The server, as a server part in a test reaches it. In the sandbox there is
/// `server/outside.rs` in its place.
///
/// What the server refuses is refused here, by the same rules
/// (`parties_proto`). `testing.rs` says what is not seen here.
pub(crate) struct Outside {
    pub(super) party: TestParty,
    pub(super) folder: String,
}

impl Outside {
    pub(crate) fn now(&self) -> u64 {
        self.party.now()
    }

    pub(crate) fn log(&self, line: &str) {
        self.party.world().log.push(line.to_owned());
    }

    pub(crate) fn folder(&self) -> &str {
        &self.folder
    }

    /// SplitMix64: enough to shuffle the same cards in every run.
    pub(crate) fn fill_random(&self, bytes: &mut [u8]) {
        let mut world = self.party.world();
        for bytes in bytes.chunks_mut(8) {
            world.chance = world.chance.wrapping_add(0x9e37_79b9_7f4a_7c15);
            let mut mixed = world.chance;
            mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
            mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
            mixed ^= mixed >> 31;
            bytes.copy_from_slice(&mixed.to_le_bytes()[..bytes.len()]);
        }
    }

    pub(crate) fn send(&self, view: ViewId, data: &[u8]) -> Result<(), SendError> {
        let mut world = self.party.world();
        if !world.views.contains_key(&view) {
            return Err(SendError::Closed);
        }
        world.said.push_back((view, data.to_owned()));
        Ok(())
    }

    pub(crate) fn send_all(&self, activity: ActivityId, data: &[u8]) -> Result<(), SendError> {
        let mut world = self.party.world();
        if !world.activities.contains_key(&activity) {
            return Err(SendError::Closed);
        }
        let of_it = world.views.iter().filter(|(_, of)| **of == activity);
        let said: Vec<_> = of_it.map(|(view, _)| (*view, data.to_owned())).collect();
        world.said.extend(said);
        Ok(())
    }

    pub(crate) fn set_picture(
        &self,
        activity: ActivityId,
        name: &str,
        data: &[u8],
    ) -> Result<(), PictureError> {
        let mut world = self.party.world();
        if !world.activities.contains_key(&activity) {
            return Err(PictureError::Invalid);
        }
        let key = (activity, name.to_owned());
        if data.is_empty() {
            world.pictures.remove(&key);
            return Ok(());
        }
        if check_picture_name(name).is_err() || !is_picture(data) {
            return Err(PictureError::Invalid);
        }
        let others = || world.pictures.iter().filter(|(one, _)| **one != key);
        let of_it = others().filter(|((of, _), _)| *of == activity).count();
        let len: usize = others().map(|(_, picture)| picture.len()).sum();
        if of_it >= MAX_PAGE_PICTURES || len + data.len() > MAX_PAGE_PICTURES_LEN {
            return Err(PictureError::TooMany);
        }
        world.pictures.insert(key, data.to_owned());
        Ok(())
    }

    pub(crate) fn start_activity(
        &self,
        channel: ChannelId,
        by: MemberId,
    ) -> Result<ActivityId, StartError> {
        let mut world = self.party.world();
        let place = world.channels.get(&channel);
        let place = place.ok_or(StartError::NoSuchChannel)?;
        let is_there = !place.voice || world.room_of(by) == Some(channel);
        if world.gone.contains(&by) || !is_there {
            return Err(StartError::NotAllowed);
        }
        world.start(channel, by)
    }

    pub(crate) fn end_activity(&self, activity: ActivityId) {
        self.party.world().end(activity);
    }

    pub(crate) fn set_status(&self, activity: ActivityId, status: Option<&Status>) {
        let fault = status.and_then(|status| {
            let status = ActivityStatus {
                text: Some(node::text(status.text.clone())),
                progress: status.progress.as_ref().map(node::timed),
            };
            check_status(&status).err()
        });
        if let Some(fault) = fault {
            return self.log(&format!("a status line was not shown: {fault}"));
        }
        let mut world = self.party.world();
        match status {
            Some(status) if world.activities.contains_key(&activity) => {
                world.statuses.insert(activity, status.clone());
            }
            Some(_) => {}
            None => {
                world.statuses.remove(&activity);
            }
        }
    }

    pub(crate) fn members(&self, ids: &[MemberId]) -> Vec<Member> {
        let world = self.party.world();
        let mut asked = BTreeSet::new();
        let there = ids.iter().filter(|id| !world.gone.contains(id));
        let once = there.filter(|id| asked.insert(**id));
        once.map(|id| world.member(*id)).collect()
    }

    pub(crate) fn channels(&self) -> Vec<Channel> {
        self.party.world().channels.values().cloned().collect()
    }

    pub(crate) fn in_voice(&self, channel: ChannelId) -> Vec<Member> {
        let there = {
            let world = self.party.world();
            let there = world.in_voice.get(&channel);
            there.into_iter().flatten().copied().collect::<Vec<_>>()
        };
        self.members(&there)
    }

    pub(crate) fn allowed(&self, member: MemberId, channel: ChannelId, right: Right) -> bool {
        let world = self.party.world();
        world.channels.contains_key(&channel)
            && !world.gone.contains(&member)
            && !world.forbidden.contains(&(member, channel, right as u8))
    }

    pub(crate) fn has_role_of(&self, member: MemberId, setting: &str) -> RoleAnswer {
        let world = self.party.world();
        match world.roles.get(setting) {
            None => RoleAnswer::NotSet,
            Some(members) if members.contains(&member) && !world.gone.contains(&member) => {
                RoleAnswer::Yes
            }
            Some(_) => RoleAnswer::No,
        }
    }

    pub(crate) fn setting(&self, key: &str) -> Option<Value> {
        self.party.world().settings.get(key).cloned()
    }

    pub(crate) fn answer(&self, command: u64, answer: Answer) -> bool {
        let (Ok(text) | Err(text)) = &answer;
        if let Err(fault) = check_answer_text(&node::text(text.clone())) {
            self.log(&format!("the answer to a command was not given: {fault}"));
            return false;
        }
        let now = self.now();
        self.party.world().answer(command, answer, now)
    }

    pub(crate) async fn post(&self, channel: ChannelId, text: &str) -> Result<u64, PostError> {
        let mut world = self.party.world();
        if !world.channels.contains_key(&channel) {
            return Err(PostError::NoSuchChannel);
        }
        // What a server allows that says nothing else.
        message(text, max_message_chars(0), 0).map_err(|_| PostError::Invalid)?;
        let id = world.new_id();
        let text = text.to_owned();
        world.posts.push(Post { id, channel, text });
        Ok(id)
    }

    pub(crate) async fn delete(&self, message: u64) -> Result<(), PostError> {
        let mut world = self.party.world();
        let count = world.posts.len();
        world.posts.retain(|post| post.id != message);
        if world.posts.len() == count {
            return Err(PostError::NoSuchChannel);
        }
        Ok(())
    }
}
