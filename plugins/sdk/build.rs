//! Makes Rust out of the interface between Parties and its plugins
//! (`crates/parties-plugin-api/wit`), as `wit_bindgen::generate!` does, and
//! takes one thing out of it.
//!
//! What is generated into a library carries a section that says what the library
//! imports, and the linker hands it on to whatever is made with the library. It
//! is there for libraries that only import. In this one it would say of every
//! server part that it knows the nodes of a page, and of every page that it
//! knows the events of a server, and a part that imports what it is not given
//! is refused. What a part imports and exports is said where it is exported,
//! in the crate of the plugin.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::{env, fs};

use wit_bindgen_core::wit_parser::Resolve;
use wit_bindgen_core::{Files, WorldGenerator as _};
use wit_bindgen_rust::{Opts, WithOption};

/// The interface between Parties and its plugins.
const INTERFACE: &str = "../../crates/parties-plugin-api/wit";
/// The server part once more, with what of WASI the standard library of Rust
/// does not reach.
const WITH_WASI: &str = "wit";
/// The types both parts name, in a world of their own.
const TYPES: &str = "package parties:both; world both { import parties:plugin/types@1.0.0; }";

/// How the section begins, and the line behind it.
const SECTION: &str =
    "#[cfg_attr(target_family = \"wasm\", unsafe(link_section = \"component-type:";
const BEHIND_IT: &str = "#[doc(hidden)]";

fn main() -> Result<(), Box<dyn Error>> {
    for folder in [INTERFACE, WITH_WASI] {
        println!("cargo::rerun-if-changed={folder}");
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").ok_or("cargo names no OUT_DIR")?);

    let mut resolve = Resolve::default();
    resolve.push_path(INTERFACE)?;
    resolve.push_str("both.wit", TYPES)?;
    let kept = ["PartialEq", "serde::Serialize", "serde::Deserialize"];
    write(
        &mut resolve,
        "parties:both/both",
        options(&kept),
        &out.join("types.rs"),
    )?;

    let with_types = |macro_name: &str| Opts {
        with: vec![(
            "parties:plugin/types@1.0.0".to_owned(),
            WithOption::Path("crate::wit::types".to_owned()),
        )],
        pub_export_macro: true,
        export_macro_name: Some(macro_name.to_owned()),
        ..options(&["PartialEq"])
    };
    let client = with_types("export_client_part");
    write(
        &mut resolve,
        "parties:plugin/client-part",
        client,
        &out.join("client.rs"),
    )?;
    resolve.push_path(WITH_WASI)?;
    let server = with_types("export_server_part");
    write(
        &mut resolve,
        "parties:sdk/server",
        server,
        &out.join("server.rs"),
    )
}

fn options(derives: &[&str]) -> Opts {
    let derives = derives.iter().map(|&derive| derive.to_owned());
    Opts {
        additional_derive_attributes: derives.collect(),
        generate_all: true,
        disable_custom_section_link_helpers: true,
        ..Opts::default()
    }
}

/// Writes the code of a world.
fn write(
    resolve: &mut Resolve,
    world: &str,
    options: Opts,
    path: &Path,
) -> Result<(), Box<dyn Error>> {
    let packages: Vec<_> = resolve.packages.iter().map(|(id, _)| id).collect();
    let world = resolve.select_world(&packages, Some(world))?;
    let mut files = Files::default();
    options.build().generate(resolve, world, &mut files)?;
    let (_, code) = files.iter().next().ok_or("nothing was generated")?;
    fs::write(path, without_the_section(std::str::from_utf8(code)?)?)?;
    Ok(())
}

/// Takes out the section of the library, the last one. The one before belongs
/// to the macro that exports a part, and stays.
fn without_the_section(code: &str) -> Result<String, Box<dyn Error>> {
    let begin = code.rfind(SECTION).ok_or("no section is where one was")?;
    let len = code[begin..]
        .find(BEHIND_IT)
        .ok_or("the section has another form")?;
    Ok([&code[..begin], &code[begin + len..]].concat())
}
