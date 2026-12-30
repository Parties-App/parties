//! The server as a plugin of a test sees it.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use parties_plugin_host::world::{
    ActivityId, Channel, ChannelId, Member, MemberId, Right, RoleAnswer, StartError, Status, Value,
    ViewId,
};
use parties_plugin_host::{Credit, World};
use tokio::sync::mpsc;

use super::{CHANNEL, member};

/// Something the plugin did.
#[derive(Clone, Debug, PartialEq)]
pub enum Done {
    Sent {
        views: Vec<ViewId>,
        text: String,
    },
    Status(ActivityId, Option<Status>),
    Started(ChannelId, MemberId),
    Ended(ActivityId),
    Picture {
        activity: ActivityId,
        name: String,
        len: Option<usize>,
    },
}

/// How a party that breaks says so.
pub const BREAKS: &str = "a fault of the server";

/// A party of three members and one channel.
pub struct Party {
    done: mpsc::UnboundedSender<Done>,
    pub credits: Mutex<Vec<Credit>>,
    pub now: Mutex<u64>,
    /// Panics where the plugin asks for or does this.
    pub breaks_at: Mutex<Option<&'static str>>,
}

impl Party {
    pub fn new() -> (Arc<Self>, mpsc::UnboundedReceiver<Done>) {
        let (done, receiver) = mpsc::unbounded_channel();
        let party = Self {
            done,
            credits: Mutex::default(),
            now: Mutex::new(1000),
            breaks_at: Mutex::default(),
        };
        (Arc::new(party), receiver)
    }

    fn reached(&self, place: &str) {
        let breaks_at = *self.breaks_at.lock().expect("a place");
        assert!(breaks_at != Some(place), "{BREAKS}: {place}");
    }

    fn did(&self, done: Done) {
        // A test that looks no longer may have dropped the other side.
        let _ = self.done.send(done);
    }
}

#[async_trait]
impl World for Party {
    async fn members(&self, ids: Vec<MemberId>) -> Vec<Member> {
        self.reached("members");
        let known = ids.into_iter().filter(|id| (1..=3).contains(id));
        known.map(member).collect()
    }

    async fn channels(&self) -> Vec<Channel> {
        vec![Channel {
            id: CHANNEL,
            name: "table".into(),
            voice: true,
        }]
    }

    async fn in_voice(&self, channel: ChannelId) -> Vec<Member> {
        if channel == CHANNEL {
            vec![member(2), member(3)]
        } else {
            Vec::new()
        }
    }

    async fn allowed(&self, member: MemberId, channel: ChannelId, right: Right) -> bool {
        (member, channel, right) == (1, CHANNEL, Right::Write)
    }

    async fn has_role_of(&self, member: MemberId, setting: &str) -> RoleAnswer {
        assert_eq!(setting, "dealers");
        if member == 1 {
            RoleAnswer::Yes
        } else {
            RoleAnswer::No
        }
    }

    async fn setting(&self, key: &str) -> Option<Value> {
        (key == "given").then(|| Value::Text("by the owner".into()))
    }

    async fn start_activity(
        &self,
        channel: ChannelId,
        by: MemberId,
    ) -> Result<ActivityId, StartError> {
        self.did(Done::Started(channel, by));
        if channel == CHANNEL {
            Ok(40)
        } else {
            Err(StartError::NoSuchChannel)
        }
    }

    async fn set_status(&self, activity: ActivityId, status: Option<Status>) {
        self.reached("status");
        self.did(Done::Status(activity, status));
    }

    async fn end_activity(&self, activity: ActivityId) {
        self.did(Done::Ended(activity));
    }

    async fn send(&self, views: Vec<ViewId>, data: Vec<u8>) {
        self.reached("send");
        let text = String::from_utf8(data).expect("the plugin writes text");
        self.did(Done::Sent { views, text });
    }

    async fn set_picture(&self, activity: ActivityId, name: String, data: Option<Vec<u8>>) {
        let len = data.map(|data| data.len());
        self.did(Done::Picture {
            activity,
            name,
            len,
        });
    }

    fn now_ms(&self) -> u64 {
        self.reached("now");
        *self.now.lock().expect("the clock")
    }

    fn taken(&self, credit: Credit) {
        self.reached("taken");
        self.credits.lock().expect("the credits").push(credit);
    }
}
