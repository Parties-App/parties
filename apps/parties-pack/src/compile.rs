//! Runs cargo for one part of a plugin.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Stdio;

use parties_release::licences::plugin::Built;
use parties_release::{cargo, source_root};
use serde_json::Value;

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
    let wrong = |what: String| Error::Compile {
        folder: folder.to_owned(),
        what,
    };
    let Crate {
        workspace,
        package,
        target_dir: its_target_dir,
    } = look_up(folder)?;
    // Cargo starts in the folder of the crate, and looks for the other there.
    let target_dir = target_dir.map(std::path::absolute).transpose();
    let target_dir = target_dir.map_err(file(folder))?;
    let builds_in = target_dir.as_deref().unwrap_or(&its_target_dir);
    let mut build = cargo(folder);
    build
        .args(["build", "--release", "--target", target])
        .args(["--package", &package])
        .args(["--message-format", "json-render-diagnostics"])
        .env(
            "CARGO_ENCODED_RUSTFLAGS",
            names_for_paths(&workspace, builds_in)?,
        )
        .stderr(Stdio::inherit());
    if let Some(target_dir) = target_dir {
        build.arg("--target-dir").arg(target_dir);
    }
    let done = build.output().map_err(file(Path::new("cargo")))?;
    if !done.status.success() {
        return Err(wrong(format!(
            "does not compile. If it is the target that is missing: rustup target add {target}"
        )));
    }
    let made = code_of(&String::from_utf8_lossy(&done.stdout), &package);
    let path = made.ok_or_else(|| {
        wrong("makes no .wasm. Its Cargo.toml needs `crate-type = [\"cdylib\"]` in [lib]".into())
    })?;
    Ok(Compiled {
        code: fs::read(&path).map_err(file(&path))?,
        workspace,
        package,
        target,
    })
}

/// What cargo says of a crate.
struct Crate {
    workspace: PathBuf,
    package: String,
    target_dir: PathBuf,
}

/// Asks cargo about the crate in this folder.
fn look_up(folder: &Path) -> Result<Crate, Error> {
    let wrong = |what: &str| Error::Compile {
        folder: folder.to_owned(),
        what: what.to_owned(),
    };
    let mut metadata = cargo(folder);
    metadata.args(["metadata", "--no-deps", "--format-version", "1"]);
    metadata.stderr(Stdio::inherit());
    let said = metadata.output().map_err(file(Path::new("cargo")))?;
    if !said.status.success() {
        return Err(wrong("has a Cargo.toml that cargo does not take"));
    }
    let said: Value = serde_json::from_slice(&said.stdout)
        .map_err(|_| wrong("is described by cargo in a way that is not understood"))?;
    let here = folder.canonicalize().map_err(file(folder))?;
    let is_here = |package: &&Value| {
        let manifest = package["manifest_path"].as_str().map(Path::new);
        let of_it = manifest.and_then(Path::parent);
        of_it.is_some_and(|of_it| of_it.canonicalize().is_ok_and(|of_it| of_it == here))
    };
    let packages = said["packages"].as_array();
    let package = packages.into_iter().flatten().find(is_here);
    let package = package.and_then(|package| package["name"].as_str());
    let package = package.ok_or_else(|| wrong("has a Cargo.toml without a [package]"))?;
    let place = |name: &str| {
        let place = said[name].as_str().map(PathBuf::from);
        place.ok_or_else(|| wrong("is in a workspace that cargo does not name"))
    };
    Ok(Crate {
        workspace: place("workspace_root")?,
        package: package.to_owned(),
        target_dir: place("target_directory")?,
    })
}

/// The flags that keep the folders of this computer out of the code: a panic
/// says where it is, and nobody has to read there who compiled it. What comes
/// later counts before what comes earlier.
fn names_for_paths(workspace: &Path, target_dir: &Path) -> Result<OsString, Error> {
    let of_cargo = std::env::var_os("CARGO_HOME").map(PathBuf::from);
    let of_cargo = of_cargo.or_else(|| Some(std::env::home_dir()?.join(".cargo")));
    let parties = source_root()?;
    let named = [
        (of_cargo.as_deref(), "cargo"),
        (Some(parties.as_path()), "parties"),
        (Some(workspace), "plugin"),
        (Some(target_dir), "target"),
    ];
    let mut flags = OsString::new();
    for (path, name) in named {
        let Some(path) = path else { continue };
        if !flags.is_empty() {
            flags.push("\x1f");
        }
        flags.push("--remap-path-prefix=");
        flags.push(path);
        flags.push("=");
        flags.push(name);
    }
    Ok(flags)
}

/// The file with the code among what cargo says it made, a JSON in each line.
fn code_of(said: &str, package: &str) -> Option<PathBuf> {
    let mut made = said.lines().filter_map(|line| {
        let line: Value = serde_json::from_str(line).ok()?;
        let is_library = line["reason"] == "compiler-artifact"
            && line["target"]["crate_types"] == serde_json::json!(["cdylib"])
            && line["target"]["name"].as_str()?.replace('-', "_") == package.replace('-', "_");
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
        let artifact = |name: &str, kind: &str, file: &str| {
            format!(
                "{{\"reason\":\"compiler-artifact\",\"target\":{{\"name\":\"{name}\",\
                 \"crate_types\":[\"{kind}\"]}},\"filenames\":[\"{file}\"]}}\n"
            )
        };
        let said = artifact("my_bell", "cdylib", "deep/my_bell.wasm")
            + "no JSON at all\n"
            + &artifact("other", "cdylib", "deep/other.wasm")
            + &artifact("serde", "lib", "deep/serde.rlib")
            + "{\"reason\":\"build-finished\",\"success\":true}\n";
        let found = |package| code_of(&said, package);
        assert_eq!(found("my-bell"), Some(PathBuf::from("deep/my_bell.wasm")));
        assert_eq!(found("serde"), None);
        assert_eq!(found("bell"), None);
    }
}
