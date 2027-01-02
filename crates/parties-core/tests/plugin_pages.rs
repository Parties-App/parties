//! Pages of a plugin that run in the client
//! (`docs/architecture/21-plugins.md` section 5.6): two members play with each
//! other, and what becomes of a page whatever happens to the plugin, the
//! activity, the member or the server.

#[path = "support/playing.rs"]
mod playing;
#[path = "support/running.rs"]
mod running;
mod support;

use core::time::Duration;

use parties_core::plugin_page::drawing::{Action, Picture};
use parties_core::{
    Acted, DisconnectReason, EngineConfig, PageCodeName, PluginPageEnd, PluginPageState,
    RemovalKind, RunPage, RunPageError, ServerRef, SessionState,
};
use parties_perm::Permissions;
use parties_proto::limits::MAX_OPEN_PAGES;
use parties_proto::v2;
use parties_testkit::LinkImpairment;
use playing::{enable, sign_in, starts, that_obeys};
use running::*;
use support::{Client, config, soon, wait_for};

/// What one does is seen by the other, with pictures of the package and of the
/// plugin, members and sounds.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_members_play_on_the_page_of_one_activity() {
    let party = Party::new(120).await;
    let mut owner = Drawer::new(&party.owner, party.activity);
    let mut member = Drawer::new(&party.member, party.activity);
    for page in [&mut owner, &mut member] {
        page.is_open().await;
        assert_eq!(page.presses("nothing"), Acted::Told);
    }
    let name = |of: &parties_core::SessionHandle| {
        parties_core::SessionState::member_name(&of.state().me).to_owned()
    };
    member
        .shows(&format!("Hello {}", name(&party.member)))
        .await;
    assert!(
        owner
            .texts()
            .contains(&&*format!("Hello {}", name(&party.owner)))
    );

    let ids = [&party.owner, &party.member].map(|one| one.state().user_id);
    let table = format!(
        "draw table packed:ace.png given:card member:{} link:https://example.org button:go",
        ids[0]
    );
    party.tells(party.activity, &table).await;
    let is_there = |page: &Drawer| page.drawn.nodes().len() == 7;
    for page in [&mut owner, &mut member] {
        page.until("the table", is_there).await;
        page.until("the members", |page| page.members > 0).await;
        let packed = page.page.picture(&Picture::Packed("ace.png".to_owned()));
        assert!(
            packed
                .expect("it is of the package")
                .starts_with(b"\x89PNG")
        );
        let members = page.page.members();
        assert_eq!(members.len(), 1);
        assert_eq!(
            (members[0].user_id, &members[0].name),
            (ids[0], &name(&party.owner))
        );
        assert_eq!(members[0].picture, None);
        // Nobody opens anything, and the plugin does not hear of it.
        let Acted::Open(link) = page.presses("link:https://example.org") else {
            panic!("a link is a wish");
        };
        assert_eq!(link.url, "https://example.org");
    }

    // A picture the plugin gives now, another in its place, and none.
    let card = Picture::Given("card".to_owned());
    for len in [Some(100_000), Some(5_000), None] {
        let order = match len {
            Some(len) => format!("party picture {} card 64 {len}", party.activity),
            None => format!("party no-picture {} card", party.activity),
        };
        for page in [&mut owner, &mut member] {
            page.pictures.clear();
        }
        party.orders(&order).await;
        for page in [&mut owner, &mut member] {
            // It can be had before the news of it is taken.
            let is_told = |page: &Drawer| page.pictures.contains(&"card".to_owned());
            let has = |page: &Drawer| page.page.picture(&card).map(|file| file.len()) == len;
            page.until("the picture", |page| has(page) && is_told(page))
                .await;
        }
    }

    // One presses, both see it.
    assert_eq!(member.presses("button:go"), Acted::Told);
    let seen = format!("{} pressed button:go", ids[1]);
    owner.shows(&seen).await;
    member.shows(&seen).await;

    party.tells(party.activity, "cue 1 deal.wav").await;
    member
        .until("a sound", |page| !page.sounds.is_empty())
        .await;
    let heard = member.sounds.remove(0);
    assert_eq!(
        (&heard.name[..], heard.sound.samples()),
        ("deal.wav", &[0.0][..])
    );
    assert!(heard.is_wanted());
    // A page is told that nobody sees it, and makes one sound in ten seconds.
    member.page.set_context(unseen()).expect("a language");
    party.tells(party.activity, "show").await;
    member
        .until("that it is not seen", |page| {
            page.texts()
                .iter()
                .any(|text| text.contains("context:unseen"))
        })
        .await;
    for _ in 0..3 {
        party.tells(party.activity, "cue 1 deal.wav").await;
    }
    party.tells(party.activity, "answer that was all").await;
    member.shows("that was all").await;
    assert_eq!(member.sounds.len(), 1);
    owner
        .until("its sounds", |page| page.sounds.len() == 4)
        .await;

    // Another name is another member, for the page as well.
    let user_id = ids[0];
    let nickname = "Countess".to_owned();
    let rename = v2::SetNickname { user_id, nickname };
    soon(party.owner.request(rename)).await.expect("renamed");
    member
        .until("the name", |page| page.page.members()[0].name == "Countess")
        .await;
    party.server.shutdown().await;
}

