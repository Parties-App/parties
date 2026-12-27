//! What `bundle.sh` puts around the program, `sign.sh` lets it do and
//! `archive.sh` hands to Apple, as far as it can be read without a Mac: the
//! rest is checked by the scripts themselves.

use std::fs;
use std::path::{Path, PathBuf};

fn here(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn read(path: impl AsRef<Path>) -> String {
    let path = path.as_ref();
    fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

const SCRIPTS: [&str; 4] = ["build.sh", "bundle.sh", "sign.sh", "archive.sh"];

/// What stands between a key of a property list and the next one.
fn value(list: &str, key: &str) -> String {
    let (_, rest) = list
        .split_once(&format!("<key>{key}</key>"))
        .unwrap_or_else(|| panic!("there is no {key}"));
    rest.split("<key>").next().unwrap_or_default().to_owned()
}

/// The texts between `<string>` and `</string>`.
fn strings(list: &str) -> Vec<&str> {
    list.split("<string>")
        .skip(1)
        .filter_map(|text| Some(text.split_once("</string>")?.0))
        .collect()
}

/// The messages of a file whose messages are all one line, as `bundle.sh`
/// reads them.
fn messages(file: &str) -> Vec<(String, String)> {
    file.lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            let (name, text) = line.split_once(" = ").expect("a message in one line");
            (name.to_owned(), text.to_owned())
        })
        .collect()
}

/// The files below `folder` that are text of ours.
fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).expect("a directory") {
        let path = entry.expect("an entry").path();
        let ending = path.extension().and_then(|it| it.to_str());
        if path.is_dir() {
            sources(&path, found);
        } else if matches!(ending, Some("rs" | "sh" | "plist" | "xcprivacy")) {
            found.push(path);
        }
    }
}

/// App Store Connect takes a build for the entry of version 1 only under the
/// identifier of that one. Everything else reads it from the `Info.plist`.
#[test]
fn the_client_is_an_update_of_version_1_and_one_place_says_so() {
    let info = here("res/Info.plist");
    let identifier = value(&read(&info), "CFBundleIdentifier");
    assert_eq!(strings(&identifier), ["com.parties.ios"]);
    let mut files = vec![here("build.rs")];
    sources(&here("src"), &mut files);
    sources(&here("res"), &mut files);
    files.extend(SCRIPTS.map(here));
    for file in files.iter().filter(|file| **file != info) {
        let text = read(file);
        for name in ["com.parties.ios", "app.parties.client"] {
            assert!(!text.contains(name), "{name} is in {}", file.display());
        }
    }
}

/// The App Store tells two builds of one version apart by the number.
#[test]
fn the_version_and_the_number_of_the_build_are_filled_in_apart() {
    let (info, script) = (read(here("res/Info.plist")), read(here("bundle.sh")));
    for (key, place, filled) in [
        ("CFBundleShortVersionString", "@VERSION@", "version"),
        ("CFBundleVersion", "@BUILD@", "number"),
    ] {
        assert_eq!(strings(&value(&info, key)), [place]);
        assert_eq!(info.matches(place).count(), 1, "{place}");
        assert!(script.contains(&format!("s/{place}/${filled}/")), "{place}");
        assert!(script.contains(&format!("is_numbers \"${filled}\" || fail")));
    }
    assert_eq!(info.matches('@').count(), 4, "nothing else is filled in");
}

/// The owner alone sends a build, with a word of its own.
#[test]
fn only_the_word_upload_sends_a_build() {
    let script = read(here("archive.sh"));
    assert!(script.contains("\ncheck) destination=export ;;\nupload) destination=upload ;;\n"));
    assert_eq!(script.matches("destination=").count(), 2);
    assert!(script.contains("-insert destination -string \"$destination\""));
    assert_eq!(script.matches("xcodebuild -exportArchive").count(), 1);
    for file in SCRIPTS {
        let script = read(here(file));
        assert!(
            file == "archive.sh" || !script.contains("exportArchive"),
            "{file}"
        );
        for sends in ["altool", "notarytool", "iTMSTransporter"] {
            assert!(!script.contains(sends), "{sends} is in {file}");
        }
    }
}

/// What must not reach the App Store is refused before a key is used.
#[test]
fn an_archive_is_judged_before_it_is_signed() {
    let script = read(here("archive.sh"));
    let (judged, _) = script
        .split_once("\nsh \"$here/sign.sh\"")
        .expect("it signs");
    for refusal in [
        "|| fail \"$app has no licences of others",
        "|| fail \"$paths texts in the program name a folder of a user",
        "|| fail \"the program is no release build",
        "\n    ! lies_in \"$given\" \"$archive\" || fail ",
        "\n    ! lies_in \"$folder\" \"$given\" || fail ",
    ] {
        assert!(judged.contains(refusal), "{refusal}");
    }
    for refusal in [
        "fail \"the version is $version",
        "fail \"the program does not say its version",
        "fail \"the bundle says $version, and the program $compiled",
        "fail \"the program calls statfs or its like",
        "fail \"the debug information at $3 is not the one of this program",
    ] {
        assert!(judged.contains(&format!("||\n    {refusal}")), "{refusal}");
    }
    // In a pipe only the last command counts: a tool that failed would find nothing wrong.
    for tool in ["strings -", "nm -", "dwarfdump -"] {
        let runs: Vec<_> = script.lines().filter(|line| line.contains(tool)).collect();
        assert!(!runs.is_empty(), "{tool}");
        for run in runs {
            assert!(
                run.trim_start().starts_with(&format!("look {tool}")),
                "{run}"
            );
            assert!(!run.contains('|'), "{run}");
        }
    }
}

