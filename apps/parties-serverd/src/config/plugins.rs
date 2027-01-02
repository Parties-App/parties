//! `[plugins]`: whether the server offers plugins, which come with it, and what
//! all of them together may take of the machine
//! (`docs/architecture/21-plugins.md` sections 6.2 and 8).
//!
//! ```toml
//! [plugins]
//! enabled = true          # false: no plugins, and nothing of them is read
//! included = "/usr/share/parties-server/plugins"  # see below
//! memory_mb = 1024
//! disk_mb = 4096
//! open_files = 512
//! in_mbit = 128
//! out_mbit = 32
//! processor_percent = 0   # of one core; 0: half of all cores
//! allow_addresses = []    # such as "192.0.2.10:8080": not on the internet, and open to them
//! listen_ports = []       # ports a plugin may listen on
//! ```
//!
//! `included` is the folder with the packages the owner can add without sending
//! a file. The server only reads it, once at its start, and installs nothing of
//! it by itself. When nobody names one it is the folder a package for Linux
//! puts there, and elsewhere [`INCLUDED_BESIDE`] beside the program; that one
//! need not exist. `PARTIES_PLUGINS_INCLUDED` names it from the environment.

use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use parties_server::net::{HostOptions, IncludedFolder};
use toml::Value;

use super::values::{int_in, path, string, switch};
use super::{ConfigError, Problem, error, socket_address};

/// The keys of the section.
pub(super) const KEYS: &[&str] = &[
    "enabled",
    "included",
    "memory_mb",
    "disk_mb",
    "open_files",
    "in_mbit",
    "out_mbit",
    "processor_percent",
    "allow_addresses",
    "listen_ports",
];

/// The range of `memory_mb`. The least is what one plugin has that does not
/// ask for more or less.
pub const MEMORY_MB_RANGE: (i64, i64) = (64, 1_048_576);
/// The range of `disk_mb`.
pub const DISK_MB_RANGE: (i64, i64) = (1, 16_777_216);
/// The range of `open_files`. The least is what is kept for one plugin.
pub const OPEN_FILES_RANGE: (i64, i64) = (8, 32_768);
/// The range of `in_mbit` and of `out_mbit`.
pub const MBIT_RANGE: (i64, i64) = (1, 100_000);
/// The range of `processor_percent`: up to 256 cores.
pub const PROCESSOR_PERCENT_RANGE: (i64, i64) = (0, 25_600);
/// The most entries of `allow_addresses` and of `listen_ports`.
pub const MAX_ENTRIES: usize = 64;

/// Where a package for Linux puts the plugins that come with the server.
pub const INCLUDED_ON_LINUX: &str = "/usr/share/parties-server/plugins";
/// What their folder is called elsewhere, beside the program.
pub const INCLUDED_BESIDE: &str = "included-plugins";

/// What `[plugins]` says of a server that offers plugins.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PluginSettings {
    /// What all of them together may take.
    pub options: HostOptions,
    /// `[plugins] included`, `PARTIES_PLUGINS_INCLUDED`; `None` when nobody
    /// names it.
    pub included: Option<PathBuf>,
}

impl PluginSettings {
    /// The folder with the plugins that come with the server. `None`: nobody
    /// names one, and where the program is cannot be found out.
    #[must_use]
    pub fn included_folder(&self) -> Option<IncludedFolder> {
        let dir = self.included.clone().or_else(default_included);
        dir.map(|dir| IncludedFolder {
            dir,
            is_named: self.included.is_some(),
        })
    }
}

/// What the configuration that comes with a package offers: the defaults, with
/// the folder that is the one of Linux.
#[cfg(test)]
pub(super) fn as_in_the_sample() -> PluginSettings {
    PluginSettings {
        included: Some(PathBuf::from(INCLUDED_ON_LINUX)),
        ..PluginSettings::default()
    }
}

fn default_included() -> Option<PathBuf> {
    if cfg!(target_os = "linux") {
        return Some(PathBuf::from(INCLUDED_ON_LINUX));
    }
    let program = std::env::current_exe().ok()?;
    Some(program.parent()?.join(INCLUDED_BESIDE))
}

