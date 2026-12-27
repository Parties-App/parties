//! The handler of `parties://` links on Linux: a desktop file that takes the
//! scheme, and the line that makes it the default, in the list the desktops
//! share (`mimeapps.list`).
//!
//! # Beside the desktop file of a package
//!
//! Of two desktop files with one name the user's hides the one of the
//! system. So the client's own has a name no package may use ([`FILE`]) and
//! does not show in menus: the entry of a package in the menu stays, and
//! starts what the package installed. The client that ran last has the
//! links, as on Windows. Once its program is gone (`TryExec`), a desktop
//! passes over the entry and takes the package's.
//!
//! # What a link can carry
//!
//! The desktop puts the link where the command says `%u`, as one argument,
//! after `--open-link`. The command line takes nothing else when it sees that
//! option, and checks the link ([`crate::cli::parse`]).

use std::io;
use std::path::{Path, PathBuf};

use super::{desktop_entry, files};
use crate::services::{LinkHandler, ServiceError};

/// The desktop file that takes the links.
const FILE: &str = "org.parties.client.links.desktop";

/// The name the desktops have for the scheme.
const SCHEME: &str = "x-scheme-handler/parties";

/// The list of the default programs, in the user's configuration folder.
const DEFAULTS: &str = "mimeapps.list";

/// The group of that list the client writes into.
const DEFAULTS_GROUP: &str = "[Default Applications]";

/// The handler of `parties://` links of the current user.
#[derive(Clone, Debug)]
pub struct SchemeHandler {
    file: PathBuf,
    defaults: PathBuf,
    program: PathBuf,
}

impl SchemeHandler {
    /// The handler that opens links with `program`, in the user's folders of
    /// data and of configuration.
    #[must_use]
    pub fn new(data: &Path, config: &Path, program: &Path) -> Self {
        Self {
            file: data.join("applications").join(FILE),
            defaults: config.join(DEFAULTS),
            program: program.to_owned(),
        }
    }
}

impl LinkHandler for SchemeHandler {
    fn register(&self) -> Result<(), ServiceError> {
        let text = desktop_entry::text(&[
            ("Type", "Application"),
            ("Name", "Parties"),
            ("NoDisplay", "true"),
            ("TryExec", desktop_entry::path(&self.program)?),
            (
                "Exec",
                &desktop_entry::exec(&self.program, "--open-link %u")?,
            ),
            ("MimeType", &format!("{SCHEME};")),
        ]);
        // Every start comes here. A file that says it already is left
        // alone: desktops read their lists again when one changes.
        if files::read(&self.file).ok().as_ref() != Some(&text) {
            files::replace(&self.file, &text).map_err(ServiceError::failed)?;
        }
        let defaults = match files::read(&self.defaults) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
            // It is every program's: what cannot be read is not replaced.
            read => read.map_err(ServiceError::failed)?,
        };
        match with_the_default(&defaults) {
            Some(changed) => files::replace(&self.defaults, &changed).map_err(ServiceError::failed),
            None => Ok(()),
        }
    }
}

/// The list of the default programs with [`FILE`] in front of whatever else
/// it names for the scheme; `None` if it says so already. No other line is
/// changed.
fn with_the_default(list: &str) -> Option<String> {
    let mut in_group = false;
    let mut group = None;
    let mut found = Vec::new();
    for (at, line) in list.split_inclusive('\n').enumerate() {
        let line = line.trim();
        if line.starts_with('[') {
            in_group = line == DEFAULTS_GROUP;
            if in_group && group.is_none() {
                group = Some(at);
            }
        } else if in_group
            && let Some((key, value)) = line.split_once('=')
            && key.trim_end() == SCHEME
        {
            found.push((at, value));
        }
    }
    let named = found
        .iter()
        .flat_map(|(_, value)| value.split(';'))
        .map(str::trim)
        .filter(|name| !name.is_empty());
    if found.len() == 1 && named.clone().next() == Some(FILE) {
        return None;
    }
    let mut ours = format!("{SCHEME}={FILE};");
    for other in named.filter(|name| *name != FILE) {
        ours.push_str(other);
        ours.push(';');
    }
    ours.push('\n');

    let mut changed = String::with_capacity(list.len() + ours.len());
    for (at, line) in list.split_inclusive('\n').enumerate() {
        if found.iter().any(|(old, _)| *old == at) {
            continue;
        }
        changed.push_str(line);
        if group == Some(at) {
            end_the_line(&mut changed);
            changed.push_str(&ours);
        }
    }
    if group.is_none() {
        end_the_line(&mut changed);
        changed.push_str(&format!("{DEFAULTS_GROUP}\n{ours}"));
    }
    Some(changed)
}

