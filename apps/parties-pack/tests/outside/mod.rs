//! A plugin of somebody else: a workspace of its own, somewhere, with a crate
//! for each part.

use std::fs;
use std::path::Path;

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
            party.send(view.id, &"I am the server part".to_owned())?;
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

/// With the profile `plugins/sdk/README.md` gives.
const WORKSPACE: &str = r#"[workspace]
resolver = "3"
members = ["server", "client"]

[profile.release]
opt-level = "s"
panic = "abort"
strip = true
"#;

/// Writes it into this folder. What comes from crates.io has the versions of
/// our own plugins, which are there when the tests run without a network.
pub fn write(plugin: &Path, repository: &Path) {
    let plugins = repository.join("plugins");
    copy(&plugins.join("bell/package"), &plugin.join("package"));
    fs::write(plugin.join("Cargo.toml"), WORKSPACE).expect("a file");
    fs::copy(plugins.join("Cargo.lock"), plugin.join("Cargo.lock")).expect("a file");
    let sdk = plugins.join("sdk").display().to_string();
    for (name, source) in [("server", SERVER), ("client", CLIENT)] {
        let folder = plugin.join(name);
        fs::create_dir_all(folder.join("src")).expect("a folder");
        let manifest = format!(
            "[package]\nname = \"my-{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n\n\
             [lib]\ncrate-type = [\"cdylib\"]\n\n\
             [dependencies]\nparties-plugin = {{ path = {sdk:?} }}\n"
        );
        fs::write(folder.join("Cargo.toml"), manifest).expect("a file");
        fs::write(folder.join("src/lib.rs"), source).expect("a file");
    }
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
