//! Pages of a plugin that run in the client
//! (`docs/architecture/21-plugins.md` section 5.6) against a server that does
//! what no real one does when a test wants it: it updates its plugin without
//! end, ends pages for any reason, and gives as many pictures as it is asked
//! for.

#[path = "support/page_server.rs"]
mod page_server;
#[path = "support/parts_server.rs"]
mod parts_server;
#[path = "support/playing.rs"]
mod playing;
#[path = "support/running.rs"]
mod running;
#[path = "support/stage_with_pages.rs"]
mod stage_with_pages;
mod support;

use core::time::Duration;

use std::sync::Arc;
use std::time::Instant;

use page_server::{ACTIVITY, MUSIC, Side};
use parties_core::limits::{
    MAX_GIVEN_PICTURES_LEN_OF_SESSION, MAX_PAGE_ATTEMPTS, PAGE_PICTURE_AGAIN_AFTER,
    PART_FETCH_EVERY, PART_RETRY_MIN, PART_VERSIONS_IN_A_PLACE,
};
use parties_core::plugin_page::drawing::Picture;
use parties_core::{Acted, PartError, PluginAssets, PluginPageEnd, PluginPageState, RunPage};
use parties_proto::limits::{MAX_PAGE_PICTURE_LEN, MAX_PAGE_PICTURES};
use parties_proto::v2::event::Body;
use parties_proto::v2::page_client_frame::Kind as FromPage;
use parties_proto::v2::page_server_frame::Kind as ToPage;
use parties_proto::v2::{MemberJoined, MemberUpdated, PageEndReason, PagePicture};
use parties_testkit::TestPlugin;
use running::{Drawer, context, sketch_of, unseen, wanted};
use stage_with_pages::*;
use support::{ME, config, member, soon};

fn ace() -> Picture {
    Picture::Packed("ace.png".to_owned())
}

/// Every version is run, so many times. After that the page is over, unless
/// something else is the matter by then: that is what is said.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_that_is_updated_without_end_loses_its_page() {
    let ends = [
        (edition(100), PluginPageEnd::GaveUp),
        (without_page(100), PluginPageEnd::NoPage),
    ];
    for (seed, (last, end)) in (180..).zip(ends) {
        let mut stage = Stage::new(seed, config()).await;
        let (mut page, mut side) = stage.opens().await;
        for turn in 1..MAX_PAGE_ATTEMPTS {
            stage.updates(&edition(turn.into())).await;
            side = stage.takes().await;
            page.states.clear();
            page.is_open().await;
        }
        stage.updates(&last).await;
        assert_eq!(page.ends().await, end);
        assert!(side.is_left().await || side.hears().await.is_none());
    }
}

/// The ends only a server can make that is wrong, or that has too much to do.
/// The link gives up after more than a minute, which is not waited for here.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn every_end_of_the_server_reaches_whoever_draws() {
    let mut stage = Stage::new(182, config()).await;
    let ends = [
        (PageEndReason::Busy, PluginPageEnd::Busy),
        (PageEndReason::Broken, PluginPageEnd::Broken),
        (PageEndReason::NotFound, PluginPageEnd::NotFound),
        (PageEndReason::NotAllowed, PluginPageEnd::NotAllowed),
        (PageEndReason::Over, PluginPageEnd::ActivityEnded),
    ];
    for (reason, end) in ends {
        let (mut page, side) = stage.opens().await;
        side.ends(reason, 0).await;
        assert_eq!(page.ends().await, end);
    }
    let (mut page, mut side) = stage.opens().await;
    // A picture nobody named.
    let nothing = ToPage::Picture(PagePicture::default());
    side.sends(Some(nothing)).await;
    assert_eq!(page.ends().await, PluginPageEnd::ServerFault);
    // The session is none the worse for it, and the code still runs.
    stage.opens().await;
}