/// Ends the last line of `text`, if it has one that is open.
fn end_the_line(text: &mut String) {
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{metadata, read_to_string, write};
    use std::os::unix::fs::MetadataExt as _;

    use super::*;

    const OURS: &str = "x-scheme-handler/parties=org.parties.client.links.desktop;";

    #[test]
    fn a_link_is_the_one_argument_of_its_option() {
        let home = tempfile::tempdir().expect("a directory");
        let (data, config) = (home.path().join("data"), home.path().join("config"));
        let handler = SchemeHandler::new(&data, &config, Path::new("/home/one/My \"Apps\"/p"));
        handler.register().expect("written");
        let file = data.join("applications/org.parties.client.links.desktop");
        assert_eq!(
            read_to_string(&file).unwrap(),
            "[Desktop Entry]\n\
             Type=Application\n\
             Name=Parties\n\
             NoDisplay=true\n\
             TryExec=/home/one/My \"Apps\"/p\n\
             Exec=\"/home/one/My \\\\\"Apps\\\\\"/p\" --open-link %u\n\
             MimeType=x-scheme-handler/parties;\n"
        );
        let defaults = config.join("mimeapps.list");
        assert_eq!(
            read_to_string(&defaults).unwrap(),
            format!("[Default Applications]\n{OURS}\n")
        );

        // The next start writes nothing; one from another place its own.
        let ids = || [&file, &defaults].map(|path| metadata(path).expect("there").ino());
        let before = ids();
        handler.register().expect("nothing to do");
        assert_eq!(ids(), before);
        let moved = SchemeHandler::new(&data, &config, Path::new("/opt/parties"));
        moved.register().expect("written");
        assert!(
            read_to_string(&file)
                .unwrap()
                .contains("Exec=/opt/parties --open-link %u\n")
        );
        assert_eq!(ids()[1], before[1]);
    }

    #[test]
    fn the_list_of_the_user_keeps_every_other_line() {
        let own = "# mine\n[Added Associations]\nx-scheme-handler/parties=other.desktop;\n";
        let group = "[Default Applications]\n";
        for (list, changed) in [
            (String::new(), format!("{group}{OURS}\n")),
            (own.to_owned(), format!("{own}{group}{OURS}\n")),
            (
                format!("{own}\n{group}text/html=a.desktop\n\n[Removed Associations]\nb=c;"),
                format!(
                    "{own}\n{group}{OURS}\ntext/html=a.desktop\n\n[Removed Associations]\nb=c;"
                ),
            ),
            // Another program had the scheme: it is the next to be asked.
            (
                format!("{group}{SCHEME}=other.desktop\r\ntext/html=a.desktop\r\n"),
                format!("{group}{OURS}other.desktop;\ntext/html=a.desktop\r\n"),
            ),
            (
                format!("{group}{SCHEME} = other.desktop;{FILE};\n"),
                format!("{group}{OURS}other.desktop;\n"),
            ),
            // The last of two lines would count.
            (
                format!("{group}{OURS}\n[X]\n{group}{SCHEME}=other.desktop"),
                format!("{group}{OURS}other.desktop;\n[X]\n{group}"),
            ),
            // No line break at the end.
            (
                "[Default Applications]".to_owned(),
                format!("{group}{OURS}\n"),
            ),
            ("[X]\na=b".to_owned(), format!("[X]\na=b\n{group}{OURS}\n")),
        ] {
            assert_eq!(with_the_default(&list).as_deref(), Some(&*changed));
            assert_eq!(with_the_default(&changed), None, "{changed}");
        }
        for says_so in [OURS.trim_end_matches(';'), &format!("{OURS}other.desktop")] {
            assert_eq!(with_the_default(&format!("{group}{says_so}")), None);
        }
    }

    #[test]
    fn a_list_on_a_disk_that_is_away_stays_a_link() {
        let home = tempfile::tempdir().expect("a directory");
        let list = home.path().join("mimeapps.list");
        std::os::unix::fs::symlink("/away/mimeapps.list", &list).expect("linked");
        let handler = SchemeHandler::new(home.path(), home.path(), Path::new("/opt/parties"));
        assert!(handler.register().is_err());
        assert!(list.is_symlink());
    }

    #[test]
    fn a_list_that_cannot_be_read_is_left_as_it_is() {
        let home = tempfile::tempdir().expect("a directory");
        let list = home.path().join("mimeapps.list");
        write(&list, b"[Default Applications]\n\xff=b\n").expect("written");
        let handler = SchemeHandler::new(home.path(), home.path(), Path::new("/opt/parties"));
        assert!(handler.register().is_err());
        assert_eq!(
            std::fs::read(&list).unwrap(),
            b"[Default Applications]\n\xff=b\n"
        );
    }
}