/// The place and the language reach the page, and a language that is none does
/// not.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_hears_of_another_place() {
    let party = Party::new(124).await;
    let mut wrong = wanted(party.activity);
    wrong.context.language = "no language".to_owned();
    let refused = party.member.run_page(wrong.clone());
    assert_eq!(refused.unwrap_err(), RunPageError::Language);

    let mut page = Drawer::opens(&party.member, party.activity).await;
    let refused = page.page.set_context(wrong.context);
    assert_eq!(refused, Err(RunPageError::Language));
    let mut other = context();
    other.place.width = 300.0;
    page.page.set_context(other).expect("a context");
    // It hears of the one it began with, and of this.
    party.tells(party.activity, "show").await;
    page.shows("context context").await;
    party.server.shutdown().await;
}

/// The plugin fails, the connection is lost, the server is restarted: each time
/// the page is new to the plugin and runs anew, and what was drawn stays until
/// it has drawn something else.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_runs_anew_when_its_link_begins_anew() {
    let mut quick = config();
    quick.transport.profile.idle_timeout = Duration::from_secs(2);
    quick.transport.keep_alive_interval = Duration::from_millis(500);
    let plugin = plugin("1.0.0", sketch().to_vec(), 1);
    let party = Party::with(127, &plugin, quick).await;
    let mut page = Drawer::opens(&party.member, party.activity).await;
    let is_away = |page: &Drawer| page.state() == Some(&PluginPageState::Connecting);
    let greeting = page.drawn.clone();
    let seen = format!("{} pressed press", party.member.state().user_id);

    let Party {
        mut server, relay, ..
    } = party;
    let (owner, channel, activity) = (&party.owner, party.channel, party.activity);
    for fault in 0..3 {
        // Something that the run before knew, and the next one does not.
        let tell = format!("party send-all {activity} answer of run {fault}");
        let told = playing::obeys(owner, channel, &tell).await;
        assert_eq!(told.expect("it answers"), "ok");
        page.shows(&format!("of run {fault}")).await;
        let last = page.drawn.clone();
        page.states.clear();
        match fault {
            0 => {
                // Nobody is left to answer.
                let _ = playing::answers(owner, channel, "trap").await;
            }
            1 => {
                let nothing = LinkImpairment::impair(1.0, 0, 0, 0.0);
                relay.set_both(nothing);
            }
            _ => server = server.restarted(true).await,
        }
        page.until("it is away", is_away).await;
        assert_eq!(page.presses("press"), Acted::Refused);
        assert_eq!(page.drawn, last);
        relay.clear();
        page.is_open().await;
        assert_eq!(page.drawn, greeting);
        assert_eq!(page.presses("press"), Acted::Told);
        page.shows(&seen).await;
        // The owner is back as well.
        wait_for(&mut owner.reader(), |state| {
            state.connection.is_connected() && state.plugins.running.contains_key(playing::MUSIC)
        })
        .await;
    }
    server.shutdown().await;
}