/// Whoever looks at the page of the run before presses what is there, and not
/// what the next run has there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_is_done_to_an_old_page_is_not_done_to_the_new_one() {
    let mut stage = Stage::new(184, config()).await;
    let (mut page, mut side) = stage.opens().await;
    let me = stage.member.state().user_id;
    tells(
        &mut side,
        &format!("draw table link:https://example.org member:{me}"),
    )
    .await;
    page.until("the member", |page| page.page.members().len() == 1)
        .await;
    page.until("the table", |page| page.drawn.nodes().len() == 4)
        .await;
    let link = "link:https://example.org";
    assert!(matches!(page.presses(link), Acted::Open(_)));

    stage.updates(&edition(1)).await;
    let mut side = stage.takes().await;
    // The next one runs and is drawn. Whoever draws has not looked.
    let is_open = async {
        while page.page.state() != PluginPageState::Open {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    soon(is_open).await;
    assert_eq!(page.presses("press"), Acted::Refused);
    assert_eq!(page.presses(link), Acted::Refused);
    page.shows(&format!("Hello {}", name(&stage))).await;
    // Nor are the members of the page before those of this one.
    assert_eq!(page.page.members().len(), 0);
    assert_eq!(page.presses("press"), Acted::Told);
    let pressed = FromPage::Message(b"pressed press".as_slice().into());
    loop {
        match side.hears().await {
            Some(FromPage::Taken(_)) => {}
            heard => break assert_eq!(heard, Some(pressed)),
        }
    }
}

/// The next message of the page.
async fn hears(side: &mut Side) -> String {
    loop {
        if let Some(FromPage::Message(message)) = side.hears().await {
            return String::from_utf8(message.to_vec()).expect("a text");
        }
    }
}

/// The next run has begun and has nothing to show yet. Whatever happens in the
/// party meanwhile, the page of the one before keeps whom and what it shows.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_old_page_keeps_its_members_until_the_new_one_is_drawn() {
    let mut stage = Stage::new(188, config()).await;
    let (mut page, mut side) = stage.opens().await;
    let own = Picture::Given("own".to_owned());
    tells(&mut side, &format!("draw table member:{ME} given:own")).await;
    while side.hears().await != Some(FromPage::Picture("own".to_owned())) {}
    let picture = PagePicture {
        name: "own".to_owned(),
        len: 4,
        data: b"file".as_slice().into(),
    };
    assert!(side.sends(Some(ToPage::Picture(picture))).await);
    page.until("all of it", |page| {
        page.page.picture(&own).is_some() && page.page.members().len() == 1
    })
    .await;
    let shows = |page: &Drawer| {
        let pictures = [&own, &ace()].map(|picture| page.page.picture(picture));
        (page.page.members(), pictures)
    };
    let shown = shows(&page);
    assert!(shown.1.iter().all(Option::is_some));

    let mut quiet = context();
    "x-quiet".clone_into(&mut quiet.language);
    page.page.set_context(quiet).expect("a language");
    stage.updates(&edition(1)).await;
    let mut side = stage.takes().await;
    // It runs, and says so instead of drawing.
    assert_eq!(hears(&mut side).await, name(&stage));
    let joined = MemberJoined {
        member: Some(member(9, "Ada")),
    };
    stage.peer.event(Body::MemberJoined(joined)).await;
    let renamed = MemberUpdated {
        member: Some(member(ME, "Bela")),
    };
    stage.peer.event(Body::MemberUpdated(renamed)).await;
    // The new run hears of what is about the user, and so all of it was seen.
    assert_eq!(hears(&mut side).await, "Bela");
    assert_eq!(page.page.state(), PluginPageState::Connecting);
    assert_eq!(shows(&page), shown);

    tells(&mut side, "answer now").await;
    page.shows("now").await;
    assert_eq!(page.page.members().len(), 0);
    assert_eq!(page.page.picture(&own), None);
}

/// Somebody who opens a page again after its code did not come has it tried at
/// once, and is not told what went wrong the last time. However fast they press,
/// the server is asked for it once in two seconds, and the client by itself asks
/// as rarely as before.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_press_is_a_new_try_and_fast_ones_are_no_more_of_them() {
    let mut stage = Stage::new(189, config()).await;
    let found_again = stage.loses_the_code();
    let did_not_come = |end: PluginPageEnd| {
        let is_so = matches!(end, PluginPageEnd::Part(PartError::NotSent(_)));
        assert!(is_so, "{end:?}");
    };
    did_not_come(Drawer::new(&stage.member, ACTIVITY).ends().await);
    tokio::time::sleep(PART_FETCH_EVERY).await;
    // A press at a time: each is a try of its own, and a quick one.
    let pressed = Instant::now();
    did_not_come(Drawer::new(&stage.member, ACTIVITY).ends().await);
    assert!(pressed.elapsed() < PART_FETCH_EVERY, "it is not waited");
    assert_eq!(stage.code_asked().len(), 2);
    let by_itself = soon(stage.member.plugin_code(MUSIC)).await;
    let error = by_itself.expect_err("it is known not to come");
    assert!(matches!(error, PartError::NotSent(_)), "{error}");

    // As fast as a finger goes, and each is closed before it is opened again.
    for _ in 0..20 {
        let page = Drawer::new(&stage.member, ACTIVITY);
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(!matches!(page.page.state(), PluginPageState::Over(_)));
        page.page.stop().await;
    }
    found_again();
    let (_page, _side) = stage.opens().await;
    let asked = stage.code_asked();
    let times = asked.windows(2).map(|two| two[1] - two[0]);
    let least = times.min().expect("more than one");
    // The client counts from a moment before the server hears of it.
    let nearly = PART_FETCH_EVERY - Duration::from_millis(100);
    assert!(least >= nearly, "{least:?} between two of {}", asked.len());
}

