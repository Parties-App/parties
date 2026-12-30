//! The books of a folder over several runs, for several plugins, and with
//! names that are hard to look at.

use parties_plugin_host::limits::MAX_PATH_LEN;
use parties_plugin_host::{HostOptions, PluginHost};

use crate::common::{Escape, MANIFEST, contents, escape};

const MIB: u64 = 1024 * 1024;
const VERSIONS: [&str; 2] = ["2", "3"];
/// What a plugin is told when its folder is full.
const NO_SPACE: &str = "refused insufficient-space";

#[tokio::test]
async fn what_was_written_through_another_name_is_counted_after_a_restart() {
    for version in VERSIONS {
        let mut escape = Escape::start().await;
        let mut refused = 0;
        for round in 0..4 {
            let written = format!("file {version} append a 400000");
            escape
                .expect(&[
                    (&format!("file {version} set-size a 0"), "ok"),
                    (&format!("file {version} link a b-{round}"), "ok"),
                ])
                .await;
            refused += usize::from(escape.ask(&written).await == NO_SPACE);
            escape
                .expect(&[(&format!("file {version} remove a"), "ok")])
                .await;
            escape = escape.again().await;
        }
        let (bytes, _) = contents(&escape.folder());
        assert!(bytes <= MIB, "{version}: {bytes}");
        assert_eq!(refused, 2, "{version}");
    }
}

#[tokio::test]
async fn a_file_with_two_names_counts_once_after_a_restart() {
    for version in VERSIONS {
        let mut escape = Escape::start().await;
        escape
            .expect(&[
                (&format!("file {version} set-size one 600000"), "ok"),
                (&format!("file {version} link one two"), "ok"),
            ])
            .await;
        let mut escape = escape.again().await;
        escape
            .expect(&[
                (&format!("file {version} set-size three 300000"), "ok"),
                (&format!("file {version} set-size three 500000"), NO_SPACE),
                (&format!("file {version} remove one"), "ok"),
                (&format!("file {version} set-size three 500000"), NO_SPACE),
                (&format!("file {version} remove two"), "ok"),
                (&format!("file {version} set-size three 1000000"), "ok"),
            ])
            .await;
    }
}

#[tokio::test]
async fn two_plugins_do_not_both_get_the_last_room() {
    let options = HostOptions {
        disk_mb: 1,
        processor_percent: 800,
        ..HostOptions::default()
    };
    let host = PluginHost::new(&options).expect("the engine starts");
    let code = host.compile(escape().to_vec()).await.expect("it compiles");
    let mut both = [0, 1].map(|_| Escape::start_in(&host, code.clone(), MANIFEST, |_| {}));
    for escape in &mut both {
        escape.open_page(1, 1).await;
    }
    for round in 0..200 {
        for escape in &both {
            escape.tell(1, "file 2 set-size a 1000000");
        }
        let mut fitted = 0;
        for escape in &mut both {
            fitted += usize::from(escape.answer(1).await == "ok");
        }
        assert_eq!(fitted, 1, "in round {round}");
        for escape in &mut both {
            escape.expect(&[("file 2 remove a", "ok")]).await;
        }
    }
}

/// Names Windows understands in several ways.
const ODD_NAMES: [&str; 12] = [
    "aux", "nul.txt", "com1", "lpt9.a", "con", "conin$", "odd.", "odd..", "odd:b", "x:", "NUL",
    "prn.",
];

#[tokio::test]
async fn no_name_gets_a_file_out_of_the_books() {
    for version in VERSIONS {
        let mut escape = Escape::start().await;
        let made = format!("file {version} set-size mine 4");
        escape.expect(&[(&made, "ok")]).await;
        for name in ODD_NAMES {
            for what in [
                "set-size {} 1",
                "folder {}",
                "link mine {}",
                "rename mine {}",
            ] {
                let what = format!("file {version} {}", what.replace("{}", name));
                let answer = escape.ask(&what).await;
                assert!(
                    !cfg!(windows) || answer == "refused invalid",
                    "{what}: {answer}"
                );
            }
            escape.expect(&[(&made, "ok")]).await;
        }
        // What is asked to go is what goes.
        escape
            .ask(&format!("file {version} set-size odd. 900000"))
            .await;
        escape.ask(&format!("file {version} set-size odd 1")).await;
        escape.ask(&format!("file {version} remove odd.")).await;
        escape
            .ask(&format!("file {version} set-size more 900000"))
            .await;
        let (bytes, _) = contents(&escape.folder());
        assert!(bytes <= MIB, "{version}: {bytes}");
        let mut escape = escape.again().await;
        escape.expect(&[("say hello", "say hello")]).await;
    }
}

/// Some systems make a file by such a name and then say that it is no folder.
#[tokio::test]
async fn a_name_of_a_folder_makes_no_file() {
    for version in VERSIONS {
        let mut escape = Escape::start_with(MANIFEST, |start| {
            std::fs::create_dir_all(&start.files).expect("a folder");
            for index in 0..9990 {
                std::fs::write(start.files.join(index.to_string()), "").expect("a file");
            }
        })
        .await;
        for name in ["a/", "b//", "c/./", "d/.", "e\\", "f\\.", "g/.\\"] {
            // Elsewhere that is a letter like any other.
            if !cfg!(windows) && name.contains('\\') {
                continue;
            }
            let made = format!("file {version} set-size {name} 0");
            escape.expect(&[(&made, "refused is-directory")]).await;
        }
        assert_eq!(contents(&escape.folder()).1, 9990, "{version}");
        // A folder may be made by such a name.
        let folder = format!("file {version} folder a/");
        escape.expect(&[(&folder, "ok")]).await;
        let more = format!("file {version} many files 20");
        let answer = escape.ask(&more).await;
        assert_eq!(answer, "9 then insufficient-space", "{version}");
        assert_eq!(contents(&escape.folder()).1, 10_000, "{version}");
    }
}

#[tokio::test]
async fn a_path_has_a_bound() {
    let mut escape = Escape::start().await;
    escape.expect(&[("file 2 set-size mine 0", "ok")]).await;
    let longest = "./".repeat((MAX_PATH_LEN - 4) / 2) + "mine";
    let too_long = format!("./{longest}");
    assert_eq!(longest.len(), 1000);
    for version in VERSIONS {
        for what in ["stat {}", "hash {}", "set-size {} 1", "times {}"] {
            let fits = format!("file {version} {}", what.replace("{}", &longest));
            let answer = escape.ask(&fits).await;
            assert!(answer.starts_with("ok"), "{version} {what}: {answer}");
        }
        for what in [
            "stat {}",
            "hash {}",
            "times {}",
            "target {}",
            "set-size {} 1",
            "folder {}",
            "remove {}",
            "remove-folder {}",
            "link {} new",
            "link mine {}",
            "rename {} new",
            "rename mine {}",
            "symlink {} new",
            "symlink mine {}",
        ] {
            let what = what.replace("{}", &too_long);
            let answer = escape.ask(&format!("file {version} {what}")).await;
            let what = what.replace("./", "");
            assert_eq!(answer, "refused name-too-long", "{version} {what}");
        }
    }
}
