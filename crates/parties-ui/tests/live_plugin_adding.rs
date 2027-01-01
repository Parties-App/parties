//! Adding a plugin from a file and updating one, from the page of the owner to
//! the real server and back. The dialog of the system is a list of answers.

#![cfg(feature = "live")]

mod live_support;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use live_support::plugins::{
    MUSIC, chosen, install, listed, open_the_page, owner_by, page, press, stands,
};
use live_support::real::{RealServer, TempDir};
use live_support::relay::through;
use live_support::{Live, soon, video::failures};
use parties_core::SessionHandle;
use parties_identity::JoinLink;
use parties_testkit::TestPlugin;
use parties_testkit::relay::{ImpairedRelay, LinkImpairment};
use parties_ui::Command;
use parties_ui::commands::PluginCommand;
use parties_ui::live::{FileRequest, LiveOptions};
use parties_ui::model::{
    AddNext, PluginDialog, PluginNotAdded, PluginOffered, PluginStep, Press, Prompt, ShellState,
};

/// A minute and more for [`heavy`]: it is on its way for as long as a test
/// looks at it, however fast the machine is.
const SLOW: LinkImpairment = LinkImpairment {
    rate_bps: 1_000_000.0,
    queue_bytes: 64 * 1024,
    ..LinkImpairment::NONE
};

fn quiet(version: &str) -> TestPlugin {
    TestPlugin::new(MUSIC, version)
        .asking("chat-post = true")
        .with_texts("name = Music\nsummary = Plays.\nlabel = A setting\n")
}

/// Eight megabytes, which a package makes no smaller.
fn heavy() -> TestPlugin {
    quiet("1.0.0").with_picture("noise.png", 8 << 20, 1)
}

/// The files of the user, and the dialog that asks for one.
struct Files {
    dir: TempDir,
    /// What the dialog answers, in order; without an answer the user closed it.
    answers: Arc<Mutex<VecDeque<PathBuf>>>,
}

impl Files {
    fn new(name: &str) -> Self {
        Self {
            dir: TempDir::new(name),
            answers: Arc::default(),
        }
    }

    fn options(&self) -> LiveOptions {
        let answers = Arc::clone(&self.answers);
        LiveOptions {
            files: Some(Arc::new(move |request: &FileRequest, _: &dyn Fn()| {
                assert_eq!(*request, FileRequest::Plugin);
                Ok(answers.lock().unwrap().pop_front().into_iter().collect())
            })),
            ..LiveOptions::default()
        }
    }

    fn write(&self, name: &str, contents: &[u8]) -> PathBuf {
        let path = self.dir.file(name);
        std::fs::write(&path, contents).expect("written");
        path
    }

    /// The next file the user chooses.
    fn choose(&self, name: &str, contents: &[u8]) {
        let path = self.write(name, contents);
        self.answers.lock().unwrap().push_back(path);
    }
}

fn link(server: &RealServer) -> JoinLink {
    server.code_with(server.claim.clone())
}

/// A code for another window of somebody who is in the party already.
async fn again(server: &RealServer, session: &SessionHandle) -> JoinLink {
    let code = session.request(parties_proto::v2::CreateJoinCode::default());
    let code = soon(code).await.expect("a join code").code;
    let code = JoinLink::parse_code(&code).expect("a whole code");
    server.code_with(code.join_code().cloned())
}

fn through_a_relay(server: &RealServer, seed: u64) -> (ImpairedRelay, JoinLink) {
    let relay = ImpairedRelay::start(server.address, seed).expect("a relay");
    let link = through(&link(server), &relay);
    (relay, JoinLink::parse(&link).expect("a link"))
}

fn offered(state: &ShellState) -> Option<&PluginOffered> {
    match &state.prompt {
        Some(Prompt::Plugin(PluginDialog::Add(offered))) => Some(offered),
        _ => None,
    }
}

fn not_added(state: &ShellState) -> Option<&PluginNotAdded> {
    match &state.prompt {
        Some(Prompt::Plugin(PluginDialog::NotAdded(failed))) => Some(failed),
        _ => None,
    }
}

/// Presses the button, and waits for the question.
async fn add(live: &Live) -> PluginOffered {
    press(live, PluginCommand::AddFromFile);
    asked(live).await
}

