//! What of other people is in a package: the text of their licences, and a
//! software bill of materials for each program.
//!
//! | Module | What it does |
//! |---|---|
//! | [`graph`] | Asks cargo which crates are linked into a program for a target |
//! | [`expression`] | Reads the licence a crate declares, and recognises the text of one |
//! | [`known`] | The tables kept by hand: crates without a text, and works no crate names |
//! | [`collect`] | Finds the texts of every one of them, or says which has none |
//! | [`java`], [`ndk`] | What the package for Android has that is no crate |
//! | [`notices`] | Writes `THIRD-PARTY-NOTICES.txt`, and the same for the page of a client for phones |
//! | [`plugin`] | The same text for the package of a plugin |
//! | `included` | The plugins that come with the server |
//! | [`sbom`] | Writes the bill of materials, CycloneDX in JSON |
//!
//! Nothing here depends on the clock, on the machine or on the order in
//! which a folder is read: the same `Cargo.lock` and toolchain give the same
//! files.

pub mod collect;
pub mod expression;
pub mod graph;
mod included;
pub mod java;
pub mod known;
pub mod ndk;
pub mod notices;
pub mod plugin;
pub mod sbom;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use parties_update::release_files::bill_name;

use crate::{ReleaseError, file, rustc, source_root};
use collect::Part;
use graph::Linked;

/// The file of the notices, in every package.
pub const NOTICES_FILE: &str = "THIRD-PARTY-NOTICES.txt";

/// The same for a page of the client, in the packages for phones: nobody opens
/// a file of an application there.
pub const PAGE_FILE: &str = "licences.json";

/// A program of a product.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Program {
    /// The package cargo builds it from.
    pub package: &'static str,
    /// The name of the executable, without an extension.
    pub binary: &'static str,
}

/// What is shipped together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Product {
    /// The client, for Windows with its installer.
    Client,
    /// The server, with `partiesctl` and the plugins that come with them.
    Server,
    /// Those plugins, one of their two parts at a time.
    Plugins,
    /// The client for Android: the library, and what its package brings along.
    Android,
    /// The client for iOS.
    Ios,
}

impl Product {
    /// Every product.
    pub const ALL: [Self; 5] = [
        Self::Client,
        Self::Server,
        Self::Plugins,
        Self::Android,
        Self::Ios,
    ];

    /// The name on the command line.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Client => "client",
            Self::Server => "server",
            Self::Plugins => "plugins",
            Self::Android => "android",
            Self::Ios => "ios",
        }
    }

    /// The folder of the workspace it is built from, below the root of the
    /// source tree.
    const fn workspace(self) -> &'static str {
        match self {
            Self::Client | Self::Server | Self::Ios => "",
            Self::Plugins => included::WORKSPACE,
            Self::Android => "apps/parties-android",
        }
    }

    /// Whether its client has a page that shows the notices.
    const fn has_a_page(self) -> bool {
        matches!(self, Self::Android | Self::Ios)
    }

    /// What it is built for: the target that is `named`. When none is, this
    /// machine for what runs on computers, and a phone for what runs on
    /// phones. Our crates for those build for a computer too, without most of
    /// what a phone gets: the notices would lack that, and nobody would know.
    /// A plugin has two parts, and only whoever asks knows which is meant.
    ///
    /// # Errors
    ///
    /// A [`ReleaseError`] when `rustc` does not say what this machine is, or
    /// when none is named for the plugins.
    pub fn target(self, named: Option<&str>) -> Result<String, ReleaseError> {
        let target = match (named, self) {
            (Some(named), _) => named,
            (None, Self::Client | Self::Server) => return host(),
            (None, Self::Plugins) => {
                let parts = included::TARGETS.join(" or ");
                return Err(ReleaseError::refused(format!(
                    "name the part of the plugins with --target: {parts}"
                )));
            }
            (None, Self::Android) => "aarch64-linux-android",
            (None, Self::Ios) => "aarch64-apple-ios",
        };
        Ok(target.to_owned())
    }

    /// Reads that name.
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|product| product.name() == name)
    }

    /// What the notices call it when it is built for `target`.
    #[must_use]
    pub fn title(self, target: &str) -> &'static str {
        match self {
            Self::Client if has_an_installer(target) => {
                "the Parties client and its installer,\nand the plugins that come with the Parties server"
            }
            Self::Client => "the Parties client\nand the plugins that come with the Parties server",
            Self::Server => "the Parties server and what comes with it",
            Self::Plugins => "the plugins that come with the Parties server",
            Self::Android => "the Parties client for Android",
            Self::Ios => "the Parties client for iOS",
        }
    }

    /// What those parts of the plugins are built for that its bills do not name
    /// and its notices do, because whoever has this product has or gets them. The
    /// clients for phones run none (docs/architecture/21-plugins.md, section 13).
    const fn plugin_parts(self) -> &'static [&'static str] {
        match self {
            Self::Server => &included::TARGETS,
            Self::Client => &[plugin::CLIENT_TARGET],
            Self::Plugins | Self::Android | Self::Ios => &[],
        }
    }

    /// The names of the bills of materials of its programs, in `version` for
    /// `target`. A plugin has a version of its own.
    #[must_use]
    pub fn bill_names(self, version: &str, target: &str) -> Vec<String> {
        let programs = self.builds(target).iter().copied().flatten();
        programs
            .map(|program| bill_name(program.binary, version, target))
            .collect()
    }

    /// Its programs for `target`, in the groups they are built in: cargo
    /// turns on the features of a crate that any program of one build asks
    /// for.
    #[must_use]
    pub fn builds(self, target: &str) -> &'static [&'static [Program]] {
        const DESKTOP: &[Program] = &[Program {
            package: "parties-desktop",
            binary: "parties",
        }];
        match self {
            Self::Client if !has_an_installer(target) => &[DESKTOP],
            Self::Client => &[
                DESKTOP,
                &[Program {
                    package: "parties-setup",
                    binary: "parties-setup",
                }],
            ],
            Self::Server => &[&[
                Program {
                    package: "parties-serverd",
                    binary: "parties-server",
                },
                Program {
                    package: "partiesctl",
                    binary: "partiesctl",
                },
            ]],
            Self::Plugins => &[included::INCLUDED],
            Self::Android => &[&[Program {
                package: "parties-android",
                binary: "libparties_android",
            }]],
            Self::Ios => &[&[Program {
                package: "parties-ios",
                binary: "parties-ios",
            }]],
        }
    }
}