/// So slow that a page is seen on its way.
fn slow() -> LinkImpairment {
    LinkImpairment::impair(0.0, 0, 0, 400_000.0)
}

/// Some of it came, and not all.
fn is_on_its_way(page: &Drawer) -> bool {
    page.states.iter().any(|state| match state {
        PluginPageState::Fetching { received, size } => received > &0 && received < size,
        _ => false,
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_says_how_far_it_is() {
    let party = Party::new(142).await;
    party.relay.set_downlink(slow());
    let mut page = Drawer::new(&party.member, party.activity);
    assert_eq!(page.page.activity_id(), party.activity);
    page.until("it is on its way", is_on_its_way).await;
    party.relay.clear();
    page.is_open().await;
    // One after the other, and nothing comes back that was over.
    let step = |state: &PluginPageState| match state {
        PluginPageState::Fetching { received, .. } => 1 + received,
        PluginPageState::Preparing => u64::MAX - 1,
        PluginPageState::Open => u64::MAX,
        _ => 0,
    };
    let states = page.states.iter();
    let steps: Vec<u64> = states.map(step).filter(|step| *step > 0).collect();
    assert!(steps.is_sorted(), "{:?}", page.states);
    // Another page of the same code is there at once, and is stopped alone.
    let mut other = Drawer::opens(&party.member, party.activity).await;
    page.page.stop().await;
    assert_eq!(other.presses("press"), Acted::Told);
    let seen = format!("{} pressed press", party.member.state().user_id);
    other.shows(&seen).await;
    party.server.shutdown().await;
}

/// The activity outlasts an update, and its page goes on with the newer code
/// and pictures.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_update_has_the_page_run_with_the_newer_parts() {
    let party = Party::new(130).await;
    let mut page = Drawer::opens(&party.member, party.activity).await;
    let ace = Picture::Packed("ace.png".to_owned());
    let old = page.page.picture(&ace).expect("the picture");
    let last = page.drawn.clone();
    page.states.clear();

    let newer = plugin("1.1.0", sketch_of(1), 2);
    party.relay.set_downlink(slow());
    party.updates(&newer, "1.1.0").await;
    page.until("it is fetched", is_on_its_way).await;
    assert_eq!(page.drawn, last);
    assert_eq!(page.presses("press"), Acted::Refused);
    assert_eq!(page.page.picture(&ace).as_ref(), Some(&old));
    party.relay.clear();
    page.is_open().await;
    let new = page.page.picture(&ace).expect("the picture");
    assert_ne!(old, new);

    // Newer code that does not run ends it, with that reason.
    party
        .updates(&that_obeys("1.2.0", "").with_client(), "1.2.0")
        .await;
    let end = page.ends().await;
    assert!(matches!(end, PluginPageEnd::Code(_)), "{end:?}");

    // And so does an update without a page.
    let again = plugin("1.3.0", sketch().to_vec(), 1);
    party.updates(&again, "1.3.0").await;
    let mut page = Drawer::opens(&party.member, party.activity).await;
    let bare = "[activity]\nchannels = [\"text\"]\nopens = \"nothing\"\n";
    party.updates(&that_obeys("1.4.0", bare), "1.4.0").await;
    assert_eq!(page.ends().await, PluginPageEnd::NoPage);
    party.server.shutdown().await;
}

/// Whoever said yes to one version has said nothing of the next: of that
/// nothing is fetched and nothing runs.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_that_is_wanted_of_one_version_ends_with_it() {
    let party = Party::new(146).await;
    let now = |party: &Party| {
        let running = party.member.state().plugins.running.clone();
        PageCodeName::of(running.values().next().expect("it runs")).expect("it has a page")
    };
    let first = now(&party);
    let only = |only| RunPage {
        only: Some(only),
        ..wanted(party.activity)
    };
    let opens = |code| Drawer::of(party.member.run_page(only(code))).expect("a page");
    let mut page = opens(first);
    page.is_open().await;
    page.states.clear();

    // The same code with another picture is another version too.
    let newer = plugin("1.1.0", sketch().to_vec(), 2);
    party.updates(&newer, "1.1.0").await;
    assert_eq!(page.ends().await, PluginPageEnd::Updated);
    assert!(!page.states.iter().any(is_fetched), "{:?}", page.states);

    // An answer that comes late is about the version it was given for.
    party
        .updates(&plugin("1.2.0", sketch_of(1), 2), "1.2.0")
        .await;
    let mut late = opens(first);
    assert_eq!(late.ends().await, PluginPageEnd::Updated);
    assert!(!late.states.iter().any(is_fetched), "{:?}", late.states);
    opens(now(&party)).is_open().await;
    party.server.shutdown().await;
}

fn is_fetched(state: &PluginPageState) -> bool {
    matches!(
        state,
        PluginPageState::Fetching { .. } | PluginPageState::Preparing
    )
}

/// What a person does goes through a hand that somebody else has, for as long
/// as the page is the one it was taken of.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_hand_acts_while_somebody_waits_for_the_page() {
    let party = Party::new(147).await;
    let mut page = Drawer::opens(&party.member, party.activity).await;
    let hand = page.page.hand();
    let seen = format!("{} pressed press", party.member.state().user_id);
    let (acted, ()) = tokio::join!(
        async { hand.act(Action::Pressed("press".to_owned())) },
        page.shows(&seen),
    );
    assert_eq!(acted, Acted::Told);
    page.page.stop().await;
    let late = hand.act(Action::Pressed("press".to_owned()));
    assert_eq!(late, Acted::Refused);
    party.server.shutdown().await;
}