async fn asked(live: &Live) -> PluginOffered {
    let state = live.until("the question", |state| offered(state).is_some());
    offered(&state.await).expect("it is there").clone()
}

fn approve(live: &Live, offered: &PluginOffered) {
    press(live, PluginCommand::ApproveFile(offered.number));
}

/// The dialog that says why not.
async fn refusal(live: &Live) -> PluginNotAdded {
    let state = live.until("why not", |state| not_added(state).is_some());
    not_added(&state.await).expect("it is there").clone()
}

/// So much of the file is under way that some of it went.
async fn is_sending(live: &Live) -> ShellState {
    live.until("a percent of it", |state| {
        let step = page(state).on_its_way.as_ref().map(|adding| adding.step);
        matches!(step, Some(PluginStep::Sending(1..)))
    })
    .await
}

/// Added, and nothing is on its way any more.
async fn is_there(live: &Live, version: &str, on: bool) -> ShellState {
    live.until("the plugin", |state| {
        let page = page(state);
        let is_it = (page.chosen.as_ref())
            .is_some_and(|one| one.id == MUSIC && one.version.contains(version));
        is_it && page.on_its_way.is_none() && page.adds == Press::Acts && stands(state, on)
    })
    .await
}

async fn turns_off(live: &Live) {
    let plugin = MUSIC.to_owned();
    press(live, PluginCommand::Turn { plugin, on: false });
    live.until("that it is off", |state| stands(state, false))
        .await;
}

async fn has(session: &SessionHandle) -> Vec<(String, bool)> {
    let all = listed(session).await.into_iter();
    all.map(|one| (one.info.version, one.info.enabled))
        .collect()
}

/// Nothing goes to the party before "Approve". A new plugin is turned on and
/// chosen; an update is chosen and stays as it is, on or off.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_is_added_and_updated_from_a_file() {
    let server = RealServer::start(171);
    let files = Files::new("adding-171");
    let (mila, session) = owner_by(&link(&server), 172, files.options()).await;
    open_the_page(&mila, 0).await;

    // The user closes the dialog of the system.
    press(&mila, PluginCommand::AddFromFile);
    mila.until("that it can be pressed again", |state| {
        page(state).adds == Press::Acts
    })
    .await;

    files.choose("music.pplug", &quiet("1.0.0").pack());
    let first = add(&mila).await;
    assert_eq!((&first.name[..], first.is_update), ("Music", false));
    assert!(has(&session).await.is_empty());
    approve(&mila, &first);
    let state = is_there(&mila, "1.0.0", true).await;
    assert_eq!(failures(&state), [""; 0]);
    assert_eq!(has(&session).await, [("1.0.0".to_owned(), true)]);

    let more = quiet("1.1.0").asking("chat-post = true\nvoice-play = true");
    files.choose("music-2.pplug", &more.pack());
    let second = add(&mila).await;
    assert!(second.is_update);
    let new: Vec<_> = second.abilities.iter().map(|one| one.is_new).collect();
    assert_eq!(new, [true, false]);
    approve(&mila, &second);
    is_there(&mila, "1.1.0", true).await;
    assert_eq!(has(&session).await, [("1.1.0".to_owned(), true)]);

    turns_off(&mila).await;
    files.choose("music-3.pplug", &quiet("1.2.0").pack());
    let third = add(&mila).await;
    approve(&mila, &third);
    let state = is_there(&mila, "1.2.0", false).await;
    assert_eq!(failures(&state), [""; 0]);
    assert_eq!(has(&session).await, [("1.2.0".to_owned(), false)]);
    mila.core.stop().await;
    server.shutdown().await;
}

