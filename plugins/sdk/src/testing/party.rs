//! The party around a server part in a test.

use std::cell::{RefCell, RefMut};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use super::Clock;
use crate::server::{
    Activity, Channel, PictureError, PostError, Presence, Right, RoleAnswer, StartError, Value,
};
use crate::text::Text;
use crate::wit::server::parties::plugin::activities::Status;
use crate::wit::server::parties::plugin::events::Event as Given;
use crate::wit::server::parties::plugin::views::SendError;
use crate::{ActivityId, ChannelId, Member, MemberId, ViewId};

/// The longest picture, as the server takes it.
const MAX_PICTURE_LEN: usize = 512 * 1024;
/// The most pictures of an activity.
const MAX_PICTURES: usize = 64;
/// The most activities on a server, and the most one member starts.
const MAX_ACTIVITIES: usize = 64;
const MAX_ACTIVITIES_OF_ONE: usize = 4;

/// The party a plugin is in: its settings, channels and members, and the folder
/// the plugin keeps things in. A copy is the same party, so that what a test
/// changes later is seen by the plugin.
///
/// A new one has the voice channel 1, called "Room". Every member a test names
/// is in the party, called "Member 7", unless it gives them another name.
#[derive(Clone)]
pub struct TestParty {
    world: Rc<RefCell<World>>,
    pub(super) clock: Clock,
}

/// A message the plugin wrote into the chat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Post {
    /// Its number.
    pub id: u64,
    /// Where it stands.
    pub channel: ChannelId,
    /// What it says.
    pub text: String,
}

pub(super) struct World {
    folder: Rc<Folder>,
    chance: u64,
    next_id: u64,
    settings: BTreeMap<String, Value>,
    channels: BTreeMap<ChannelId, Channel>,
    names: BTreeMap<MemberId, String>,
    gone: BTreeSet<MemberId>,
    in_voice: BTreeMap<ChannelId, BTreeSet<MemberId>>,
    /// Those the plugin is told of are allowed everything but this.
    forbidden: BTreeSet<(MemberId, ChannelId, u8)>,
    roles: BTreeMap<String, BTreeSet<MemberId>>,
    pub(super) activities: BTreeMap<ActivityId, Activity>,
    statuses: BTreeMap<ActivityId, Status>,
    pictures: BTreeMap<(ActivityId, String), Vec<u8>>,
    pub(super) views: BTreeMap<ViewId, ActivityId>,
    pub(super) said: VecDeque<(ViewId, Vec<u8>)>,
    pub(super) answers: BTreeMap<u64, Option<Result<Text, Text>>>,
    posts: Vec<Post>,
    log: Vec<String>,
    /// What the plugin itself caused and hears of.
    pub(super) events: VecDeque<Given>,
}

impl Default for TestParty {
    fn default() -> Self {
        Self::new()
    }
}

impl TestParty {
    /// A party with one channel.
    #[must_use]
    pub fn new() -> Self {
        let world = World {
            folder: Rc::new(Folder::new()),
            chance: 1,
            next_id: 1000,
            settings: BTreeMap::new(),
            channels: BTreeMap::new(),
            names: BTreeMap::new(),
            gone: BTreeSet::new(),
            in_voice: BTreeMap::new(),
            forbidden: BTreeSet::new(),
            roles: BTreeMap::new(),
            activities: BTreeMap::new(),
            statuses: BTreeMap::new(),
            pictures: BTreeMap::new(),
            views: BTreeMap::new(),
            said: VecDeque::new(),
            answers: BTreeMap::new(),
            posts: Vec::new(),
            log: Vec::new(),
            events: VecDeque::new(),
        };
        let party = Self {
            world: Rc::new(RefCell::new(world)),
            clock: Clock::default(),
        };
        party.channel(1, "Room", true)
    }

