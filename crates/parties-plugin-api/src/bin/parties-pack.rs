//! `parties-pack <folder> <file.pplug>` makes the package of a plugin out of
//! a folder with its files (docs/architecture/21-plugins.md, section 3), or
//! says what is wrong with them.

use std::path::Path;
use std::process::ExitCode;

use parties_plugin_api::manifest::Capability;
use parties_plugin_api::pack::pack;
use parties_plugin_api::{Package, Part};

const USAGE: &str = "Usage: parties-pack <folder> <file.pplug>";

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    let [folder, file] = arguments.as_slice() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match make(Path::new(folder), Path::new(file)) {
        Ok(facts) => {
            println!("{facts}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("No package was made: {error}");
            ExitCode::FAILURE
        }
    }
}

fn make(folder: &Path, file: &Path) -> Result<String, String> {
    let (bytes, package) = pack(folder).map_err(|error| error.to_string())?;
    std::fs::write(file, &bytes)
        .map_err(|error| format!("{} cannot be written: {error}", file.display()))?;
    Ok(facts(&package, bytes.len()))
}

/// What was made, and what the owner of a party will be asked for.
fn facts(package: &Package, len: usize) -> String {
    let manifest = package.manifest();
    let plugin = &manifest.face.plugin;
    let mut wants: Vec<String> = [
        Capability::VoicePlay,
        Capability::VoiceListen,
        Capability::ChatPost,
        Capability::ChatRead,
        Capability::Commands,
    ]
    .into_iter()
    .filter(|capability| manifest.capabilities.has(*capability))
    .map(|capability| capability.to_string())
    .collect();
    wants.extend(
        manifest
            .capabilities
            .network
            .iter()
            .map(|rule| format!("network {rule}")),
    );
    if wants.is_empty() {
        wants.push("nothing".to_owned());
    }
    let parts = package.parts();
    let size = |part: Option<&Part>| part.map_or(0, |part| part.bytes().len());
    format!(
        "{} {}, {len} bytes\nIt asks for: {}\nA client fetches: face {}, assets {}, code {} bytes",
        plugin.id,
        plugin.version,
        wants.join(", "),
        size(Some(&parts.face)),
        size(parts.assets.as_ref()),
        size(parts.code.as_ref()),
    )
}