/// The end is told in the words of whoever knows the most of it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn every_end_from_outside_has_its_reason() {
    let party = Party::new(133).await;
    let mut unknown = Drawer::new(&party.member, party.activity + 1000);
    assert_eq!(unknown.ends().await, PluginPageEnd::NotFound);

    // Pages that others opened take the places at the server as well.
    let opened = (0..MAX_OPEN_PAGES).map(|_| party.member.open_page(party.activity, "en"));
    let mut others = Vec::new();
    for page in opened {
        others.push(soon(page).await.expect("a page"));
    }
    let mut more = Drawer::new(&party.member, party.activity);
    assert_eq!(more.ends().await, PluginPageEnd::TooMany);
    drop(others);

    let mut page = Drawer::opens(&party.member, party.activity).await;
    party.denies(Permissions::USE_ACTIVITIES).await;
    assert_eq!(page.ends().await, PluginPageEnd::NotAllowed);
    party.denies(Permissions::EMPTY).await;

    let mut page = Drawer::opens(&party.member, party.activity).await;
    party.orders(&format!("party end {}", party.activity)).await;
    assert_eq!(page.ends().await, PluginPageEnd::ActivityEnded);

    let activity = party.starts().await;
    let mut page = Drawer::opens(&party.member, activity).await;
    enable(&party.owner, false).await;
    assert_eq!(page.ends().await, PluginPageEnd::PluginEnded);
    enable(&party.owner, true).await;
    playing::runs(&mut party.owner.reader(), "1.0.0").await;

    let activity = party.starts().await;
    let mut kicked = Drawer::opens(&party.member, activity).await;
    let user_id = party.member.state().user_id;
    let kick = v2::KickMember { user_id };
    soon(party.owner.request(kick)).await.expect("kicked");
    match kicked.ends().await {
        PluginPageEnd::Left(DisconnectReason::Removed(removal)) => {
            assert_eq!(removal.kind, RemovalKind::Kicked);
        }
        other => panic!("the member was removed: {other:?}"),
    }

    let mut left = Drawer::opens(&party.owner, activity).await;
    assert!(soon(party.clients[0].engine.disconnect(party.owner.id())).await);
    let away = PluginPageEnd::Left(DisconnectReason::Local);
    assert_eq!(left.ends().await, away);
    let none = party.owner.run_page(wanted(activity));
    assert_eq!(none.unwrap_err(), RunPageError::NoSuchSession);
    party.server.shutdown().await;
}