/// Who opened a page pressed once, and that was a try of the code there was. What an
/// update brings after that is asked for by the client: it knows already that it
/// does not come, and asks no server for it again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_update_is_no_new_try_of_the_person() {
    let mut stage = Stage::new(190, config()).await;
    // Made ready once, it is there at once below.
    let (page, side) = stage.opens().await;
    page.page.stop().await;
    drop(side);

    let newer = without_page(1).with_page(sketch_of(1));
    stage.updates(&newer).await;
    let _found_again = stage.loses_the_code();
    let failed = Instant::now();
    let by_itself = soon(stage.member.plugin_code(MUSIC)).await;
    let came = soon(by_itself.expect("it is asked for").ready()).await;
    assert!(matches!(came, Err(PartError::NotSent(_))));
    assert_eq!(stage.code_asked().len(), 1);

    stage.updates(&edition(0)).await;
    let (mut page, _side) = stage.opens().await;
    stage.updates(&newer).await;
    let end = page.ends().await;
    assert!(
        matches!(end, PluginPageEnd::Part(PartError::NotSent(_))),
        "{end:?}"
    );
    assert!(failed.elapsed() < PART_RETRY_MIN, "it is known still");
    assert_eq!(stage.code_asked().len(), 1, "nobody asked for it again");
}

fn name(stage: &Stage) -> String {
    parties_core::SessionState::member_name(&stage.member.state().me).to_owned()
}

/// Somebody has the pictures of as many other plugins as there are places for.
async fn takes_all_places(stage: &mut Stage) -> Vec<Arc<PluginAssets>> {
    let mut taken = Vec::new();
    loop {
        let id = format!("org.example.other-{}", taken.len());
        let plugin = TestPlugin::new(&id, "1.0.0").with_picture("a.png", 100, 1);
        stage.updates(&plugin).await;
        match soon(stage.member.plugin_assets(&id)).await {
            Ok(mut asked) => taken.push(soon(asked.ready()).await.expect("whole")),
            Err(error) => {
                assert_eq!(error, PartError::TooMany);
                return taken;
            }
        }
    }
}

/// All places for parts are taken, by two pages of the plugin and by what
/// somebody has of others. An update needs none of its own, also when each page
/// was heard last in another version.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_update_has_the_place_of_what_it_replaces() {
    let mut stage = Stage::new(185, config()).await;
    let mut others = takes_all_places(&mut stage).await;
    // One goes, for this plugin.
    others.pop();
    let (mut page, side) = stage.opens().await;
    let (mut twin, its_side) = stage.opens().await;
    // The server drops them only once it has the next ones: a page whose stream
    // is dropped asks again in a quarter of a second, and the test would take
    // that stream for one of those after the update.
    let mut _sides = [side, its_side];
    for turn in 1..4 {
        // Somebody has the old picture, as whoever draws it does.
        let old = page.page.picture(&ace()).expect("it is there");
        let changes = page.packed;
        stage.updates(&edition(turn)).await;
        _sides = [stage.takes().await, stage.takes().await];
        for page in [&mut page, &mut twin] {
            page.states.clear();
            page.is_open().await;
        }
        assert_ne!(page.page.picture(&ace()), Some(old));
        assert_eq!(page.packed, changes + 1);
        for side in _sides.iter_mut().take(3 - turn as usize) {
            tells(side, "cue 1 deal.wav").await;
        }
        let is_heard = |page: &Drawer| page.sounds.len() == turn as usize;
        match turn {
            1 => {
                page.until("its sound", is_heard).await;
                twin.until("its sound", is_heard).await;
            }
            // Which of them has which side is not known.
            2 => tokio::select! {
                () = page.until("a sound", is_heard) => {}
                () = twin.until("a sound", is_heard) => {}
            },
            _ => {}
        }
    }
}

/// What a version brought goes with it, and a page that was heard holds on to
/// nothing of it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_that_was_heard_lets_go_of_the_version_before() {
    let mut stage = Stage::new(191, config()).await;
    let (mut page, mut side) = stage.opens().await;
    tells(&mut side, "cue 1 deal.wav").await;
    page.until("its sound", |page| page.sounds.len() == 1).await;
    let of_page = stage.member.plugin_assets(MUSIC).await;
    let assets = soon(of_page.expect("of the page").ready()).await;
    let assets = Arc::downgrade(&assets.expect("whole"));
    assert!(assets.upgrade().is_some(), "the page has them");
    stage.updates(&edition(1)).await;
    let _side = stage.takes().await;
    page.states.clear();
    page.is_open().await;
    let gone = async {
        while assets.upgrade().is_some() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    soon(gone).await;
}

