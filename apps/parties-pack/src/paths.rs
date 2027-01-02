//! Keeps the folders of this computer out of a package. A panic says in which
//! file it is, and so the code has the paths of its sources in it. Everybody
//! who opens the plugin gets that code, and nobody has to read there who
//! compiled it, nor is it to differ with the folder it was compiled in.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use parties_release::licences::{sysroot, version_line};
use parties_release::source_root;

use crate::Error;

/// Names for folders, each of which stands in the code in place of the folder.
pub(crate) struct Names(Vec<(PathBuf, String)>);

impl Names {
    /// The names for everything a part in this workspace is made of. `crates`
    /// are the crates it needs, each called as it is to be named.
    pub(crate) fn of(
        workspace: &Path,
        target_dir: &Path,
        crates: impl IntoIterator<Item = (String, PathBuf)>,
    ) -> Result<Self, Error> {
        let of_cargo = std::env::var_os("CARGO_HOME").map(PathBuf::from);
        let of_cargo = of_cargo.or_else(|| Some(std::env::home_dir()?.join(".cargo")));
        let mut names = vec![
            (source_root()?, "parties".to_owned()),
            (workspace.to_owned(), "plugin".to_owned()),
        ];
        names.extend(of_cargo.map(|folder| (folder, "cargo".to_owned())));
        // What lies somewhere else. `../rules` is such a crate.
        for (name, folder) in crates {
            if !names.iter().any(|(named, _)| folder.starts_with(named)) {
                names.push((folder, name));
            }
        }
        names.push((target_dir.to_owned(), "target".to_owned()));
        let commit = version_line(workspace, "commit-hash: ")?;
        names.push(of_the_library(&sysroot(workspace)?, &commit));
        // Of two names for a file the compiler takes the later. That is to be
        // the one of the inner folder.
        names.sort_by_key(|(folder, _)| folder.components().count());
        Ok(Self(names))
    }

    /// Tells them to the compiler, as `CARGO_ENCODED_RUSTFLAGS`.
    pub(crate) fn flags(&self) -> OsString {
        let mut flags = OsString::new();
        for (folder, name) in &self.0 {
            if !flags.is_empty() {
                flags.push("\x1f");
            }
            flags.push("--remap-path-prefix=");
            flags.push(folder);
            flags.push("=");
            flags.push(name);
        }
        flags
    }
}

/// The standard library is compiled already, and names its files as they were
/// called where that was done. But where the toolchain has the component
/// `rust-src`, the compiler puts the place of that in front. This takes it back,
/// so that the same compiler makes the same code with that component and
/// without.
fn of_the_library(sysroot: &Path, commit: &str) -> (PathBuf, String) {
    let library = sysroot.join("lib/rustlib/src/rust/library");
    // With a slash at the end. Otherwise Windows puts one of its own there.
    (library, format!("/rustc/{commit}/library/"))
}

/// Refuses the code of a part that still says whose computer it was made on.
pub(crate) fn check(part: &'static str, code: &[u8]) -> Result<(), Error> {
    let home = std::env::home_dir();
    let trace = home.and_then(|home| trace_of(&home.to_string_lossy(), code));
    trace.map_or(Ok(()), |path| Err(Error::Traces { part, path }))
}

/// The most bytes of a path that are looked at and shown.
const MAX_SHOWN: usize = 200;

