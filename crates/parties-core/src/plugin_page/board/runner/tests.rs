use core::time::Duration;

use super::*;
use crate::plugin_page::drawing::{Element, Label, Node, Size, TextAlign, TextRole};
use crate::plugin_page::{Acted, PageHand, PluginPage};

fn context() -> PageContext {
    PageContext {
        place: Size {
            width: 800.0,
            height: 600.0,
        },
        touch: false,
        dark: false,
        still: false,
        seen: true,
        language: "en".to_owned(),
    }
}

/// The page as its drawer has it, and the board behind it.
fn page() -> (PluginPage, Arc<Board>) {
    let board = Arc::new(Board::new(context()));
    let page = PluginPage {
        activity_id: 1,
        hand: PageHand {
            board: Arc::clone(&board),
            shown: Arc::default(),
            run: 0,
        },
    };
    (page, board)
}

/// A page with this text and a picture of this name.
fn drawn(text: &str, picture: &str) -> Arc<Page> {
    let node = |key: &str, element, children| Node {
        key: key.to_owned(),
        name: None,
        element,
        style: crate::plugin_page::drawing::Style::default(),
        children,
    };
    let text = Element::Text(Label {
        text: plain(text),
        role: TextRole::Body,
        lines: 0,
        align: TextAlign::Start,
        said: false,
    });
    let picture = Element::Image(Picture::Given(picture.to_owned()));
    let nodes = vec![
        node("root", Element::Column, vec![1, 2]),
        node("text", text, Vec::new()),
        node("picture", picture, Vec::new()),
    ];
    Arc::new(Page::check(nodes).expect("a page"))
}

fn plain(text: &str) -> crate::plugin_page::drawing::Text {
    let kind = parties_proto::v2::plugin_text::Kind::Plain(text.to_owned());
    crate::plugin_page::drawing::Text { kind: Some(kind) }
}

fn assets() -> Arc<PluginAssets> {
    let files = [("ace.png".to_owned(), Bytes::from_static(b"ace"))];
    Arc::new(PluginAssets {
        files: files.into(),
    })
}

async fn news(page: &mut PluginPage) -> PluginPageNews {
    let next = tokio::time::timeout(Duration::from_secs(10), page.next());
    let news = next.await.expect("there is something");
    news.expect("it is not over")
}

async fn nothing(page: &mut PluginPage) {
    let next = tokio::time::timeout(Duration::from_millis(20), page.next());
    assert!(next.await.is_err());
}

/// However slow whoever draws is, there is one page for them, and it is the
/// newest.
#[tokio::test]
async fn a_slow_drawer_gets_the_newest_page_and_what_differs() {
    let (mut page, board) = page();
    assert_eq!(
        news(&mut page).await.state,
        Some(PluginPageState::Connecting)
    );
    nothing(&mut page).await;
    let first = drawn("0", "card");
    let kept = Arc::downgrade(&first);
    let assets = assets();
    board.say(|plain| plain.shows(first, &assets, Box::new(|_| true)));
    for text in 1..=1000 {
        let next = drawn(&text.to_string(), "card");
        board.say(|plain| plain.shows(next, &assets, Box::new(|_| true)));
    }
    assert!(kept.upgrade().is_none(), "nobody takes that one any more");
    let first = news(&mut page).await;
    assert_eq!(first.state, Some(PluginPageState::Open));
    assert_eq!(**page.page(), *drawn("1000", "card"));
    assert!(first.page.is_some());
    nothing(&mut page).await;
    // The same once more is nothing new.
    board.say(|plain| plain.shows(drawn("1000", "card"), &assets, Box::new(|_| true)));
    nothing(&mut page).await;
}

/// What a person did to a page the run before has drawn is not for the next
/// one, also when that has drawn and whoever draws does not know it yet.
#[tokio::test]
async fn what_is_done_to_a_page_reaches_the_run_that_drew_it() {
    let (mut page, board) = page();
    let press = || Action::Pressed("text".to_owned());
    let files = assets();
    let shows = |text: &str| {
        let page = drawn(text, "card");
        board.say(|plain| plain.shows(page, &files, Box::new(|_| true)));
    };
    shows("a");
    // Nothing was given out yet.
    assert_eq!(page.act(press()), Acted::Refused);
    news(&mut page).await;
    assert_eq!(page.act(press()), Acted::Told);
    shows("b");
    assert_eq!(page.act(press()), Acted::Told);
    board.say(Plain::halts);
    shows("c");
    assert_eq!(page.act(press()), Acted::Refused);
    news(&mut page).await;
    assert_eq!(page.act(press()), Acted::Told);
    // The next one may draw the very same, and that is live as well.
    board.say(Plain::halts);
    shows("c");
    assert_eq!(page.act(press()), Acted::Refused);
    assert_eq!(news(&mut page).await.page, None);
    assert_eq!(page.act(press()), Acted::Told);
}

