//! A plugin that is added from a file, step by step: who may, what is asked and
//! shown at each step, and what is sent.

use std::path::PathBuf;
use std::sync::Arc;

use parties_core::{InstalledPlugin, PluginFile, PluginFileError};
use parties_proto::v2::{PluginAbilityKind, PluginState};

use super::super::super::super::effect::{AddingCall, AddingDone};
use super::super::super::super::limits::{MAX_FILE_NAME_SHOWN, PLUGIN_READING_SAID_AFTER};
use super::super::super::super::testing::plugins::ability;
use super::*;
use crate::model::{
    AddNumber, PluginNotAdded, PluginOffered, PluginOnItsWay, PluginStep, Press, Prompt,
};

pub(super) const NIGHT: SessionKey = SessionKey(1);
pub(super) const SKETCH: &str = "org.example.sketch";

pub(super) fn path() -> PathBuf {
    ["home", "private", "sketch.pplug"].iter().collect()
}

/// What was read: a new plugin, or an update from 1.0.0.
pub(super) fn sketch(is_update: bool) -> PluginFile {
    PluginFile {
        id: SKETCH.to_owned(),
        name: "Sketch".to_owned(),
        version: "1.1.0".to_owned(),
        publisher: "Harbour Works".to_owned(),
        abilities: vec![
            ability(PluginAbilityKind::VoicePlay, "voice-play", is_update),
            ability(PluginAbilityKind::ChatPost, "chat-post", false),
        ],
        installed: is_update.then(|| InstalledPlugin {
            version: "1.0.0".to_owned(),
            sha512: vec![1; 64],
            was_approved: true,
            approved: ["voice-play".to_owned()].into(),
        }),
        path: Some(path()),
        sha512: [7; 64],
        size: 900,
    }
}

impl Page {
    /// Takes the step that is asked for and not answered.
    pub(super) fn step(&mut self) -> (AddNumber, AddingCall) {
        let ask = self.change();
        assert_eq!(ask.session, NIGHT);
        match ask.call {
            PluginCall::Adding(number, call) => (number, call),
            other => panic!("no step of a file: {other:?}"),
        }
    }

    pub(super) fn answers(&mut self, number: AddNumber, done: AddingDone) {
        self.done(NIGHT, PluginDone::Adding(number, done));
    }

    /// Chooses [`path`], from the page.
    pub(super) fn chooses(&mut self) -> AddNumber {
        self.press(PluginCommand::AddFromFile);
        let (number, call) = self.step();
        assert_eq!(call, AddingCall::Choose);
        self.answers(number, AddingDone::Chosen(Some(path())));
        let (read, call) = self.step();
        assert_eq!((read, call), (number, AddingCall::Read(path())));
        number
    }

    /// Chooses a file, in which this is found.
    pub(super) fn reads(&mut self, file: PluginFile) -> AddNumber {
        let number = self.chooses();
        self.answers(number, AddingDone::Read(Ok(Arc::new(file))));
        number
    }

    /// The same, approved and on its way.
    pub(super) fn sends(&mut self, file: PluginFile) -> AddNumber {
        let number = self.reads(file);
        self.press(PluginCommand::ApproveFile(number));
        let (sent, call) = self.step();
        assert!(matches!(call, AddingCall::Send { .. }), "{call:?}");
        assert_eq!(sent, number);
        number
    }

    pub(super) fn on_its_way(&self) -> Option<PluginOnItsWay> {
        self.shown().on_its_way
    }

    pub(super) fn offered(&self) -> PluginOffered {
        match self.state().prompt {
            Some(Prompt::Plugin(PluginDialog::Add(offered))) => offered,
            other => panic!("no question: {other:?}"),
        }
    }

    pub(super) fn not_added(&self) -> PluginNotAdded {
        match self.state().prompt {
            Some(Prompt::Plugin(PluginDialog::NotAdded(failed))) => failed,
            other => panic!("nothing is said: {other:?}"),
        }
    }

