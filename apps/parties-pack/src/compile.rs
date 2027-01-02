//! Runs cargo for one part of a plugin.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use parties_release::cargo;
use parties_release::licences::plugin::Built;
use serde_json::Value;

use crate::paths::Names;
use crate::{Error, file};

pub(crate) const SERVER_TARGET: &str = "wasm32-wasip2";
pub(crate) const CLIENT_TARGET: &str = "wasm32-unknown-unknown";

/// A part that was compiled.
pub(crate) struct Compiled {
    pub(crate) code: Vec<u8>,
    workspace: PathBuf,
    package: String,
    target: &'static str,
}

impl Compiled {
    pub(crate) fn for_licences(&self) -> Built<'_> {
        Built {
            workspace: &self.workspace,
            package: &self.package,
            target: self.target,
        }
    }
}

/// Compiles the crate in `folder` for release. What the compiler says goes to
/// whoever runs this.
pub(crate) fn compile(
    folder: &Path,
    target: &'static str,
    target_dir: Option<&Path>,
) -> Result<Compiled, Error> {
    let part = look_up(folder)?;
    // Cargo starts in the folder of the crate, and looks for the other there.
    let target_dir = target_dir.map(std::path::absolute).transpose();
    let target_dir = target_dir.map_err(file(folder))?;
    let builds_in = target_dir.as_deref().unwrap_or(&part.target_dir);
    let names = Names::of(&part.workspace, builds_in, part.crates(folder, target)?)?;
    let mut build = cargo(folder);
    build
        .args(["build", "--release", "--target", target])
        .args(["--package", &part.package])
        .args(["--message-format", "json-render-diagnostics"])
        .args(part.locked())
        .env("CARGO_ENCODED_RUSTFLAGS", names.flags())
        .stderr(Stdio::inherit());
    if let Some(target_dir) = target_dir {
        build.arg("--target-dir").arg(target_dir);
    }
    let done = build.output().map_err(file(Path::new("cargo")))?;
    if !done.status.success() {
        return Err(wrong(
            folder,
            format!(
                "does not compile. If it is the target that is missing: rustup target add {target}"
            ),
        ));
    }
    let made = code_of(&String::from_utf8_lossy(&done.stdout), &part.id);
    let path = made.ok_or_else(|| wrong(folder, "makes no .wasm"))?;
    Ok(Compiled {
        code: fs::read(&path).map_err(file(&path))?,
        workspace: part.workspace,
        package: part.package,
        target,
    })
}

fn wrong(folder: &Path, what: impl Into<String>) -> Error {
    Error::Compile {
        folder: folder.to_owned(),
        what: what.into(),
    }
}

/// What cargo says of a crate.
struct Crate {
    workspace: PathBuf,
    package: String,
    /// The package, as cargo calls it in what it makes.
    id: String,
    target_dir: PathBuf,
    has_lock: bool,
}

/// Asks cargo about the crate in this folder.
fn look_up(folder: &Path) -> Result<Crate, Error> {
    let refused = "has a Cargo.toml that cargo does not take";
    let said = metadata(folder, &["--no-deps"], refused)?;
    let here = folder.canonicalize().map_err(file(folder))?;
    let is_here = |package: &&Value| {
        let of_it = folder_of(package);
        of_it.is_some_and(|of_it| of_it.canonicalize().is_ok_and(|of_it| of_it == here))
    };
    let packages = said["packages"].as_array();
    let package = packages.into_iter().flatten().find(is_here);
    let package = package.ok_or_else(|| wrong(folder, "has a Cargo.toml without a [package]"))?;
    if !package["targets"]
        .as_array()
        .into_iter()
        .flatten()
        .any(is_part)
    {
        let what = "makes no part of a plugin. Its Cargo.toml needs \
                    `crate-type = [\"cdylib\"]` in [lib]";
        return Err(wrong(folder, what));
    }
    let text = |value: &Value| value.as_str().map(str::to_owned);
    let not_understood = || {
        wrong(
            folder,
            "is described by cargo in a way that is not understood",
        )
    };
    let place = |name: &str| {
        text(&said[name])
            .map(PathBuf::from)
            .ok_or_else(not_understood)
    };
    let workspace = place("workspace_root")?;
    Ok(Crate {
        package: text(&package["name"]).ok_or_else(not_understood)?,
        id: text(&package["id"]).ok_or_else(not_understood)?,
        target_dir: place("target_directory")?,
        has_lock: workspace.join("Cargo.lock").exists(),
        workspace,
    })
}

