//! Backups of the server (`docs/architecture/07-server-management.md`
//! section 11): the database, copied with SQLite's online backup, into
//! `backups/`, on a schedule while the server runs (`[backup]` of
//! `server.toml`) and on demand (`parties-server backup`).
//!
//! | File | Made by | Removed |
//! |---|---|---|
//! | `scheduled-<ms>.db` | The schedule | The oldest beyond `[backup] keep` |
//! | `manual-<ms>.db` | `parties-server backup` | Never by the server |
//! | `parties-v<n>-<ms>.db` | The start before a migration | Never by the server |
//!
//! `<ms>` is the time of the copy in milliseconds since the Unix epoch,
//! zero-padded to 20 digits, so that the names sort by time. A copy is
//! written to a `.partial` name and renamed when it is complete: a file
//! with the final name is always a whole database. What a server that was
//! killed during a copy left under a `.partial` name goes at the next start
//! ([`remove_unfinished`]).
//!
//! A backup is the database and nothing else, and the database holds the
//! server's identity key (decision D-38): a backup brings the server back
//! as the server its members know, and whoever holds a backup holds the
//! key. Every copy is owner-only before a byte is written to it, in a
//! `backups/` that is owner-only too ([`crate::data_dir`]).
//!
//! # Restoring
//!
//! 1. Stop the server.
//! 2. Move `parties.db`, `parties.db-wal` and `parties.db-shm` aside.
//! 3. Copy the backup's `.db` file to `parties.db` in the data directory.
//! 4. Start the server. A backup made by an older build is migrated as any
//!    old database is, after a copy of its own.
//!
//! The files under `files/` are not in the database; a restore of the
//! database alone leaves attachments the restored messages do not name,
//! and the retention task removes them in time. Neither are the packages
//! under `plugins/`: a plugin the restored database names and that is not
//! there is off until it is installed again.

use core::time::Duration;
use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};

use parties_server::Storage;
use parties_server::net::wall_clock;

use crate::data_dir::{DataDir, DataError};

/// The prefix of a scheduled backup.
pub const SCHEDULED_PREFIX: &str = "scheduled-";

/// The prefix of a backup made by `parties-server backup`.
pub const MANUAL_PREFIX: &str = "manual-";

/// The prefix of a backup made before a migration; the schema version and a
/// hyphen follow.
const MIGRATION_PREFIX: &str = "parties-v";

/// What a copy has after its final name until it is whole.
const PARTIAL_SUFFIX: &str = ".partial";

/// What SQLite puts after the name of a database it writes a copy into, for
/// the file it keeps beside it meanwhile.
const JOURNAL_SUFFIX: &str = "-journal";

/// The most entries of `backups/` looked at when the scheduled backups are
/// counted or unfinished ones are looked for; in a directory with more, those
/// beyond them stay.
pub const MAX_BACKUP_SCAN: usize = 10_000;

/// The name of a backup made at `now_ms`.
#[must_use]
pub fn backup_name(prefix: &str, now_ms: u64) -> String {
    format!("{prefix}{now_ms:020}.db")
}

/// Copies the database of `dir` into `backups/` under `prefix`; the path of
/// the copy. The server may be running: the copy is made with SQLite's
/// online backup, as of one transaction. The copy holds the server's
/// identity key, as the database does.
///
/// # Errors
///
/// [`DataError::NoDatabase`] when there is no database,
/// [`DataError::Database`] when the copy fails, [`DataError::Io`] when a
/// file cannot be written or renamed into place.
pub fn backup_now(dir: &DataDir, prefix: &str, now_ms: u64) -> Result<PathBuf, DataError> {
    let source = dir.database();
    if !source.is_file() {
        return Err(DataError::NoDatabase(dir.root().to_path_buf()));
    }
    dir.prepare()?;
    // The files SQLite opens beside the database are owner-only before it
    // writes to them, also when no server runs.
    dir.protect_database()?;
    let backups = dir.backups();
    let name = backup_name(prefix, now_ms);
    let target = backups.join(&name);
    if target.exists() {
        return Err(DataError::Io {
            path: target,
            source: std::io::ErrorKind::AlreadyExists.into(),
        });
    }
    let partial = backups.join(name + PARTIAL_SUFFIX);
    // A partial copy left by a crash is not a backup.
    let _ = fs::remove_file(&partial);
    // Made owner-only and empty first: SQLite takes an empty file as a new
    // database and writes the copy into it.
    dir.create_private(&partial)?;
    if let Err(source) = Storage::backup_file(&source, &partial) {
        let _ = fs::remove_file(&partial);
        return Err(DataError::Database {
            path: dir.database(),
            source,
        });
    }
    fs::rename(&partial, &target).map_err(|source| DataError::Io {
        path: target.clone(),
        source,
    })?;
    #[cfg(unix)]
    keep_names(&backups);
    Ok(target)
}

