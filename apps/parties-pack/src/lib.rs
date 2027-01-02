//! Makes the package of a plugin (docs/architecture/21-plugins.md, sections 3
//! and 9). `plugins/sdk/README.md` says how a plugin is written.
//!
//! - [`build`] does everything: it compiles both parts and packs them;
//! - [`pack()`] takes parts that are compiled already.

mod compile;
mod component;
mod paths;
mod source;

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use parties_plugin_api::manifest::Capability;
use parties_plugin_api::{Code, Manifest, ManifestError, Package, Part, pack};
use parties_release::ReleaseError;
use parties_release::licences::plugin::{self as licences, Licences};

use source::Source;

/// Where the licences of what is compiled in stand, in the folder and in the
/// package.
const LICENCES_FILE: &str = "LICENSES.txt";

/// Why there is no package.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// What was to be packed is wrong.
    #[error(transparent)]
    Pack(#[from] pack::PackError),
    /// A file.
    #[error("{}: {error}", path.display())]
    File {
        /// Which.
        path: PathBuf,
        /// What the system says.
        error: std::io::Error,
    },
    /// The manifest, which is read first.
    #[error("plugin.toml: {0}")]
    Manifest(#[from] ManifestError),
    /// A part is not where it is looked for.
    #[error("{} is the folder of no crate, and has none for the server part below it", .0.display())]
    NoSource(PathBuf),
    /// Cargo says no, or makes something else than a part.
    #[error("{} {what}", folder.display())]
    Compile {
        /// The folder of the crate.
        folder: PathBuf,
        /// What is wrong with it.
        what: String,
    },
    /// The code of the client part has no client part in it.
    #[error("the client part is none: {0}. Does its lib.rs have `plugin! {{ client: … }}`?")]
    NoClient(String),
    /// The code of a part says on whose computer it was made.
    #[error(
        "the {part} part has a folder of this computer in its code, and everybody who opens the \
         plugin would get it: {path}\nIt is there when the code asks for it, as with \
         `env!(\"CARGO_MANIFEST_DIR\")`, or when the part was compiled some other way without \
         `--remap-path-prefix`"
    )]
    Traces {
        /// `server` or `client`.
        part: &'static str,
        /// The path, and what stands around it.
        path: String,
    },
    /// Something that is compiled in has no licence that could be given along.
    #[error(transparent)]
    Licences(#[from] ReleaseError),
}

/// A package that was made.
pub struct Made {
    /// The file.
    pub bytes: Vec<u8>,
    /// What is in it, read as a server reads it.
    pub package: Package,
    /// The crates in it that were taken for the work of whoever wrote the
    /// plugin, and are not in the `LICENSES.txt` that was made. None when the
    /// plugin has one of its own.
    pub own: Option<Vec<String>>,
}

/// Parts that are compiled already, in place of those in the folder.
#[derive(Clone, Copy, Debug, Default)]
pub struct Given<'a> {
    /// The server part: the component the compiler makes for `wasm32-wasip2`.
    pub server: Option<&'a [u8]>,
    /// The client part: the module the compiler makes for
    /// `wasm32-unknown-unknown`, or a component.
    pub client: Option<&'a [u8]>,
}

/// Packs a folder with `plugin.toml`, `icon.png`, `l10n/`, `LICENSES.txt` and,
/// if there are any, `assets/`, with these parts.
///
/// # Errors
///
/// An [`Error`] with the first thing that is wrong.
pub fn pack(folder: &Path, given: Given<'_>) -> Result<Made, Error> {
    pack_with(folder, given, None)
}

fn pack_with(folder: &Path, given: Given<'_>, licences: Option<Licences>) -> Result<Made, Error> {
    let client = given.client.map(component::of_client).transpose()?;
    let text = licences.as_ref().map(|licences| licences.text.as_bytes());
    let files = [
        ("server.wasm", given.server),
        ("client.wasm", client.as_deref()),
        (LICENCES_FILE, text),
    ];
    let files = files
        .into_iter()
        .filter_map(|(name, file)| Some((name, file?)));
    let files: Vec<_> = files.collect();
    let (bytes, package) = pack::pack_with(folder, &files)?;
    // What is in the package is looked at, wherever it came from.
    paths::check("server", package.server())?;
    if let Some(client) = &package.parts().code {
        let client = Code::read(client.bytes()).map_err(pack::PackError::from)?;
        paths::check("client", &client.component)?;
    }
    Ok(Made {
        bytes,
        package,
        own: licences.map(|licences| licences.own),
    })
}

/// Compiles the plugin in this folder and packs it. Beside its crate, or its two
/// crates `server` and `client`, it has a folder `package` with everything that
/// is not compiled. Without a `LICENSES.txt` there, one is made.
///
/// Cargo builds into `target_dir`, or where it always does. The flags of
/// `RUSTFLAGS` are not used: what is compiled is to be the same on every
/// computer.
///
/// # Errors
///
/// An [`Error`] with the first thing that is wrong.
pub fn build(plugin: &Path, target_dir: Option<&Path>) -> Result<Made, Error> {
    let folder = plugin.join("package");
    let manifest = folder.join("plugin.toml");
    let manifest = fs::read_to_string(&manifest).map_err(file(&manifest))?;
    let manifest = Manifest::parse(&manifest)?;
    let source = Source::find(plugin, &manifest)?;

    let server = compile::compile(&source.server, compile::SERVER_TARGET, target_dir)?;
    let client = source.client.as_deref();
    let client = client
        .map(|client| compile::compile(client, compile::CLIENT_TARGET, target_dir))
        .transpose()?;
    let licences = if folder.join(LICENCES_FILE).exists() {
        None
    } else {
        let built = [Some(&server), client.as_ref()].into_iter().flatten();
        let built: Vec<_> = built.map(compile::Compiled::for_licences).collect();
        let name = manifest.face.plugin.id.as_str();
        Some(licences::licences(name, plugin, &built)?)
    };
    let given = Given {
        server: Some(&server.code),
        client: client.as_ref().map(|client| &*client.code),
    };
    pack_with(&folder, given, licences)
}

fn file(path: &Path) -> impl FnOnce(std::io::Error) -> Error {
    let path = path.to_owned();
    move |error| Error::File { path, error }
}

/// What was made, and what the owner of a party will be asked for.
impl fmt::Display for Made {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let manifest = self.package.manifest();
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
        let network = manifest.capabilities.network.iter();
        wants.extend(network.map(|rule| format!("network {rule}")));
        if wants.is_empty() {
            wants.push("nothing".to_owned());
        }
        let parts = self.package.parts();
        let size = |part: Option<&Part>| part.map_or(0, |part| part.bytes().len());
        let (id, version, len) = (&plugin.id, &plugin.version, self.bytes.len());
        writeln!(formatter, "{id} {version}, {len} bytes")?;
        writeln!(formatter, "It asks for: {}", wants.join(", "))?;
        if let Some(own) = &self.own {
            let own = own.join(", ");
            writeln!(formatter, "Yours, and so not in {LICENCES_FILE}: {own}")?;
        }
        write!(
            formatter,
            "A client fetches: face {}, assets {}, code {} bytes",
            size(Some(&parts.face)),
            size(parts.assets.as_ref()),
            size(parts.code.as_ref()),
        )
    }
}
