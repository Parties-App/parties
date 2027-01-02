//! The window in the made-up language of `parties_l10n::pseudo`: a
//! translation nobody wrote. Every text that came through a message is
//! accented and longer there, so what is still English is a text the
//! interface forgot to translate, and what is cut is a control without
//! room for a longer word.
//!
//! The language is one of the whole program, so no test in this file is
//! about English.

mod common;

use std::collections::BTreeMap;

use common::{
    Harness,
    audit::{audit, cut_short, is_in, nodes, owner},
    screens::{SIZES, drawn, screens},
};
use parties_l10n::{Language, pseudo};
use parties_ui::{
    fixtures::{self, Pictures},
    model::{StreamSource, UserId},
};

/// `LAYOUT_ONLY` names the screens to look at (a part of a name).
fn wanted(name: &str) -> bool {
    std::env::var("LAYOUT_ONLY").map_or(true, |only| name.contains(&only))
}

/// What the fixtures say in place of people, servers and devices.
const SAMPLES: &[&str] = &[
    // People, parties, channels and roles.
    "tuxick",
    "IceTroll",
    "Sara",
    "ivan",
    "Maks",
    "Maya",
    "Liam",
    "Nadia",
    "Oleg",
    "Kai",
    "Rook",
    "vex_",
    "tuxick@night",
    "Night Shift",
    "Cinema Sunday",
    "Old Guild",
    "Basement LAN",
    "Raiders",
    "Attic",
    "Raid Night",
    "Study Hall",
    "Synth Lab",
    "Tabletop Thursday",
    "Chess Club",
    "Film Crew",
    "Trail Runners",
    "Pixel Forge",
    "General",
    "Late night",
    "Quiet focus",
    "general",
    // Features, by the names of their branches.
    "video",
    "new-mixer",
    "vertical-tabs",
    "screen-sharing-with-many-windows",
    "try-",
    "clips-and-links",
    "#general",
    "off-topic",
    "Admin",
    "Moderator",
    "Moderators",
    "Member",
    "everyone",
    // What they wrote, sent and named.
    "Final scoreboard from last night. The 1v3 at the end still makes no sense.",
    "Recorded the whole thing. These are the capture settings I used for 1440p at 60 fps.",
    "Pinned both so they do not get buried. Keep them coming.",
    "Welcome, Nadia. Voice is in General whenever you want to drop in.",
    "Adding the map callouts here too, so everything lives in one place.",
    "Clips, screenshots and links worth keeping.",
    "Hang out, no agenda. Streams welcome.",
    "Spam links in #general",
    "10 failed logins in one minute",
    "For Nadia",
    "For Alex",
    "For Dana",
    "You play like a bot. Leave before I make you, and take your friend with you.",
    "It is the third time this week, always late in the evening.",
    "Poker",
    "Word Duel",
    "Quiz Night",
    "Reading Corner",
    "Harbour Works",
    "Mila",
    "Parties",
    "For 2 to 9 people, with play chips.",
    "Music",
    "Radio",
    "Checkers",
    "Game",
    "One of many",
    "Night Drive, 2:14 left",
    "Round 3 of 5",
    "4 at the table, Nadia to play",
    "Questions for everybody",
    "Who finds the longest word?",
    "The old game for two",
    "Name of the table",
    "Stands over the cards.",
    "Chips to begin with",
    "Others may watch",
    "They see the cards on the table, and no others.",
    "Pace",
    "How long somebody may think.",
    "As usual",
    "Who may open a table",
    "Without a role everybody may.",
    "Key of the ranking",
    "From the page of your club.",
    "Chips are for play and worth nothing. A table that nobody sits at closes.",
    "Two teams, one word.",
    "Questions for the whole room.",
    "One page at a time, together.",
    "api.quiz.example",
    "Cheap skins, only today, first ten people pay half. Write to me.",
    "Plays loud music over everybody in General and does not stop when asked.",
    "Somebody take the microphone away from this clown.",
    "I will not be there on Friday, sorry.",
    "last-round.png",
    "capture-1440p60-av1.json",
    "scoreboard-final.png",
    "callouts-dust.pdf",
    "clip-0412.mp4",
    // Keys, codes and the words of recovery phrases.
    "5E:7A:91:C2:4D:3F:08:B1",
    "A8:14:6D:F0:52:C7:9B:23",
    "71:08:BB:6E:20:91:4F:3A",
    "C4:1D:07:E2:9A:55:B0:6F",
    "5C:21:9F:D0:3B:77:A1:64",
    "9D:4E:02:AA:7C:15:E8:30",
    "E2:60:1B:C9:58:0D:F4:12",
    "5C:21: ...",
    "K7QMD-\u{b7}\u{b7}\u{b7}\u{b7}\u{b7}",
    "9WTRB-\u{b7}\u{b7}\u{b7}\u{b7}\u{b7}",
    "H3KXV-\u{b7}\u{b7}\u{b7}\u{b7}\u{b7}",
    "P2NFC-\u{b7}\u{b7}\u{b7}\u{b7}\u{b7}",
    "T8YLD-\u{b7}\u{b7}\u{b7}\u{b7}\u{b7}",
    "R6GZM-\u{b7}\u{b7}\u{b7}\u{b7}\u{b7}",
    "V4JQA-\u{b7}\u{b7}\u{b7}\u{b7}\u{b7}",
    "FRE0gYdOURcAw8sSU5EYeeJnvRpO",
    "4Fa7CXyM1aB2eUfPD6DyT27LMGiA",
    "FRE0gYdOURcAw8sSU5EYeeM3VXH8",
    "T2QKCXyM1aB2eUfPD6DyT27LMGiA",
    "amber",
    "copper",
    "ec",
    "echo",
    "gentle",
    "harbor",
    "island",
    "lunar",
    "marble",
    "meadow",
    "orbit",
    "velvet",
    "vessel",
    // Devices, programs and their windows, and what the system calls a key.
    "Microphone (fifine SC3)",
    "Microphone (Arctis Nova 7)",
    "Line In (Realtek Audio)",
    "Speakers (fifine SC3)",
    "Logitech C920 HD Pro",
    "OBS Virtual Camera",
    "Orbit Browser",
    "Photo board",
    "Skyline Arena",
    "Tern Editor",
    "parties, main.rs",
    "Relay Studio",
    "Preview",
    "Files",
    "Downloads",
    "Lumen Player",
    "Karaoke mix",
    "Firefox",
    "Spotify",
    "foobar2000",
    "YubiKey 5C NFC",
    "Passkey",
    "Windows Hello",
    "iCloud Keychain",
    // The links in what members wrote.
    "https://example.org/?id=1&host=https%3A%2F%2Fexample.org%2Fserver",
    "https://example.org/rules",
    "https://media.example.org/recordings/night-shift/evening/\
     capture-1440p60-av1-with-the-sound-of-the-room.mkv?token=0123456789abcdef0123456789abcdef&\
     start=01h12m44s&end=01h58m03s&title=The%20last%20round%20of%20the%20evening#comments",
    "https://example.org/a_(b)",
    "http://example.net:8080/maps?floor=2",
    "https://ru.example.org/wiki/\u{413}\u{43e}\u{43b}\u{43e}\u{441}",
    "https://example.org/sending",
    "https://example.org/failed",
    // What the design writes where the live window has words of its own,
    // which come through messages.
    "Default device",
    "Automatic (AV1)",
    "Same as source (2560 \u{d7} 1440)",
    "Match report",
    "Full-screen game, 2560 \u{d7} 1440",
    "protocol 2.0",
    "Idle, 12 min",
    "Speaking in General",
    "speaking in General",
    "Join code from tuxick",
    "claimed ownership",
    "join code from tuxick",
    "join code from IceTroll",
    "join code from Sara",
    "join code from ivan",
    "For Nadia, just now",
    "by Nadia, 2 hours ago",
    "by Oleg, 8 days ago",
    "by Sara, 3 Nov",
    "5 Nov",
    "Just now",
    "Yesterday 22:14",
    "Yesterday 03:41",
    "8 Nov 19:02",
    "6 Nov 23:30",
    "created a join code for role Member",
    "muted Maks in General",
    "joined with a join code from",
    "joined with a join code from Sara",
    "changed permissions of Moderator",
    "banned key",
    "after 10 failed logins",
    "renamed channel #links to #clips-and-links",
    "banned Rook, spam links in #general",
    "Nadia joined with your join code",
    "Could not reach night.example.org",
    "Added 11 Nov 2026",
    "Added 11 Nov 2026 on iPhone 17 Pro",
    "Added 2 Nov 2026",
    "last used today",
    "last used yesterday",
    "linked to 3 of 4 parties",
    "Needed once on this computer",
    "Signing in to Night Shift",
    "YubiKey 5C NFC is blinking",
    "Windows Hello is asking for your face, fingerprint or PIN",
    "1280 \u{d7} 720 (720p)",
    "15120 packets",
    "3 packets",
    "48211 packets",
];