/// Whoever reads out what changed gets the page before, itself and not a copy,
/// and none for the first page of a run: neither for that of the first run, nor
/// for one that takes the place of a page of the run before.
#[tokio::test]
async fn the_page_before_comes_with_the_next_one_of_its_run() {
    let (mut page, board) = page();
    let files = assets();
    let shows = |page: &Arc<Page>| {
        let page = Arc::clone(page);
        board.say(|plain| plain.shows(page, &files, Box::new(|_| true)));
    };
    let [first, second, third] = ["a", "b", "c"].map(|text| drawn(text, "card"));
    shows(&first);
    let news_of_first = news(&mut page).await;
    assert!(news_of_first.page.is_some());
    assert_eq!(news_of_first.before, None);
    shows(&second);
    let before = news(&mut page).await.before.expect("the first one");
    assert!(Arc::ptr_eq(&before, &first));
    assert!(Arc::ptr_eq(page.page(), &second));

    // The next run begins with another page, and then with the very same.
    board.say(Plain::halts);
    shows(&third);
    let begins = news(&mut page).await;
    assert!(begins.page.is_some());
    assert_eq!(begins.before, None);
    board.say(Plain::halts);
    shows(&third);
    assert_eq!(news(&mut page).await.before, None);
    shows(&first);
    let before = news(&mut page).await.before.expect("that of this run");
    assert_eq!(*before, *third);

    // What is new beside the page has no page before.
    board.say(|plain| plain.picture("card", || None));
    assert_eq!(news(&mut page).await.before, None);
}

/// Whoever draws hears when the pictures of the package came, are others or
/// went, and which members the first page of a run names.
#[tokio::test]
async fn whoever_draws_hears_what_became_of_pictures_and_members() {
    let (mut page, board) = page();
    let ace = Picture::Packed("ace.png".to_owned());
    let shows = |files: &Arc<PluginAssets>| {
        let page = drawn("a", "card");
        board.say(|plain| plain.shows(page, files, Box::new(|_| true)));
    };
    let [old, new] = [assets(), assets()];
    shows(&old);
    assert!(news(&mut page).await.packed);
    // Another run of the same version.
    board.say(Plain::halts);
    shows(&old);
    assert!(!news(&mut page).await.packed);
    shows(&new);
    assert!(news(&mut page).await.packed);
    board.say(Plain::forget_assets);
    assert_eq!(page.picture(&ace), None);
    assert!(news(&mut page).await.packed);
    board.say(Plain::forget_assets);
    nothing(&mut page).await;

    let member = PageMember {
        user_id: 1,
        name: "Ada".to_owned(),
        picture: None,
    };
    let names = |members: &[PageMember]| board.say(|plain| plain.names(members.into()));
    names(&[]);
    nothing(&mut page).await;
    names(&[member]);
    assert!(news(&mut page).await.members);
    names(&[]);
    assert!(news(&mut page).await.members && page.members().is_empty());
}

#[tokio::test]
async fn so_many_sounds_wait_and_one_more_is_left_out() {
    let (mut page, board) = page();
    let sounds = |count: usize| {
        board.say(|plain| {
            for index in 0..count {
                let sound = PluginSound::from_pcm(&[1, 0]);
                plain.sound(&index.to_string(), sound, &board);
            }
        });
    };
    for count in [MAX_WAITING_SOUNDS, MAX_WAITING_SOUNDS + 1] {
        sounds(count);
        let heard = news(&mut page).await.sounds;
        assert_eq!(heard.len(), MAX_WAITING_SOUNDS);
        assert_eq!(heard[MAX_WAITING_SOUNDS - 1].name, "3");
    }
    // A run that ended is not heard any more.
    sounds(1);
    board.say(Plain::halts);
    nothing(&mut page).await;
}