/// The first path in the code that has the home folder in it, or, in one of the
/// usual places ([`is_in_a_path`]), a folder that is called as the home folder
/// is: most are called as their owner.
///
/// Slashes of both kinds are the same here, and so are large and small letters:
/// Windows takes either, and programs write either.
fn trace_of(home: &str, code: &[u8]) -> Option<String> {
    let plain = |byte: &u8| match byte {
        b'\\' => b'/',
        other => other.to_ascii_lowercase(),
    };
    let text: Vec<u8> = code.iter().map(plain).collect();
    let home: Vec<u8> = home.trim_end_matches(['/', '\\']).bytes().collect();
    let home: Vec<u8> = home.iter().map(plain).collect();
    // A home that is all of a disk, as in some containers, is in every path.
    let last = home.iter().rposition(|byte| *byte == b'/')?;
    let (above, name) = (&home[..last], &home[last + 1..]);
    // `/home/ann` is not the folder of Annika.
    let goes_on = |byte: &u8| byte.is_ascii_alphanumeric() || b"_-".contains(byte) || *byte >= 0x80;
    let is_whole = |at: &usize| !text.get(at + home.len()).is_some_and(goes_on);
    // `/build` is a home in some containers, and is in `target/build/` too. So a
    // single folder has to begin a path. `c:/users/ann` and `/home/ann` are
    // nothing else, and are found behind a letter as well: texts lie in the code
    // side by side, and one may have its length as a byte before it.
    let begins = |at: &usize| {
        let before = at.checked_sub(1).map(|before| &text[before]);
        !above.is_empty() || !before.is_some_and(|byte| goes_on(byte) || b"./".contains(byte))
    };
    let of_home = places(&text, &home).find(|at| is_whole(at) && begins(at));
    let of_home = of_home.map(|at| (at, at));
    let folder = [b"/", name, b"/"].concat();
    let of_name = places(&text, &folder).map(|at| (begin(&text, at), at));
    let mut of_name = of_name.filter(|(begin, at)| is_in_a_path(&text[*begin..*at]));
    let (begin, at) = of_home.or_else(|| of_name.next())?;
    Some(String::from_utf8_lossy(&code[begin..end(&text, at)]).into_owned())
}

fn places<'a>(text: &'a [u8], word: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
    let windows = text.windows(word.len()).enumerate();
    windows.filter_map(move |(at, part)| (part == word).then_some(at))
}

/// Whether what stands before the name of a folder is the beginning of a path
/// on some computer. `/user/` alone may be part of a web address, or of a file
/// below a folder that has a name already.
fn is_in_a_path(before: &[u8]) -> bool {
    /// Where people and their disks are on systems without letters for disks.
    const PLACES: [&[u8]; 8] = [
        b"/home/",
        b"/users/",
        b"/mnt/",
        b"/media/",
        b"/volumes/",
        b"/opt/",
        b"/srv/",
        b"/tmp/",
    ];
    // With the slash in front of the name.
    let before = [before, b"/"].concat();
    let is_disk =
        |part: &[u8]| part[0].is_ascii_lowercase() && part[1..3] == *b":/" && part[3] != b'/';
    let has_disk = before.windows(4).any(is_disk) || before.ends_with(b":/");
    has_disk
        || PLACES
            .iter()
            .any(|place| places(&before, place).next().is_some())
}

/// Whether a path in the code may have this in it.
fn is_of_a_path(byte: u8) -> bool {
    byte == b' ' || (!byte.is_ascii_control() && !b"\"<>|*?".contains(&byte))
}

fn begin(text: &[u8], at: usize) -> usize {
    let before = text[..at].iter().rev().take(MAX_SHOWN);
    at - before.take_while(|byte| is_of_a_path(**byte)).count()
}

