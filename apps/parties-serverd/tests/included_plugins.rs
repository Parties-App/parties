//! `[plugins] included` of `server.toml`: where it goes, and what
//! `check-config` says of the folder.

use std::path::{Path, PathBuf};

use parties_proto::limits::MAX_PLUGINS_INCLUDED;
use parties_serverd::cli::describe;
use parties_serverd::config::{self, Config};
use parties_serverd::data_dir::DataDir;
use parties_serverd::serve;
use parties_testkit::TestPlugin;

/// A folder that goes with the test.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let name = format!("parties-serverd-{name}-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("a temporary directory");
        Self(path)
    }

    fn put(&self, name: &str, bytes: &[u8]) {
        std::fs::write(self.0.join(name), bytes).expect("written");
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The configuration of a server whose file has this under `[plugins]`.
fn configured(plugins: &str) -> Config {
    let text = format!("[plugins]\n{plugins}\n");
    let data = Some(PathBuf::from("data"));
    config::parse(&text, None, |_| None, data, None).expect("valid")
}

/// What is said of the plugins that come with the server.
fn said(config: &Config) -> String {
    let text = describe(config);
    let (_, said) = text
        .split_once("plugins that come with the server: ")
        .expect("it is said");
    said.to_owned()
}

fn naming(folder: &Path) -> Config {
    // A literal TOML string: no escapes in a Windows path.
    configured(&format!("included = '{}'", folder.display()))
}

#[test]
fn the_folder_of_the_configuration_is_the_one_of_the_server() {
    let folder = PathBuf::from("extra");
    let of = |config: &Config| {
        let dir = DataDir::new(config.data_dir.clone());
        let plugins = serve::net_config(config, &dir).plugins.expect("plugins");
        plugins.included.expect("a folder")
    };
    let named = of(&naming(&folder));
    assert_eq!((named.dir, named.is_named), (folder, true));
    assert!(!of(&configured("")).is_named);
}

#[test]
fn what_is_found_is_said_with_what_is_left_out_and_why() {
    let folder = Folder::new("found");
    let package = |version: &str| TestPlugin::new("org.example.quiz", version).pack();
    folder.put("quiz.pplug", &package("1.2.0"));
    folder.put("quiz-old.pplug", &package("1.1.0"));
    folder.put("broken.pplug", b"no package");
    let said = said(&naming(&folder.0));
    let lines: Vec<&str> = said.lines().collect();
    let name = folder.0.display().to_string();
    assert_eq!(lines[0], format!("{name}: 1 can be added"));
    assert_eq!(lines[1], "  org.example.quiz 1.2.0");
    assert!(lines[2].contains("left out") && lines[2].contains("broken.pplug"));
    assert!(lines[3].contains("quiz-old.pplug") && lines[3].contains("same plugin"));
    assert_eq!(lines.len(), 4);
}

#[test]
fn that_there_is_more_than_is_read_is_said() {
    let folder = Folder::new("more");
    for number in 0..MAX_PLUGINS_INCLUDED {
        folder.put(&format!("{number:02}.pplug"), b"no package");
    }
    let more = "there is more in the folder";
    assert!(!said(&naming(&folder.0)).contains(more));
    folder.put("more.pplug", b"no package");
    let said = said(&naming(&folder.0));
    assert!(said.contains(more), "{said}");
}

#[test]
fn why_there_is_nothing_is_said() {
    let folder = Folder::new("nothing");
    assert!(said(&naming(&folder.0)).ends_with("0 can be added"));
    let missing = said(&naming(&folder.0.join("nowhere")));
    assert!(missing.contains("nowhere: cannot be read"), "{missing}");
    let off = said(&configured("enabled = false\nincluded = 'extra'"));
    assert!(off.contains("plugins are off"), "{off}");
    // Nobody named it, and it is not there.
    let default = said(&configured(""));
    assert!(default.contains(": none ("), "{default}");
}
