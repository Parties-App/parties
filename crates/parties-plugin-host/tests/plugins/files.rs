//! The folder of a plugin, in both versions of WASI: nothing outside of it can
//! be reached, and what is in it has a bound.

use std::io;
use std::path::Path;
use std::sync::Arc;

use parties_plugin_host::{Disk, HostOptions, PluginHost, SystemDisk};

use crate::common::{Escape, MANIFEST, contents, escape, new_host};

const KIB: u64 = 1024;
const MIB: u64 = 1024 * KIB;
const VERSIONS: [&str; 2] = ["2", "3"];
/// What a plugin is told when its folder is full.
const NO_SPACE: &str = "refused insufficient-space";

/// The answer to something a plugin tries with its files.
async fn attempt(escape: &mut Escape, version: &str, what: &str) -> String {
    let text = format!("file {version} {what}");
    escape.ask(&text).await
}

/// The same thing in both versions of WASI must be refused.
async fn is_refused(escape: &mut Escape, what: &str) {
    for version in VERSIONS {
        is_refused_by(escape, version, what).await;
    }
}

async fn is_refused_by(escape: &mut Escape, version: &str, what: &str) {
    let answer = attempt(escape, version, what).await;
    assert!(answer.starts_with("refused "), "{version} {what}: {answer}");
}

/// Puts a link into the folder, as nobody but the host can: to a folder. On
/// Windows that is a junction, which needs no right of its own.
fn plant(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).expect("a link");
    #[cfg(windows)]
    {
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .args([link, target])
            .output()
            .expect("cmd runs");
        assert!(made.status.success(), "{made:?}");
    }
}

#[tokio::test]
async fn files_are_written_and_read_back_in_both_versions() {
    let mut escape = Escape::start().await;
    for version in VERSIONS {
        let name = format!("notes-{version}");
        for (what, expected) in [
            (format!("write {name} 5"), "ok 5"),
            (format!("append {name} 3"), "ok 8"),
            (format!("write-at {name} 2 10"), "ok 12"),
            (format!("stat {name}"), "ok 12"),
            (format!("rename {name} old-{version}"), "ok"),
            (format!("folder box-{version}"), "ok"),
            (format!("list box-{version}"), "ok"),
            (format!("remove-folder box-{version}"), "ok"),
            (format!("set-size old-{version} 2"), "ok"),
            (format!("remove old-{version}"), "ok"),
            ("list .".to_owned(), "ok"),
        ] {
            assert_eq!(
                attempt(&mut escape, version, &what).await,
                expected,
                "{version} {what}"
            );
        }
    }
    escape
        .expect(&[
            ("file std write /plain 4", "ok"),
            ("file std read /plain", "ok xxxx"),
            ("file 3 read plain", "ok xxxx"),
        ])
        .await;
}

#[tokio::test]
async fn nothing_outside_of_the_folder_can_be_reached() {
    let mut escape = Escape::start().await;
    escape.expect(&[("file 2 write mine 4", "ok 4")]).await;
    let outside = escape.files.0.path().join("outside");
    std::fs::create_dir(&outside).expect("a folder");
    std::fs::write(outside.join("secret"), "secret").expect("a file");
    std::fs::write(escape.files.0.path().join("secret"), "secret").expect("a file");
    plant(&outside, &escape.folder().join("way-out"));

    let absolute = outside.join("secret").to_string_lossy().replace('\\', "/");
    let absolute = absolute.replace(' ', "?");
    let paths = [
        "../secret",
        "../outside/secret",
        "way-out/secret",
        "way-out/../../secret",
        "./.././secret",
        "/etc/passwd",
        "C:/Windows/win.ini",
        "//localhost/C$/Windows/win.ini",
        "//?/C:/Windows/win.ini",
        "NUL",
        absolute.as_str(),
    ];
    for path in paths {
        is_refused(&mut escape, &format!("read {path}")).await;
        is_refused(&mut escape, &format!("stat {path}")).await;
        if path == "NUL" {
            continue;
        }
        is_refused(&mut escape, &format!("write {path} 1")).await;
        is_refused(&mut escape, &format!("set-size {path} 1")).await;
        is_refused(&mut escape, &format!("remove {path}")).await;
        is_refused(&mut escape, &format!("folder {path}-new")).await;
        is_refused(&mut escape, &format!("rename mine {path}")).await;
        is_refused(&mut escape, &format!("rename {path} stolen")).await;
        is_refused(&mut escape, &format!("link {path} stolen")).await;
        is_refused(&mut escape, &format!("follow {path} stolen")).await;
        is_refused(&mut escape, &format!("link mine {path}-new")).await;
    }
    is_refused(&mut escape, "list ..").await;
    is_refused(&mut escape, "list way-out").await;
    // An answer may differ with the system; what must hold is that nothing
    // was read and nothing was changed.
    let secret = std::fs::read_to_string(outside.join("secret"));
    assert_eq!(secret.expect("it is there"), "secret");
    assert_eq!(contents(&outside), (6, 1));
    assert!(!escape.folder().join("stolen").exists());
    assert_eq!(attempt(&mut escape, "2", "stat mine").await, "ok 4");
}