/// Has the system write down the names in `folder`. Without it a loss of power
/// could take the final name of a copy back and leave the changed database, and
/// the next start would remove the copy as an unfinished one. Some file systems
/// cannot do it for a folder; the copy is as good as before then.
#[cfg(unix)]
fn keep_names(folder: &Path) {
    if let Err(error) = fs::File::open(folder).and_then(|folder| folder.sync_all()) {
        tracing::debug!(%error, "the names of the backups were not flushed");
    }
}

/// Copies the database of `dir`, which has the schema `version`, into
/// `backups/` before it is migrated. Only once this has returned is there a
/// whole copy, and only then may the migration begin.
///
/// # Errors
///
/// As [`backup_now`].
pub fn before_migration(dir: &DataDir, version: u32, now_ms: u64) -> Result<(), DataError> {
    let path = backup_now(dir, &format!("{MIGRATION_PREFIX}{version}-"), now_ms)?;
    tracing::info!(backup = %shown_name(&path), "database backed up before its migration");
    Ok(())
}

/// Removes the copies in `backups` that a server was making when it was
/// killed. Only for the process that holds the directory
/// ([`DataDir::lock`]): no other makes a scheduled copy or one before a
/// migration, so none of these is still being written. `parties-server
/// backup` runs beside a server, so a copy of that one stays.
///
/// A file that cannot be removed takes room and does no other harm: that is
/// logged, and the start goes on.
pub fn remove_unfinished(backups: &Path) {
    let unfinished = match files_named(backups, is_unfinished) {
        Ok(unfinished) => unfinished,
        Err(error) => {
            tracing::warn!(%error, "unfinished copies of the database were not looked for");
            return;
        }
    };
    for path in unfinished {
        match remove(&path) {
            Ok(()) => tracing::info!(
                file = %shown_name(&path),
                "removed what was left of an unfinished copy of the database"
            ),
            Err(error) => tracing::warn!(%error, "an unfinished copy of the database stays"),
        }
    }
}

/// Removes the oldest scheduled backups of `backups` beyond `keep`; how
/// many were removed. Other files are left alone.
///
/// # Errors
///
/// [`DataError::Io`] when the directory cannot be read or a file cannot be
/// removed.
pub fn prune(backups: &Path, keep: usize) -> Result<usize, DataError> {
    let mut scheduled = files_named(backups, is_scheduled)?;
    // The names sort by time.
    scheduled.sort();
    let excess = scheduled.len().saturating_sub(keep);
    scheduled
        .iter()
        .take(excess)
        .try_for_each(|path| remove(path))?;
    Ok(excess)
}

/// The entries of `backups` whose names `wanted` takes, of the first
/// [`MAX_BACKUP_SCAN`], in no order.
fn files_named(backups: &Path, wanted: fn(&str) -> bool) -> Result<Vec<PathBuf>, DataError> {
    let io = |source| DataError::Io {
        path: backups.to_path_buf(),
        source,
    };
    let mut found = Vec::new();
    for entry in fs::read_dir(backups).map_err(io)?.take(MAX_BACKUP_SCAN) {
        let entry = entry.map_err(io)?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if wanted(name) {
            found.push(entry.path());
        }
    }
    Ok(found)
}

