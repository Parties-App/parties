//! The tables `bans` and `ban_keys`.

use std::collections::BTreeMap;

use parties_identity::PublicKey;
use parties_perm::{Timestamp, UserId};
use rusqlite::params;

use super::{Storage, StorageError, Tx, corrupt, loaded, loaded_opt_time};
use super::{stored, stored_opt_time, stored_time};
use crate::ids::BanId;
use crate::model::Ban;

impl Storage {
    pub(super) fn load_bans(&self) -> Result<BTreeMap<BanId, Ban>, StorageError> {
        let mut statement = self.connection.prepare_cached(
            "SELECT id, user_id, display_name, reason, actor_id, created_at, expires_at FROM bans",
        )?;
        let mut rows = statement.query([])?;
        let mut bans = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let id = BanId(loaded(row.get(0)?));
            let actor: Option<i64> = row.get(4)?;
            let ban = Ban {
                id,
                user: UserId(loaded(row.get(1)?)),
                display_name: row.get(2)?,
                keys: Vec::new(),
                reason: row.get(3)?,
                actor: actor.map(|actor| UserId(loaded(actor))),
                created_at: Timestamp(loaded(row.get(5)?)),
                expires_at: loaded_opt_time(row.get(6)?),
            };
            bans.insert(id, ban);
        }

        let mut statement = self.connection.prepare_cached(
            "SELECT ban_id, public_key FROM ban_keys ORDER BY ban_id, public_key",
        )?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let ban = BanId(loaded(row.get(0)?));
            let bytes: Vec<u8> = row.get(1)?;
            let key = PublicKey::from_slice(&bytes)
                .map_err(|_| corrupt("ban_keys", "public_key is not a valid key"))?;
            if let Some(ban) = bans.get_mut(&ban) {
                ban.keys.push(key);
            }
        }
        for ban in bans.values_mut() {
            ban.keys.sort_unstable();
        }
        Ok(bans)
    }
}

impl Tx<'_> {
    /// Writes a new ban, with the keys it refuses.
    pub(crate) fn put_ban(&self, ban: &Ban) -> Result<(), StorageError> {
        self.tx
            .prepare_cached(
                "INSERT INTO bans (id, user_id, display_name, reason, actor_id, created_at, \
                 expires_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            )?
            .execute(params![
                stored(ban.id.0),
                stored(ban.user.0),
                ban.display_name,
                ban.reason,
                ban.actor.map(|actor| stored(actor.0)),
                stored_time(ban.created_at),
                stored_opt_time(ban.expires_at),
            ])?;
        let mut insert = self
            .tx
            .prepare_cached("INSERT INTO ban_keys (ban_id, public_key) VALUES (?1, ?2)")?;
        for key in &ban.keys {
            insert.execute(params![stored(ban.id.0), key.as_bytes().as_slice()])?;
        }
        Ok(())
    }

    /// Deletes a ban.
    pub(crate) fn delete_ban(&self, ban: BanId) -> Result<(), StorageError> {
        self.tx
            .execute("DELETE FROM bans WHERE id = ?1", [stored(ban.0)])?;
        Ok(())
    }
}
