//! What a plugin that runs asks of the party
//! (`docs/architecture/21-plugins.md` section 8).
//!
//! A plugin is told of the channels it is on for and of no other: for it they
//! do not exist. What a member may do is answered by the permission engine, as
//! it is for the member.

use std::collections::BTreeSet;

use parties_perm::{ChannelId, Permissions, RoleId, Timestamp, UserId};
use parties_plugin_api::manifest::{PluginId, SettingKind};
use parties_plugin_host::world::{Channel, Member, Right, RoleAnswer, Value};
use parties_proto::names;

use super::super::World;
use super::super::routes::plays_aux_audio;
use crate::model::{ChannelKind, ChannelState};
use crate::outcome::Outcome;
use crate::plugins::{InstalledPlugin, RunId, SettingValue};

/// The world for one plugin that is wanted, while it asks.
#[derive(Debug)]
pub struct AskingPlugin<'a> {
    pub(super) world: &'a mut World,
    pub(super) plugin: InstalledPlugin,
}

impl World {
    /// Lets a run of a plugin ask something. `None` when nobody wants it any
    /// more: whatever it asks then is not answered.
    pub fn plugin_asks<T>(
        &mut self,
        plugin: &PluginId,
        run: RunId,
        now: Timestamp,
        ask: impl FnOnce(&mut AskingPlugin<'_>) -> T,
    ) -> (Option<T>, Outcome) {
        self.begin(now);
        let desk = self.plugins.as_ref();
        let is_current = desk.is_some_and(|desk| desk.runs.is_current(plugin, run));
        let plugin = self.d.plugins.get(plugin).filter(|_| is_current).cloned();
        let answer = plugin.map(|plugin| {
            ask(&mut AskingPlugin {
                world: self,
                plugin,
            })
        });
        (answer, self.finish())
    }
}

impl AskingPlugin<'_> {
    /// Those of these who are members.
    #[must_use]
    pub fn members(&self, ids: &[u64]) -> Vec<Member> {
        let members = ids.iter().filter_map(|id| self.member(UserId(*id)));
        members.collect()
    }

    fn member(&self, user: UserId) -> Option<Member> {
        let member = self.world.d.members.get(&user)?;
        Some(Member {
            id: user.0,
            name: names::shown(&member.display_name, &member.nickname).to_owned(),
        })
    }

    /// The channels it is on for.
    #[must_use]
    pub fn channels(&self) -> Vec<Channel> {
        let channels = self.plugin.channels.iter();
        channels
            .filter_map(|id| self.channel(*id))
            .map(|channel| Channel {
                id: channel.id.0,
                name: channel.name.clone(),
                voice: channel.kind == ChannelKind::Voice,
            })
            .collect()
    }

    /// A channel, if the plugin is on for it.
    pub(super) fn channel(&self, id: ChannelId) -> Option<&ChannelState> {
        let is_on = self.plugin.channels.contains(&id);
        self.world.d.channels.get(&id).filter(|_| is_on)
    }

    /// Who is in a voice channel.
    #[must_use]
    pub fn in_voice(&self, channel: u64) -> Vec<Member> {
        let room = self.channel(ChannelId(channel));
        let room = room.and_then(|channel| self.world.rooms.get(&channel.id));
        let sessions = room.into_iter().flatten();
        // Somebody may be there with two devices.
        let users: BTreeSet<UserId> = sessions
            .filter_map(|session| self.world.session_user(*session))
            .collect();
        users.into_iter().filter_map(|id| self.member(id)).collect()
    }

    /// Whether a member may do this in a channel.
    #[must_use]
    pub fn allowed(&self, member: u64, channel: u64, right: Right) -> bool {
        let Some(channel) = self.channel(ChannelId(channel)) else {
            return false;
        };
        let user = UserId(member);
        let state = self.world.d.members.get(&user);
        let Some((perm, member)) = self.world.perm(user).zip(state) else {
            return false;
        };
        // Nothing in a channel the member cannot see.
        let held = perm.in_channel(channel, self.world.now);
        match right {
            Right::ManageActivity => {
                let mutes = held.contains(Permissions::MUTE_MEMBERS) && self.plays_sound();
                mutes || held.contains(Permissions::MANAGE_CHANNELS)
            }
            Right::Write => held.contains(Permissions::SEND_MESSAGES),
            Right::PlaySound => plays_aux_audio(held, member),
        }
    }

    fn plays_sound(&self) -> bool {
        let facts = self.world.package_state(&self.plugin.id).facts();
        facts.is_some_and(|facts| facts.plays_sound())
    }

    /// Whether a member has one of the roles a setting names. Roles that are
    /// gone are nobody's.
    #[must_use]
    pub fn has_role_of(&self, member: u64, setting: &str) -> RoleAnswer {
        let Some(SettingValue::Plain(roles)) = self.plugin.settings.get(setting) else {
            return RoleAnswer::NotSet;
        };
        let mut roles = roles.split(',').filter_map(|id| id.parse().ok());
        let member = self.world.d.members.get(&UserId(member));
        let has = |role: RoleId| {
            member.is_some_and(|member| role == self.world.everyone || member.roles.contains(&role))
        };
        if roles.any(|role| has(RoleId(role))) {
            RoleAnswer::Yes
        } else {
            RoleAnswer::No
        }
    }

    /// The value of a setting, or the default of the manifest. The one place
    /// where a secret comes back from the database.
    pub fn setting(&mut self, key: &str) -> Option<Value> {
        let facts = self.world.package_state(&self.plugin.id).facts()?;
        let kind = facts.setting(key)?.kind.clone();
        let written = match self.plugin.settings.get(key) {
            Some(SettingValue::Plain(value)) => value.clone(),
            Some(SettingValue::Secret) => {
                let number = self.plugin.number;
                let secret = self
                    .world
                    .read(|storage| storage.plugin_secret(number, key));
                // A failure is in the outcome.
                secret.ok()??.0
            }
            None => kind.default_value()?,
        };
        match kind {
            SettingKind::Text { .. } | SettingKind::Secret { .. } => Some(Value::Text(written)),
            SettingKind::Number { .. } => written.parse().ok().map(Value::Number),
            SettingKind::Toggle { .. } => written.parse().ok().map(Value::Toggle),
            SettingKind::Choice { .. } => Some(Value::Choice(written)),
            SettingKind::Roles => None,
        }
    }
}
