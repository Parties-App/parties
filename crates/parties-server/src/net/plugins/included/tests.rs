use std::fs::OpenOptions;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};

use parties_testkit::TestPlugin;
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Level, Metadata, Subscriber};

use super::*;

/// A folder that goes with the test.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("parties-included-{}-{number}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).expect("a folder");
        Self(dir)
    }

    fn put(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        fs::write(&path, bytes).expect("written");
        path
    }

    fn found(&self) -> Found {
        look_into(&self.0).expect("the folder is read")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The warnings of one thread: what each says beside its words.
#[derive(Clone, Default)]
struct Warnings(Arc<Mutex<Vec<String>>>);

impl Warnings {
    /// Of what `read` says, which runs on this thread.
    async fn of<T>(read: impl Future<Output = T>) -> (T, Vec<String>) {
        let warnings = Self::default();
        let listening = tracing::subscriber::set_default(warnings.clone());
        let done = read.await;
        drop(listening);
        let said = warnings.0.lock().expect("the warnings").clone();
        (done, said)
    }
}

impl Subscriber for Warnings {
    fn enabled(&self, about: &Metadata<'_>) -> bool {
        *about.level() == Level::WARN
    }
    fn event(&self, event: &Event<'_>) {
        let mut said = Said(String::new());
        event.record(&mut said);
        self.0.lock().expect("the warnings").push(said.0);
    }
    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }
    fn record(&self, _: &Id, _: &Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn enter(&self, _: &Id) {}
    fn exit(&self, _: &Id) {}
}

/// The values of a line of the log, without its words.
struct Said(String);

impl Visit for Said {
    fn record_debug(&mut self, field: &Field, value: &dyn core::fmt::Debug) {
        if field.name() != "message" {
            self.0 += &format!("{field}={value:?} ");
        }
    }
}

fn plugin(id: &str, version: &str) -> Vec<u8> {
    TestPlugin::new(id, version).pack()
}

/// The names of what is offered and of what is not.
fn names(found: &Found) -> (Vec<String>, Vec<String>) {
    let name = |path: &Path| {
        let name = path.file_name().expect("a name");
        name.to_string_lossy().into_owned()
    };
    let plugins = found.plugins.iter().map(|one| name(&one.file)).collect();
    let left_out = found.left_out.iter().map(|(file, _)| name(file)).collect();
    (plugins, left_out)
}

#[test]
fn what_a_file_says_is_kept_with_its_size_and_its_hash() {
    let folder = Folder::new();
    let package = plugin("org.example.a", "1.0.0");
    let file = folder.put("a.pplug", &package);
    folder.put("a.zip", &package);
    let found = folder.found();
    let [one] = &found.plugins[..] else {
        panic!("one plugin: {found:?}");
    };
    assert_eq!(one.facts.id.as_str(), "org.example.a");
    assert_eq!(one.facts.sha512[..], Sha512::digest(&package)[..]);
    assert_eq!((one.size, &one.file), (package.len() as u64, &file));
    assert!(found.left_out.is_empty() && !found.has_more);
}

#[test]
fn what_is_no_package_is_left_out_and_named() {
    let folder = Folder::new();
    folder.put("broken.pplug", b"PK");
    folder.put("empty.pplug", b"");
    fs::create_dir(folder.0.join("folder.pplug")).expect("a folder");
    folder.put("good.pplug", &plugin("org.example.good", "1.0.0"));
    let large = folder.put("large.pplug", b"");
    let large = OpenOptions::new().write(true).open(large).expect("open");
    // No byte of it is written, and none may be read.
    large
        .set_len(MAX_PLUGIN_PACKAGE_LEN as u64 + 1)
        .expect("so long");
    drop(large);

    let found = folder.found();
    let left_out = ["broken.pplug", "empty.pplug", "folder.pplug", "large.pplug"];
    let (plugins, others) = names(&found);
    assert_eq!(plugins, ["good.pplug"]);
    assert_eq!(others, left_out);
    let why: Vec<_> = found.left_out.iter().map(|(_, why)| why).collect();
    assert!(matches!(why[0], NotIncluded::Broken(_)), "{why:?}");
    assert!(matches!(why[2], NotIncluded::NotAFile), "{why:?}");
    assert!(matches!(why[3], NotIncluded::TooLarge), "{why:?}");
}

/// A link names a file outside of the folder, which nobody put there.
#[test]
fn a_link_is_not_followed() {
    let folder = Folder::new();
    let outside = Folder::new();
    let package = outside.put("a.pplug", &plugin("org.example.a", "1.0.0"));
    let link = folder.0.join("a.pplug");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&package, &link).expect("a link");
    #[cfg(windows)]
    if let Err(error) = std::os::windows::fs::symlink_file(&package, &link) {
        // Windows lets only some accounts make one.
        const PRIVILEGE_NOT_HELD: i32 = 1314;
        assert_eq!(error.raw_os_error(), Some(PRIVILEGE_NOT_HELD), "{error}");
        return;
    }
    let found = folder.found();
    assert!(found.plugins.is_empty());
    assert!(matches!(found.left_out[..], [(_, NotIncluded::NotAFile)]));
}

