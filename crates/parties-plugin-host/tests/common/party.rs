//! The server as a plugin of a test sees it.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use parties_plugin_host::world::{
    ActivityId, ActivityStatus, Channel, ChannelId, CommandId, Member, MemberId, NewSound,
    PlayError, PluginText, PostError, Right, RoleAnswer, SoundEnd, SoundId, StartError, Value,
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
    Status(ActivityId, Option<ActivityStatus>),
    Started(ChannelId, MemberId),
    Ended(ActivityId),
    Picture {
        activity: ActivityId,
        name: String,
        len: Option<usize>,
    },
}

/// What became of a command.
pub type Answer = Option<Result<PluginText, PluginText>>;

/// What a room hears.
#[derive(Clone, Debug, PartialEq)]
pub enum Sound {
    Started(NewSound),
    Frame {
        activity: ActivityId,
        sound: SoundId,
        samples: Vec<i16>,
    },
    Ended(SoundEnd),
}

/// How a party that breaks says so.
pub const BREAKS: &str = "a fault of the server";

/// A party of three members and one channel.
pub struct Party {
    done: mpsc::UnboundedSender<Done>,
    pub credits: Mutex<Vec<Credit>>,
    pub now: Mutex<u64>,
    /// How long it takes to say it.
    pub now_takes: Mutex<Duration>,
    pub sounds: Mutex<Vec<Sound>>,
    /// The channels of activities are voice channels.
    pub is_voice: Mutex<bool>,
    pub answers: Mutex<Vec<(CommandId, Answer)>>,
    /// Every message somebody tried to write.
    pub posts: Mutex<Vec<(ChannelId, String)>>,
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
            now_takes: Mutex::default(),
            sounds: Mutex::default(),
            is_voice: Mutex::new(true),
            answers: Mutex::default(),
            posts: Mutex::default(),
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

    fn heard(&self, sound: Sound) {
        self.sounds.lock().expect("the sounds").push(sound);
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

    async fn set_status(&self, activity: ActivityId, status: Option<ActivityStatus>) {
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
        std::thread::sleep(*self.now_takes.lock().expect("a time"));
        *self.now.lock().expect("the clock")
    }

    fn taken(&self, credit: Credit) {
        self.reached("taken");
        self.credits.lock().expect("the credits").push(credit);
    }

    fn command_answered(&self, command: CommandId, answer: Answer) {
        let mut answers = self.answers.lock().expect("the answers");
        answers.push((command, answer));
        drop(answers);
        self.reached("answer");
    }

    async fn post(&self, channel: ChannelId, text: String) -> Result<u64, PostError> {
        self.reached("post");
        let mut posts = self.posts.lock().expect("the messages");
        posts.push((channel, text));
        if channel == CHANNEL {
            Ok(posts.len() as u64)
        } else {
            Err(PostError::NoSuchChannel)
        }
    }

    async fn delete_post(&self, message: u64) -> Result<(), PostError> {
        let posts = self.posts.lock().expect("the messages").len() as u64;
        if (1..=posts).contains(&message) {
            Ok(())
        } else {
            Err(PostError::NoSuchChannel)
        }
    }

    fn sound_started(&self, sound: NewSound) -> Result<(), PlayError> {
        self.reached("play");
        if !*self.is_voice.lock().expect("a flag") {
            return Err(PlayError::NotVoice);
        }
        self.heard(Sound::Started(sound));
        Ok(())
    }

    fn sound_frame(&self, activity: ActivityId, sound: SoundId, samples: Vec<i16>) {
        self.reached("frame");
        self.heard(Sound::Frame {
            activity,
            sound,
            samples,
        });
    }

    fn sound_ended(&self, end: SoundEnd) {
        self.heard(Sound::Ended(end));
        self.reached("sound-end");
    }
}
