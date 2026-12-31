//! What a part of a plugin is made of, read without compiling it: that it is
//! a component, what it imports and exports, and what it costs.
//!
//! Only the names are compared. Whether a component is valid and its types
//! are those of the interface shows when wasmtime compiles and links it.

use semver::Version;
use wasmparser::{ComponentExternalKind, ComponentTypeRef, Encoding, Parser, Payload, TypeBounds};

use crate::ApiVersion;
use crate::cost::{CostError, check_cost};
use crate::limits::MAX_COMPONENT_DEPTH;
use crate::manifest::{Capabilities, Capability};
use crate::shown::shown;

/// The interfaces of the server part that need no capability.
const ALWAYS: &[&str] = &[
    "types",
    "events",
    "party",
    "settings",
    "activities",
    "views",
    "time",
];

/// The interfaces of the client part.
const CLIENT: &[&str] = &["types", "ui", "client", "time"];

/// The packages of WASI 0.2 the server part is given (section 4.2).
const WASI_0_2: &[&str] = &[
    "cli",
    "clocks",
    "filesystem",
    "http",
    "io",
    "random",
    "sockets",
];

/// Those of WASI 0.3, which has the streams of `io` built in.
const WASI_0_3: &[&str] = &["cli", "clocks", "filesystem", "http", "random", "sockets"];

/// The capability an interface of the server part needs.
fn needs(interface: &str) -> Option<Capability> {
    match interface {
        "audio" => Some(Capability::VoicePlay),
        "commands" => Some(Capability::Commands),
        "chat" => Some(Capability::ChatPost),
        "voice" => Some(Capability::VoiceListen),
        _ => None,
    }
}

/// Why a part of a plugin is refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ComponentError {
    /// It is no WebAssembly, or damaged.
    #[error("it is not WebAssembly, or damaged: {0}")]
    Broken(String),
    /// It is a module.
    #[error("it is a WebAssembly module and not a component")]
    NotAComponent,
    /// It imports something that its side of the interface does not have.
    #[error("it imports {0}, which this part of a plugin is not given")]
    Import(String),
    /// It imports something the manifest does not ask for.
    #[error("it imports {import}, for which the manifest has to ask with {capability}")]
    Capability {
        /// The interface.
        import: String,
        /// What is missing in the manifest.
        capability: Capability,
    },
    /// It is built against another version of an interface.
    #[error("it imports {0}, a version this plugin cannot have")]
    Version(String),
    /// It lacks a function its side has to have.
    #[error("it has no function \"{0}\" to call")]
    Export(&'static str),
    /// Its modules and components lie too deep in each other.
    #[error("more than {MAX_COMPONENT_DEPTH} modules and components in it lie in each other")]
    TooDeep,
    /// It takes too much to compile it or to keep it.
    #[error(transparent)]
    Cost(#[from] CostError),
}

/// Checks `server.wasm`: it is given WASI, and of our interface what the
/// manifest asks for, and is small enough to be compiled and kept.
pub(crate) fn check_server(
    data: &[u8],
    api: ApiVersion,
    capabilities: &Capabilities,
) -> Result<(), ComponentError> {
    let import = |import: &Import<'_>| match import.package {
        "parties:plugin" => {
            if let Some(capability) = needs(import.interface) {
                if !capabilities.has(capability) {
                    return Err(ComponentError::Capability {
                        import: import.shown(),
                        capability,
                    });
                }
            } else if !ALWAYS.contains(&import.interface) {
                return Err(ComponentError::Import(import.shown()));
            }
            import.of_api(api)
        }
        _ => import.of_wasi(),
    };
    check(data, import, &["run"])
}

/// Checks `client.wasm`: it is given its side of our interface and nothing
/// else, and is small enough to be compiled and kept, by the same bounds as a
/// server part.
///
/// # Errors
///
/// A [`ComponentError`] with the first rule that is broken.
pub fn check_client(data: &[u8], api: ApiVersion) -> Result<(), ComponentError> {
    let import = |import: &Import<'_>| {
        if import.package != "parties:plugin" || !CLIENT.contains(&import.interface) {
            return Err(ComponentError::Import(import.shown()));
        }
        import.of_api(api)
    };
    check(data, import, &["update", "page"])
}