/// Stopped while it is sent, the party has nothing of it, and nothing of it is
/// in the way of another window of the same owner, which is told so meanwhile.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_windows_add_at_once_and_one_stops() {
    let server = RealServer::start(173);
    let (relay, slowly) = through_a_relay(&server, 1);
    let (here, there) = (Files::new("adding-173"), Files::new("adding-174"));
    let (mila, session) = owner_by(&slowly, 174, here.options()).await;
    let (other, _) = owner_by(&again(&server, &session).await, 174, there.options()).await;
    for window in [&mila, &other] {
        open_the_page(window, 0).await;
    }

    here.choose("heavy.pplug", &heavy().pack());
    let first = add(&mila).await;
    relay.set_uplink(SLOW);
    approve(&mila, &first);
    is_sending(&mila).await;
    there.choose("music.pplug", &quiet("1.0.0").pack());
    let second = add(&other).await;
    approve(&other, &second);
    let said = refusal(&other).await;
    assert!(said.text.starts_with("Somebody else is adding"), "{said:?}");
    assert_eq!(said.next, AddNext::Again(Press::Acts));
    // The first goes on.
    let state = mila.model.snapshot();
    assert!(page(&state).on_its_way.is_some());

    press(&mila, PluginCommand::StopAdding(first.number));
    let state = mila.until("that nothing is on its way", |state| {
        page(state).on_its_way.is_none() && page(state).adds == Press::Acts
    });
    assert_eq!(failures(&state.await), [""; 0]);
    // It would be a minute before this could be sent if the first still were.
    press(&other, PluginCommand::AddAgain(said.number));
    is_there(&other, "1.0.0", true).await;
    relay.clear();
    // The window that stopped sees what the other one added.
    mila.until("the plugin of the other window", |state| {
        page(state).rows.len() == 1 && stands(state, true)
    })
    .await;
    assert_eq!(has(&session).await, [("1.0.0".to_owned(), true)]);
    mila.core.stop().await;
    other.core.stop().await;
    server.shutdown().await;
}

/// The other window of the same owner is told that one is on its way, and tries
/// again once the plugin is there and off. What was approved was a new plugin:
/// nothing is sent, and the question is now that of an update.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_was_added_meanwhile_is_not_replaced_without_a_question() {
    let server = RealServer::start(183);
    let (relay, slowly) = through_a_relay(&server, 3);
    let (here, there) = (Files::new("adding-183"), Files::new("adding-184"));
    let (mila, session) = owner_by(&slowly, 184, here.options()).await;
    let (other, _) = owner_by(&again(&server, &session).await, 184, there.options()).await;
    for window in [&mila, &other] {
        open_the_page(window, 0).await;
    }
    here.choose("heavy.pplug", &heavy().pack());
    let first = add(&mila).await;
    relay.set_uplink(SLOW);
    approve(&mila, &first);
    is_sending(&mila).await;
    there.choose("music.pplug", &quiet("0.9.0").pack());
    let second = add(&other).await;
    assert!(!second.is_update);
    approve(&other, &second);
    let said = refusal(&other).await;
    assert!(said.text.starts_with("Somebody else is adding"), "{said:?}");

    relay.clear();
    is_there(&mila, "1.0.0", true).await;
    turns_off(&mila).await;
    press(&other, PluginCommand::AddAgain(said.number));
    let third = asked(&other).await;
    assert!(third.is_update);
    assert!(third.about.contains("1.0.0"), "{}", third.about);
    assert_eq!(has(&session).await, [("1.0.0".to_owned(), false)]);
    approve(&other, &third);
    is_there(&other, "0.9.0", false).await;
    assert_eq!(has(&session).await, [("0.9.0".to_owned(), false)]);
    mila.core.stop().await;
    other.core.stop().await;
    server.shutdown().await;
}

/// The same while the question is open: the page may not have looked since.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_was_added_while_the_question_was_open_is_asked_about() {
    let server = RealServer::start(185);
    let files = Files::new("adding-185");
    let (mila, session) = owner_by(&link(&server), 186, files.options()).await;
    open_the_page(&mila, 0).await;
    files.choose("music.pplug", &quiet("1.1.0").pack());
    let first = add(&mila).await;
    assert!(!first.is_update);
    install(&session, &quiet("1.0.0")).await;
    let approval = listed(&session).await[0].approval();
    soon(session.request(approval)).await.expect("approved");

    approve(&mila, &first);
    let state = mila.until("another question", |state| {
        offered(state).is_some_and(|offered| offered.number != first.number)
    });
    let second = offered(&state.await).expect("it is there").clone();
    assert!(second.is_update);
    assert_eq!(has(&session).await, [("1.0.0".to_owned(), false)]);
    approve(&mila, &second);
    is_there(&mila, "1.1.0", false).await;
    assert_eq!(has(&session).await, [("1.1.0".to_owned(), false)]);
    mila.core.stop().await;
    server.shutdown().await;
}