fn end(text: &[u8], at: usize) -> usize {
    let behind = text[at..].iter().take(MAX_SHOWN);
    at + behind.take_while(|byte| is_of_a_path(**byte)).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_folder_has_a_name_and_the_inner_one_is_said_last() {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let place = here.ancestors().nth(3).expect("a folder above");
        let crates = [
            ("rules-0.1.0".to_owned(), place.join("rules")),
            ("server-0.1.0".to_owned(), place.join("plugin/server")),
        ];
        let workspace = place.join("plugin");
        // The compiler is asked where the workspace is, and here is none.
        let names = Names::of(here, &workspace.join("target"), crates).expect("names");
        let flags = names.flags().into_string().expect("a text");
        let flags: Vec<&str> = flags.split('\x1f').collect();
        let place_of = |folder: &Path, name: &str| {
            let flag = format!("--remap-path-prefix={}={name}", folder.display());
            let place = flags.iter().position(|one| *one == flag);
            place.unwrap_or_else(|| panic!("no {flag} in {flags:#?}"))
        };
        place_of(&place.join("rules"), "rules-0.1.0");
        place_of(&place.join("plugin/server"), "server-0.1.0");
        let target = place_of(&workspace.join("target"), "target");
        let parties = place_of(&source_root().expect("it is there"), "parties");
        let plugin = place_of(here, "plugin");
        assert!(parties < plugin && target < flags.len(), "{flags:#?}");

        // With `rust-src` or without, which the toolchain of this repository
        // is: the same flag.
        let library = sysroot(here).expect("a toolchain");
        let library = library.join("lib/rustlib/src/rust/library");
        let commit = version_line(here, "commit-hash: ").expect("a compiler");
        place_of(&library, &format!("/rustc/{commit}/library/"));
    }

    fn trace(home: &str, code: &str) -> Option<String> {
        trace_of(home, format!("before\0{code}\0behind").as_bytes())
    }

    #[test]
    fn a_home_folder_is_found_however_it_is_written() {
        let home = "C:\\Users\\Olena";
        for path in [
            "C:\\Users\\Olena\\.rustup\\library",
            "c:\\Users\\Olena\\a.rs",
            "c:/users/olena/a.rs",
            "C:\\Users/Olena",
            "/c/Users/Olena/a.rs",
            "/mnt/c/Users/Olena/a.rs",
            "D:\\Olena\\a.rs",
            "d:/work/olena/a.rs",
        ] {
            assert_eq!(trace(home, path).as_deref(), Some(path));
        }
        assert_eq!(
            trace("/home/olena/", "/home/olena/a.rs").as_deref(),
            Some("/home/olena/a.rs")
        );
        assert!(trace("/root", "/root/a.rs").is_some());
        assert!(trace("/root", "/root").is_some());
        for home in ["/build", "/src", "/root"] {
            let path = format!("{home}/a.rs");
            assert_eq!(trace(home, &path).as_deref(), Some(&*path));
        }
        // Texts lie side by side. Before one of 97 bytes may stand an `a`.
        for (home, code) in [
            (home, "a valueC:\\Users\\Olena"),
            (home, "a valueC:\\Users\\Olena\\a.rs"),
            ("/home/ann", "a/home/ann/a.rs"),
            ("/data/ann", "a/data/ann/a.rs"),
        ] {
            assert!(trace(home, code).is_some(), "{code}");
        }
    }

    /// People are called as folders of a program are.
    #[test]
    fn what_is_called_like_somebody_is_no_trace_of_them() {
        for code in [
            "plugin\\server\\src\\lib.rs",
            "/rustc/0123/library\\core\\src\\num\\mod.rs",
            "https://example.org/server/1",
            "http://server/src/library",
            "/server/",
        ] {
            for name in ["server", "src", "library", "num"] {
                for home in [format!("C:\\Users\\{name}"), format!("/home/{name}")] {
                    assert_eq!(trace(&home, code), None, "{home}");
                }
            }
        }
        assert_eq!(trace("/home/ann", "/home/annika/a.rs"), None);
        assert_eq!(trace("/root", "https://example.org/rooted"), None);
        // Homes of containers, which are called as folders of a build are.
        for (home, code) in [
            (
                "/build",
                "target\\wasm32-wasip2\\release\\build\\sdk\\out/server.rs",
            ),
            ("/src", "/rustc/0123/library/core/src/str/lossy.rs"),
            ("/root", "a tree/root/a.rs"),
            ("/src", "https://src/a"),
        ] {
            assert_eq!(trace(home, code), None, "{home}");
        }
        // A computer may say nothing of a home, or that it is all of a disk.
        for home in ["", "/", "D:\\", "D:"] {
            for code in ["/home/olena/a.rs", "D:\\work\\a.rs", "d: match edge {"] {
                assert_eq!(trace(home, code), None, "{home}");
            }
        }
    }
}