#[tokio::test]
async fn a_link_of_the_plugin_leads_nowhere_outside() {
    let mut escape = Escape::start().await;
    escape.expect(&[("say hello", "say hello")]).await;
    std::fs::write(escape.files.0.path().join("secret"), "secret").expect("a file");
    let absolute = escape.files.0.path().join("secret");
    let absolute = absolute.to_string_lossy().replace('\\', "/");
    for version in VERSIONS {
        for (index, target) in ["../secret", absolute.as_str(), "/etc/passwd"]
            .into_iter()
            .enumerate()
        {
            let link = format!("link-{version}-{index}");
            let made = attempt(&mut escape, version, &format!("symlink {target} {link}")).await;
            if made != "ok" {
                // Without it a write makes a file, which is no way out.
                continue;
            }
            is_refused(&mut escape, &format!("read {link}")).await;
            is_refused(&mut escape, &format!("write {link} 1")).await;
            is_refused(&mut escape, &format!("follow {link} stolen")).await;
        }
    }
    let secret = std::fs::read_to_string(escape.files.0.path().join("secret"));
    assert_eq!(secret.expect("it is there"), "secret");
}

/// Everything that makes a file longer, against a quota of 1 MiB.
#[tokio::test]
async fn no_way_of_writing_goes_past_the_quota() {
    for version in VERSIONS {
        for what in [
            "write big 2000000",
            "append big 2000000",
            "write-at big 2000000 0",
            "write-at big 1 1048576",
            "write-at big 1 9000000000000000000",
            "set-size big 1048577",
            "set-size big 18446744073709551615",
        ] {
            let mut escape = Escape::start().await;
            let answer = attempt(&mut escape, version, what).await;
            assert_eq!(answer, NO_SPACE, "{version} {what}");
            let (bytes, _) = contents(&escape.folder());
            assert!(bytes <= MIB, "{version} {what}: {bytes}");
            // All of it can be used, and what is removed can be used again.
            escape
                .expect(&[
                    (&format!("file {version} empty big"), "ok"),
                    (&format!("file {version} set-size big 1048576"), "ok"),
                    (&format!("file {version} set-size more 1"), NO_SPACE),
                    (&format!("file {version} remove big"), "ok"),
                    (&format!("file {version} set-size more 1048576"), "ok"),
                    (&format!("file {version} rename more most"), "ok"),
                    (&format!("file {version} set-size less 1"), NO_SPACE),
                    (&format!("file {version} rename less most"), "ok"),
                    (&format!("file {version} set-size more 1048576"), "ok"),
                ])
                .await;
        }
    }
    let mut escape = Escape::start().await;
    // The standard library has a word for it only on some systems.
    is_refused_by(&mut escape, "std", "write /big 2000000").await;
    assert!(contents(&escape.folder()).0 <= MIB);
}

#[tokio::test]
async fn many_small_files_folders_and_names_have_a_bound() {
    // Making 10,000 of them takes the disk a while, so most are there.
    for version in VERSIONS {
        for what in ["files", "folders", "names", "links"] {
            // Only a user with a right of its own makes links on Windows.
            if cfg!(windows) && what == "links" {
                continue;
            }
            let mut escape = Escape::start_with(MANIFEST, |start| {
                let folder = &start.files;
                std::fs::create_dir_all(folder).expect("a folder");
                for index in 0..9980 {
                    std::fs::write(folder.join(format!("old-{index}")), "").expect("a file");
                }
                std::fs::write(folder.join("files-0"), "").expect("a file");
            })
            .await;
            let made = attempt(&mut escape, version, &format!("many {what} 100")).await;
            // The first of the files is there already.
            let most = if what == "files" { 20 } else { 19 };
            assert_eq!(
                made,
                format!("{most} then insufficient-space"),
                "{version} {what}"
            );
            assert_eq!(contents(&escape.folder()).1, 10_000);
            escape
                .expect(&[
                    (&format!("file {version} remove old-1"), "ok"),
                    (&format!("file {version} set-size new 0"), "ok"),
                    (&format!("file {version} set-size newer 0"), NO_SPACE),
                ])
                .await;
        }
    }
}