/// An interface a component imports: `wasi:http/client@0.3.0`.
struct Import<'a> {
    name: &'a str,
    package: &'a str,
    interface: &'a str,
    version: Version,
}

impl<'a> Import<'a> {
    /// None for a name of another form: a function of its own, a link to a
    /// file, an interface without a version.
    fn read(name: &'a str) -> Option<Self> {
        let (path, version) = name.split_once('@')?;
        let (package, interface) = path.split_once('/')?;
        let version = Version::parse(version).ok()?;
        Some(Self {
            name,
            package,
            interface,
            version,
        })
    }

    fn shown(&self) -> String {
        shown(self.name)
    }

    fn of_api(&self, api: ApiVersion) -> Result<(), ComponentError> {
        let version = ApiVersion {
            major: self.version.major,
            minor: self.version.minor,
        };
        self.if_known(version.runs_on(api))
    }

    fn of_wasi(&self) -> Result<(), ComponentError> {
        let packages = match self.version.minor {
            2 => WASI_0_2,
            _ => WASI_0_3,
        };
        let given = self
            .package
            .strip_prefix("wasi:")
            .is_some_and(|package| packages.contains(&package));
        if !given {
            return Err(ComponentError::Import(self.shown()));
        }
        self.if_known(self.version.major == 0 && matches!(self.version.minor, 2 | 3))
    }

    /// A preview of a version is never known: it changes until it is one.
    fn if_known(&self, known: bool) -> Result<(), ComponentError> {
        if known && self.version.pre.is_empty() {
            Ok(())
        } else {
            Err(ComponentError::Version(self.shown()))
        }
    }
}

/// Checks a component by the interfaces it imports, which `import` judges, the
/// functions it has to have, and what it costs.
fn check(
    data: &[u8],
    import: impl Fn(&Import<'_>) -> Result<(), ComponentError>,
    wanted: &[&'static str],
) -> Result<(), ComponentError> {
    let mut exported = vec![false; wanted.len()];
    // How many modules and components the parser is inside of. What those
    // import comes from the component around them.
    let mut inside = 0_usize;
    for payload in Parser::new(0).parse_all(data) {
        match payload.map_err(broken)? {
            Payload::Version {
                encoding: Encoding::Module,
                ..
            } if inside == 0 => {
                return Err(ComponentError::NotAComponent);
            }
            Payload::ModuleSection { .. } | Payload::ComponentSection { .. } => {
                inside += 1;
                if inside > MAX_COMPONENT_DEPTH {
                    return Err(ComponentError::TooDeep);
                }
            }
            Payload::End(_) => inside = inside.saturating_sub(1),
            Payload::ComponentImportSection(section) if inside == 0 => {
                for imported in section {
                    let imported = imported.map_err(broken)?;
                    check_import(imported.name.name, imported.ty, &import)?;
                }
            }
            Payload::ComponentExportSection(section) if inside == 0 => {
                for export in section {
                    let export = export.map_err(broken)?;
                    for (name, exported) in wanted.iter().zip(&mut exported) {
                        *exported |=
                            export.name.name == *name && export.kind == ComponentExternalKind::Func;
                    }
                }
            }
            _ => {}
        }
    }
    match wanted.iter().zip(exported).find(|(_, exported)| !exported) {
        Some((name, _)) => Err(ComponentError::Export(name)),
        None => Ok(check_cost(data)?),
    }
}

fn check_import(
    name: &str,
    kind: ComponentTypeRef,
    judge: impl Fn(&Import<'_>) -> Result<(), ComponentError>,
) -> Result<(), ComponentError> {
    match kind {
        // Another name for a type. It gives the component nothing to call.
        ComponentTypeRef::Type(TypeBounds::Eq(_)) => Ok(()),
        ComponentTypeRef::Instance(_) => match Import::read(name) {
            Some(import) => judge(&import),
            None => Err(ComponentError::Import(shown(name))),
        },
        _ => Err(ComponentError::Import(shown(name))),
    }
}

fn broken(error: wasmparser::BinaryReaderError) -> ComponentError {
    ComponentError::Broken(shown(error.message()))
}
