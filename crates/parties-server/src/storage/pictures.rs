//! The table `pictures`.

use std::collections::BTreeMap;

use parties_perm::Timestamp;
use rusqlite::params;

use super::{Storage, StorageError, Tx, corrupt, loaded, loaded_u32, stored_time};
use crate::model::{PictureHash, PictureInfo, PictureType};

impl Storage {
    pub(super) fn load_pictures(&self) -> Result<BTreeMap<PictureHash, PictureInfo>, StorageError> {
        const TABLE: &str = "pictures";
        let mut statement = self
            .connection
            .prepare_cached("SELECT hash, size, media_type, added_at FROM pictures")?;
        let mut rows = statement.query([])?;
        let mut pictures = BTreeMap::new();
        while let Some(row) = rows.next()? {
            let hash: Vec<u8> = row.get(0)?;
            let hash = PictureHash::from_slice(&hash)
                .ok_or_else(|| corrupt(TABLE, "hash does not have 64 bytes"))?;
            let info = PictureInfo {
                size: loaded_u32(TABLE, "size", row.get(1)?)?,
                media_type: PictureType::from_code(row.get(2)?)
                    .ok_or_else(|| corrupt(TABLE, "media_type is unknown"))?,
                added_at: Timestamp(loaded(row.get(3)?)),
            };
            pictures.insert(hash, info);
        }
        Ok(pictures)
    }
}

impl Tx<'_> {
    /// Stores a picture: its record and its bytes.
    pub(crate) fn put_picture(
        &self,
        hash: &PictureHash,
        info: &PictureInfo,
        data: &[u8],
    ) -> Result<(), StorageError> {
        self.tx
            .prepare_cached(
                "INSERT INTO pictures (hash, size, media_type, added_at, data) \
                 VALUES (?1, ?2, ?3, ?4, ?5) \
                 ON CONFLICT(hash) DO UPDATE SET size = excluded.size, \
                 media_type = excluded.media_type, added_at = excluded.added_at, \
                 data = excluded.data",
            )?
            .execute(params![
                hash.as_bytes().as_slice(),
                info.size,
                info.media_type.code(),
                stored_time(info.added_at),
                data,
            ])?;
        Ok(())
    }

    /// Forgets a picture no member refers to any more.
    pub(crate) fn delete_picture(&self, hash: &PictureHash) -> Result<(), StorageError> {
        self.tx.execute(
            "DELETE FROM pictures WHERE hash = ?1",
            [hash.as_bytes().as_slice()],
        )?;
        Ok(())
    }
}