/// What `section` says, the value of `[plugins]` by its key, and the folder the
/// environment names. `base` is the directory of the file. `None`: the server
/// offers no plugins. What is wrong is an error also then.
pub(super) fn read<'a>(
    section: impl Fn(&str) -> Option<&'a Value>,
    base: Option<&Path>,
    included: Option<PathBuf>,
) -> Result<Option<PluginSettings>, ConfigError> {
    let default = HostOptions::default();
    let number = |key: &str, range, default| match section(key) {
        Some(value) => int_in(value, &named(key), range),
        None => Ok(default),
    };
    let options = HostOptions {
        memory_mb: number("memory_mb", MEMORY_MB_RANGE, default.memory_mb)?,
        disk_mb: number("disk_mb", DISK_MB_RANGE, default.disk_mb)?,
        open_files: number("open_files", OPEN_FILES_RANGE, default.open_files)?,
        in_mbit: number("in_mbit", MBIT_RANGE, default.in_mbit)?,
        out_mbit: number("out_mbit", MBIT_RANGE, default.out_mbit)?,
        processor_percent: number(
            "processor_percent",
            PROCESSOR_PERCENT_RANGE,
            default.processor_percent,
        )?,
        allow_addresses: list(section("allow_addresses"), "allow_addresses", address)?,
        listen_ports: list(section("listen_ports"), "listen_ports", |value, key| {
            int_in(value, key, (1, 65_535))
        })?,
        authorities: default.authorities,
    };
    let of_the_file = section("included");
    let of_the_file = of_the_file.map(|value| path(value, "plugins.included", base));
    let included = included.or(of_the_file.transpose()?);
    let is_on = switch(section("enabled"), "plugins.enabled", true)?;
    Ok(is_on.then_some(PluginSettings { options, included }))
}

fn named(key: &str) -> String {
    format!("plugins.{key}")
}

/// A list without the same twice.
fn list<T: Ord + Clone + ToString>(
    value: Option<&Value>,
    key: &str,
    read: impl Fn(&Value, &str) -> Result<T, ConfigError>,
) -> Result<Vec<T>, ConfigError> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let key = named(key);
    let entries = value.as_array();
    let entries = entries.ok_or_else(|| error(key.as_str(), Problem::Type("a list")))?;
    if entries.len() > MAX_ENTRIES {
        return Err(error(key, Problem::TooMany(MAX_ENTRIES)));
    }
    let mut known = BTreeSet::new();
    let mut list = Vec::new();
    for entry in entries {
        let entry = read(entry, &key)?;
        if !known.insert(entry.clone()) {
            return Err(error(key, Problem::Duplicate(entry.to_string())));
        }
        list.push(entry);
    }
    Ok(list)
}