    /// Whether anything of a file is held for the party.
    pub(super) fn holds(&self) -> bool {
        self.view.admin.plugins.adding.of(NIGHT).is_some()
    }
}

pub(super) const ADDED: AddingDone = AddingDone::Added {
    result: Ok(()),
    turned_on: Some(Ok(())),
};

fn reading(plugin: &ListedPlugin) -> ListedPlugin {
    let mut plugin = plugin.clone();
    plugin.info.state = PluginState::Checking as i32;
    plugin
}

#[test]
fn only_the_owner_adds_and_only_one_at_a_time() {
    let mut page = Page::open(with_plugins(false));
    page.lists(&two());
    assert!(!page.shown().is_owner);
    page.press(PluginCommand::AddFromFile);
    assert!(page.asked.is_empty() && !page.holds());

    let mut page = Page::with(&two());
    assert_eq!(page.shown().adds, Press::Acts);
    page.press(PluginCommand::AddFromFile);
    assert_eq!(page.shown().adds, Press::Waits);
    page.press(PluginCommand::AddFromFile);
    // One dialog, and nothing is said before a file was chosen.
    let (number, call) = page.step();
    assert_eq!(call, AddingCall::Choose);
    assert!(page.asked.is_empty());
    assert_eq!(page.on_its_way(), None);
    // The user closed it.
    page.answers(number, AddingDone::Chosen(None));
    assert_eq!(page.shown().adds, Press::Acts);
    assert!(page.asked.is_empty() && !page.holds());
    assert!(page.toasts().is_empty() && page.view.prompt.is_none());
}

#[test]
fn nothing_is_added_while_the_server_reads_its_plugins() {
    let [music, poker] = two();
    let mut page = Page::with(&[music.clone(), reading(&poker)]);
    assert_eq!(page.shown().adds, Press::Rests);
    page.press(PluginCommand::AddFromFile);
    assert!(!page.holds());
    // The page looks again by itself, and then it may.
    page.wait(10);
    page.lists(&[music, poker]);
    assert_eq!(page.shown().adds, Press::Acts);
}

#[test]
fn that_a_file_is_read_is_said_when_it_takes_long() {
    let mut page = Page::with(&two());
    let number = page.chooses();
    let after = i64::try_from(PLUGIN_READING_SAID_AFTER.as_millis()).unwrap();
    assert_eq!(after, 300);
    assert_eq!(page.view.next_expiry(), Some(NOW + after));
    page.now = NOW + after - 1;
    page.settle(Outcome::Tick);
    assert_eq!(page.on_its_way(), None);
    page.now += 1;
    page.settle(Outcome::Tick);
    let said = PluginOnItsWay {
        number,
        // The name of the file, and not where it is.
        name: "sketch.pplug".to_owned(),
        step: PluginStep::Reading,
    };
    assert_eq!(page.on_its_way(), Some(said));
    assert!(PluginStep::Reading.stops());
    // It is said once, and nothing wakes the window for it again.
    assert!(page.view.next_expiry().is_none_or(|at| at > page.now));
    page.answers(number, AddingDone::Read(Ok(Arc::new(sketch(false)))));
    assert_eq!(page.on_its_way(), None);
}

#[test]
fn the_question_says_what_the_plugin_is_and_may_do() {
    let mut page = Page::with(&two());
    page.reads(sketch(false));
    let offered = page.offered();
    assert!(!offered.is_update && offered.approves);
    assert_eq!(
        PluginDialog::Add(offered.clone()).title(),
        msg::plugins_add_title("Sketch")
    );
    assert_eq!(
        offered.about,
        msg::plugins_add_text("1.1.0", "Harbour Works")
    );
    let may: Vec<_> = (offered.abilities.iter())
        .map(|one| (one.what.as_str(), one.is_new))
        .collect();
    let (play, write) = (msg::plugins_may_play(), msg::plugins_may_write());
    assert_eq!(may, [(play, false), (write, false)]);
    // Nothing was sent.
    assert!(page.asked.is_empty());

    let mut page = Page::with(&two());
    page.reads(sketch(true));
    let offered = page.offered();
    assert!(offered.is_update);
    assert_eq!(
        PluginDialog::Add(offered.clone()).title(),
        msg::plugins_update_title("Sketch")
    );
    let about = msg::plugins_update_text_file("1.1.0", "1.0.0", "Harbour Works");
    assert_eq!(offered.about, about);
    let new: Vec<_> = offered.abilities.iter().map(|one| one.is_new).collect();
    assert_eq!(new, [false, true]);
}

