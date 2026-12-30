//! What a start makes of the files a server left that stopped at any point.

use std::collections::BTreeMap;

use parties_testkit::TestPlugin;

use super::*;

const MUSIC: &str = "org.example.music";

struct Fixture {
    root: PathBuf,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn id() -> PluginId {
    PluginId::parse(MUSIC).expect("an id")
}

fn package(version: &str) -> Vec<u8> {
    TestPlugin::new(MUSIC, version).pack()
}

fn hash(bytes: &[u8]) -> [u8; CONTENT_HASH_LEN] {
    Sha512::digest(bytes).into()
}

/// A server that knows the plugin in this version, or no plugin.
fn known(version: Option<&str>) -> BTreeMap<PluginId, InstalledPlugin> {
    let plugin = version.map(|version| InstalledPlugin {
        number: PluginNumber(1),
        id: id(),
        version: version.to_owned(),
        sha512: hash(&package(version)),
        enabled: true,
        off_because: None,
        approved: Default::default(),
        channels: Default::default(),
        settings: BTreeMap::new(),
    });
    plugin.into_iter().map(|plugin| (id(), plugin)).collect()
}

impl Fixture {
    fn new(test: &str) -> Self {
        let name = format!("parties-server-store-{}-{test}", std::process::id());
        let root = std::env::temp_dir().join(name);
        let _ = fs::remove_dir_all(&root);
        Self { root }
    }

    fn open(&self, known: &BTreeMap<PluginId, InstalledPlugin>) -> PluginStore {
        PluginStore::open(&self.root, known, &BTreeMap::new()).0
    }

    /// Starts a server that knows the plugin in this version, and reads its
    /// package.
    fn start(&self, version: &str) -> Result<PluginFacts, NotThePackage> {
        let known = known(Some(version));
        let plugin = &known[&id()];
        self.open(&known).read_installed(&plugin.id, &plugin.sha512)
    }

    /// Puts a version in place as far as step 3.
    fn place(&self, store: &PluginStore, version: &str) {
        let incoming = store.incoming(PluginNumber(7));
        fs::write(incoming.path(), package(version)).expect("written");
        store.place(&id(), &incoming).expect("placed");
    }

    fn path(&self, name: &str) -> PathBuf {
        self.root.join(MUSIC).join(name)
    }

