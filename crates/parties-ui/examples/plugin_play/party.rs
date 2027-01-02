//! The party a plugin plays in here: its members, its clock and its settings.
//! What belongs to no page is taken and forgotten.

use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicU64, Ordering},
    time::Instant,
};

use async_trait::async_trait;
use parties_plugin_host::{
    Credit, World,
    world::{
        ActivityId, ActivityStatus, Channel, ChannelId, CommandId, Member, MemberId, NewSound,
        PlayError, PluginText, PostError, Right, RoleAnswer, SoundEnd, SoundId, StartError, Value,
        ViewId,
    },
};
use tokio::sync::mpsc;

/// The one channel there is, a voice channel.
pub const CHANNEL: ChannelId = 1;
/// The time it is when a play begins, in milliseconds since the Unix epoch: an
/// evening in January 2027. So the same steps give the same times.
const BEGIN_MS: u64 = 1_799_002_440_000;

/// What goes from the server part to a page.
pub enum ToPage {
    Said(Vec<u8>),
    Took(Credit),
}

pub struct Party {
    begun: Instant,
    /// How much the clock was put forward.
    skipped_ms: AtomicU64,
    names: BTreeMap<MemberId, String>,
    settings: BTreeMap<String, Value>,
    to_pages: mpsc::UnboundedSender<(ViewId, ToPage)>,
}

impl Party {
    pub fn new(
        names: BTreeMap<MemberId, String>,
        settings: BTreeMap<String, Value>,
        to_pages: mpsc::UnboundedSender<(ViewId, ToPage)>,
    ) -> Self {
        Self {
            begun: Instant::now(),
            skipped_ms: AtomicU64::new(0),
            names,
            settings,
            to_pages,
        }
    }

    pub fn now(&self) -> u64 {
        let passed = self.begun.elapsed().as_millis() as u64;
        BEGIN_MS + passed + self.skipped_ms.load(Ordering::Relaxed)
    }

    pub fn skip(&self, ms: u64) {
        self.skipped_ms.fetch_add(ms, Ordering::Relaxed);
    }

    pub fn names(&self) -> &BTreeMap<MemberId, String> {
        &self.names
    }

    pub fn member(&self, id: MemberId) -> Member {
        let name = self.names.get(&id).cloned();
        Member {
            id,
            name: name.unwrap_or_else(|| format!("Member {id}")),
        }
    }

    /// Nobody hears it when the play is over.
    fn tell(&self, view: ViewId, what: ToPage) {
        let _ = self.to_pages.send((view, what));
    }
}

#[async_trait]
impl World for Party {
    async fn members(&self, ids: Vec<MemberId>) -> Vec<Member> {
        ids.into_iter().map(|id| self.member(id)).collect()
    }

    async fn channels(&self) -> Vec<Channel> {
        vec![Channel {
            id: CHANNEL,
            name: "Table".into(),
            voice: true,
        }]
    }

    async fn in_voice(&self, _channel: ChannelId) -> Vec<Member> {
        self.names.keys().map(|id| self.member(*id)).collect()
    }

    async fn allowed(&self, _member: MemberId, _channel: ChannelId, _right: Right) -> bool {
        true
    }

    async fn has_role_of(&self, _member: MemberId, _setting: &str) -> RoleAnswer {
        RoleAnswer::NotSet
    }

    async fn setting(&self, key: &str) -> Option<Value> {
        self.settings.get(key).cloned()
    }

    async fn start_activity(
        &self,
        _channel: ChannelId,
        _by: MemberId,
    ) -> Result<ActivityId, StartError> {
        Err(StartError::TooMany)
    }

    async fn set_status(&self, _activity: ActivityId, _status: Option<ActivityStatus>) {}

    async fn end_activity(&self, _activity: ActivityId) {}

    async fn send(&self, views: Vec<ViewId>, data: Vec<u8>) {
        for view in views {
            self.tell(view, ToPage::Said(data.clone()));
        }
    }

    async fn set_picture(&self, _activity: ActivityId, _name: String, _data: Option<Vec<u8>>) {}

    fn now_ms(&self) -> u64 {
        self.now()
    }

    fn taken(&self, credit: Credit) {
        self.tell(credit.view, ToPage::Took(credit));
    }

    fn command_answered(&self, _: CommandId, _: Option<Result<PluginText, PluginText>>) {}

    async fn post(&self, _channel: ChannelId, _text: String) -> Result<u64, PostError> {
        Err(PostError::NoSuchChannel)
    }

    async fn delete_post(&self, _message: u64) -> Result<(), PostError> {
        Err(PostError::NoSuchChannel)
    }

    fn sound_started(&self, _sound: NewSound) -> Result<(), PlayError> {
        Err(PlayError::Busy)
    }

    fn sound_frame(&self, _activity: ActivityId, _sound: SoundId, _samples: Vec<i16>) {}

    fn sound_ended(&self, _end: SoundEnd) {}
}