/// To open a pipe waits for somebody who writes into it.
#[cfg(unix)]
#[test]
fn what_is_no_file_is_not_opened() {
    let folder = Folder::new();
    let socket = folder.0.join("a.pplug");
    let _listens = std::os::unix::net::UnixListener::bind(&socket).expect("a socket");
    let found = folder.found();
    assert!(matches!(found.left_out[..], [(_, NotIncluded::NotAFile)]));
}

/// The newer one counts wherever it stands, and of two of one version the one
/// whose name comes first.
#[test]
fn of_two_files_with_one_plugin_one_counts_and_the_other_is_named() {
    let old = plugin("org.example.a", "1.9.0");
    let new = plugin("org.example.a", "1.10.0");
    let other = TestPlugin::new("org.example.a", "1.10.0").made_by("Others");
    let other = other.pack();
    for (first, second, counts, left_out) in [
        (&old, &new, "b.pplug", "a.pplug"),
        (&new, &old, "a.pplug", "b.pplug"),
        (&new, &other, "a.pplug", "b.pplug"),
        (&other, &new, "a.pplug", "b.pplug"),
    ] {
        let folder = Folder::new();
        folder.put("b.pplug", second);
        folder.put("a.pplug", first);
        let found = folder.found();
        let (plugins, others) = names(&found);
        assert_eq!(
            (&plugins[..], &others[..]),
            (&[counts.to_owned()][..], &[left_out.to_owned()][..])
        );
        let (_, why) = &found.left_out[0];
        assert!(matches!(why, NotIncluded::Doubled(by) if by.ends_with(counts)));
    }
}

#[test]
fn so_many_packages_are_read_and_no_more() {
    let folder = Folder::new();
    for number in 0..MAX_PLUGINS_INCLUDED {
        let id = format!("org.example.n{number}");
        folder.put(&format!("{number:04}.pplug"), &plugin(&id, "1.0.0"));
    }
    let found = folder.found();
    assert_eq!(found.plugins.len(), MAX_PLUGINS_INCLUDED);
    assert!(!found.has_more);
    folder.put("9999.pplug", &plugin("org.example.more", "1.0.0"));
    let found = folder.found();
    assert_eq!(found.plugins.len(), MAX_PLUGINS_INCLUDED);
    assert!(found.has_more && found.left_out.is_empty());
}

#[test]
fn of_a_folder_with_thousands_of_files_so_many_are_looked_at() {
    let folder = Folder::new();
    for number in 0..MAX_ENTRIES {
        folder.put(&format!("{number}.txt"), b"");
    }
    assert!(!folder.found().has_more);
    folder.put("another.txt", b"");
    assert!(folder.found().has_more);
}

