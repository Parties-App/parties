//! Whoever manages channels may make and change one that their roles do not
//! let them see. The command did what it was told, and says so
//! (`docs/architecture/05-permissions-and-roles.md` section 7.3).

mod support;

use serde_json::json;
use support::{TempDir, TestServer, join, owner_of, text};

#[test]
fn a_channel_that_its_maker_may_not_see_was_made() {
    let server = TestServer::start();
    let dir = TempDir::new("hidden");
    let link = server.link();
    let (owner, _) = owner_of(&server, &dir);
    let hide = ["role", "update", "@everyone", "--revoke", "ViewChannel"];
    owner.json(&link, &hide);
    let may = [
        "role",
        "create",
        "Builder",
        "--permissions",
        "ManageChannels",
    ];
    let builder = text(&owner.json(&link, &may)["role"]["id"]);
    let (jonas, id) = join(&server, &dir, &owner, "Jonas");
    owner.json(&link, &["role", "assign", &builder, &id]);

    let made = jonas.json(&link, &["channel", "create", "attic"]);
    assert_eq!(made, json!({ "channel": null }));
    let shown = jonas.run(&link, &["channel", "create", "cellar"]).ok();
    assert_eq!(shown.stdout, "done, but you may not see the channel\n");

    let all = owner.json(&link, &["channel", "list"]);
    let rows = all["channels"].as_array().expect("channels");
    let names: Vec<_> = rows.iter().map(|row| text(&row["name"])).collect();
    for name in ["attic", "cellar"] {
        assert!(names.iter().any(|there| there == name), "{names:?}");
    }
}
