//! A plugin of somebody else: a workspace of its own, somewhere, with a crate
//! for each part and one for both, a copy of a stranger's crate in it, and a
//! crate beside it.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const SERVER: &str = r#"
use parties_plugin::server::{Event, EventOf, Party, ServerPart};

struct Server;

struct Talk;

impl parties_plugin::Talk for Talk {
    type FromPage = ();
    type FromServer = String;
}

impl ServerPart for Server {
    type Talk = Talk;
    type Alarm = ();

    fn start(_party: &mut Party<Self>) -> parties_plugin::Result<Self> {
        Ok(Self)
    }

    async fn hear(&mut self, event: EventOf<Self>, party: &mut Party<Self>) -> parties_plugin::Result {
        if let Event::ViewOpened(view) = event {
            let card = my_rules::card(view.id) + cards::card(view.id) + shared_rules::card(view.id);
            party.send(view.id, &format!("I am the server part {card}"))?;
        }
        Ok(())
    }
}

parties_plugin::plugin! { server: Server }
"#;

const CLIENT: &str = r#"
use parties_plugin::client::build::text;
use parties_plugin::client::{Client, ClientPart, Context, EventOf, Node};

struct Page;

struct Talk;

impl parties_plugin::Talk for Talk {
    type FromPage = ();
    type FromServer = String;
}

impl ClientPart for Page {
    type Talk = Talk;
    type Act = ();

    fn open(_client: &mut Client<Self>) -> Self {
        Self
    }

    fn update(&mut self, _event: EventOf<Self>, _client: &mut Client<Self>) {}

    fn page(&self, _context: &Context) -> Node<()> {
        text("I am the page").into()
    }
}

parties_plugin::plugin! { client: Page }
"#;

/// It may panic, and the panic says in which file.
const CARDS: &str = "pub fn card(seat: u64) -> usize {
    [7, 8, 9][std::hint::black_box(seat) as usize]
}
";

/// With the profile `plugins/sdk/README.md` gives.
const WORKSPACE: &str = r#"[workspace]
resolver = "3"
members = ["server", "client"]

[profile.release]
opt-level = "s"
panic = "abort"
strip = true
"#;

/// What stands in the `[lib]` of each part: the one is a library too and has a
/// name of its own.
const PARTS: [(&str, &str, &str); 2] = [
    (
        "server",
        SERVER,
        "name = \"any_name\"\ncrate-type = [\"cdylib\", \"rlib\"]",
    ),
    ("client", CLIENT, "crate-type = [\"cdylib\"]"),
];

/// Writes the plugin into the folder `plugin` of this place, and answers that.
/// What comes from crates.io has the versions of our own plugins, which are
/// there when the tests run without a network.
pub fn write(place: &Path, repository: &Path) -> PathBuf {
    let plugin = place.join("plugin");
    let plugins = repository.join("plugins");
    copy(&plugins.join("bell/package"), &plugin.join("package"));
    fs::write(plugin.join("Cargo.toml"), WORKSPACE).expect("a file");

    let stranger = "license = \"MIT\"\nauthors = [\"Somebody Else\"]\n";
    for (folder, name, about) in [
        (plugin.join("rules"), "my-rules", ""),
        (plugin.join("vendor/cards"), "cards", stranger),
        (place.join("shared-rules"), "shared-rules", stranger),
    ] {
        write_crate(&folder, name, about, CARDS);
        if about == stranger {
            fs::copy(repository.join("LICENSE"), folder.join("LICENSE")).expect("a file");
        }
    }
    let sdk = plugins.join("sdk").display().to_string();
    for (name, source, library) in PARTS {
        let mut about = format!("\n[lib]\n{library}\n\n[dependencies]\n");
        about += &format!("parties-plugin = {{ path = {sdk:?} }}\n");
        if name == "server" {
            about += "my-rules = { path = \"../rules\" }\n\
                      cards = { path = \"../vendor/cards\" }\n\
                      shared-rules = { path = \"../../shared-rules\" }\n";
        }
        write_crate(&plugin.join(name), &format!("my-{name}"), &about, source);
    }

    let lock = plugin.join("Cargo.lock");
    fs::copy(plugins.join("Cargo.lock"), lock).expect("a file");
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut update = Command::new(cargo);
    update.args(["update", "--workspace", "--offline", "--quiet"]);
    let updated = update.current_dir(&plugin).status().expect("cargo");
    assert!(
        updated.success(),
        "the lock file does not become that of the plugin"
    );
    plugin
}

fn write_crate(folder: &Path, name: &str, about: &str, source: &str) {
    fs::create_dir_all(folder.join("src")).expect("a folder");
    let manifest =
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{about}");
    fs::write(folder.join("Cargo.toml"), manifest).expect("a file");
    fs::write(folder.join("src/lib.rs"), source).expect("a file");
}

/// Copies a folder with everything below it.
pub fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("a folder");
    for entry in fs::read_dir(from).expect("a folder") {
        let entry = entry.expect("an entry");
        let (from, to) = (entry.path(), to.join(entry.file_name()));
        if from.is_dir() {
            copy(&from, &to);
        } else {
            fs::copy(from, to).expect("a file");
        }
    }
}
