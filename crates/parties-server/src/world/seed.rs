//! What a new server starts with.

use std::collections::BTreeMap;

use parties_perm::{ChannelId, Role, RoleId, ServerDefaults, Timestamp};

use crate::ids::IdGenerator;
use crate::model::{ChannelKind, ChannelState, Durable, RoleState};
use crate::settings::{Settings, WorldConfig};
use crate::storage::{Storage, StorageError};

/// Creates a new server in an empty database: the roles and the new-member
/// policy of the preset
/// (`docs/architecture/05-permissions-and-roles.md` section 9), the default
/// settings, and one text and one voice channel.
pub(super) fn seed(
    storage: &mut Storage,
    config: &WorldConfig,
    ids: &mut IdGenerator,
    now: Timestamp,
) -> Result<Durable, StorageError> {
    let defaults = ServerDefaults::new(config.preset);
    let mut roles = BTreeMap::new();
    for template in defaults.roles() {
        let id = RoleId(ids.next(now));
        roles.insert(
            id,
            RoleState {
                role: Role {
                    id,
                    position: template.position,
                    permissions: template.permissions,
                    limits: template.limits,
                },
                revision: 1,
                name: template.name.to_owned(),
                color: 0,
                hoisted: template.position != 0,
                mentionable: false,
                requires_hardware_key: false,
                created_at: now,
            },
        );
    }
    let mut channels = BTreeMap::new();
    for (position, (kind, name)) in [
        (ChannelKind::Text, "general"),
        (ChannelKind::Voice, "General"),
    ]
    .into_iter()
    .enumerate()
    {
        let id = ChannelId(ids.next(now));
        channels.insert(
            id,
            ChannelState {
                id,
                revision: 1,
                kind,
                parent: None,
                position: u32::try_from(position).unwrap_or(0),
                name: name.to_owned(),
                topic: String::new(),
                overwrites: Vec::new(),
                user_limit: 0,
                limit_caps: parties_perm::RoleLimits::UNLIMITED,
                slow_mode_seconds: 0,
                created_at: now,
            },
        );
    }
    let mut settings = Settings::new_server(defaults.new_members);
    // The text channel is where a new member lands, and where the server
    // says that they joined.
    settings.default_channel = channels
        .values()
        .find(|channel| channel.kind == ChannelKind::Text)
        .map(|channel| channel.id);
    let d = Durable {
        settings,
        owner: None,
        roles,
        channels,
        members: BTreeMap::new(),
        join_codes: BTreeMap::new(),
        bans: BTreeMap::new(),
        pictures: BTreeMap::new(),
        uploads: BTreeMap::new(),
        plugins: BTreeMap::new(),
        removed_plugins: BTreeMap::new(),
        activities: BTreeMap::new(),
        plugin_authors: BTreeMap::new(),
        owner_code: None,
    };
    storage.write(|tx| {
        tx.put_settings(&d.settings)?;
        tx.put_owner(None)?;
        let roles: Vec<&RoleState> = d.roles.values().collect();
        tx.put_roles(&roles)?;
        for channel in d.channels.values() {
            tx.put_channel(channel)?;
        }
        Ok(())
    })?;
    Ok(d)
}