/// Somebody added it and nobody approved it: the question is that of a new one,
/// and it is turned on.
#[test]
fn a_plugin_nobody_approved_is_a_new_one() {
    let mut page = Page::with(&two());
    let number = page.reads(PluginFile {
        installed: Some(InstalledPlugin {
            was_approved: false,
            ..sketch(true).installed.expect("there is one")
        }),
        ..sketch(false)
    });
    let offered = page.offered();
    assert!(!offered.is_update);
    assert_eq!(
        offered.about,
        msg::plugins_add_text("1.1.0", "Harbour Works")
    );
    page.press(PluginCommand::ApproveFile(number));
    let (_, call) = page.step();
    assert!(matches!(call, AddingCall::Send { turns_on: true, .. }));
}

/// The very file that was read goes, with its hash, and no other.
#[test]
fn what_was_shown_is_what_is_sent() {
    for is_update in [false, true] {
        let mut page = Page::with(&two());
        let number = page.reads(sketch(is_update));
        // Enter does not approve: the button says which file it is for.
        page.go(Command::AcceptPrompt);
        assert!(page.asked.is_empty());
        assert_eq!(page.offered().number, number);
        page.press(PluginCommand::ApproveFile(number));
        let send = AddingCall::Send {
            file: Arc::new(sketch(is_update)),
            // An update stays as it is, on or off.
            turns_on: !is_update,
        };
        assert_eq!(page.step(), (number, send));
        assert_eq!(page.view.prompt, None);
        // A second press of the same button finds nothing.
        page.press(PluginCommand::ApproveFile(number));
        assert!(page.asked.is_empty());
    }
}

#[test]
fn a_press_for_another_file_does_nothing() {
    let mut page = Page::with(&two());
    let first = page.reads(sketch(false));
    page.go(Command::CancelPrompt);
    let second = page.reads(sketch(true));
    assert_ne!(first, second);
    for late in [
        PluginCommand::ApproveFile(first),
        PluginCommand::StopAdding(first),
        PluginCommand::AddAgain(first),
        PluginCommand::ChooseAnotherFile(first),
    ] {
        page.press(late.clone());
        assert!(page.asked.is_empty(), "{late:?}");
        assert_eq!(page.offered().number, second, "{late:?}");
    }
    page.answers(first, AddingDone::Arrived);
    page.answers(first, ADDED);
    assert_eq!(page.offered().number, second);
}

#[test]
fn cancel_sends_nothing_and_forgets_the_file() {
    let mut page = Page::with(&two());
    let number = page.reads(sketch(false));
    page.go(Command::CancelPrompt);
    assert!(page.asked.is_empty() && !page.holds());
    assert_eq!(page.view.prompt, None);
    page.press(PluginCommand::ApproveFile(number));
    assert!(page.asked.is_empty());
    assert_eq!(page.shown().adds, Press::Acts);
}

/// A capability this version has no words for: nobody can approve it.
#[test]
fn what_is_not_known_is_not_approved() {
    let mut file = sketch(false);
    file.abilities
        .push(ability(PluginAbilityKind::Unspecified, "read-minds", false));
    let mut page = Page::with(&two());
    let number = page.reads(file);
    let offered = page.offered();
    assert!(!offered.approves);
    assert_eq!(
        offered.abilities.last().expect("it is named").what,
        "read-minds"
    );
    page.press(PluginCommand::ApproveFile(number));
    assert!(page.asked.is_empty());
    assert_eq!(page.offered().number, number);
}