    pub(super) fn world(&self) -> RefMut<'_, World> {
        self.world.borrow_mut()
    }

    pub(crate) fn outside(&self) -> Outside {
        Outside {
            folder: self.folder().to_string_lossy().into_owned(),
            party: self.clone(),
        }
    }

    #[cfg(test)]
    pub(crate) fn clock_for_tests(&self) -> &Clock {
        &self.clock
    }

    /// Gives a setting of the plugin a value. There are no defaults here, for
    /// nobody reads `plugin.toml`. A plugin that runs hears of it with
    /// [`TestServer::configure`](super::TestServer::configure).
    #[must_use]
    pub fn setting(self, key: &str, value: Value) -> Self {
        self.world().settings.insert(key.to_owned(), value);
        self
    }

    /// Adds a channel the plugin is on for, or renames it.
    #[must_use]
    pub fn channel(self, id: ChannelId, name: &str, voice: bool) -> Self {
        let name = name.to_owned();
        let channel = Channel { id, name, voice };
        self.world().channels.insert(id, channel);
        self
    }

    /// Gives a member this name.
    #[must_use]
    pub fn named(self, member: MemberId, name: &str) -> Self {
        self.world().names.insert(member, name.to_owned());
        self
    }

    /// Gives these members a role that the setting `key` names, and nobody
    /// else. Without this the setting names no role.
    #[must_use]
    pub fn role(self, key: &str, members: &[MemberId]) -> Self {
        let members = members.iter().copied().collect();
        self.world().roles.insert(key.to_owned(), members);
        self
    }

    /// The member may not do this in the channel. Everything else everybody
    /// may.
    #[must_use]
    pub fn forbid(self, member: MemberId, channel: ChannelId, right: Right) -> Self {
        let what = (member, channel, right as u8);
        self.world().forbidden.insert(what);
        self
    }

    /// The member leaves the party for good.
    pub fn leave(&self, member: MemberId) {
        self.world().gone.insert(member);
    }

    /// The member, as the server tells of them.
    #[must_use]
    pub fn member(&self, id: MemberId) -> Member {
        self.world().member(id)
    }

    /// The time of the party.
    #[must_use]
    pub fn now(&self) -> u64 {
        self.clock.now()
    }

    /// The folder of the plugin. It is gone with the last copy of the party.
    #[must_use]
    pub fn folder(&self) -> PathBuf {
        self.world().folder.path().to_owned()
    }

    /// What is in the log of the plugin.
    #[must_use]
    pub fn log(&self) -> Vec<String> {
        self.world().log.clone()
    }

    /// What the plugin wrote into the chat and did not take back.
    #[must_use]
    pub fn posts(&self) -> Vec<Post> {
        self.world().posts.clone()
    }

    /// The line of an activity ([`read`](super::read)).
    #[must_use]
    pub fn status(&self, activity: ActivityId) -> Option<String> {
        let world = self.world();
        let status = world.statuses.get(&activity)?;
        Some(super::read(&status.text))
    }

    /// The picture the plugin gave an activity under this name.
    #[must_use]
    pub fn picture(&self, activity: ActivityId, name: &str) -> Option<Vec<u8>> {
        let world = self.world();
        world.pictures.get(&(activity, name.to_owned())).cloned()
    }

    pub(super) fn voice(&self, channel: ChannelId, id: MemberId, is_there: bool) -> Presence {
        let mut world = self.world();
        let there = world.in_voice.entry(channel).or_default();
        if is_there {
            there.insert(id);
        } else {
            there.remove(&id);
        }
        let member = world.member(id);
        Presence { channel, member }
    }
}

impl World {
    pub(super) fn new_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }

    pub(super) fn member(&self, id: MemberId) -> Member {
        let name = self.names.get(&id).cloned();
        let name = name.unwrap_or_else(|| format!("Member {id}"));
        Member { id, name }
    }

    pub(super) fn start(
        &mut self,
        channel: ChannelId,
        by: MemberId,
    ) -> Result<ActivityId, StartError> {
        if !self.channels.contains_key(&channel) {
            return Err(StartError::NoSuchChannel);
        }
        let running = || self.activities.values();
        if running().any(|activity| activity.channel == channel) {
            return Err(StartError::Running);
        }
        let of_one = running().filter(|activity| activity.started_by == by);
        if running().count() >= MAX_ACTIVITIES || of_one.count() >= MAX_ACTIVITIES_OF_ONE {
            return Err(StartError::TooMany);
        }
        let id = self.new_id();
        let activity = Activity {
            id,
            channel,
            started_by: by,
            resumed: false,
        };
        self.activities.insert(id, activity);
        self.events.push_back(Given::ActivityStarted(activity));
        Ok(id)
    }

    pub(super) fn end(&mut self, id: ActivityId) {
        if self.activities.remove(&id).is_none() {
            return;
        }
        self.statuses.remove(&id);
        self.pictures.retain(|(of, _), _| *of != id);
        let closed = self.views.extract_if(.., |_, of| *of == id);
        let closed = closed.map(|(view, _)| Given::ViewClosed(view));
        self.events.extend(closed);
        self.events.push_back(Given::ActivityEnded(id));
    }

    /// Takes out what was said to these pages.
    pub(super) fn said_to(&mut self, view: ViewId) -> Vec<Vec<u8>> {
        let (of_it, rest) = self.said.drain(..).partition(|(to, _)| *to == view);
        self.said = rest;
        let of_it: VecDeque<(ViewId, Vec<u8>)> = of_it;
        of_it.into_iter().map(|(_, data)| data).collect()
    }
}