    fn holds(&self, name: &str) -> Option<Vec<u8>> {
        fs::read(self.path(name)).ok()
    }
}

/// Makes a folder that is not empty: no file can be removed there and none can
/// take its place, on any system.
fn in_the_way(path: &Path) {
    fs::create_dir_all(path).expect("made");
    fs::write(path.join("file"), "").expect("written");
}

/// The database knows the version before: the server stopped before it was
/// told, or the machine lost its power a moment after.
#[test]
fn the_version_before_comes_back_when_the_database_means_it() {
    let f = Fixture::new("before");
    let store = f.open(&known(None));
    f.place(&store, "1.0.0");
    f.place(&store, "2.0.0");
    assert_eq!(f.holds(PACKAGE_BEFORE), Some(package("1.0.0")));

    assert_eq!(f.start("1.0.0").expect("it is there").version, "1.0.0");
    assert_eq!(f.holds(PACKAGE), Some(package("1.0.0")));
    assert_eq!(f.holds(PACKAGE_BEFORE), None);
}

#[test]
fn the_new_version_stays_when_the_database_means_it() {
    let f = Fixture::new("after");
    let store = f.open(&known(None));
    for version in ["1.0.0", "2.0.0", "3.0.0"] {
        f.place(&store, version);
    }
    assert_eq!(f.holds(PACKAGE_BEFORE), Some(package("2.0.0")));
    assert_eq!(f.start("3.0.0").expect("it is there").version, "3.0.0");
    assert_eq!(f.holds(PACKAGE), Some(package("3.0.0")));
    assert_eq!(f.holds(PACKAGE_BEFORE), None);
}

/// Once the right package is found, no trouble with the files around it
/// costs the plugin.
#[test]
fn a_package_that_is_there_is_read_whatever_cannot_be_tidied_up() {
    let f = Fixture::new("tidy");
    let store = f.open(&known(None));
    f.place(&store, "1.0.0");
    in_the_way(&f.path(PACKAGE_BEFORE));
    fs::remove_dir(f.path(FILES)).expect("empty");
    fs::write(f.path(FILES), "no folder").expect("written");
    assert_eq!(f.start("1.0.0").expect("it is there").version, "1.0.0");

    // The one before is the right one, and cannot go back to its place.
    let f = Fixture::new("tidy-before");
    f.open(&known(None));
    in_the_way(&f.path(PACKAGE));
    fs::write(f.path(PACKAGE_BEFORE), package("1.0.0")).expect("written");
    for start in 1..=2 {
        let read = f.start("1.0.0");
        assert_eq!(read.expect("it is there").version, "1.0.0", "start {start}");
    }
}

/// Only a package that is not there, or is another, is lost.
#[test]
fn a_package_that_cannot_be_read_is_not_a_lost_one() {
    let lost = |f: &Fixture| f.start("1.0.0").expect_err("no package").is_lost();
    let f = Fixture::new("lost");
    assert!(lost(&f), "nothing is there");
    let store = f.open(&known(Some("1.0.0")));
    f.place(&store, "2.0.0");
    assert!(lost(&f), "another version is there");
    f.place(&store, "3.0.0");
    assert!(lost(&f), "two others are there");

    let f = Fixture::new("unreadable");
    in_the_way(&f.path(PACKAGE));
    assert!(!lost(&f), "it cannot be opened");
    fs::write(f.path(PACKAGE_BEFORE), package("2.0.0")).expect("written");
    assert!(
        !lost(&f),
        "it cannot be opened, and the one before is another"
    );

    let f = Fixture::new("before-unreadable");
    in_the_way(&f.path(PACKAGE_BEFORE));
    assert!(!lost(&f), "the one before may be it");

    // What was installed, and this server cannot read it: a newer one wrote it.
    let f = Fixture::new("newer");
    let newer = b"a package of another time";
    fs::create_dir_all(f.root.join(MUSIC)).expect("made");
    fs::write(f.path(PACKAGE), newer).expect("written");
    let store = f.open(&known(Some("1.0.0")));
    let read = store.read_installed(&id(), &hash(newer));
    assert!(!read.expect_err("no package").is_lost());

    // The disk is not there.
    let f = Fixture::new("no-folder");
    fs::write(&f.root, "no folder").expect("written");
    assert!(!lost(&f));
    fs::remove_file(&f.root).expect("removed");
}

/// Nothing in the folder of the plugins keeps a server from starting.
#[test]
fn a_file_that_cannot_be_removed_is_left_and_the_store_opens() {
    let f = Fixture::new("incoming-held");
    let store = f.open(&known(None));
    f.place(&store, "1.0.0");
    let incoming = f.root.join(INCOMING);
    fs::remove_dir(&incoming).expect("empty");
    fs::write(&incoming, "no folder").expect("written");
    assert!(f.start("1.0.0").is_ok());
    fs::remove_file(&incoming).expect("removed");
    assert!(f.start("1.0.0").is_ok());
    assert!(incoming.is_dir());
}

/// Another program has the file open and lets nobody remove it, as a scanner
/// may. A package that arrives after that has its place all the same.
#[cfg(windows)]
#[test]
fn a_package_on_its_way_that_another_program_holds_is_in_nobodys_way() {
    use std::os::windows::fs::OpenOptionsExt as _;
    const FILE_SHARE_READ: u32 = 1;
    let f = Fixture::new("incoming-open");
    f.open(&known(None));
    let left = f.root.join(INCOMING).join("0000000000000001.part");
    fs::write(&left, "half").expect("written");
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(&left)
        .expect("open");
    let store = f.open(&known(None));
    assert!(left.exists(), "it is held");
    f.place(&store, "1.0.0");
    assert!(f.start("1.0.0").is_ok());
    drop(held);
    f.start("1.0.0").expect("it is there");
    assert!(!left.exists(), "the next start takes it");
}

#[test]
fn a_package_the_database_knows_nothing_of_goes_and_what_was_kept_stays() {
    let f = Fixture::new("stray");
    let store = f.open(&known(None));
    f.place(&store, "1.0.0");
    let half = store.incoming(PluginNumber(9));
    fs::write(half.path(), "half").expect("written");
    // As after a hard stop: nobody drops it.
    let path = half.path().to_owned();
    core::mem::forget(half);
    let store = f.open(&known(None));
    assert!(!path.exists());
    assert!(!f.root.join(MUSIC).exists(), "nothing of it is left");

    f.place(&store, "1.0.0");
    f.place(&store, "2.0.0");
    fs::write(f.path("files/songs.txt"), "one").expect("written");
    // What is not a plugin's is not touched.
    fs::write(f.root.join("notes.txt"), "mine").expect("written");
    f.open(&known(None));
    assert_eq!((f.holds(PACKAGE), f.holds(PACKAGE_BEFORE)), (None, None));
    assert_eq!(f.holds("files/songs.txt"), Some(b"one".to_vec()));
    assert!(f.root.join("notes.txt").exists());
}

#[test]
fn a_removal_that_was_not_finished_is_finished_at_the_start() {
    for keep_files in [false, true] {
        let f = Fixture::new(&format!("removal-{keep_files}"));
        let store = f.open(&known(None));
        f.place(&store, "1.0.0");
        f.place(&store, "2.0.0");
        fs::write(f.path("files/songs.txt"), "one").expect("written");
        let removed = BTreeMap::from([(id(), keep_files)]);
        let (_, gone) = PluginStore::open(&f.root, &known(None), &removed);
        assert_eq!(gone, [id()]);
        assert_eq!((f.holds(PACKAGE), f.holds(PACKAGE_BEFORE)), (None, None));
        assert_eq!(f.path("files/songs.txt").exists(), keep_files);
        assert_eq!(f.root.join(MUSIC).exists(), keep_files);
    }
}

#[test]
fn a_package_that_cannot_be_placed_leaves_the_one_before() {
    let f = Fixture::new("fails");
    let store = f.open(&known(None));
    f.place(&store, "1.0.0");
    let next = store.incoming(PluginNumber(8));
    store.place(&id(), &next).expect_err("there is no file");
    assert_eq!(f.holds(PACKAGE), Some(package("1.0.0")));

    fs::write(next.path(), package("2.0.0")).expect("written");
    in_the_way(&f.path(PACKAGE_BEFORE));
    store
        .place(&id(), &next)
        .expect_err("the one before has no place");
    assert_eq!(f.holds(PACKAGE), Some(package("1.0.0")));
}

#[test]
fn a_package_on_its_way_goes_with_the_last_who_holds_it() {
    let f = Fixture::new("incoming");
    let store = f.open(&known(None));
    let incoming = store.incoming(PluginNumber(8));
    let path = incoming.path().to_owned();
    fs::write(&path, "half").expect("written");
    drop(incoming);
    assert!(!path.exists());
}