#[test]
fn the_steps_are_said_as_they_come() {
    let mut page = Page::with(&two());
    let number = page.sends(sketch(false));
    let step = |page: &Page| {
        let said = page.on_its_way().expect("it is on its way");
        assert_eq!((said.number, &said.name[..]), (number, "Sketch"));
        said.step
    };
    assert_eq!(step(&page), PluginStep::Sending(0));
    page.answers(number, AddingDone::Sent(40));
    assert_eq!(step(&page), PluginStep::Sending(40));
    assert_eq!(step(&page).text(), "Sending, 40%");
    assert_eq!(step(&page).begins(), "Sending");
    assert_eq!(step(&page).line(), Some(40));
    page.answers(number, AddingDone::Arrived);
    assert_eq!(step(&page), PluginStep::Checking);
    assert_eq!(step(&page).line(), Some(100));
    assert!(!step(&page).stops());
    // It is not stopped any more, and another one not begun.
    page.press(PluginCommand::StopAdding(number));
    page.press(PluginCommand::AddFromFile);
    assert_eq!(step(&page), PluginStep::Checking);
    assert_eq!(page.shown().adds, Press::Waits);
    assert!(page.asked.is_empty());
}

#[test]
fn stop_ends_the_reading_and_the_sending() {
    let mut page = Page::with(&two());
    let number = page.chooses();
    page.press(PluginCommand::StopAdding(number));
    assert!(!page.holds());
    page.answers(number, AddingDone::Read(Ok(Arc::new(sketch(false)))));
    assert_eq!(page.view.prompt, None);

    let mut page = Page::with(&two());
    let number = page.sends(sketch(false));
    page.answers(number, AddingDone::Sent(40));
    page.press(PluginCommand::StopAdding(number));
    assert!(!page.holds());
    assert_eq!(page.on_its_way(), None);
    assert_eq!(page.shown().adds, Press::Acts);
    assert!(page.toasts().is_empty());
    // The party may have had all of it in that moment: the list says.
    page.lists(&two());
    page.answers(number, ADDED);
    assert!(page.asked.is_empty());
}

/// The name of a file and the texts in it are of whoever made them.
#[test]
fn a_hostile_file_says_no_more_than_a_name() {
    let said = |name: &str| {
        let mut page = Page::with(&two());
        page.press(PluginCommand::AddFromFile);
        let (number, _) = page.step();
        let path = PathBuf::from("private").join(name);
        page.answers(number, AddingDone::Chosen(Some(path)));
        let gone = PluginFileError::Io(std::io::ErrorKind::NotFound);
        page.step();
        page.answers(number, AddingDone::Read(Err(gone)));
        page.not_added().text
    };
    // What turns the text around it is not there any more.
    let turned = said("cod\u{202e}gulpp.exe");
    assert!(!turned.contains('\u{202e}'), "{turned:?}");
    assert!(turned.contains("gulpp.exe"), "{turned:?}");
    assert!(!said("a.pplug").contains("private"));
    assert_eq!(
        said("\u{200b}\u{202e}"),
        msg::plugins_file_unreadable(msg::plugins_file_unnamed())
    );
    let long = said(&format!("{}.pplug", "w".repeat(200)));
    let spare = msg::plugins_file_unreadable("").chars().count();
    assert!(
        long.chars().count() <= spare + MAX_FILE_NAME_SHOWN + 4,
        "{long}"
    );
    assert!(long.contains('\u{2026}') && long.contains(".pplug"));

    let mut page = Page::with(&two());
    page.reads(PluginFile {
        name: "Po\u{202e}ker\nfree".to_owned(),
        publisher: "Par\u{2066}ties".to_owned(),
        ..sketch(false)
    });
    let offered = page.offered();
    for text in [&offered.name, &offered.about] {
        assert!(!text.contains(['\u{202e}', '\u{2066}', '\n']), "{text:?}");
    }
    assert_eq!(offered.abilities[1].what, msg::plugins_may_write());
}
