//! `partiesctl plugins`, against a real server.

#[path = "../../../crates/parties-plugin-host/tests/common/guest.rs"]
mod guest;
mod support;

use std::time::{Duration, Instant};

use parties_testkit::TestPlugin;
use serde_json::{Value, json};
use support::{Actor, INCLUDED, TempDir, TestServer, join, owner_of, text};

const MUSIC: &str = "org.example.music";
const TEXTS: &str = "name = Music\nsummary = Plays\nlabel = A setting\n\
                     terms = The service has terms\nwhere = On its page\n";
const SECRET: &str = "correct-horse";

fn package(dir: &TempDir, version: &str, asks: &str) -> String {
    let settings = "[[setting]]\nkey = \"volume\"\nkind = \"number\"\nlabel = \"label\"\n\
                    least = 0\nmost = 10\nstep = 1\ndefault = 5\n\
                    [[setting]]\nkey = \"token\"\nkind = \"secret\"\nlabel = \"label\"\nhint = \"where\"\n";
    let bytes = TestPlugin::new(MUSIC, version)
        .with_notice("terms")
        .with_texts(TEXTS)
        .asking(asks)
        .with_settings(settings)
        .pack();
    let path = dir.file(&format!("music-{version}.pplug"));
    std::fs::write(&path, bytes).expect("written");
    path
}

struct Fixture {
    dir: TempDir,
    server: TestServer,
    owner: Actor,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let dir = TempDir::new(name);
        let server = TestServer::start();
        let (owner, _) = owner_of(&server, &dir);
        Self { dir, server, owner }
    }

    #[track_caller]
    fn json(&self, args: &[&str]) -> Value {
        self.owner.json(&self.server.link(), args)
    }

    /// Starts the server anew with this version of the plugin in the folder it
    /// comes with. Gives the list once all of it is read.
    fn restarted_with(&mut self, version: &str) -> Value {
        let plugin = TestPlugin::new(MUSIC, version)
            .with_texts(TEXTS)
            .asking("voice-play = true");
        self.server.restart_after(|dir| {
            let folder = dir.join(INCLUDED);
            std::fs::create_dir_all(&folder).expect("a folder");
            std::fs::write(folder.join("music.pplug"), plugin.pack()).expect("written");
        });
        let deadline = Instant::now() + Duration::from_secs(60);
        loop {
            let list = self.json(&["plugins", "list"]);
            if list["is_reading_included"] == false {
                return list;
            }
            assert!(Instant::now() < deadline, "its folder is still read");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn installed(name: &str, asks: &str) -> Self {
        let f = Self::new(name);
        f.json(&["plugins", "install", &package(&f.dir, "1.0.0", asks)]);
        f
    }
}

fn setting<'a>(plugin: &'a Value, key: &str) -> &'a Value {
    let settings = plugin["plugin"]["settings"].as_array().expect("settings");
    let mut found = settings.iter().filter(|setting| setting["key"] == key);
    found.next().expect("the setting")
}

