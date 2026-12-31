//! Our interfaces (`crates/parties-plugin-api/wit`). What can be decided
//! without the server is decided here, the rest is asked of the [`World`].

mod audio;
mod left_out;
mod talk;

use std::collections::HashSet;
use std::sync::Arc;
use std::time::Instant;

use parties_plugin_api::manifest::SettingKind;
use parties_proto::plugins::check_status;

use crate::bindings::server::parties::plugin::activities::{self, StartError, Status};
use crate::bindings::server::parties::plugin::party::{self, Channel, Right, RoleAnswer};
use crate::bindings::server::parties::plugin::settings::{self, Value};
use crate::bindings::server::parties::plugin::views::{self, PictureError, SendError};
use crate::bindings::server::parties::plugin::{events, time};
use crate::bindings::types;
use crate::limits::MAX_PAGE_MESSAGE_LEN;
use crate::plugin::Plugin;
use crate::stage::PictureRefused;
use crate::texts::wire_status;
use crate::world::{ActivityId, ChannelId, Member, MemberId, ViewId, World};

pub use audio::Sound;

impl types::Host for Plugin {}

impl events::Host for Plugin {}

impl party::Host for Plugin {
    async fn members(&mut self, mut ids: Vec<MemberId>) -> wasmtime::Result<Vec<Member>> {
        // The answer is no longer than the party has members.
        let mut asked = HashSet::with_capacity(ids.len());
        ids.retain(|id| asked.insert(*id));
        Ok(self.shared.world.members(ids).await)
    }

    async fn channels(&mut self) -> wasmtime::Result<Vec<Channel>> {
        Ok(self.shared.world.channels().await)
    }

    async fn in_voice(&mut self, channel: ChannelId) -> wasmtime::Result<Vec<Member>> {
        Ok(self.shared.world.in_voice(channel).await)
    }

    async fn allowed(
        &mut self,
        member: MemberId,
        channel: ChannelId,
        right: Right,
    ) -> wasmtime::Result<bool> {
        Ok(self.shared.world.allowed(member, channel, right).await)
    }

    async fn has_role_of(
        &mut self,
        member: MemberId,
        setting: String,
    ) -> wasmtime::Result<RoleAnswer> {
        if self.setting(&setting) != Some(&SettingKind::Roles) {
            return Ok(RoleAnswer::NotSet);
        }
        Ok(self.shared.world.has_role_of(member, &setting).await)
    }
}

impl settings::Host for Plugin {
    async fn get(&mut self, key: String) -> wasmtime::Result<Option<Value>> {
        let default = match self.setting(&key) {
            None | Some(SettingKind::Roles) => return Ok(None),
            Some(kind) => default(kind),
        };
        Ok(self.shared.world.setting(&key).await.or(default))
    }
}

impl activities::Host for Plugin {
    async fn start(
        &mut self,
        channel: ChannelId,
        by: MemberId,
    ) -> wasmtime::Result<Result<ActivityId, StartError>> {
        if !self.shared.deeds.start(Instant::now()) {
            return Ok(Err(StartError::TooMany));
        }
        Ok(self.shared.world.start_activity(channel, by).await)
    }

    async fn set_status(
        &mut self,
        activity: ActivityId,
        status: Option<Status>,
    ) -> wasmtime::Result<()> {
        let status = status.map(wire_status);
        if let Some(Err(fault)) = status.as_ref().map(check_status) {
            let line = format!("a status line was not shown: {fault}");
            self.shared.log.note(&line);
            return Ok(());
        }
        self.shared.inbox().stage.set_status(activity, status);
        self.shared.status.notify_one();
        Ok(())
    }

    async fn end(&mut self, activity: ActivityId) -> wasmtime::Result<()> {
        let runs = self.shared.inbox().stage.has(activity);
        if runs {
            self.shared.world.end_activity(activity).await;
        }
        Ok(())
    }
}

impl views::Host for Plugin {
    async fn send(
        &mut self,
        view: ViewId,
        data: Vec<u8>,
    ) -> wasmtime::Result<Result<(), SendError>> {
        let is_open = self.shared.inbox().stage.is_open(view);
        let views = is_open.then(|| vec![view]);
        let world = Arc::clone(&self.shared.world);
        Ok(send(world, views, data).await)
    }

    async fn send_all(
        &mut self,
        activity: ActivityId,
        data: Vec<u8>,
    ) -> wasmtime::Result<Result<(), SendError>> {
        let views = self.shared.inbox().stage.views(activity);
        let world = Arc::clone(&self.shared.world);
        Ok(send(world, views, data).await)
    }

    async fn set_picture(
        &mut self,
        activity: ActivityId,
        name: String,
        data: Vec<u8>,
    ) -> wasmtime::Result<Result<(), PictureError>> {
        let now = Instant::now();
        let checked = {
            let stage = &mut self.shared.inbox().stage;
            stage.set_picture(activity, &name, &data, now)
        };
        match checked {
            Ok(()) => {}
            Err(PictureRefused::Invalid) => return Ok(Err(PictureError::Invalid)),
            Err(PictureRefused::TooMany) => return Ok(Err(PictureError::TooMany)),
        }
        let data = (!data.is_empty()).then_some(data);
        self.shared.world.set_picture(activity, name, data).await;
        Ok(Ok(()))
    }
}

impl time::Host for Plugin {
    async fn now(&mut self) -> wasmtime::Result<u64> {
        Ok(self.shared.world.now_ms())
    }
}

impl Plugin {
    fn setting(&self, key: &str) -> Option<&SettingKind> {
        let setting = self.settings.iter().find(|setting| setting.key == key);
        setting.map(|setting| &setting.kind)
    }
}

async fn send(
    world: Arc<dyn World>,
    views: Option<Vec<ViewId>>,
    data: Vec<u8>,
) -> Result<(), SendError> {
    let views = views.ok_or(SendError::Closed)?;
    if data.len() > MAX_PAGE_MESSAGE_LEN {
        return Err(SendError::TooLong);
    }
    if !views.is_empty() {
        world.send(views, data).await;
    }
    Ok(())
}

/// What a setting has before the owner touches it.
fn default(kind: &SettingKind) -> Option<Value> {
    match kind {
        SettingKind::Text { default, .. } => default.clone().map(Value::Text),
        SettingKind::Number { default, .. } => default.map(Value::Number),
        SettingKind::Toggle { default } => default.map(Value::Toggle),
        SettingKind::Choice { default, .. } => default.clone().map(Value::Choice),
        SettingKind::Secret { .. } | SettingKind::Roles => None,
    }
}
