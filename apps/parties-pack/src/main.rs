//! `parties-pack`: see the library.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use parties_pack::{Error, Given, Made, build, pack};

const USAGE: &str = "\
Makes the package of a plugin, or says what is wrong with it.

  parties-pack build <plugin> <file.pplug>

      Compiles the plugin in the folder <plugin> and packs it with what is in
      <plugin>/package: plugin.toml, icon.png, l10n/ and, if there are any,
      assets/. Without a LICENSES.txt there, it writes one into the package.

  parties-pack <folder> <file.pplug> [--server <file.wasm>] [--client <file.wasm>]

      Packs a folder with all of that, LICENSES.txt too. The parts are
      server.wasm and client.wasm in it, or those that are named here, as the
      compiler made them for wasm32-wasip2 and wasm32-unknown-unknown.
";

fn main() -> ExitCode {
    let Some(order) = Order::read(std::env::args_os().skip(1)) else {
        eprint!("{USAGE}");
        return ExitCode::from(2);
    };
    match order.carry_out() {
        Ok(made) => {
            println!("{made}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("No package was made: {error}");
            ExitCode::FAILURE
        }
    }
}

/// What was typed.
#[derive(Debug, Default, PartialEq, Eq)]
struct Order {
    is_build: bool,
    from: PathBuf,
    to: PathBuf,
    server: Option<PathBuf>,
    client: Option<PathBuf>,
}

impl Order {
    fn read(arguments: impl Iterator<Item = OsString>) -> Option<Self> {
        let mut arguments = arguments.peekable();
        let mut order = Self {
            is_build: arguments.next_if(|first| first == "build").is_some(),
            from: arguments.next()?.into(),
            to: arguments.next()?.into(),
            ..Self::default()
        };
        while let Some(option) = arguments.next() {
            let part = match option.to_str()? {
                "--server" if !order.is_build => &mut order.server,
                "--client" if !order.is_build => &mut order.client,
                _ => return None,
            };
            *part = Some(arguments.next()?.into());
        }
        let is_option = |path: &Path| path.to_string_lossy().starts_with("--");
        (!is_option(&order.from) && !is_option(&order.to)).then_some(order)
    }

    fn carry_out(&self) -> Result<Made, Error> {
        let made = if self.is_build {
            build(&self.from, None)?
        } else {
            let read = |path: &Option<PathBuf>| path.as_deref().map(read).transpose();
            let (server, client) = (read(&self.server)?, read(&self.client)?);
            let given = Given {
                server: server.as_deref(),
                client: client.as_deref(),
            };
            pack(&self.from, given)?
        };
        fs::write(&self.to, &made.bytes).map_err(of_file(&self.to))?;
        Ok(made)
    }
}

fn read(path: &Path) -> Result<Vec<u8>, Error> {
    fs::read(path).map_err(of_file(path))
}

fn of_file(path: &Path) -> impl FnOnce(std::io::Error) -> Error {
    let path = path.to_owned();
    move |error| Error::File { path, error }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(words: &str) -> Option<Order> {
        Order::read(words.split_whitespace().map(OsString::from))
    }

    #[test]
    fn what_is_typed_is_understood_or_refused() {
        let order = read("folder file --client c.wasm --server s.wasm").expect("understood");
        assert!(!order.is_build);
        assert_eq!(order.from, Path::new("folder"));
        assert_eq!(order.to, Path::new("file"));
        assert_eq!(order.server.as_deref(), Some(Path::new("s.wasm")));
        assert_eq!(order.client.as_deref(), Some(Path::new("c.wasm")));
        let order = read("build plugin file").expect("understood");
        assert!(order.is_build);
        for wrong in [
            "",
            "build",
            "build plugin",
            "folder",
            "--help",
            "--help me",
            "build plugin file --server s.wasm",
            "folder file --server",
            "folder file more",
        ] {
            assert_eq!(read(wrong), None, "{wrong}");
        }
    }
}