#[test]
fn a_plugin_is_installed_approved_set_up_turned_on_and_removed() {
    let f = Fixture::new("plugins-life");
    let nothing = json!({ "plugins": [], "included": [], "is_reading_included": false });
    assert_eq!(f.json(&["plugins", "list"]), nothing);
    let file = package(&f.dir, "1.0.0", "voice-play = true");
    let installed = f.json(&["plugins", "install", &file]);
    let plugin = &installed["plugin"];
    assert_eq!(plugin["id"], MUSIC);
    assert_eq!(plugin["state"], "needs_approval");
    assert_eq!(plugin["unapproved"], json!(["voice-play"]));
    assert_eq!(plugin["notice"], "The service has terms");
    assert_eq!(setting(&installed, "token")["hint"], "On its page");
    assert_eq!(setting(&installed, "volume")["hint"], Value::Null);

    let approved = f.json(&["plugins", "approve", MUSIC, "--yes"]);
    assert_eq!(approved["plugin"]["unapproved"], json!([]));
    assert_eq!(approved["plugin"]["state"], "off");
    assert_eq!(approved["plugin"]["cause"], "turned_off");
    assert_eq!(setting(&approved, "volume")["value"], "5");

    let set = f.json(&["plugins", "set", MUSIC, "volume", "7"]);
    assert_eq!(setting(&set, "volume")["value"], "7");
    let unset = f.json(&["plugins", "set", MUSIC, "volume", "--unset"]);
    assert_eq!(setting(&unset, "volume")["value"], "5");

    let channels = f.json(&["channel", "list"]);
    let first = text(&channels["channels"][0]["id"]);
    let set = f.json(&["plugins", "channels", MUSIC, &first]);
    assert_eq!(set["plugin"]["channel_ids"], json!([first]));
    let none = f.json(&["plugins", "channels", MUSIC, "--none"]);
    assert_eq!(none["plugin"]["channel_ids"], json!([]));

    let on = f.json(&["plugins", "on", MUSIC]);
    assert_eq!(on["plugin"]["enabled"], true);
    // Its server part has no code: the server finds that out in a moment.
    let states = [json!("preparing"), json!("failed")];
    assert!(states.contains(&on["plugin"]["state"]), "{on}");
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let list = f.json(&["plugins", "list"]);
        // Its files are counted by and by after it was installed.
        let plugin = &list["plugins"][0];
        if plugin["state"] == "failed" && plugin["folder_size"] == 0 {
            break;
        }
        assert!(Instant::now() < deadline, "it does not fail: {list}");
        std::thread::sleep(Duration::from_millis(10));
    }
    let table = f.owner.run(&f.server.link(), &["plugins", "list"]).ok();
    let reason = "the code of the plugin cannot be compiled";
    for told in [reason, "The service has terms", "On its page"] {
        assert!(table.stdout.contains(told), "{}", table.stdout);
    }
    let log = f.json(&["plugins", "log", MUSIC]);
    assert_eq!(log, json!({ "lines": [] }), "it never ran");
    let off = f.json(&["plugins", "off", MUSIC]);
    assert_eq!(off["plugin"]["enabled"], false);

    let kept = f.json(&["plugins", "remove", MUSIC, "--keep-files"]);
    assert_eq!(kept, json!({ "ok": true }));
    assert_eq!(f.json(&["plugins", "list"]), nothing);

    let log = f.json(&["audit", "tail", "--target", "plugin"]);
    let actions = log["entries"].as_array().expect("entries").iter();
    let actions: Vec<_> = actions.map(|entry| text(&entry["action"])).collect();
    assert_eq!(actions.first().map(String::as_str), Some("plugin_removed"));
    assert_eq!(actions.last().map(String::as_str), Some("plugin_installed"));
}

#[test]
fn the_owner_is_shown_what_a_plugin_asks_for_and_says_yes() {
    let asks = "voice-play = true\nchat-read = true";
    let f = Fixture::installed("plugins-approve", asks);
    let link = f.server.link();
    let approve = ["plugins", "approve", MUSIC];
    for answer in ["", "n\n", "\n"] {
        let refused = f.owner.run_stdin(&link, &approve, answer);
        assert_eq!(refused.code, 1);
        assert!(refused.stderr.contains("read all messages"));
        assert!(refused.stderr.contains("play sound"));
        assert!(refused.stderr.contains("not approved; nothing changed"));
        let plugins = f.json(&["plugins", "list"]);
        assert_eq!(plugins["plugins"][0]["state"], "needs_approval");
    }
    let approved = f.owner.run_stdin(&link, &approve, "y\n").ok();
    assert!(approved.stdout.contains("off"), "{}", approved.stdout);
    let plugins = f.json(&["plugins", "list"]);
    assert_eq!(plugins["plugins"][0]["unapproved"], json!([]));
}

#[test]
fn a_secret_is_asked_for_and_never_printed() {
    let f = Fixture::installed("plugins-secret", "voice-play = true");
    let link = f.server.link();
    let set = ["plugins", "set", MUSIC, "token"];

    // Not on the command line, where others see it; nor is it repeated.
    let given = f.owner.run(&link, &[&set[..], &[SECRET]].concat());
    assert_eq!(given.code, 2);
    assert!(given.stderr.contains("leave the value out"));
    assert!(!given.stderr.contains(SECRET));
    let words = [&set[..], &["correct", "horse"]].concat();
    let given = f.owner.run(&link, &words);
    assert_eq!(given.code, 2);
    assert!(given.stderr.contains("leave the value out"));
    assert!(!given.stderr.contains("horse"), "{}", given.stderr);
    let plugins = f.json(&["plugins", "list"]);
    assert_eq!(plugins["plugins"][0]["settings"][1]["is_set"], false);

    for json in [&[][..], &["--json"]] {
        let line = format!("{SECRET}\n");
        let done = f.owner.run_stdin(&link, &[&set[..], json].concat(), &line);
        let done = done.ok();
        assert!(!done.stdout.contains(SECRET) && !done.stderr.contains(SECRET));
    }
    for args in [&["plugins", "list"][..], &["audit", "tail"]] {
        for json in [&[][..], &["--json"]] {
            let shown = f.owner.run(&link, &[args, json].concat()).ok();
            assert!(shown.stdout.contains("token"), "{args:?}");
            assert!(!shown.stdout.contains(SECRET), "{args:?}");
        }
    }
    let plugins = f.json(&["plugins", "list"]);
    let token = &plugins["plugins"][0]["settings"][1];
    assert_eq!(token["is_set"], true);
    assert_eq!(token["value"], Value::Null);
}