impl Crate {
    /// What is in a `Cargo.lock` is what its author tried, so nothing newer is
    /// taken. Without one cargo writes it.
    fn locked(&self) -> Option<&'static str> {
        self.has_lock.then_some("--locked")
    }

    /// Every crate of its workspace and all they need, by name and version.
    fn crates(&self, folder: &Path, target: &str) -> Result<Vec<(String, PathBuf)>, Error> {
        let arguments = ["--filter-platform", target]
            .into_iter()
            .chain(self.locked());
        let refused = if self.has_lock {
            "needs something that cannot be had, or its Cargo.lock does not fit its Cargo.toml \
             any more. Cargo says which, above. For the second: run `cargo update --workspace` in \
             this folder, and try again"
        } else {
            "needs something that cannot be had. Cargo says what, above"
        };
        let said = metadata(folder, &arguments.collect::<Vec<_>>(), refused)?;
        let packages = said["packages"].as_array().into_iter().flatten();
        let named = packages.filter_map(|package| {
            let (name, version) = (package["name"].as_str()?, package["version"].as_str()?);
            Some((format!("{name}-{version}"), folder_of(package)?.to_owned()))
        });
        Ok(named.collect())
    }
}

/// What `cargo metadata` says in this folder. `refused` is what it means when
/// it says no.
fn metadata(folder: &Path, arguments: &[&str], refused: &str) -> Result<Value, Error> {
    let mut metadata = cargo(folder);
    metadata.args(["metadata", "--format-version", "1"]);
    metadata.args(arguments).stderr(Stdio::inherit());
    let said = metadata.output().map_err(file(Path::new("cargo")))?;
    if !said.status.success() {
        return Err(wrong(folder, refused));
    }
    serde_json::from_slice(&said.stdout).map_err(|_| {
        wrong(
            folder,
            "is described by cargo in a way that is not understood",
        )
    })
}

fn folder_of(package: &Value) -> Option<&Path> {
    Path::new(package["manifest_path"].as_str()?).parent()
}

/// Whether this target of a package becomes a part. It may become a library for
/// other crates as well.
fn is_part(target: &Value) -> bool {
    let mut kinds = target["crate_types"].as_array().into_iter().flatten();
    kinds.any(|kind| kind == "cdylib")
}

/// The file with the code among what cargo says it made, a JSON in each line.
fn code_of(said: &str, package_id: &str) -> Option<PathBuf> {
    let mut made = said.lines().filter_map(|line| {
        let line: Value = serde_json::from_str(line).ok()?;
        let is_library = line["reason"] == "compiler-artifact"
            && line["package_id"] == package_id
            && is_part(&line["target"]);
        let files = line["filenames"].as_array().filter(|_| is_library)?;
        let mut files = files.iter().filter_map(Value::as_str);
        files
            .find(|file| file.ends_with(".wasm"))
            .map(PathBuf::from)
    });
    made.next_back()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_code_is_that_of_the_part_and_not_of_what_it_needs() {
        let artifact = |id: &str, kinds: &str, files: &str| {
            format!(
                "{{\"reason\":\"compiler-artifact\",\"package_id\":\"{id}\",\
                 \"target\":{{\"name\":\"any\",\"crate_types\":[{kinds}]}},\
                 \"filenames\":[{files}]}}\n"
            )
        };
        let both = r#""deep/any.rlib","deep/any.wasm""#;
        let said = artifact("my-bell 1", r#""cdylib","rlib""#, both)
            + "no JSON at all\n"
            + &artifact("other 1", r#""cdylib""#, r#""deep/other.wasm""#)
            + &artifact("serde 1", r#""lib""#, r#""deep/serde.rlib""#)
            + "{\"reason\":\"build-finished\",\"success\":true}\n";
        let found = |id| code_of(&said, id);
        assert_eq!(found("my-bell 1"), Some(PathBuf::from("deep/any.wasm")));
        assert_eq!(found("serde 1"), None);
        assert_eq!(found("bell 1"), None);
    }
}
