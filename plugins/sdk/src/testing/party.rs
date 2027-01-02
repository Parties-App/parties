//! The party around a server part in a test.

mod outside;

use std::cell::{RefCell, RefMut};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

use parties_plugin_api::limits::ANSWERING;
use parties_proto::limits::{MAX_ACTIVITIES, MAX_ACTIVITIES_STARTED};

use super::Clock;
use crate::server::{Activity, Channel, Presence, Right, StartError, Value};
use crate::text::Text;
use crate::wit::server::parties::plugin::activities::Status;
use crate::wit::server::parties::plugin::events::Event as Given;
use crate::{ActivityId, ChannelId, Member, MemberId, ViewId};

pub(crate) use outside::Outside;

/// What became of a command: the text for whoever gave it.
pub(super) type Answer = Result<Text, Text>;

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
    /// The commands that wait for an answer, with the time each was given at.
    open_commands: BTreeMap<u64, u64>,
    /// In the order they were given in.
    answers: Vec<(u64, Answer)>,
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
            open_commands: BTreeMap::new(),
            answers: Vec::new(),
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

    /// The member leaves the party for good. What they have open stays open
    /// until the test closes it.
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

    /// Somebody comes into a voice channel, or leaves it. None when they were
    /// there already, or not there.
    pub(super) fn voice(
        &self,
        channel: ChannelId,
        id: MemberId,
        is_there: bool,
    ) -> Option<Presence> {
        let mut world = self.world();
        world.expect_channel(channel);
        let there = world.in_voice.entry(channel).or_default();
        let is_new = if is_there {
            there.insert(id)
        } else {
            there.remove(&id)
        };
        let member = world.member(id);
        is_new.then_some(Presence { channel, member })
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

    /// The test may be wrong, and says so then.
    pub(super) fn expect_channel(&self, id: ChannelId) {
        let is_there = self.channels.contains_key(&id);
        assert!(
            is_there,
            "the plugin is not on for a channel {id} (`TestParty::channel`)"
        );
    }

    /// The voice channel the member is in.
    pub(super) fn room_of(&self, member: MemberId) -> Option<ChannelId> {
        let mut rooms = self.in_voice.iter();
        let room = rooms.find(|(_, there)| there.contains(&member));
        room.map(|(channel, _)| *channel)
    }

    /// A command waits for its answer from now on.
    pub(super) fn begin_command(&mut self, now_ms: u64) -> u64 {
        let id = self.new_id();
        self.open_commands.insert(id, now_ms);
        id
    }

    /// Whether this answer is the first one and in time.
    fn answer(&mut self, command: u64, answer: Answer, now_ms: u64) -> bool {
        let given = self.open_commands.remove(&command);
        let is_open = given.is_some_and(|at| now_ms < at + ANSWERING.as_millis() as u64);
        if is_open {
            self.answers.push((command, answer));
        }
        is_open
    }

    /// Takes the answer to this command out.
    pub(super) fn answer_to(&mut self, command: u64) -> Option<Answer> {
        let at = self.answers.iter().position(|(id, _)| *id == command)?;
        Some(self.answers.remove(at).1)
    }

    /// Takes all answers out.
    pub(super) fn take_answers(&mut self) -> Vec<Answer> {
        let answers = std::mem::take(&mut self.answers).into_iter();
        answers.map(|(_, answer)| answer).collect()
    }

    /// An activity begins. Whether the member may have one there is for
    /// [`may_start`](Self::may_start) to say.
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
        if running().count() >= MAX_ACTIVITIES || of_one.count() >= MAX_ACTIVITIES_STARTED {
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