/// The server, as a server part in a test reaches it. In the sandbox there is
/// `server/outside.rs` in its place.
pub(crate) struct Outside {
    party: TestParty,
    folder: String,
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
        let key = (activity, name.to_owned());
        if data.is_empty() {
            world.pictures.remove(&key);
            return Ok(());
        }
        let is_named = (1..=128).contains(&name.chars().count());
        if data.len() > MAX_PICTURE_LEN || !is_named {
            return Err(PictureError::Invalid);
        }
        let others = world.pictures.keys();
        let others = others.filter(|one| one.0 == activity && **one != key);
        if others.count() >= MAX_PICTURES {
            return Err(PictureError::TooMany);
        }
        if world.activities.contains_key(&activity) {
            world.pictures.insert(key, data.to_owned());
        }
        Ok(())
    }

    pub(crate) fn start_activity(
        &self,
        channel: ChannelId,
        by: MemberId,
    ) -> Result<ActivityId, StartError> {
        self.party.world().start(channel, by)
    }

    pub(crate) fn end_activity(&self, activity: ActivityId) {
        self.party.world().end(activity);
    }

    pub(crate) fn set_status(&self, activity: ActivityId, status: Option<&Status>) {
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
        let there = ids.iter().filter(|id| !world.gone.contains(id));
        there.map(|id| world.member(*id)).collect()
    }

    pub(crate) fn channels(&self) -> Vec<Channel> {
        self.party.world().channels.values().cloned().collect()
    }

    pub(crate) fn in_voice(&self, channel: ChannelId) -> Vec<Member> {
        let world = self.party.world();
        let there = world.in_voice.get(&channel).into_iter().flatten();
        there.map(|id| world.member(*id)).collect()
    }

    pub(crate) fn allowed(&self, member: MemberId, channel: ChannelId, right: Right) -> bool {
        let world = self.party.world();
        world.channels.contains_key(&channel)
            && !world.gone.contains(&member)
            && !world.forbidden.contains(&(member, channel, right as u8))
    }

    pub(crate) fn has_role_of(&self, member: MemberId, setting: &str) -> RoleAnswer {
        match self.party.world().roles.get(setting) {
            None => RoleAnswer::NotSet,
            Some(members) if members.contains(&member) => RoleAnswer::Yes,
            Some(_) => RoleAnswer::No,
        }
    }

    pub(crate) fn setting(&self, key: &str) -> Option<Value> {
        self.party.world().settings.get(key).cloned()
    }

    pub(crate) fn answer(&self, command: u64, answer: Result<Text, Text>) -> bool {
        match self.party.world().answers.get_mut(&command) {
            Some(none @ None) => {
                *none = Some(answer);
                true
            }
            _ => false,
        }
    }

    pub(crate) async fn post(&self, channel: ChannelId, text: &str) -> Result<u64, PostError> {
        let mut world = self.party.world();
        if !world.channels.contains_key(&channel) {
            return Err(PostError::NoSuchChannel);
        }
        if text.trim().is_empty() {
            return Err(PostError::Invalid);
        }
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
            return Err(PostError::Invalid);
        }
        Ok(())
    }
}

/// A folder for one test, gone with it.
pub(crate) struct Folder(PathBuf);

impl Folder {
    pub(crate) fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!("parties-plugin-test-{}-{number}", std::process::id());
        let path = std::env::temp_dir().join(name);
        // One of a process that had this number before, and was killed.
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("a folder for the test");
        Self(path)
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