fn remove(path: &Path) -> Result<(), DataError> {
    fs::remove_file(path).map_err(|source| DataError::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// The name of the backup at `path`, for the log.
fn shown_name(path: &Path) -> Cow<'_, str> {
    path.file_name().unwrap_or_default().to_string_lossy()
}

/// Whether `name` is a whole scheduled backup.
fn is_scheduled(name: &str) -> bool {
    name.strip_prefix(SCHEDULED_PREFIX)
        .and_then(|rest| rest.strip_suffix(".db"))
        .is_some_and(is_number)
}

/// Whether `name` is a whole backup from before a migration.
fn is_before_migration(name: &str) -> bool {
    name.strip_prefix(MIGRATION_PREFIX)
        .and_then(|rest| rest.strip_suffix(".db"))
        .and_then(|rest| rest.split_once('-'))
        .is_some_and(|(version, time)| is_number(version) && is_number(time))
}

/// Whether `name` is that of a copy the server itself had not finished, or
/// of the file SQLite kept beside it.
fn is_unfinished(name: &str) -> bool {
    name.strip_suffix(JOURNAL_SUFFIX)
        .unwrap_or(name)
        .strip_suffix(PARTIAL_SUFFIX)
        .is_some_and(|whole| is_scheduled(whole) || is_before_migration(whole))
}

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

/// Makes a scheduled backup every `interval` and keeps the newest `keep`.
/// Runs until its task is dropped; a failure is logged and the next round
/// tries again.
pub async fn schedule(dir: DataDir, interval: Duration, keep: usize) {
    let mut ticks = tokio::time::interval_at(tokio::time::Instant::now() + interval, interval);
    ticks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        ticks.tick().await;
        let round = {
            let dir = dir.clone();
            tokio::task::spawn_blocking(move || {
                let path = backup_now(&dir, SCHEDULED_PREFIX, wall_clock().0)?;
                let removed = prune(&dir.backups(), keep)?;
                Ok::<_, DataError>((path, removed))
            })
        };
        match round.await {
            Ok(Ok((path, removed))) => tracing::info!(
                backup = %shown_name(&path),
                removed,
                "database backed up"
            ),
            Ok(Err(error)) => tracing::error!(%error, "the scheduled backup failed"),
            Err(error) => tracing::error!(%error, "the scheduled backup did not finish"),
        }
    }
}

#[cfg(test)]
mod tests {
    use parties_server::storage::{MIGRATIONS, SCHEMA_VERSION};

    use super::*;

    struct Temp(PathBuf);

