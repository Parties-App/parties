//! A plugin that breaks, in a program that has crash reports: the engine of
//! the plugins has handlers for faults of the machine too, and each of the two
//! has to leave alone what is the other's.

#[path = "../../../parties-plugin-host/tests/common/guest.rs"]
pub mod guest;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use parties_plugin_api::Manifest;
use parties_plugin_host::world::{
    ActivityId, ActivityStatus, Channel, ChannelId, CommandId, Member, MemberId, NewSound,
    PlayError, PluginText, PostError, Right, RoleAnswer, SoundEnd, SoundId, StartError, Value,
    ViewId, World,
};
use parties_plugin_host::{Credit, End, Failure, HostOptions, PluginHost, Start};
use tokio::time::timeout;

/// How long a plugin may be compiled, and may run until it breaks.
const LONG: Duration = Duration::from_secs(60);

const MANIFEST: &str = r#"[plugin]
id = "app.parties.escape"
version = "1.0.0"
api = "1.0"
name = "name"
summary = "summary"
publisher = "Parties"

[[setting]]
key = "orders"
kind = "text"
label = "label"
"#;

/// Runs a plugin that breaks in both ways the processor tells of: by an
/// instruction that is none, and by memory that is not there.
pub fn breaks() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    runtime.block_on(async {
        let host = PluginHost::new(&HostOptions::default()).expect("the engine");
        let code = timeout(LONG, host.compile(guest::escape().to_vec())).await;
        let code = code.expect("SCENARIO FAILED: the compiler is still at work");
        let code = code.expect("the plugin compiles");
        for orders in ["trap", "strain wild"] {
            let files = tempfile::tempdir().expect("a folder");
            let mut run = host
                .start(Start::new(
                    code.clone(),
                    Manifest::parse(MANIFEST).expect("a manifest"),
                    files.path().join("files"),
                    Arc::new(Orders(orders)),
                ))
                .expect("it starts");
            let end = timeout(LONG, run.ended()).await;
            let end = end.unwrap_or_else(|_| panic!("SCENARIO FAILED: {orders} goes on"));
            assert!(
                matches!(end, End::Failed(Failure::Trap(_))),
                "SCENARIO FAILED: {orders} ended with {end:?}"
            );
        }
    });
}

/// A party that says what to do and is asked nothing else.
struct Orders(&'static str);

#[async_trait]
impl World for Orders {
    async fn setting(&self, _: &str) -> Option<Value> {
        Some(Value::Text(self.0.to_owned()))
    }

    async fn members(&self, _: Vec<MemberId>) -> Vec<Member> {
        Vec::new()
    }

    async fn channels(&self) -> Vec<Channel> {
        Vec::new()
    }

    async fn in_voice(&self, _: ChannelId) -> Vec<Member> {
        Vec::new()
    }

    async fn allowed(&self, _: MemberId, _: ChannelId, _: Right) -> bool {
        false
    }

    async fn has_role_of(&self, _: MemberId, _: &str) -> RoleAnswer {
        RoleAnswer::NotSet
    }

    async fn start_activity(&self, _: ChannelId, _: MemberId) -> Result<ActivityId, StartError> {
        Err(StartError::NoSuchChannel)
    }

    async fn set_status(&self, _: ActivityId, _: Option<ActivityStatus>) {}

    async fn end_activity(&self, _: ActivityId) {}

    async fn send(&self, _: Vec<ViewId>, _: Vec<u8>) {}

    async fn set_picture(&self, _: ActivityId, _: String, _: Option<Vec<u8>>) {}

    fn now_ms(&self) -> u64 {
        0
    }

    fn taken(&self, _: Credit) {}

    fn command_answered(&self, _: CommandId, _: Option<Result<PluginText, PluginText>>) {}

    async fn post(&self, _: ChannelId, _: String) -> Result<u64, PostError> {
        Err(PostError::NoSuchChannel)
    }

    async fn delete_post(&self, _: u64) -> Result<(), PostError> {
        Err(PostError::NoSuchChannel)
    }

    fn sound_started(&self, _: NewSound) -> Result<(), PlayError> {
        Err(PlayError::NoSuchActivity)
    }

    fn sound_frame(&self, _: ActivityId, _: SoundId, _: Vec<i16>) {}

    fn sound_ended(&self, _: SoundEnd) {}
}