#[test]
fn what_the_server_refuses_is_said_and_nothing_is_guessed() {
    let f = Fixture::new("plugins-refused");
    let link = f.server.link();
    let run = |args: &[&str]| f.owner.run(&link, args);

    let missing = run(&["plugins", "install", &f.dir.file("none.pplug")]);
    assert_eq!(missing.code, 1);
    let broken = f.dir.file("broken.pplug");
    std::fs::write(&broken, "no package").expect("written");
    let refused = run(&["plugins", "install", &broken]);
    assert_eq!(refused.code, 5, "{}", refused.stderr);
    assert!(refused.stderr.contains("INVALID"));
    for args in [
        &["plugins", "approve", MUSIC, "--yes"][..],
        &["plugins", "set", MUSIC, "volume", "7"],
        &["plugins", "on", MUSIC],
        &["plugins", "remove", MUSIC],
    ] {
        let refused = run(args);
        assert_eq!(refused.code, 5, "{args:?}: {}", refused.stderr);
        assert!(refused.stderr.contains("NOT_FOUND"), "{args:?}");
    }

    let file = package(&f.dir, "1.0.0", "voice-play = true");
    run(&["plugins", "install", &file]).ok();
    let no_setting = run(&["plugins", "set", MUSIC, "bass", "7"]);
    assert_eq!(no_setting.code, 5);
    let no_value = run(&["plugins", "set", MUSIC, "volume"]);
    assert_eq!(no_value.code, 2);
    assert!(no_value.stderr.contains("--unset"));
    let out_of_range = run(&["plugins", "set", MUSIC, "volume", "11"]);
    assert_eq!(out_of_range.code, 5);
    assert!(out_of_range.stderr.contains("INVALID"));

    let (member, _) = join(&f.server, &f.dir, &f.owner, "Ada");
    for args in [
        &["plugins", "list"][..],
        &["plugins", "install", &file],
        &["plugins", "remove", MUSIC],
        &["plugins", "log", MUSIC],
    ] {
        let refused = member.run(&link, args);
        assert_eq!(refused.code, 5, "{args:?}: {}", refused.stderr);
        assert!(refused.stderr.contains("PERMISSION_DENIED"), "{args:?}");
    }
}

#[test]
fn a_server_without_plugins_says_the_same_to_every_question_about_them() {
    let dir = TempDir::new("plugins-none");
    let server = TestServer::start_without_plugins();
    let (owner, _) = owner_of(&server, &dir);
    for args in [
        &["plugins", "list"][..],
        &["plugins", "activities"],
        &["plugins", "end", "7"],
        &["plugins", "log", MUSIC],
    ] {
        let refused = owner.run(&server.link(), args);
        assert_eq!(refused.code, 5, "{args:?}: {}", refused.stderr);
        assert!(refused.stderr.contains("UNSUPPORTED"), "{args:?}");
    }
}

/// The list names it, its id adds it, and a file called like it is a file when
/// it is written as one.
#[test]
fn a_plugin_that_comes_with_the_server_is_installed_by_its_id() {
    let mut f = Fixture::new("plugins-included");
    let list = f.restarted_with("1.0.0");
    let link = f.server.link();
    let included = &list["included"][0];
    assert_eq!(list["plugins"], json!([]));
    assert_eq!(
        (&included["id"], &included["name"]),
        (&json!(MUSIC), &json!("Music"))
    );
    assert_eq!(included["capabilities"], json!(["voice-play"]));
    assert_eq!(included["replaces_installed"], false);
    let table = f.owner.run(&link, &["plugins", "list"]).ok();
    assert!(
        table.stdout.contains("plugins install ID"),
        "{}",
        table.stdout
    );

    let none = f
        .owner
        .run(&link, &["plugins", "install", "org.example.none"]);
    assert_eq!(none.code, 5);
    assert!(none.stderr.contains("NOT_FOUND"), "{}", none.stderr);
    let installed = f.json(&["plugins", "install", MUSIC]);
    assert_eq!(installed["plugin"]["id"], MUSIC);
    assert_eq!(installed["plugin"]["state"], "needs_approval");
    assert_eq!(f.json(&["plugins", "list"])["included"], json!([]));
    let approved = f.json(&["plugins", "approve", MUSIC, "--yes"]);
    assert_eq!(approved["plugin"]["state"], "off");

    let again = f.owner.run(&link, &["plugins", "install", MUSIC]);
    assert!(
        again.stderr.contains("or has it already"),
        "{}",
        again.stderr
    );
    let list = f.restarted_with("2.0.0");
    assert_eq!(list["plugins"][0]["version"], "1.0.0");
    assert_eq!(list["included"][0]["version"], "2.0.0");
    assert_eq!(list["included"][0]["replaces_installed"], true);
    let updated = f.json(&["plugins", "install", MUSIC]);
    assert_eq!(updated["plugin"]["version"], "2.0.0");

    let newer = f.dir.file("music");
    std::fs::copy(package(&f.dir, "3.0.0", "voice-play = true"), &newer).expect("copied");
    let updated = f.json(&["plugins", "install", &newer]);
    assert_eq!(updated["plugin"]["version"], "3.0.0");
}

