//! What a run says to its pages.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

use parties_plugin_api::manifest::PluginId;
use parties_plugin_host::world::{Member, World as _};
use tokio::sync::{mpsc, watch};

use super::*;
use crate::net::plugins::party::Party;
use crate::net::wall_clock;
use crate::plugins::{PartyClock, RunId};

/// A page of an activity in a book, and what it hears.
fn open(book: &Book, activity: ActivityId, id: ViewId) -> Receiver<PageNews> {
    let (sender, heard) = channel();
    let view = View {
        id,
        activity,
        member: Member {
            id: 1,
            name: String::new(),
        },
        language: "en".into(),
    };
    let ear = PageEar::new(move |news| {
        let _ = sender.send(news);
    });
    book.open(&view, ear);
    heard
}

fn texts(heard: &Receiver<PageNews>) -> Vec<String> {
    let text = |news| match news {
        PageNews::Message(data) => format!("said {}", String::from_utf8_lossy(&data)),
        PageNews::Taken(bytes) => format!("took {bytes}"),
        PageNews::Picture(name, picture) => {
            format!("{name} {}", picture.map_or(0, |one| one.len()))
        }
        PageNews::Ended(_) => "over".to_owned(),
    };
    heard.try_iter().map(text).collect()
}

#[tokio::test]
async fn a_page_hears_what_is_for_it() {
    let book = Book::new();
    book.begin(1);
    let (one, two) = (open(&book, 1, 11), open(&book, 1, 12));
    book.send(&[11], &"a".into());
    book.send(&[11, 12, 99], &"b".into());
    book.taken(Credit { view: 12, bytes: 5 });
    book.close(11);
    book.send(&[11, 12], &"c".into());
    assert_eq!(texts(&one), ["said a", "said b"]);
    assert_eq!(texts(&two), ["said b", "took 5", "said c"]);
}

#[tokio::test]
async fn pictures_are_of_an_activity_and_gone_with_it() {
    let book = Book::new();
    for activity in [1, 2] {
        book.begin(activity);
    }
    let (one, other) = (open(&book, 1, 11), open(&book, 2, 21));
    book.set_picture(1, "cover", Some("four".into()));
    book.picture(11, "cover".into());
    book.picture(21, "cover".into());
    book.set_picture(1, "cover", None);
    book.picture(11, "cover".into());
    assert_eq!(texts(&one), ["cover 4", "cover 4", "cover 0", "cover 0"]);
    assert_eq!(texts(&other), ["cover 0"]);

    book.set_picture(1, "cover", Some("four".into()));
    book.end(1);
    // One that was given while the activity ended.
    book.set_picture(1, "cover", Some("four".into()));
    book.send(&[11], &"late".into());
    assert_eq!(texts(&one), ["cover 4"]);
    let pages = book.pages();
    assert_eq!((pages.activities.len(), pages.open.len()), (1, 1));
}

/// The plugin replaces a picture while a page is told of it: the page would
/// keep the old one for good if that came last.
#[test]
fn a_page_hears_of_a_picture_in_the_order_it_changed() {
    let first_ways: [fn(&Book, u64); 2] = [
        |book, _| book.picture(11, "cover".into()),
        |book, len| book.set_picture(1, "cover", Some(vec![0; len as usize].into())),
    ];
    for first in first_ways {
        let book = Book::new();
        book.begin(1);
        let (told, is_told) = channel();
        let (sender, heard) = channel();
        let view = View {
            id: 11,
            activity: 1,
            member: Member {
                id: 1,
                name: String::new(),
            },
            language: "en".into(),
        };
        let ear = PageEar::new(move |news| {
            let _ = told.send(());
            // Long enough for the other thread to be told of its own, if
            // nothing keeps it from that.
            if matches!(&news, PageNews::Picture(_, Some(old)) if old.len() == 3) {
                std::thread::sleep(Duration::from_millis(100));
            }
            let _ = sender.send(news);
        });
        book.set_picture(1, "cover", Some("old".into()));
        book.open(&view, ear);
        std::thread::scope(|scope| {
            let book = &book;
            scope.spawn(move || {
                is_told.recv().expect("it is told");
                book.set_picture(1, "cover", Some("newer".into()));
            });
            first(book, 3);
        });
        assert_eq!(texts(&heard), ["cover 3", "cover 5"]);
    }
}

#[tokio::test(start_paused = true)]
async fn a_plugin_waits_when_it_says_too_much() {
    tokio::time::advance(Duration::from_secs(60)).await;
    let book = Book::new();
    book.begin(1);
    let heard: Vec<_> = (0..32).map(|view| open(&book, 1, view)).collect();
    let len = 64 * 1024 - 64;
    let now = Instant::now();
    // To one page no less than to all: that page waits, and not the plugin.
    for _ in 0..32 {
        assert!(book.turn(&[0], len) <= now);
    }
    // To all of them: four mebibytes at once, then as much a second.
    let all: Vec<ViewId> = (0..32).collect();
    let mut last = now;
    for _ in 0..4 {
        last = book.turn(&all, len);
    }
    let sent = Duration::from_secs_f64(f64::from(32 + 3 * 32) / 64.0 - 1.0);
    assert!(
        (last - now).abs_diff(sent) < Duration::from_millis(5),
        "{:?}",
        last - now
    );
    // Pages that are not open cost nothing.
    assert_eq!(
        book.turn(&[900], len).max(last),
        book.turn(&[901], len).max(last)
    );
    drop(heard);
}

/// It is the plugin that waits, in the call it makes: nothing of it is said
/// before its time.
#[tokio::test(start_paused = true)]
async fn what_a_plugin_says_too_early_is_held_back() {
    let book = Arc::new(Book::new());
    book.begin(1);
    let heard = open(&book, 1, 11);
    let plugin = PluginId::parse("org.example.music").expect("an id");
    let (world, _asked) = mpsc::channel(1);
    let (_asks, may_ask) = watch::channel(true);
    let clock = PartyClock::start(wall_clock());
    let party = Party::new(plugin, RunId(1), world, clock, may_ask, Arc::clone(&book));
    let begin = Instant::now();
    let speaks = tokio::spawn(async move {
        for _ in 0..192 {
            party.send(vec![11], vec![1; 64 * 1024]).await;
        }
    });
    tokio::time::sleep(Duration::from_secs(1)).await;
    let part = texts(&heard).len();
    assert!((120..135).contains(&part), "{part} after a second");
    speaks.await.expect("it ends");
    assert_eq!(part + texts(&heard).len(), 192);
    // Four mebibytes of the twelve came at once, the others in two seconds.
    let took = begin.elapsed();
    assert!(took >= Duration::from_millis(1900), "{took:?}");
}