/// The dialog of the shell breaks: it is as if the user had closed it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn after_a_dialog_that_broke_another_one_is_opened() {
    let server = RealServer::start(187);
    let files = Files::new("adding-187");
    let path = files.write("music.pplug", &quiet("1.0.0").pack());
    let is_broken = AtomicBool::new(true);
    let options = LiveOptions {
        files: Some(Arc::new(move |_: &FileRequest, _: &dyn Fn()| {
            assert!(
                !is_broken.swap(false, Ordering::SeqCst),
                "the dialog of this test breaks"
            );
            Ok(vec![path.clone()])
        })),
        ..LiveOptions::default()
    };
    let (mila, session) = owner_by(&link(&server), 188, options).await;
    open_the_page(&mila, 0).await;
    press(&mila, PluginCommand::AddFromFile);
    let state = mila.until("that it can be pressed again", |state| {
        page(state).adds == Press::Acts
    });
    assert_eq!(state.await.prompt, None);
    let first = add(&mila).await;
    approve(&mila, &first);
    is_there(&mila, "1.0.0", true).await;
    assert_eq!(has(&session).await, [("1.0.0".to_owned(), true)]);
    mila.core.stop().await;
    server.shutdown().await;
}

/// What is no plugin is said here, and another file is chosen from there. A
/// file that became another one is not sent.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_file_that_is_refused_says_why_and_another_is_chosen() {
    let server = RealServer::start(175);
    let files = Files::new("adding-175");
    let (mila, session) = owner_by(&link(&server), 176, files.options()).await;
    open_the_page(&mila, 0).await;
    files.choose("notes.txt", b"a list of songs");
    press(&mila, PluginCommand::AddFromFile);
    let said = refusal(&mila).await;
    assert_eq!(said.title, "This file cannot be added");
    assert!(
        said.text.starts_with("notes.txt is not a plugin."),
        "{said:?}"
    );

    files.choose("music.pplug", &quiet("1.0.0").pack());
    press(&mila, PluginCommand::ChooseAnotherFile(said.number));
    let first = asked(&mila).await;
    files.write(
        "music.pplug",
        &quiet("1.0.0").asking("chat-read = true").pack(),
    );
    approve(&mila, &first);
    let said = refusal(&mila).await;
    assert_eq!(said.title, "Music was not added");
    assert!(
        said.text.starts_with("The file is not the one you saw"),
        "{said:?}"
    );
    assert!(has(&session).await.is_empty());
    mila.core.stop().await;
    server.shutdown().await;
}

/// The server goes while the file is sent. The button is at rest until it is
/// back, and sends the same file then.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn after_a_lost_connection_the_same_file_is_sent_again() {
    let server = RealServer::start(177);
    let (relay, slowly) = through_a_relay(&server, 2);
    let files = Files::new("adding-177");
    let (mila, session) = owner_by(&slowly, 178, files.options()).await;
    open_the_page(&mila, 0).await;
    files.choose("heavy.pplug", &heavy().pack());
    let first = add(&mila).await;
    relay.set_uplink(SLOW);
    approve(&mila, &first);
    is_sending(&mila).await;

    let server = server.restart_having(177, |_| relay.clear()).await;
    let said = refusal(&mila).await;
    assert_eq!(said.title, "Music may not have arrived");
    let back = mila.until("that the party is back", |state| {
        not_added(state).is_some_and(|said| said.next == AddNext::Again(Press::Acts))
    });
    let number = not_added(&back.await).expect("it stays").number;
    press(&mila, PluginCommand::AddAgain(number));
    is_there(&mila, "1.0.0", true).await;
    assert_eq!(has(&session).await, [("1.0.0".to_owned(), true)]);
    mila.core.stop().await;
    server.shutdown().await;
}

