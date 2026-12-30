//! What it was given at its start, in both versions of WASI.

use std::io::Read;

use crate::bindings::wasi::cli::{environment, stdin};

pub async fn by(version: &str) -> String {
    let (variables, arguments, place, input) = match version {
        "2" => {
            let mut input = Vec::new();
            // What cannot be read is not there either.
            let _ = std::io::stdin().read_to_end(&mut input);
            let place = wasip2::cli::environment::initial_cwd();
            let arguments = wasip2::cli::environment::get_arguments();
            (std::env::vars().count(), arguments.len(), place, input)
        }
        _ => {
            let (input, _) = stdin::read_via_stream();
            (
                environment::get_environment().len(),
                environment::get_arguments().len(),
                environment::get_initial_cwd(),
                input.collect().await,
            )
        }
    };
    format!(
        "variables {variables} arguments {arguments} place {} input {}",
        place.unwrap_or_default(),
        input.len()
    )
}