#[test]
fn a_folder_that_cannot_be_read_says_so() {
    let folder = Folder::new();
    let missing = look_into(&folder.0.join("nowhere")).expect_err("nothing there");
    assert_eq!(missing.kind(), ErrorKind::NotFound);
    let file = folder.put("file", b"");
    look_into(&file).expect_err("no folder");
}

/// Whoever put a file there finds out from the log why it is not offered.
#[tokio::test]
async fn each_file_that_is_left_out_has_its_line_in_the_log() {
    let (world, _commands) = mpsc::channel(1);
    let folder = Folder::new();
    folder.put("broken.pplug", b"PK");
    folder.put("good.pplug", &plugin("org.example.a", "1.1.0"));
    folder.put("old.pplug", &plugin("org.example.a", "1.0.0"));
    let included = IncludedFolder {
        dir: folder.0.clone(),
        is_named: false,
    };
    let (found, warnings) = Warnings::of(found_in(&world, &included)).await;
    assert_eq!(found.expect("the folder").plugins.len(), 1);
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    for (warning, file) in warnings.iter().zip(["broken.pplug", "old.pplug"]) {
        assert!(warning.contains(file), "{warning}");
    }
    assert!(warnings[1].contains("good.pplug"), "why: {}", warnings[1]);

    for number in 0..MAX_PLUGINS_INCLUDED {
        folder.put(&format!("a{number:02}.pplug"), b"PK");
    }
    let (_, warnings) = Warnings::of(found_in(&world, &included)).await;
    assert_eq!(warnings.len(), MAX_PLUGINS_INCLUDED + 1);
    let last = warnings.last().expect("there is more");
    assert!(last.contains("dir="), "{last}");
}

/// Most servers come with none, and that is not worth a word unless somebody
/// named the folder.
#[tokio::test]
async fn a_folder_that_is_not_there_is_told_when_somebody_named_it() {
    let (world, _commands) = mpsc::channel(1);
    let folder = Folder::new();
    for is_named in [false, true] {
        let included = IncludedFolder {
            dir: folder.0.join("nowhere"),
            is_named,
        };
        let (found, warnings) = Warnings::of(found_in(&world, &included)).await;
        assert!(found.is_none());
        assert_eq!(warnings.len(), usize::from(is_named), "{warnings:?}");
        assert!(warnings.iter().all(|warning| warning.contains("nowhere")));
    }
}

/// Only the very bytes that were offered are taken.
#[test]
fn what_is_copied_is_what_was_named() {
    let folder = Folder::new();
    let package = plugin("org.example.a", "1.0.0");
    let (from, to) = (folder.put("a.pplug", &package), folder.0.join("copy"));
    let sha512: [u8; 64] = Sha512::digest(&package).into();
    copy(&from, &to, &sha512).expect("copied");
    assert_eq!(fs::read(&to).expect("the copy"), package);
    fs::remove_file(&to).expect("gone");

    let conflict = |error: &NotCopied| not_copied(&from, error).plugin_conflict();
    folder.put("a.pplug", &plugin("org.example.a", "1.0.1"));
    let changed = copy(&from, &to, &sha512).expect_err("another");
    assert_eq!(conflict(&changed), PluginConflict::PackageChanged);
    fs::remove_file(&from).expect("gone");
    let gone = copy(&from, &to, &sha512).expect_err("gone");
    assert_eq!(conflict(&gone), PluginConflict::PackageChanged);
    fs::create_dir(&from).expect("a folder");
    let folder_now = copy(&from, &to, &sha512).expect_err("a folder");
    assert_eq!(conflict(&folder_now), PluginConflict::PackageChanged);
    assert!(!to.exists(), "nothing was written");

    fs::remove_dir(&from).expect("gone");
    folder.put("a.pplug", &package);
    let nowhere = folder.0.join("nowhere").join("copy");
    let unwritten = copy(&from, &nowhere, &sha512).expect_err("no such folder");
    assert_eq!(conflict(&unwritten), PluginConflict::Unspecified);
}