/// Units, formats and names that are the same in every language: "1080p,
/// 60 fps, AV1".
const SAME_EVERYWHERE: &[&str] = &[
    "ms", "fps", "Mbps", "KB", "MB", "GB", "dB", "p", "AV1", "H.264", "H.265", "NVENC", "NVDEC",
    "IPv4", "Parties", "F3",
];

/// Whether `part` of a text needs no message: it is a sample, or has only
/// numbers with their units, single letters (of a key, or for a picture),
/// versions and the addresses of parties.
fn is_exempt(part: &str) -> bool {
    let part = part.trim_start_matches(',').trim();
    // The parties of a long list have a number after their names.
    let name = part.trim_end_matches(|letter: char| letter.is_ascii_digit() || letter == ' ');
    SAMPLES.contains(&part)
        || SAMPLES.contains(&name)
        || part.split(' ').all(|word| {
            let word = word.trim_end_matches(',');
            let unit = word.trim_start_matches(|letter: char| !letter.is_ascii_alphabetic());
            SAME_EVERYWHERE.contains(&word)
                || SAME_EVERYWHERE.contains(&unit)
                || word.chars().count() == 1
                || parties_update::parse_version(word).is_some()
                || word.ends_with(".example.org:7800")
                || !word.contains(|letter: char| letter.is_ascii_alphabetic())
        })
}