/// A single address with a port, both of which something can stand at.
fn address(value: &Value, key: &str) -> Result<SocketAddr, ConfigError> {
    let address = socket_address(string(value, key)?, key)?;
    let ip = address.ip();
    if address.port() == 0 || ip.is_unspecified() || ip.is_multicast() {
        return Err(error(
            key,
            Problem::Invalid("the address and the port of one machine"),
        ));
    }
    Ok(address)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::super::{Config, parse};
    use super::*;

    fn read(plugins: &str) -> Result<Config, ConfigError> {
        let text = format!("[plugins]\n{plugins}");
        parse(&text, None, |_| None, None, Some(PathBuf::from("default")))
    }

    fn options(plugins: &str) -> Option<HostOptions> {
        let settings = read(plugins).expect("a configuration").plugins;
        settings.map(|settings| settings.options)
    }

    /// As every path: of the file it is beside the file, and the environment
    /// comes before it.
    #[test]
    fn the_folder_of_what_comes_with_the_server_is_where_somebody_says() {
        let folder = |text: &str, variable: Option<&str>| {
            let env = |name: &str| {
                let asked = name == "PARTIES_PLUGINS_INCLUDED";
                variable.filter(|_| asked).map(str::to_owned)
            };
            let base = Some(Path::new("etc"));
            let config = parse(text, base, env, None, Some(PathBuf::from("default")));
            let plugins = config.expect("a configuration").plugins;
            let folder = plugins.expect("plugins").included_folder();
            let folder = folder.expect("a folder");
            (folder.dir, folder.is_named)
        };
        let named = "[plugins]\nincluded = \"extra\"";
        assert_eq!(folder(named, None), (Path::new("etc").join("extra"), true));
        for text in [named, ""] {
            let other = (PathBuf::from("other"), true);
            assert_eq!(folder(text, Some("other")), other);
        }
        let (default, is_named) = folder("", Some(""));
        assert!(!is_named);
        if cfg!(target_os = "linux") {
            assert_eq!(default, Path::new("/usr/share/parties-server/plugins"));
        } else {
            let program = std::env::current_exe().expect("this test");
            assert_eq!(default, program.with_file_name("included-plugins"));
        }
        assert_eq!(
            read("enabled = false\nincluded = \"x\"")
                .expect("read")
                .plugins,
            None
        );
    }

    #[test]
    fn plugins_are_on_unless_the_operator_says_otherwise() {
        assert_eq!(options(""), Some(HostOptions::default()));
        assert_eq!(options("enabled = true"), Some(HostOptions::default()));
        assert_eq!(options("enabled = false\nmemory_mb = 100"), None);
    }

    #[test]
    fn every_key_reaches_the_plugin_host() {
        let all = "memory_mb = 100\ndisk_mb = 200\nopen_files = 300\nin_mbit = 4\nout_mbit = 5\n\
                   processor_percent = 60\nallow_addresses = [\"192.0.2.10:8080\", \"[2001:db8::1]:7\"]\n\
                   listen_ports = [9000, 9001]";
        let expected = HostOptions {
            memory_mb: 100,
            disk_mb: 200,
            open_files: 300,
            processor_percent: 60,
            in_mbit: 4,
            out_mbit: 5,
            allow_addresses: vec![
                "192.0.2.10:8080".parse().expect("an address"),
                "[2001:db8::1]:7".parse().expect("an address"),
            ],
            listen_ports: vec![9000, 9001],
            authorities: Vec::new(),
        };
        assert_eq!(options(all), Some(expected));
    }

    #[test]
    fn what_is_wrong_is_refused_in_words() {
        let many: Vec<String> = (1..=65).map(|port| port.to_string()).collect();
        let many = format!("listen_ports = [{}]", many.join(", "));
        for (text, words) in [
            ("enabled = 0", "plugins.enabled: must be true or false"),
            ("hosted_pages = 1", "plugins.hosted_pages: unknown key"),
            ("included = 1", "plugins.included: must be a string"),
            ("included = \"\"", "plugins.included: must not be empty"),
            (
                "memory_mb = 63",
                "plugins.memory_mb: must be between 64 and 1048576",
            ),
            ("memory_mb = \"1\"", "plugins.memory_mb: must be an integer"),
            (
                "disk_mb = 0",
                "plugins.disk_mb: must be between 1 and 16777216",
            ),
            (
                "open_files = 7",
                "plugins.open_files: must be between 8 and 32768",
            ),
            (
                "in_mbit = 0",
                "plugins.in_mbit: must be between 1 and 100000",
            ),
            (
                "out_mbit = 100001",
                "plugins.out_mbit: must be between 1 and 100000",
            ),
            (
                "processor_percent = -1",
                "plugins.processor_percent: must be between 0 and 25600",
            ),
            (
                "allow_addresses = 1",
                "plugins.allow_addresses: must be a list",
            ),
            (
                "allow_addresses = [\"192.0.2.1:0\"]",
                "plugins.allow_addresses: must be the address and the port of one machine",
            ),
            (
                "allow_addresses = [\"0.0.0.0:80\"]",
                "plugins.allow_addresses: must be the address and the port of one machine",
            ),
            (
                "listen_ports = [0]",
                "plugins.listen_ports: must be between 1 and 65535",
            ),
            (
                "listen_ports = [80, 80]",
                "plugins.listen_ports: names 80 twice",
            ),
            (&many, "plugins.listen_ports: has more than 64 entries"),
            // Also on a server that has none.
            (
                "enabled = false\ndisk_mb = 0",
                "plugins.disk_mb: must be between 1 and 16777216",
            ),
        ] {
            assert_eq!(read(text).expect_err(text).to_string(), words);
        }
        let name = "allow_addresses = [\"example.org:80\"]";
        assert_eq!(read(name).expect_err(name).key, "plugins.allow_addresses");
    }
}