/// A file of an earlier run would pass for the one of a run that was refused.
#[test]
fn what_an_earlier_run_left_goes_before_anything_is_judged() {
    let script = read(here("archive.sh"));
    let gone = "\nrm -rf \"$archive\"\nrm -f \"$folder/Parties.ipa\" \"$log\"\n";
    let (before, after) = script.split_once(gone).expect("it goes");
    // But not when what was given is a part of it.
    assert!(before.contains("! lies_in \"$given\" \"$archive\" || fail"));
    assert!(after.contains("of_the_app CFBundleIdentifier"));
}

/// Xcode names people, teams and accounts in more ways than can be listed.
#[test]
fn nothing_xcode_said_is_printed() {
    let script = read(here("archive.sh"));
    let (_, after) = script
        .split_once("xcodebuild -exportArchive")
        .expect("Xcode exports");
    let reads: Vec<_> = script
        .lines()
        .filter(|line| line.contains("\"$log\""))
        .collect();
    let expected = [
        "rm -f \"$folder/Parties.ipa\" \"$log\"",
        "    ! grep -Eq \"$1\" \"$log\" || echo \"archive.sh: Xcode's log speaks of this: $2\" >&2",
        "    -exportOptionsPlist \"$options\" -allowProvisioningUpdates > \"$log\" 2>&1; then",
    ];
    assert_eq!(reads, expected);
    assert_eq!(after.matches("\n    known '").count(), 5);
}

/// What the client shows as its version is what `archive.sh` holds against the bundle.
#[test]
fn the_program_says_its_version_in_a_place_of_its_own() {
    let own = "env!(\"CARGO_PKG_VERSION\")";
    assert!(read(here("build.rs")).contains(&format!("(\"__version\", {own})")));
    assert!(read(here("src/ios/mod.rs")).contains(&format!("version: {own}")));
    assert!(read(here("archive.sh")).contains("-extract __TEXT __version "));
}

#[test]
fn ios_opens_the_client_with_its_links_and_starts_it_through_the_toolkit() {
    let info = read(here("res/Info.plist"));
    assert!(value(&info, "CFBundleURLSchemes").contains("<string>parties</string>"));
    // Without it an application linked with the newest SDK ends at once.
    let delegate = value(&info, "UISceneDelegateClassName");
    assert!(delegate.contains("<string>LurqSceneDelegate</string>"));
    // Without it the room falls silent behind a locked screen.
    assert!(value(&info, "UIBackgroundModes").contains("<string>audio</string>"));
}

/// Files shows what the user saved. The picker of photos runs outside of the
/// application, which so asks for no permission.
#[test]
fn the_user_finds_what_they_saved_and_is_asked_for_no_photos() {
    let info = read(here("res/Info.plist"));
    for key in ["UIFileSharingEnabled", "LSSupportsOpeningDocumentsInPlace"] {
        assert!(value(&info, key).contains("<true/>"), "{key}");
    }
    let script = read(here("bundle.sh"));
    let asks = "NSPhotoLibrary";
    assert!(!info.contains(asks) && !script.contains(asks));
}

/// iOS ends an application that opens a microphone or a camera without having
/// said what for. The script refuses to make such a bundle.
#[test]
fn no_bundle_is_made_without_the_words_for_the_microphone_and_the_camera() {
    let script = read(here("bundle.sh"));
    let (_, checks) = script
        .split_once("for key in ")
        .expect("what the bundle is checked for");
    let (keys, _) = checks.split_once("; do").expect("a list");
    let keys: Vec<_> = keys.split(' ').collect();
    for key in ["NSMicrophoneUsageDescription", "NSCameraUsageDescription"] {
        assert!(keys.contains(&key), "{key} is not among {keys:?}");
    }
}

/// The notifications are made on the phone: iOS wants nothing said about them
/// here. What a server sends would take both: another background mode, and an
/// entitlement. The modes that are there are those of the voice room.
#[test]
fn nothing_is_sent_to_the_phone_for_a_notification() {
    let info = read(here("res/Info.plist"));
    let modes = value(&info, "UIBackgroundModes");
    assert_eq!(strings(&modes), ["audio", "voip"]);
    for file in ["build.rs", "bundle.sh", "sign.sh"] {
        assert!(!read(here(file)).contains("aps-environment"), "{file}");
    }
}

#[test]
fn the_launch_screen_has_the_colour_the_window_begins_with() {
    let colour = read(here(
        "res/Assets.xcassets/LaunchBackground.colorset/Contents.json",
    ));
    let ground = parties_ios::cover::ground();
    for (name, part) in ["red", "green", "blue"].into_iter().zip(ground) {
        let stands = format!("\"{name}\": \"0x{part:02X}\"");
        assert!(colour.contains(&stands), "{stands} is not in {colour}");
    }
}