/// A page is started before anybody told the client of its activity.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn whoever_starts_an_activity_opens_its_page_at_once() {
    let party = Party::new(136).await;
    party.orders(&format!("party end {}", party.activity)).await;
    let activity = starts(&party.member, party.channel).await;
    let mut page = Drawer::new(&party.member, activity);
    page.is_open().await;
    // Its end by whoever has it is an end like the others.
    party.clients[1].engine.close().await;
    assert_eq!(page.ends().await, PluginPageEnd::Closed);
    party.server.shutdown().await;
}

/// So many pages in a session and in all of them, and a place again for each
/// that ended, whatever ended it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn everything_of_a_page_is_given_back() {
    let notes = support::real::TempDir::new("notes");
    let config = EngineConfig {
        page_notes: Some(notes.file("pages")),
        ..config()
    };
    let plugin = plugin("1.0.0", sketch().to_vec(), 1);
    let party = Party::with(139, &plugin, config).await;
    let member = &party.member;
    for turn in 0..3 {
        let mut pages = Vec::new();
        for _ in 0..MAX_OPEN_PAGES {
            pages.push(Drawer::new(member, party.activity));
        }
        let more = member.run_page(wanted(party.activity));
        assert_eq!(more.unwrap_err(), RunPageError::TooMany);
        for page in &mut pages {
            page.is_open().await;
        }
        // One code for all of them, and one note.
        assert_eq!(notes_in(&notes.file("pages")), 1);
        match turn {
            // Each is told to stop.
            0 => {
                for page in pages {
                    page.page.stop().await;
                }
            }
            // Each ends by itself.
            1 => {
                party.tells(party.activity, "x-trap").await;
                for page in &mut pages {
                    assert_eq!(page.ends().await, PluginPageEnd::BrokeOff);
                }
            }
            // Whoever had them forgot them.
            _ => drop(pages),
        }
        // The code went with the last of them, and the note about it.
        let is_left = || notes_in(&notes.file("pages")) > 0;
        if turn < 2 {
            assert!(!is_left(), "{turn}");
        }
        let gone = async {
            while is_left() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        soon(gone).await;
    }
    Drawer::opens(member, party.activity).await;
    party.server.shutdown().await;
}

/// A page that is open has all it needs in memory: "Clear" in the settings takes
/// the files from the disk and nothing from the page. The next page has them
/// fetched and kept again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_open_page_goes_on_when_the_kept_files_are_cleared() {
    let party = Party::new(142).await;
    let folder = support::real::TempDir::new("cleared");
    let client = Client::with_config(
        145,
        EngineConfig {
            picture_cache: Some(folder.path().to_owned()),
            ..config()
        },
    );
    let link = ServerRef::link(&party.server.link(None)).expect("a link");
    let link = link.with_join_code(join_code(&party.owner).await);
    let guest = sign_in(&client, link).await;
    let knows = |state: &SessionState| state.plugins.activities.contains(party.activity);
    wait_for(&mut guest.reader(), knows).await;
    let mut page = Drawer::opens(&guest, party.activity).await;

    let kept = client.engine.picture_cache();
    // The face, the assets and the code.
    let mut usage = kept.watch().expect("it has a folder");
    let waits = usage.wait_for(|now| now.plugins.files == 3);
    soon(waits).await.expect("the engine lives");
    let left = kept.clear().await.expect("it has a folder");
    assert_eq!((left.files(), left.bytes()), (0, 0));

    party
        .tells(party.activity, "draw table packed:ace.png")
        .await;
    let is_there = |page: &Drawer| page.drawn.nodes().len() == 3;
    page.until("the table", is_there).await;
    let picture = page.page.picture(&Picture::Packed("ace.png".to_owned()));
    assert!(picture.expect("it has it still").starts_with(b"\x89PNG"));
    page.page.stop().await;

    // The face is in the state of the session, and nobody fetches it.
    Drawer::opens(&guest, party.activity).await;
    let waits = usage.wait_for(|now| now.plugins.files == 2);
    soon(waits).await.expect("the engine lives");
    party.server.shutdown().await;
}