/// Without its package nobody knows what a plugin asks for, and nothing is
/// not what it asks for.
#[test]
fn a_plugin_that_lost_its_package_is_not_put_to_the_owner_for_a_yes() {
    let mut f = Fixture::installed("plugins-lost", "voice-play = true");
    f.server.restart_after(|dir| {
        let package = dir.join("plugins").join(MUSIC).join("package.pplug");
        std::fs::remove_file(package).expect("removed");
    });
    let link = f.server.link();
    let state = || f.json(&["plugins", "list"])["plugins"][0]["state"].clone();
    let deadline = Instant::now() + Duration::from_secs(60);
    while state() == "checking" {
        assert!(Instant::now() < deadline, "its package is still read");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(state(), "install_again");
    let approve = ["plugins", "approve", MUSIC];
    let set = ["plugins", "set", MUSIC, "token"];
    for (args, typed) in [(&approve[..], "y\n"), (&set[..], "secret\n")] {
        let refused = f.owner.run_stdin(&link, args, typed);
        assert_ne!(refused.code, 0);
        assert!(refused.stderr.contains("nstall"), "{}", refused.stderr);
        for asked in ["asks to", "Allow it?", "nothing"] {
            assert!(!refused.stderr.contains(asked), "{}", refused.stderr);
        }
    }

    let again = package(&f.dir, "1.0.0", "voice-play = true");
    f.json(&["plugins", "install", &again]);
    let approved = f.owner.run_stdin(&link, &approve, "y\n").ok();
    assert!(approved.stdout.contains("off"), "{}", approved.stdout);
    f.json(&["plugins", "remove", MUSIC]);
}

/// What runs of a plugin is seen and ended by whoever keeps the server.
#[test]
fn an_activity_is_listed_and_ended() {
    let f = Fixture::new("plugins-activities");
    let none = json!({ "activities": [] });
    assert_eq!(f.json(&["plugins", "activities"]), none);
    let settings = "[[setting]]\nkey = \"orders\"\nkind = \"text\"\nlabel = \"label\"\n\
                    [activity]\nchannels = [\"text\"]\nopens = \"nothing\"\n\
                    [[command]]\nname = \"obey\"\nsummary = \"label\"\n";
    let plugin = TestPlugin::new(MUSIC, "1.0.0")
        .asking("voice-play = true\nvoice-listen = true\nchat-post = true")
        .with_settings(settings)
        .with_server(guest::escape());
    let path = f.dir.file("music.pplug");
    std::fs::write(&path, plugin.pack()).expect("written");
    f.json(&["plugins", "install", &path]);
    f.json(&["plugins", "approve", MUSIC, "--yes"]);
    let channels = f.json(&["channel", "list"]);
    let mut channels = channels["channels"].as_array().expect("some").iter();
    let general = channels.find(|channel| channel["kind"] == "text");
    let general = text(&general.expect("a text channel")["id"]);
    f.json(&["plugins", "channels", MUSIC, &general]);
    let members = f.json(&["member", "list"]);
    let me = text(&members["members"][0]["user_id"]);
    f.json(&["plugins", "on", MUSIC]);
    let orders = format!("party start {general} {me}");
    f.json(&["plugins", "set", MUSIC, "orders", &orders]);

    let deadline = Instant::now() + Duration::from_secs(60);
    let running = loop {
        let running = f.json(&["plugins", "activities"]);
        if running != none {
            break running;
        }
        let list = f.json(&["plugins", "list"]);
        assert!(Instant::now() < deadline, "nothing starts: {list}");
        std::thread::sleep(Duration::from_millis(50));
    };
    let activity = &running["activities"][0];
    assert_eq!(activity["plugin_id"], MUSIC);
    assert_eq!(activity["channel_id"], json!(general));
    assert_eq!(activity["started_by"], json!(me));
    let id = text(&activity["id"]);
    let table = f
        .owner
        .run(&f.server.link(), &["plugins", "activities"])
        .ok();
    assert!(table.stdout.contains(&id), "{}", table.stdout);

    let ended = f.json(&["plugins", "end", &id]);
    assert_eq!(ended, json!({ "ok": true }));
    assert_eq!(f.json(&["plugins", "activities"]), none);
    let again = f.owner.run(&f.server.link(), &["plugins", "end", &id]);
    assert_ne!(again.code, 0, "it is over");
}