/// Whether the client for `target` comes with an installer of ours. On a Mac
/// the user puts it in its place, on Linux the system does or nobody.
fn has_an_installer(target: &str) -> bool {
    target.contains("-windows-")
}

/// The files of a product, not written yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Papers {
    /// The text of [`NOTICES_FILE`].
    pub notices: String,
    /// The text of [`PAGE_FILE`], for a product whose client shows it.
    pub page: Option<String>,
    /// The bills of materials: the name of the file, and what is in it.
    pub boms: Vec<(String, String)>,
}

/// Makes the notices and the bills of materials of `product`, built for
/// `target`.
///
/// # Errors
///
/// A [`ReleaseError`]; one that names the crate or the Java library whose
/// licence has no text.
pub fn papers(product: Product, target: &str) -> Result<Papers, ReleaseError> {
    let beside = match product {
        Product::Client | Product::Server | Product::Ios => Vec::new(),
        Product::Plugins => plugin::the_c_library(target).into_iter().collect(),
        Product::Android => beside_the_android_library()?,
    };
    papers_with(product, target, &beside)
}

/// What is in the package for Android and is no crate.
fn beside_the_android_library() -> Result<Vec<Part>, ReleaseError> {
    let list = source_root()?.join(java::LIST);
    let list = fs::read_to_string(&list).map_err(|error| {
        ReleaseError::refused(format!(
            "{}: {error}. Gradle writes it: `gradlew :app:javaLibraries` in \
             apps/parties-android/host",
            list.display()
        ))
    })?;
    let mut parts = java::parts(&list)?;
    let ndk = std::env::var_os("ANDROID_NDK_HOME").filter(|path| !path.is_empty());
    let ndk = ndk.ok_or_else(|| ReleaseError::refused("ANDROID_NDK_HOME does not name an NDK"))?;
    parts.extend(ndk::parts(Path::new(&ndk))?);
    Ok(parts)
}

/// The folders of our own crates in the repository. Everything else in it is a
/// crate of others with a correction of ours (`vendor/`), and has to have the
/// text of its licence.
const OURS: [&str; 3] = ["apps", "crates", "plugins"];