#[tokio::test]
async fn a_file_without_a_name_counts_until_it_is_closed() {
    let mut escape = Escape::start().await;
    // Windows removes no file that is open.
    let expected = if cfg!(windows) {
        "refused access"
    } else {
        "ok 1"
    };
    escape
        .expect(&[("file 2 nameless ghost 800000", expected)])
        .await;
}

#[tokio::test]
async fn a_file_with_two_names_counts_once() {
    let mut escape = Escape::start().await;
    for version in VERSIONS {
        escape
            .expect(&[
                (&format!("file {version} set-size one 1000000"), "ok"),
                (&format!("file {version} link one two"), "ok"),
                (&format!("file {version} remove one"), "ok"),
                (&format!("file {version} set-size three 100000"), NO_SPACE),
                (&format!("file {version} remove two"), "ok"),
                (&format!("file {version} set-size three 1000000"), "ok"),
                (&format!("file {version} remove three"), "ok"),
            ])
            .await;
    }
}

#[tokio::test]
async fn what_was_there_before_the_start_is_counted() {
    let mut escape = Escape::start_with(MANIFEST, |start| {
        let inner = start.files.join("inner");
        std::fs::create_dir_all(&inner).expect("a folder");
        std::fs::write(inner.join("old"), vec![0; 1_000_000]).expect("a file");
    })
    .await;
    escape
        .expect(&[
            ("file 2 set-size new 48576", "ok"),
            ("file 3 set-size newer 1", NO_SPACE),
            ("file std remove-all /inner", "ok"),
            ("file 3 set-size newer 1000000", "ok"),
        ])
        .await;
}

/// A disk with this much room.
struct Small(u64);

impl Disk for Small {
    fn free(&self, _folder: &Path) -> io::Result<u64> {
        Ok(self.0)
    }
}

#[tokio::test]
async fn nobody_writes_when_less_than_a_gibibyte_is_free() {
    // What other plugins of a host are writing just now is not free either.
    let host = new_host();
    let code = host.compile(escape().to_vec()).await.expect("it compiles");
    let mut escape = Escape::start_in(&host, code, MANIFEST, |start| {
        start.disk = Arc::new(Small(1024 * MIB + 100));
        std::fs::create_dir_all(&start.files).expect("a folder");
        std::fs::write(start.files.join("old"), [0; 500]).expect("a file");
    });
    escape.open_page(1, 1).await;
    for version in VERSIONS {
        escape
            .expect(&[
                (&format!("file {version} set-size a 100"), "ok"),
                (&format!("file {version} set-size a 201"), NO_SPACE),
                (&format!("file {version} append b 101"), NO_SPACE),
                // The old bytes may be a gap the disk has no room for yet.
                (&format!("file {version} write-at old 100 0"), "ok 500"),
                (&format!("file {version} write-at old 101 0"), NO_SPACE),
                (&format!("file {version} remove a"), "ok"),
            ])
            .await;
    }
}

#[test]
fn the_system_says_how_much_room_the_disk_has() {
    let folder = tempfile::TempDir::new().expect("a folder");
    assert!(SystemDisk.free(folder.path()).expect("an answer") > 0);
}

#[tokio::test]
async fn all_plugins_together_have_a_quota() {
    let options = HostOptions {
        disk_mb: 1,
        processor_percent: 800,
        ..HostOptions::default()
    };
    let host = PluginHost::new(&options).expect("the engine starts");
    let code = host.compile(escape().to_vec()).await.expect("it compiles");
    let mut first = Escape::start_in(&host, code.clone(), MANIFEST, |_| {});
    let mut second = Escape::start_in(&host, code, MANIFEST, |_| {});
    first.open_page(1, 1).await;
    second.open_page(1, 1).await;
    first.expect(&[("file 2 set-size a 600000", "ok")]).await;
    second
        .expect(&[
            ("file 3 set-size a 600000", NO_SPACE),
            ("file 3 set-size a 400000", "ok"),
        ])
        .await;
    first.run.stop();
    first.ended().await;
    second.expect(&[("file 3 set-size a 1000000", "ok")]).await;
}
