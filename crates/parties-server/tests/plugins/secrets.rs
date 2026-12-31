//! A secret goes into the database and comes out nowhere else.

use parties_proto::v2::{self, StatusCode, client_frame::Body};
use parties_server::Storage;
use rusqlite::types::ValueRef;

use super::common::temp::TempDatabase;
use super::common::{Client, Harness, OWNER_SEED, config};
use super::{kept, last_entry, music, remove, secret, set};

const SECRET: &str = "what-nobody-but-the-plugin-reads";

/// The tables of the database that hold the secret, in any column.
fn tables_with_it(file: &TempDatabase) -> Vec<String> {
    let connection = rusqlite::Connection::open(&file.0).expect("the file");
    let mut names = connection
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
        .expect("a query");
    let names = names.query_map([], |row| row.get::<_, String>(0));
    let names: Result<Vec<_>, _> = names.expect("the tables").collect();
    let holds = |table: &String| {
        // A virtual table without its module cannot be read here.
        let Ok(mut all) = connection.prepare(&format!("SELECT * FROM {table}")) else {
            return false;
        };
        let columns = all.column_count();
        let mut rows = all.query([]).expect("the rows");
        while let Some(row) = rows.next().expect("a row") {
            for column in 0..columns {
                if let ValueRef::Text(bytes) | ValueRef::Blob(bytes) =
                    row.get_ref(column).expect("a value")
                    && String::from_utf8_lossy(bytes).contains(SECRET)
                {
                    return true;
                }
            }
        }
        false
    };
    names
        .expect("their names")
        .into_iter()
        .filter(holds)
        .collect()
}

#[test]
fn a_secret_is_in_no_answer_entry_error_or_debug_output() {
    let file = TempDatabase::new("plugin-secret");
    let mut h = Harness::over(file.open(), config());
    let owner = h.join(OWNER_SEED, "Owner");
    h.install(owner, &music("1.0.0"));

    let request = set(&[("token", secret(SECRET))]);
    assert!(!format!("{request:?}").contains(SECRET));
    let frame = v2::ClientFrame {
        body: Some(request.clone()),
        ..v2::ClientFrame::default()
    };
    assert!(!format!("{frame:?}").contains(SECRET));

    let too_long = format!("{SECRET}{SECRET}");
    for refused in [
        set(&[("token", secret(&too_long))]),
        set(&[("greeting", secret(SECRET))]),
        set(&[("nothing", secret(SECRET))]),
        set(&[("token", secret(&format!("{SECRET}\n")))]),
    ] {
        let status = h.refused_whole(owner, refused, StatusCode::Invalid);
        assert!(!format!("{status:?}").contains(SECRET));
    }
    assert!(tables_with_it(&file).is_empty());

    let answer = h.request(owner, request);
    assert_eq!(answer.payload, None);
    assert!(!format!("{answer:?}").contains(SECRET));
    let entry = last_entry(&h);
    assert!(!format!("{entry:?}").contains(SECRET));
    assert!(entry.changes[0].secret);
    let page = h.page(owner, Body::ListPlugins(v2::ListPlugins::default()));
    assert!(!format!("{page:?}").contains(SECRET));
    let log = h.page(owner, Body::FetchAuditLog(v2::FetchAuditLog::default()));
    assert!(!format!("{log:?}").contains(SECRET));
    assert!(!format!("{:?}", h.durable()).contains(SECRET));
    assert!(!format!("{:?}", h.world.storage().load()).contains(SECRET));
    let token = h.plugin_list(owner).remove(0).settings.remove(1);
    assert_eq!((&token.key[..], &token.value[..]), ("token", ""));
    assert!(token.is_set);

    // It is there, in one place, and survives an update.
    assert_eq!(tables_with_it(&file), ["plugin_settings"]);
    h.install(owner, &music("2.0.0"));
    assert_eq!(tables_with_it(&file), ["plugin_settings"]);
    assert!(kept(&h).settings.contains_key("token"));
    h.check();

    h.ok(owner, remove(true));
    assert!(tables_with_it(&file).is_empty(), "it goes, whatever stays");
}

#[test]
fn a_secret_a_new_version_no_longer_has_is_deleted() {
    let file = TempDatabase::new("plugin-secret-gone");
    let mut h = Harness::over(file.open(), config());
    let owner = h.join(OWNER_SEED, "Owner");
    h.install(owner, &music("1.0.0"));
    h.ok(owner, set(&[("token", secret(SECRET))]));
    h.install(owner, &music("2.0.0").with_settings(""));
    assert!(tables_with_it(&file).is_empty());
    h.install(owner, &music("3.0.0"));
    assert!(kept(&h).settings.is_empty());
    h.check();
}

/// The bytes of the file, and of a backup made of it.
fn bytes_of(file: &TempDatabase) -> [Vec<u8>; 2] {
    let backup = file.0.with_extension("backup");
    let _ = std::fs::remove_file(&backup);
    Storage::backup_file(&file.0, &backup).expect("a backup");
    let copied = std::fs::read(&backup).expect("the backup");
    std::fs::remove_file(&backup).expect("removed");
    [std::fs::read(&file.0).expect("the file"), copied]
}

/// A row that is deleted stays in the file until something is written over
/// it, and every backup copies it.
#[test]
fn a_secret_that_is_gone_is_in_no_byte_of_the_file_nor_of_a_later_backup() {
    let holds = |bytes: &[u8]| {
        bytes
            .windows(SECRET.len())
            .any(|bytes| bytes == SECRET.as_bytes())
    };
    type Go = fn(&mut Harness, Client);
    let gone: [(&str, Go); 4] = [
        ("replaced", |h, owner| {
            h.ok(owner, set(&[("token", secret("another"))]));
        }),
        ("taken away", |h, owner| {
            h.ok(owner, set(&[("token", None)]));
        }),
        ("dropped by an update", |h, owner| {
            h.install(owner, &music("2.0.0").with_settings(""));
        }),
        ("removed with its plugin", |h, owner| {
            h.ok(owner, remove(false));
        }),
    ];
    for (how, go) in gone {
        let file = TempDatabase::new("plugin-secret-bytes");
        let mut h = Harness::over(file.open(), config());
        let owner = h.join(OWNER_SEED, "Owner");
        h.install(owner, &music("1.0.0"));
        h.ok(owner, set(&[("token", secret(SECRET))]));
        drop(h);
        assert!(bytes_of(&file).iter().all(|bytes| holds(bytes)), "{how}");

        let mut h = Harness::over(file.open(), config());
        let owner = h.join(OWNER_SEED, "Owner");
        h.install(owner, &music("1.0.0"));
        go(&mut h, owner);
        drop(h);
        assert!(!bytes_of(&file).iter().any(|bytes| holds(bytes)), "{how}");
    }
}