    impl Temp {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "parties-serverd-backup-{name}-{}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            Self(path)
        }
    }

    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    /// The names in `folder`, sorted.
    fn names(folder: &Path) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(folder)
            .expect("there")
            .map(|entry| shown_name(&entry.expect("an entry").path()).into_owned())
            .collect();
        names.sort();
        names
    }

    /// Puts the database of a server of the schema before this one into
    /// `dir`.
    fn older_database(dir: &DataDir) -> u32 {
        let older = SCHEMA_VERSION - 1;
        let database = rusqlite::Connection::open(dir.database()).expect("made");
        for step in MIGRATIONS.iter().filter(|step| step.version <= older) {
            database.execute_batch(step.sql).expect("the schema");
        }
        database
            .execute(
                "INSERT INTO server_settings (key, value) VALUES ('identity_key', ?1)",
                [[7_u8; 32].as_slice()],
            )
            .expect("the key");
        database
            .pragma_update(None, "user_version", older)
            .expect("the version");
        older
    }

    #[test]
    fn names_sort_by_time_and_only_scheduled_ones_are_pruned() {
        assert!(backup_name(SCHEDULED_PREFIX, 9) < backup_name(SCHEDULED_PREFIX, 10));
        assert!(is_scheduled(&backup_name(SCHEDULED_PREFIX, 1)));
        assert!(!is_scheduled(&backup_name(MANUAL_PREFIX, 1)));
        assert!(!is_scheduled("scheduled-00000000000000000001.db.partial"));
        assert!(!is_scheduled("scheduled-.db"));

        let temp = Temp::new("prune");
        fs::create_dir_all(&temp.0).expect("made");
        for ms in [5, 1, 3, 2, 4] {
            fs::write(temp.0.join(backup_name(SCHEDULED_PREFIX, ms)), b"x").expect("written");
        }
        fs::write(temp.0.join(backup_name(MANUAL_PREFIX, 0)), b"x").expect("written");
        fs::write(temp.0.join("parties-v1-0.db"), b"x").expect("written");
        assert_eq!(prune(&temp.0, 2).expect("pruned"), 3);
        assert_eq!(
            names(&temp.0),
            [
                backup_name(MANUAL_PREFIX, 0),
                "parties-v1-0.db".to_owned(),
                backup_name(SCHEDULED_PREFIX, 4),
                backup_name(SCHEDULED_PREFIX, 5),
            ]
        );
        assert_eq!(prune(&temp.0, 2).expect("pruned"), 0);
    }

    #[test]
    fn a_backup_is_a_whole_database_that_opens() {
        let temp = Temp::new("copy");
        let dir = DataDir::new(temp.0.clone());
        dir.prepare().expect("made");
        assert!(matches!(
            backup_now(&dir, MANUAL_PREFIX, 1),
            Err(DataError::NoDatabase(_))
        ));
        // A database held open by a writer, as a running server holds it.
        let database = dir.open_database(1).expect("opened");
        let path = backup_now(&dir, MANUAL_PREFIX, 2).expect("copied");
        assert!(path.ends_with(backup_name(MANUAL_PREFIX, 2)));
        let copy = Storage::open(&path).expect("the copy opens");
        assert_eq!(
            copy.schema_version().expect("readable"),
            database.storage.schema_version().expect("readable")
        );
        assert!(copy.pending_migrations().expect("readable").is_empty());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = fs::metadata(&path).expect("there").permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        #[cfg(windows)]
        {
            let list = crate::data_dir::windows_acl::show(&path).expect("icacls runs");
            assert!(!list.contains("(I)"), "{list}");
        }
        // The same name twice is refused rather than overwritten.
        assert!(backup_now(&dir, MANUAL_PREFIX, 2).is_err());
    }

    /// The copy before a migration breaks off while it still has its
    /// `.partial` name: something is in the way there. Nothing has the final
    /// name, the database is as it was, and the next start makes a whole
    /// copy of it.
    #[test]
    fn a_copy_before_a_migration_that_breaks_off_is_no_backup() {
        let temp = Temp::new("broken-off");
        let dir = DataDir::new(temp.0.clone());
        dir.prepare().expect("made");
        let older = older_database(&dir);
        let whole = |now_ms| backup_name(&format!("parties-v{older}-"), now_ms);
        let in_the_way = dir.backups().join(whole(1) + ".partial");
        fs::create_dir(&in_the_way).expect("made");

        assert!(dir.open_database(1).is_err(), "no start without a copy");
        assert_eq!(names(&dir.backups()), [whole(1) + ".partial"]);
        let version = |path: &Path| Storage::schema_version_of(path).expect("readable");
        assert_eq!(version(&dir.database()), Some(older), "not migrated");

        fs::remove_dir(&in_the_way).expect("removed");
        let database = dir.open_database(2).expect("the next start");
        assert!(!database.created);
        assert_eq!(version(&dir.database()), Some(SCHEMA_VERSION));
        assert_eq!(names(&dir.backups()), [whole(2)]);
        let copy = dir.backups().join(whole(2));
        assert_eq!(version(&copy), Some(older));
        let copied = Storage::open(&copy).expect("the copy opens");
        assert_eq!(
            copied.pending_migrations().expect("readable").len(),
            1,
            "the copy is from before the migration"
        );
    }

    /// What a killed server left of its own copies goes at the next start.
    /// Whole copies, one that `parties-server backup` may be making at this
    /// moment and files of somebody else stay.
    #[test]
    fn what_a_killed_server_left_of_a_copy_goes_at_the_next_start() {
        let temp = Temp::new("killed");
        let dir = DataDir::new(temp.0.clone());
        dir.prepare().expect("made");
        let scheduled = backup_name(SCHEDULED_PREFIX, 1);
        let before_migration = backup_name("parties-v3-", 1);
        for whole in [&scheduled, &before_migration] {
            for end in ["", ".partial", ".partial-journal"] {
                fs::write(dir.backups().join(format!("{whole}{end}")), b"x").expect("written");
            }
        }
        let others = [
            backup_name(MANUAL_PREFIX, 1) + ".partial",
            "mine.db.partial".to_owned(),
            "parties-v3-old.db.partial".to_owned(),
            "parties-vx-1.db.partial".to_owned(),
            "scheduled-1.db.partial.txt".to_owned(),
        ];
        for name in &others {
            fs::write(dir.backups().join(name), b"x").expect("written");
        }

        drop(dir.open_database(2).expect("the next start"));
        let mut stay = others.to_vec();
        stay.extend([scheduled, before_migration]);
        stay.sort();
        assert_eq!(names(&dir.backups()), stay);
    }

    /// What C-7 was about, and decision D-38 settles: the backup alone
    /// brings the server back as the server its members know. A backup
    /// copied into an empty directory, as the restore steps say, starts
    /// with the key the server had.
    #[test]
    fn a_backup_restores_the_server_with_its_identity() {
        let temp = Temp::new("restore");
        let dir = DataDir::new(temp.0.join("old"));
        dir.prepare().expect("made");
        let key = dir.open_database(1).expect("opened").key.public_key();
        let backup = backup_now(&dir, MANUAL_PREFIX, 2).expect("copied");

        let restored = DataDir::new(temp.0.join("new"));
        restored.prepare().expect("made");
        fs::copy(&backup, restored.database()).expect("the database is put back");
        let again = restored.open_database(3).expect("the backup opens");
        assert!(!again.created, "the server is not made anew");
        assert_eq!(again.key.public_key(), key);
    }
}
