//! A server from before the plugins: its database opens with all that is in
//! it, and a client that knows nothing of plugins is told nothing of them.

use parties_proto::v2::{self, client_frame::Body};
use parties_server::Storage;
use parties_server::storage::{MIGRATIONS, SCHEMA_VERSION};

use super::common::temp::{TempDatabase, WITHOUT_PLUGINS};
use super::common::{Harness, Login, OWNER_SEED, config};
use super::{enable, music};

/// Every table and index with its text, but for the white space.
fn schema(connection: &rusqlite::Connection) -> Vec<(String, String)> {
    let mut all = connection
        .prepare("SELECT name, coalesce(sql, '') FROM sqlite_master ORDER BY name")
        .expect("a query");
    let all = all.query_map([], |row| Ok((row.get(0)?, row.get(1)?)));
    all.expect("the schema")
        .collect::<Result<_, _>>()
        .expect("its rows")
}

#[test]
fn a_database_from_before_the_plugins_opens_with_all_that_is_in_it() {
    let file = TempDatabase::new("before-plugins");
    let mut h = Harness::over(file.open(), config());
    let owner = h.join(OWNER_SEED, "Owner");
    let general = h.channel("general");
    let role = h.create_role(owner, "Band", parties_perm::Permissions::SPEAK);
    h.assign(owner, owner, role);
    let message = h.send(owner, general, "still here");
    let before = h.durable().clone();
    let log = h.world.storage().audit_log(100).expect("the log");
    drop(h);

    // The file as version 3 left it.
    let connection = rusqlite::Connection::open(&file.0).expect("the file");
    let back = format!("{WITHOUT_PLUGINS} PRAGMA user_version = 3;");
    connection.execute_batch(&back).expect("version 3");
    let third = rusqlite::Connection::open_in_memory().expect("a database");
    for migration in &MIGRATIONS[..3] {
        third.execute_batch(migration.sql).expect("version 3");
    }
    assert_eq!(schema(&connection), schema(&third));
    drop(connection);

    let mut storage = Storage::open(&file.0).expect("the file opens");
    let pending = storage.pending_migrations().expect("pending");
    assert_eq!(pending[0].version, 4);
    assert_eq!(storage.migrate().expect("migrates"), SCHEMA_VERSION);
    assert_eq!(storage.load().expect("loads").as_ref(), Some(&before));
    assert_eq!(storage.audit_log(100).expect("the log"), log);
    assert!(storage.is_consistent().expect("checks run"));
    let mut h = Harness::over(storage, config());
    let owner = h.join(OWNER_SEED, "Owner");
    let history = h.history(owner, general);
    assert_eq!(history.last().expect("the message").id, message.id);
    assert!(h.plugin_list(owner).is_empty());
    h.install(owner, &music("1.0.0"));
    h.check();
}

#[test]
fn a_client_that_knows_nothing_of_plugins_is_told_nothing_of_them() {
    let (mut h, owner) = Harness::open();
    let old = Login {
        without_features: true,
        ..Login::named("Old")
    };
    let old = h.login(2, &old).expect("admitted");
    let new = h.join(3, "New");
    let marks = [old, new, owner].map(|client| (client, h.mark(client)));
    h.install(owner, &music("1.0.0"));
    h.ok(owner, enable(true));
    for (client, mark) in marks {
        let since = h.mirror(client).kinds_since(mark);
        assert!(since.is_empty(), "{since:?}");
    }
    // The new right is a bit an old client does not know.
    let message = h.send(old, h.channel("general"), "hello");
    assert_ne!(message.id, 0);
    h.ok(
        owner,
        Body::EnablePlugin(v2::EnablePlugin {
            plugin_id: super::MUSIC.to_owned(),
            enabled: false,
        }),
    );
    // The snapshot of one that signs in now names none either: the mirror
    // looks.
    h.join(4, "Late");
}