/// `bundle.sh` takes a text as it stands after " = ": one with an argument, or
/// one that goes on in the next line, would reach the user in pieces.
#[test]
fn ios_can_ask_for_each_permission_in_every_language() {
    let root = here("../../l10n");
    let of = |language: &Path| messages(&read(language.join("ios-permissions.ftl")));
    let english: Vec<_> = of(&root.join("en"))
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(english, ["microphone", "camera", "local-network"]);
    let script = read(here("bundle.sh"));
    for name in &english {
        assert!(
            script.contains(&format!("Description:{name}")),
            "{name} is not in the bundle"
        );
    }
    for language in fs::read_dir(&root).expect("the languages") {
        let language = language.expect("a language").path();
        if !language.join("ios-permissions.ftl").is_file() {
            continue;
        }
        for (name, text) in of(&language) {
            assert!(english.contains(&name), "{name} is not in English");
            assert!(!text.contains(['{', '}']), "{name} has an argument");
            assert!(text.ends_with('.'), "{name} is no whole sentence: {text}");
        }
    }
}

/// The licences are put under the name the application looks for, before the
/// bundle is signed, and one that is made without them is not made in silence.
#[test]
fn the_licences_are_in_the_bundle_or_it_is_said_that_they_are_not() {
    let script = read(here("bundle.sh"));
    let copied = format!("cp \"$licences\" \"$app/{}\"", parties_ios::licences::FILE);
    let (before, after) = script.split_once(&copied).expect("they are copied");
    assert!(before.contains("licences=${4-}"));
    assert!(before.contains("|| [ -s \"$licences\" ] || fail"));
    assert!(before.trim_end().ends_with("if [ -n \"$licences\" ]; then"));
    let without = after.lines().nth(2).expect("what else is done");
    assert!(without.contains("no licences.json was given"), "{without}");
    assert!(without.ends_with(">&2"), "{without}");
    assert!(!before.contains("codesign") && after.contains("codesign"));
}

/// The lines of `sign.sh` that do something.
fn signing() -> String {
    let script = read(here("sign.sh"));
    let lines = script.lines();
    lines
        .filter(|line| !line.trim_start().starts_with('#'))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The keychain gives an entry to every application of its group. On a phone
/// as in the simulator that is this one alone: its group is its identifier.
#[test]
fn the_keys_of_the_user_are_for_this_application_alone() {
    for file in ["build.rs", "sign.sh"] {
        let script = read(here(file));
        let id = value(&script, "application-identifier");
        let groups = value(&script, "keychain-access-groups");
        assert_eq!(strings(&id).len(), 1, "{file}");
        assert_eq!(strings(&groups), strings(&id), "{file}");
        assert!(!strings(&groups)[0].contains('*'), "{file}");
    }
}

/// A phone refuses a program that asks for what its profile does not have.
#[test]
fn a_phone_is_asked_for_four_entitlements() {
    let script = signing();
    let keys: Vec<_> = script
        .split("<key>")
        .skip(1)
        .filter_map(|key| Some(key.split_once("</key>")?.0))
        .collect();
    let expected = [
        "application-identifier",
        "com.apple.developer.team-identifier",
        "get-task-allow",
        "keychain-access-groups",
    ];
    assert_eq!(keys, expected);
}

/// Who signs is found on their Mac. A team is ten capitals and digits, a
/// certificate forty hexadecimal digits, and the file of a profile a UUID.
#[test]
fn the_scripts_know_nobody() {
    for file in SCRIPTS {
        let script = read(here(file));
        for word in script.split(|c: char| !c.is_ascii_alphanumeric() && c != '-') {
            // Of IPHONEOS_DEPLOYMENT_TARGET.
            let team = word != "DEPLOYMENT"
                && word.len() == 10
                && word
                    .chars()
                    .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit());
            let hexadecimal = word.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
            assert!(
                !team && !(hexadecimal && word.len() >= 36),
                "{word} in {file}"
            );
        }
        for name in ["Apple Development:", "iPhone Developer:"] {
            assert!(!script.contains(name), "{name} in {file}");
        }
        let mut folders = script.split("/Users/").skip(1);
        assert!(
            folders.all(|rest| !rest.starts_with(char::is_alphanumeric)),
            "{file}"
        );
    }
    let script = read(here("sign.sh"));
    let signs: Vec<_> = script.split("--sign ").skip(1).collect();
    assert_eq!(signs.len(), 1);
    assert!(signs[0].starts_with("\"$identity\" "));
}

/// Of the keychain it is asked which certificates can be used, and nothing
/// else: even reading a profile with `security cms` leaves certificates there.
#[test]
fn signing_leaves_the_keychain_as_it_is() {
    let script = signing();
    let asked: Vec<_> = script.split("security ").skip(1).collect();
    assert_eq!(asked.len(), 1);
    assert!(asked[0].starts_with("find-identity -v -p codesigning "));
}