/// One that was taken and did not begin yet is over with the run that asked for it,
/// however that ends.
#[tokio::test]
async fn a_sound_is_wanted_for_as_long_as_its_page_runs() {
    type Ends = fn(PluginPage, &Arc<Board>) -> Option<PluginPage>;
    let ends: [(&str, Ends); 4] = [
        ("the connection is lost", |page, board| {
            board.say(Plain::halts);
            Some(page)
        }),
        ("the activity is over", |page, board| {
            board.end(PluginPageEnd::ActivityEnded);
            Some(page)
        }),
        ("the page is closed", |page, _| {
            drop(page);
            None
        }),
        ("nothing of it is left", |_, _| None),
    ];
    for (why, end) in ends {
        let (mut page, board) = page();
        let sounds = || {
            let sound = PluginSound::from_pcm(&[1, 0]);
            board.say(|plain| plain.sound("deal.wav", sound, &board));
        };
        sounds();
        let heard = news(&mut page).await.sounds.remove(0);
        assert!(heard.is_wanted());
        let page = end(page, &board);
        assert!(!heard.is_wanted(), "{why}");
        // The next run is heard, and the one before is not again.
        if let Some(mut page) = page.filter(|_| why.contains("connection")) {
            sounds();
            let next = news(&mut page).await.sounds.remove(0);
            assert!(next.is_wanted() && !heard.is_wanted());
        }
        drop(board);
        assert!(!heard.is_wanted(), "{why}");
    }
}

/// Pictures of the plugin are kept for as long as the newest page names them.
#[tokio::test]
async fn a_picture_goes_with_the_page_that_named_it() {
    let (mut page, board) = page();
    let card = Picture::Given("card".to_owned());
    let shows = |picture: &str| {
        let page = drawn("a", picture);
        board.say(|plain| plain.shows(page, &assets(), Box::new(|_| true)));
    };
    let file = Bytes::from_static(b"card");
    shows("card");
    board.say(|plain| plain.picture("card", || Some(file.clone())));
    assert_eq!(news(&mut page).await.pictures, ["card"]);
    assert_eq!(page.picture(&card), Some(file.clone()));
    // Between two runs it stays, and the next one may still name it.
    board.say(Plain::halts);
    assert_eq!(page.picture(&card), Some(file.clone()));
    shows("card");
    assert_eq!(page.picture(&card), Some(file.clone()));
    // The room of the one before is free before there is another.
    let before = page.picture(&card).map(|file| file.as_ptr());
    board.say(|plain| plain.picture("card", || None));
    assert!(before.is_some() && page.picture(&card).is_none());
    board.say(|plain| plain.picture("card", || Some(file.clone())));
    shows("other");
    assert_eq!(page.picture(&card), None);
    assert!(news(&mut page).await.pictures.is_empty());
}

/// The first reason stays, everything else goes, and it is said once.
#[tokio::test]
async fn nothing_is_left_of_a_page_that_is_over() {
    let (mut page, board) = page();
    let (files, card) = (assets(), Arc::<[u8]>::from([1; 10]));
    let file = Bytes::from_owner(Arc::clone(&card));
    board.say(|plain| plain.shows(drawn("a", "card"), &files, Box::new(|_| true)));
    board.say(|plain| plain.picture("card", || Some(file)));
    let press = || Action::Pressed("text".to_owned());
    news(&mut page).await;
    assert_eq!(page.act(press()), Acted::Told);
    board.say(Plain::halts);
    assert_eq!(page.act(press()), Acted::Refused);

    board.end(PluginPageEnd::ActivityEnded);
    board.end(PluginPageEnd::OurFault);
    board.say(|plain| plain.shows(drawn("b", "card"), &files, Box::new(|_| true)));
    let over = PluginPageState::Over(PluginPageEnd::ActivityEnded);
    let last = news(&mut page).await;
    assert_eq!((last.state, last.page), (Some(over.clone()), None));
    assert_eq!(page.next().await, None);
    assert_eq!(page.state(), over);
    assert_eq!(page.act(press()), Acted::Refused);
    assert_eq!(Arc::strong_count(&files), 1);
    assert_eq!(Arc::strong_count(&card), 1);
    page.stop().await;
}