/// The facts of `text` that came through no message and need one.
fn loose(text: &str) -> Vec<String> {
    let outside = pseudo::outside(text);
    outside
        .split(" \u{b7} ")
        .filter(|fact| !is_exempt(fact))
        .map(str::to_owned)
        .collect()
}

#[test]
fn every_text_comes_through_a_message() {
    parties_l10n::set_language(Language::PSEUDO);
    let mut found: BTreeMap<String, String> = BTreeMap::new();
    // The screens with long names say the same between them.
    for screen in screens()
        .iter()
        .filter(|screen| !screen.long && wanted(&screen.name))
    {
        let (_, mut tree) = drawn(screen, (1920, 1080));
        let nodes = nodes(&tree);
        for (index, node) in nodes.iter().enumerate() {
            let place = || format!("{}{}", screen.name, owner(&nodes, index));
            let placeholder = node
                .id
                .as_deref()
                .filter(|_| node.tag == "TextInput")
                .and_then(|id| {
                    tree.get_element_by_id_mut(id)?
                        .as_text_input()?
                        .placeholder()
                });
            // What is typed into a field is the user's.
            let shown = node.text.clone().filter(|_| node.tag != "TextInput");
            for text in shown.into_iter().chain(placeholder) {
                for part in loose(&text) {
                    found.entry(part).or_insert_with(place);
                }
            }
        }
    }
    let report: Vec<String> = found
        .iter()
        .map(|(part, place)| format!("{part:?} at {place}"))
        .collect();
    assert!(
        report.is_empty(),
        "{} texts came through no message:\n{}",
        report.len(),
        report.join("\n")
    );
}

/// Where a longer text loses its end to an ellipsis, or its place gets too
/// narrow, and an English one does not: to give it room would change how
/// the English window looks. A place is the start of the id of the nearest
/// element that has one. A translation is checked here by eye, and the
/// comments of the messages say that they have little space.
const TIGHT: &[&str] = &[
    // The menu "Activities": one line under its title and one under each name,
    // beside a button.
    "activity-menu",
    "activity-row-",
    // The tiles of the room and the strip under a large picture, in the
    // smallest window: a name and two words beside it.
    "stage-stream-",
    "strip-person-",
    // The columns of numbers: a word and a value on a line of a fixed
    // width.
    "diagnostics-overlay-",
    "share-diagnostics-",
    "stream-diagnostics-",
    // One line of a bar or a column that has no second one.
    "ban-",
    // The two buttons that share the width of the left panel.
    "key-request-dismiss",
    "key-request-link",
    "leave-button",
    "sound-button",
    "new-code-expires",
    // Beside "Report", in halves: the card has no line more to give.
    "profile-card-mute",
    "reconnecting",
    "roles-list",
    "roles-unsaved",
    "room-header",
    "settings-identity",
    "video-codec-automatic",
    // The longest version there can be, of a feature: its line ends in an
    // ellipsis, and "Build" has the whole of it.
    "app-updates",
    "update-chip",
    "update-text",
];