/// What was heard while nobody saw the page counts when its code runs anew, and
/// the page knows of it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_new_run_of_a_page_nobody_sees_has_no_sound_of_its_own() {
    let mut stage = Stage::new(192, config()).await;
    let page = stage.member.run_page(RunPage {
        context: unseen(),
        ..wanted(ACTIVITY)
    });
    let mut page = Drawer::of(page).expect("a page");
    let mut side = stage.takes().await;
    page.is_open().await;
    let says = |page: &Drawer| page.texts().iter().any(|text| text.contains("cued:"));
    tells(&mut side, "cue 2 deal.wav").await;
    tells(&mut side, "show").await;
    page.until("how many were taken", says).await;
    assert!(page.texts().contains(&"context:unseen cued:1"));
    stage.updates(&edition(1)).await;
    let mut side = stage.takes().await;
    page.states.clear();
    page.is_open().await;
    tells(&mut side, "cue 2 deal.wav").await;
    tells(&mut side, "show").await;
    page.until("how many were taken", says).await;
    assert!(page.texts().contains(&"context:unseen cued:0"));
    assert_eq!(page.sounds.len(), 1);
}

/// More versions are in use than have one place. The page lets go of the
/// pictures it shows, says so, and goes on when there is a place.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_lets_go_of_its_pictures_for_the_next_ones() {
    let mut stage = Stage::new(186, config()).await;
    let (mut page, mut _side) = stage.opens().await;
    // Those of the page have one place, and every other place is taken.
    let _others = takes_all_places(&mut stage).await;
    let mut held = Vec::new();
    for turn in 1..=PART_VERSIONS_IN_A_PLACE as u64 {
        let of_page = stage.member.plugin_assets(MUSIC).await;
        held.push(
            soon(of_page.expect("of the page").ready())
                .await
                .expect("whole"),
        );
        stage.updates(&edition(turn)).await;
        if turn < PART_VERSIONS_IN_A_PLACE as u64 {
            _side = stage.takes().await;
            page.states.clear();
            page.is_open().await;
        }
    }
    let (last, changes) = (page.drawn.clone(), page.packed);
    // They are gone before the news of it is taken.
    page.until("its pictures are gone", |page| {
        page.page.picture(&ace()).is_none() && page.packed > changes
    })
    .await;
    assert_eq!(page.drawn, last);
    let changes = page.packed;
    drop(held);
    _side = stage.takes().await;
    page.states.clear();
    page.is_open().await;
    assert!(page.page.picture(&ace()).is_some());
    assert_eq!(page.packed, changes + 1);
}

/// A page has all the pictures its session may have. One that found no room is
/// there as soon as there is some, and is not sent for nothing meanwhile.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_picture_that_found_no_room_comes_later() {
    assert_eq!(
        MAX_PAGE_PICTURES * MAX_PAGE_PICTURE_LEN,
        MAX_GIVEN_PICTURES_LEN_OF_SESSION
    );
    let mut stage = Stage::new(187, config()).await;
    let (mut full, mut side) = stage.opens().await;
    let names: Vec<_> = (0..MAX_PAGE_PICTURES)
        .map(|name| name.to_string())
        .collect();
    tells(
        &mut side,
        &format!("draw table given:{}", names.join(" given:")),
    )
    .await;
    let _gives = gives_pictures(side, MAX_PAGE_PICTURE_LEN);
    let given = |name: &str| Picture::Given(name.to_owned());
    full.until("all of them", |full| {
        let has = |name: &String| full.page.picture(&given(name)).is_some();
        names.iter().all(has)
    })
    .await;

    let (mut late, mut side) = stage.opens().await;
    tells(&mut side, "draw table given:late").await;
    let mut gives = gives_pictures(side, 1000);
    assert_eq!(soon(gives.recv()).await.as_deref(), Some("late"));
    tokio::time::sleep(3 * PAGE_PICTURE_AGAIN_AFTER).await;
    assert!(gives.is_empty(), "it is not asked for without room");
    assert_eq!(late.page.picture(&given("late")), None);
    full.page.stop().await;
    late.until("it is there", |late| {
        let file = late.page.picture(&given("late"));
        file.is_some_and(|file| file.len() == 1000)
    })
    .await;
    assert_eq!(gives.len(), 1);
}