/// All of it arrived and was approved, and only the answer was lost: another
/// window does here what the server had done. "Try again" comes to the same end
/// without sending it or asking once more.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_arrived_before_the_connection_was_lost_is_only_turned_on() {
    let server = RealServer::start(189);
    let files = Files::new("adding-189");
    let (relay, slowly) = through_a_relay(&server, 4);
    let (mila, session) = owner_by(&slowly, 190, files.options()).await;
    open_the_page(&mila, 0).await;
    files.choose("heavy.pplug", &heavy().pack());
    let first = add(&mila).await;
    relay.set_uplink(SLOW);
    approve(&mila, &first);
    is_sending(&mila).await;
    let server = server.restart_having(189, |_| relay.clear()).await;
    let back = mila.until("that the party is back", |state| {
        not_added(state).is_some_and(|said| said.next == AddNext::Again(Press::Acts))
    });
    let number = not_added(&back.await).expect("it stays").number;
    install(&session, &heavy()).await;
    let approval = listed(&session).await[0].approval();
    soon(session.request(approval)).await.expect("approved");
    assert_eq!(has(&session).await, [("1.0.0".to_owned(), false)]);

    // If it were sent, it would be on its way for a minute.
    relay.set_uplink(SLOW);
    press(&mila, PluginCommand::AddAgain(number));
    let state = mila.until("that it is on", |state| {
        assert!(offered(state).is_none(), "nobody is asked once more");
        stands(state, true)
    });
    assert!(failures(&state.await).is_empty());
    assert_eq!(has(&session).await, [("1.0.0".to_owned(), true)]);
    mila.core.stop().await;
    server.shutdown().await;
}

/// The dialog of the system stays open for as long as the user likes: nothing
/// else waits for it. What comes of it while the settings are closed is said in
/// a notice, which the window brings by itself.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_window_does_not_wait_for_the_dialog_of_the_system() {
    let server = RealServer::start(179);
    let files = Files::new("adding-179");
    let (answer, answers) = std::sync::mpsc::channel::<PathBuf>();
    let answers = Mutex::new(answers);
    let options = LiveOptions {
        files: Some(Arc::new(move |_: &FileRequest, _: &dyn Fn()| {
            Ok(answers.lock().unwrap().recv().into_iter().collect())
        })),
        ..LiveOptions::default()
    };
    let (mila, _) = owner_by(&link(&server), 180, options).await;
    open_the_page(&mila, 0).await;
    press(&mila, PluginCommand::AddFromFile);
    mila.until("the dialog", |state| page(state).adds == Press::Waits)
        .await;
    mila.settled().await;
    mila.dispatch(Command::ClosePartySettings);
    answer
        .send(files.write("notes.txt", b"a list of songs"))
        .expect("the dialog is open");
    let state = mila
        .until("a notice", |state| !failures(state).is_empty())
        .await;
    let said = failures(&state);
    assert_eq!(said.len(), 1);
    assert!(said[0].starts_with("Could not add notes.txt. notes.txt is not a plugin."));
    assert_eq!(state.prompt, None);

    // Nor does the end of the window.
    open_the_page(&mila, 0).await;
    press(&mila, PluginCommand::AddFromFile);
    mila.until("the dialog", |state| page(state).adds == Press::Waits)
        .await;
    soon(mila.core.stop()).await;
    drop(answer);
    server.shutdown().await;
}

/// It is sent, approved and turned on while nobody looks, and is on show when
/// somebody does.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn it_arrives_while_the_settings_are_closed() {
    let server = RealServer::start(181);
    let files = Files::new("adding-181");
    let (mila, session) = owner_by(&link(&server), 182, files.options()).await;
    open_the_page(&mila, 0).await;
    files.choose("music.pplug", &quiet("1.0.0").pack());
    let first = add(&mila).await;
    approve(&mila, &first);
    mila.dispatch(Command::ClosePartySettings);
    soon(async {
        while has(&session).await != [("1.0.0".to_owned(), true)] {
            tokio::time::sleep(live_support::POLL).await;
        }
    })
    .await;
    let state = open_the_page(&mila, 1).await;
    assert_eq!(chosen(&state).id, MUSIC);
    let state = is_there(&mila, "1.0.0", true).await;
    assert_eq!(failures(&state), [""; 0]);
    mila.core.stop().await;
    server.shutdown().await;
}