fn is_tight(place: &str) -> bool {
    place
        .split_once('#')
        .is_some_and(|(_, id)| TIGHT.iter().any(|tight| id.starts_with(tight)))
}

/// What has no room at `size`, with the first screen it was seen in.
fn without_room(size: (u32, u32)) -> BTreeMap<String, String> {
    let mut wrong = BTreeMap::new();
    for screen in screens().iter().filter(|screen| wanted(&screen.name)) {
        let (_, tree) = drawn(screen, size);
        let nodes = nodes(&tree);
        let cut = cut_short(&tree, &nodes).into_iter().filter_map(|index| {
            let text = nodes[index].text.as_deref()?;
            let place = owner(&nodes, index);
            // The name of somebody ends where its row ends.
            let ours = text.contains([pseudo::MARKS.0, pseudo::MARKS.1]);
            (ours && !is_tight(&place)).then(|| format!("cut to an ellipsis{place}: {text:?}"))
        });
        let squeezed = audit(&tree, screen.long)
            .into_iter()
            .filter(|finding| !(finding.starts_with("text cut") && is_tight(finding)));
        for finding in cut.chain(squeezed) {
            wrong
                .entry(finding)
                .or_insert_with(|| format!("{} at {}x{}", screen.name, size.0, size.1));
        }
    }
    wrong
}

#[test]
fn every_screen_has_room_for_longer_texts() {
    parties_l10n::set_language(Language::PSEUDO);
    // The sizes one beside the other: together they take minutes.
    let mut wrong: BTreeMap<String, String> = BTreeMap::new();
    std::thread::scope(|scope| {
        let sizes = SIZES.map(|size| scope.spawn(move || without_room(size)));
        for found in sizes {
            for (finding, place) in found.join().expect("a size was audited") {
                wrong.entry(finding).or_insert(place);
            }
        }
    });
    let report: Vec<String> = wrong
        .iter()
        .map(|(finding, place)| format!("{finding}, first in {place}"))
        .collect();
    assert!(
        report.is_empty(),
        "{} texts have no room:\n{}",
        report.len(),
        report.join("\n")
    );
}

/// What the middle of a tile in the strip says, and its buttons, which are
/// there only under the pointer: where the words need the room the icons go,
/// and no word loses its end.
#[test]
fn the_middle_of_a_tile_in_the_strip_loses_its_icons_before_its_words() {
    parties_l10n::set_language(Language::PSEUDO);
    // The first of three streams is watched, here or in its own window, and
    // the third is on the canvas.
    let state = |apart: bool| {
        let mut state = fixtures::glass_strip(&Pictures::none(), 3, 1);
        let watched = &mut state.watching.streams;
        let mut third = watched[0].clone();
        (third.owner, third.source) = (UserId(3), StreamSource::Camera);
        watched[0].popped_out = apart;
        watched.push(third);
        state
    };
    for (tile, apart, buttons) in [
        ("strip-stream-2-screen", false, vec!["button"]),
        ("strip-stream-2-screen", true, vec!["button"]),
        ("strip-stream-4-screen", false, vec!["button", "add"]),
    ] {
        let mut shell = Harness::with(state(apart));
        let (x, y, width, height) = shell.bounds(tile);
        for pointed_at in [false, true] {
            if pointed_at {
                shell.move_to((x + width / 2.0, y + height * 0.9));
            }
            let nodes = nodes(&shell.tree);
            let on_tile = |index: &usize| is_in(&nodes, *index, tile);
            let cut = cut_short(&shell.tree, &nodes).into_iter().filter(on_tile);
            let cut: Vec<_> = cut.map(|index| &nodes[index].text).collect();
            assert!(cut.is_empty(), "{tile}, pointed at: {pointed_at}: {cut:?}");
        }
        for which in &buttons {
            let button = shell.bounds(&format!("{tile}-{which}"));
            let inside = button.0 >= x + 8.0 && button.0 + button.2 <= x + width - 8.0;
            assert!(inside, "{tile}-{which}: {button:?} in {x} and {width}");
        }
        // The two beside each other need more than there is.
        let nodes = nodes(&shell.tree);
        let icons = (0..nodes.len()).filter(|index| nodes[*index].tag == "Svg");
        let mut on_a_button = icons.filter(|index| {
            let mut of = buttons.iter().map(|which| format!("{tile}-{which}"));
            of.any(|button| is_in(&nodes, *index, &button))
        });
        let went = on_a_button.any(|index| nodes[index].dropped);
        assert_eq!(went, buttons.len() == 2, "{tile}");
    }
}