/// The papers of a product that has these things `beside` its crates.
fn papers_with(product: Product, target: &str, beside: &[Part]) -> Result<Papers, ReleaseError> {
    let root = source_root()?;
    let ours = OURS.map(|folder| root.join(folder));
    let workspace = root.join(product.workspace());
    let toolchain = Toolchain::of(&root)?;
    let mut everything = Linked::default();
    let mut boms = Vec::new();
    for programs in product.builds(target) {
        let packages: Vec<_> = programs.iter().map(|program| program.package).collect();
        let linked = graph::read(&workspace, &ours, &packages, target)?;
        for program in *programs {
            let of_program = linked.of_program(program.package)?;
            let parts = collect::parts(&of_program, &toolchain, beside)?;
            let version = match product {
                Product::Plugins => included::version(&root, program)?,
                _ => of_program.version_of(program.package)?.to_owned(),
            };
            boms.push((
                bill_name(program.binary, &version, target),
                sbom::write(program, &version, target, &of_program, &parts)?,
            ));
        }
        everything.add(linked);
    }
    // Their bills are made once, where they are built, and not with the programs
    // for each system.
    let plugin_parts = product.plugin_parts();
    everything.add(included::linked(&root, &ours, plugin_parts)?);
    let mut beside = beside.to_vec();
    beside.extend(
        plugin_parts
            .iter()
            .copied()
            .filter_map(plugin::the_c_library),
    );
    let parts = collect::parts(&everything, &toolchain, &beside)?;
    let page = if product.has_a_page() {
        let own = collect::read_text(&root.join("LICENSE"))?;
        Some(notices::write_page(&own, &parts))
    } else {
        None
    };
    Ok(Papers {
        notices: notices::write(product, target, &parts),
        page,
        boms,
    })
}

/// Writes the files into the folder `out`, and returns where they are: the
/// notices first.
///
/// # Errors
///
/// A [`ReleaseError`].
pub fn write(papers: &Papers, out: &Path) -> Result<Vec<PathBuf>, ReleaseError> {
    fs::create_dir_all(out).map_err(file(out))?;
    let notices = std::iter::once((NOTICES_FILE, &papers.notices));
    let page = papers.page.iter().map(|text| (PAGE_FILE, text));
    let boms = papers.boms.iter().map(|(name, text)| (name.as_str(), text));
    notices
        .chain(page)
        .chain(boms)
        .map(|(name, text)| {
            let path = out.join(name);
            fs::write(&path, text).map_err(file(&path))?;
            Ok(path)
        })
        .collect()
}

/// The Rust toolchain, whose standard library is in every program.
#[derive(Clone, Debug)]
pub struct Toolchain {
    /// Its version.
    pub version: String,
    /// What it says about the licences of the standard library.
    pub statement: String,
    /// The licences themselves, by name.
    pub texts: Vec<(String, String)>,
}

impl Toolchain {
    /// The licences the statement speaks of and does not repeat.
    const LICENCES: [&'static str; 4] = [
        "MIT.txt",
        "Apache-2.0.txt",
        "BSD-2-Clause.txt",
        "Unicode-3.0.txt",
    ];

    /// The toolchain that builds the workspace at `root`.
    fn of(root: &Path) -> Result<Self, ReleaseError> {
        let version = version_line(root, "release: ")?;
        let folder = sysroot(root)?.join("share/doc/rust");
        let read = |path: PathBuf| fs::read_to_string(&path).map_err(file(&path));
        Ok(Self {
            version,
            statement: read(folder.join("COPYRIGHT-library.html"))?,
            texts: Self::LICENCES
                .into_iter()
                .map(|name| Ok((name.to_owned(), read(folder.join("licenses").join(name))?)))
                .collect::<Result<_, ReleaseError>>()?,
        })
    }
}

/// The folder of the toolchain that builds the workspace at `root`.
///
/// # Errors
///
/// A [`ReleaseError`] when `rustc` does not say it.
pub fn sysroot(root: &Path) -> Result<PathBuf, ReleaseError> {
    let folder = output(rustc(root).args(["--print", "sysroot"]))?;
    Ok(PathBuf::from(folder.trim()))
}

/// The target of this machine.
fn host() -> Result<String, ReleaseError> {
    version_line(&source_root()?, "host: ")
}

/// The rest of the line of `rustc -vV` that starts with `start`, for the
/// toolchain that builds the workspace at `root`.
///
/// # Errors
///
/// A [`ReleaseError`] when there is none.
pub fn version_line(root: &Path, start: &str) -> Result<String, ReleaseError> {
    output(rustc(root).arg("-vV"))?
        .lines()
        .find_map(|line| line.strip_prefix(start))
        .map(|rest| rest.trim().to_owned())
        .ok_or_else(|| ReleaseError::refused(format!("rustc -vV says no \"{start}\"")))
}

/// Runs a program to its end, and returns what it printed.
fn output(command: &mut Command) -> Result<String, ReleaseError> {
    let program = PathBuf::from(command.get_program());
    let done = command.output().map_err(file(&program))?;
    if !done.status.success() {
        return Err(ReleaseError::refused(format!(
            "{} failed: {}\n{}",
            program.display(),
            done.status,
            String::from_utf8_lossy(&done.stderr).trim_end()
        )));
    }
    String::from_utf8(done.stdout)
        .map_err(|_| ReleaseError::refused(format!("{} printed no text", program.display())))
}

#[cfg(test)]
mod tests;
