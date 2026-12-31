//! What a request of a plugin costs the server, and how long
//! (docs/architecture/21-plugins.md, section 4.3).

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use parties_plugin_host::limits::{
    MAX_WEB_FIELDS_LEN, MAX_WEB_HOST_LEN, MAX_WEB_METHOD_LEN, MAX_WEB_PATH_LEN, MAX_WEB_RESOURCES,
    SENT_BEHIND, WEB_CONNECTING,
};
use parties_plugin_host::{End, Failure, HostOptions, Outside, PluginHost};

use crate::common::endings::Ending;
use crate::common::outside::{MIDDLE, Names, SECRET_NAME, TOGETHER, outside, servers};
use crate::common::{Escape, MANIFEST, escape as escape_code};

fn manifest() -> String {
    format!("{MANIFEST}\n[capabilities]\nnetwork = [\"*\"]\n")
}

fn names() -> Outside {
    let home: &[&str] = &["127.0.0.1"];
    outside(&Names::new(&[("web.test", home), (SECRET_NAME, home)]))
}

async fn start() -> Escape {
    Escape::start_with(&manifest(), |start| start.outside = names()).await
}

fn web() -> String {
    format!("http://web.test:{}", servers().web.port())
}

fn secret() -> String {
    format!("https://{SECRET_NAME}:{}", servers().secret.port())
}

#[tokio::test]
async fn a_request_that_was_let_go_of_ends_whatever_the_peer_does() {
    let there = || {
        let servers = servers();
        [&servers.ignored, &servers.dripping].map(|count| count.load(Ordering::SeqCst))
    };
    let mut escape = start().await;
    let web = web();
    // They have answered and take nothing of the request, or hardly anything.
    let early = format!("net post many-full {web}/early 16");
    escape.expect(&[(&early, "16")]).await;
    let dripping = format!("net post many-full {web}/dripping 40");
    let answer = escape.ask(&dripping).await;
    assert_eq!(answer, "16 then connection-limit-reached");
    assert_eq!(there(), [16, 16]);
    escape.expect(&[("net let-go", "ok")]).await;
    let let_go = Instant::now();
    // What it said is still sent, and has its places for as long.
    let one_more = format!("net get {web}/early");
    let answer = escape.ask(&one_more).await;
    assert_eq!(answer, "refused connection-limit-reached");
    let most = SENT_BEHIND + Duration::from_secs(4);
    // Neither the plugin nor the system has any of them for longer.
    while there() != [0, 0] {
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert!(let_go.elapsed() < most, "{:?} are there", there());
    }
    // All the places are free.
    let again = format!("net get-many {web}/early 32");
    escape.expect(&[(&again, "32")]).await;
}

#[tokio::test]
async fn answers_that_come_together_do_not_end_the_plugin() {
    let manifest = manifest().replace("[limits]", "[limits]\nconnections = 128");
    let mut escape = Escape::start_with(&manifest, |start| start.outside = names()).await;
    let posts = format!("net post many {}/together {TOGETHER} 100", web());
    assert_eq!(escape.ask(&posts).await, TOGETHER.to_string());
}

/// What the other side saw of a request that all of came.
fn good(letters: usize) -> Ending {
    Ending {
        letters,
        is_whole: letters > 0,
        failure: None,
    }
}

async fn ending(name: &str) -> Ending {
    let ending = servers().endings.of(name);
    let ending = tokio::time::timeout(SENT_BEHIND / 2, ending).await;
    ending.unwrap_or_else(|_| panic!("{name} goes on, {}", servers().endings.going(name)))
}

#[tokio::test]
async fn a_request_ends_in_good_order_though_nobody_asks_about_it() {
    let mut escape = start().await;
    for (scheme, web) in [("http", web()), ("https", secret())] {
        for how in ["first", "closing"] {
            let name = format!("get-{how}-{scheme}");
            let asked = format!("net get {web}/heed/{how}/{name}");
            assert_eq!(escape.ask(&asked).await, "ok 200 - hello", "{name}");
            assert_eq!(ending(&name).await, good(0), "{name}");
        }
        let name = format!("glance-{scheme}");
        let asked = format!("net leave glance {web}/heed/first/{name}");
        assert_eq!(escape.ask(&asked).await, "ok", "{name}");
        assert_eq!(ending(&name).await, good(0), "{name}");
    }
}

#[tokio::test]
async fn a_body_that_was_handed_over_arrives_whole() {
    let mut escape = start().await;
    let hello = "ok 200 - hello";
    for (scheme, web) in [("http", web()), ("https", secret())] {
        for (what, how, expected) in [
            // The answer is there long before the body was taken.
            ("read", "first", hello),
            ("read", "closing", hello),
            ("read", "half", hello),
            ("read", "last", hello),
            ("unread", "first", "ok"),
            ("cancelled", "never", "ok"),
        ] {
            // Behind encryption nothing may end without a word.
            if (how, scheme) == ("half", "https") {
                continue;
            }
            let name = format!("{what}-{how}-{scheme}");
            let post = format!("net leave post {what} 60000 {web}/heed/{how}/{name}");
            assert_eq!(escape.ask(&post).await, expected, "{name}");
            assert_eq!(ending(&name).await, good(60_000), "{name}");
        }
    }
}

#[tokio::test]
async fn whoever_waits_for_a_body_is_told_how_long_it_is() {
    let mut escape = start().await;
    let web = web();
    let (none, zero) = ("", " | content-length: 0");
    let (pieces, five) = (" | transfer-encoding: chunked", " | content-length: 5");
    for (method, how, length, letters) in [
        ("GET", "nothing", none, 0),
        ("MAKE", "nothing", zero, 0),
        ("OPTIONS", "nothing", none, 0),
        ("DELETE", "nothing", none, 0),
        ("POST", "nothing", zero, 0),
        ("PUT", "nothing", zero, 0),
        ("PATCH", "nothing", zero, 0),
        // Once.
        ("POST", "nothing-counted", zero, 0),
        ("GET", "nothing-counted", zero, 0),
        ("POST", "letters", pieces, 5),
        ("POST", "letters-counted", five, 5),
        ("DELETE", "letters", pieces, 5),
        // What the document says of these.
        ("GET", "letters", none, 0),
        ("GET", "letters-counted", five, 5),
    ] {
        let said = format!("net post said {method} {how} {web}/head");
        let expected = format!("ok 200 - {method} /head HTTP/1.1{length} | {letters}");
        assert_eq!(escape.ask(&said).await, expected, "{method} {how}");
    }
    for (scheme, web) in [("http", web), ("https", secret())] {
        let name = format!("empty-{scheme}");
        let said = format!("net post said POST nothing {web}/heed/first/{name}");
        escape.expect(&[(&said, "ok 200 - hello")]).await;
        assert_eq!(ending(&name).await, good(0), "{name}");
    }
}

#[tokio::test]
async fn a_body_the_plugin_breaks_off_does_not_look_whole() {
    let mut escape = start().await;
    for (scheme, web) in [("http", web()), ("https", secret())] {
        let name = format!("broken-{scheme}");
        let post = format!("net leave post broken 60000 {web}/heed/first/{name}");
        escape.expect(&[(&post, "ok")]).await;
        let ending = ending(&name).await;
        assert!(!ending.is_whole, "{ending:?}");
        assert!(ending.failure.is_some(), "{ending:?}");
    }
}

#[tokio::test]
async fn whoever_still_takes_a_request_is_not_silent() {
    let mut escape = start().await;
    let (web, secret) = (web(), secret());
    // macOS keeps some 400 KiB of what goes over the loopback, whatever the
    // two sides ask it for. The other side is silent for the second in which it
    // sips those, though it still has something to take.
    let (patience, pieces) = if cfg!(target_vendor = "apple") {
        (2500, 2500)
    } else {
        (500, 700)
    };
    let sipped = format!("ok 200 - {}", pieces * 1024);
    for (patience, post, expected) in [
        // The plugin takes its time.
        (500, format!("10 150 {web}/count"), "ok 200 - 10240"),
        // The other side does, and longer than that.
        (patience, format!("{pieces} 0 {web}/sipping"), &*sipped),
        (patience, format!("{pieces} 0 {secret}/sipping"), &*sipped),
    ] {
        let start = Instant::now();
        let post = format!("{patience} {post}");
        let answer = escape.ask(&format!("net leave slowly {post}")).await;
        assert_eq!(answer, expected, "{post}");
        let least = Duration::from_millis(2 * patience);
        assert!(start.elapsed() > least, "{post}");
    }
    // When all was sent, or the plugin says nothing more, it has so long.
    for post in [
        format!("500 10 0 {web}/heed/never/silent"),
        format!("500 2 5000 {web}/heed/never/silent"),
    ] {
        let start = Instant::now();
        let answer = escape.ask(&format!("net leave slowly {post}")).await;
        assert_eq!(answer, "refused connection-read-timeout", "{post}");
        let took = start.elapsed();
        assert!(took > Duration::from_millis(500), "{post}: {took:?}");
        assert!(took < Duration::from_secs(4), "{post}: {took:?}");
    }
}

#[tokio::test]
async fn who_is_held_back_by_the_line_is_not_silent() {
    let servers = servers();
    // A megabit for all: what is said here takes two seconds.
    let options = HostOptions {
        processor_percent: 3200,
        in_mbit: 1,
        allow_addresses: servers.allowed(),
        authorities: vec![servers.authority.clone()],
        ..HostOptions::default()
    };
    let host = PluginHost::new(&options).expect("the engine starts");
    let code = host
        .compile(escape_code().to_vec())
        .await
        .expect("it compiles");
    let mut escape = Escape::start_in(&host, code, &manifest(), |start| start.outside = names());
    escape.open_page(1, 1).await;
    for web in [web(), secret()] {
        let start = Instant::now();
        let asked = format!("net get-slowly 100 0 {web}/middle");
        assert_eq!(
            escape.ask(&asked).await,
            format!("ok 200 - {MIDDLE}"),
            "{web}"
        );
        assert!(start.elapsed() > Duration::from_secs(1), "{web}");
    }
}

#[tokio::test]
async fn who_takes_nothing_is_waited_for_as_long_as_who_says_nothing() {
    let mut escape = start().await;
    for web in [web(), secret()] {
        let start = Instant::now();
        let held = format!("net post held 300 {web}/deaf");
        let answer = escape.ask(&held).await;
        assert_eq!(answer, "connection-write-timeout", "{web}");
        assert!(start.elapsed() > Duration::from_millis(300));
        // Whoever takes something is not hurried, though the line holds the
        // plugin back for longer than that.
        let whole = format!("net post whole 300 1500000 {web}/count");
        assert_eq!(escape.ask(&whole).await, "ok 200 - 1500000", "{web}");
    }
}

#[tokio::test]
async fn an_answer_that_came_is_not_lost_with_its_connection() {
    let mut escape = start().await;
    let (web, secret) = (servers().web.port(), servers().secret.port());
    for _ in 0..10 {
        for (scheme, host, path) in [
            ("https", format!("{SECRET_NAME}:{secret}"), "/abrupt"),
            ("http", format!("web.test:{web}"), "/abrupt"),
            ("http", format!("web.test:{web}"), "/more"),
        ] {
            let answer = escape
                .ask(&format!("net get {scheme}://{host}{path}"))
                .await;
            assert_eq!(answer, format!("ok 200 - {path} of {host}"), "{scheme}");
        }
    }
}

#[tokio::test]
async fn an_answer_nobody_reads_keeps_the_place_of_its_connection() {
    let mut escape = start().await;
    // The other side closes them at once, and what it said is still here.
    let answer = escape.ask(&format!("net get-many {}/ 33", web())).await;
    assert_eq!(answer, "32 then connection-limit-reached");
}

#[tokio::test]
async fn far_more_requests_than_connections_do_not_end_the_plugin() {
    let mut escape = start().await;
    let together = format!("net get-together {}/ 200", web());
    let answer = escape.ask(&together).await;
    assert_eq!(answer, "32 then connection-limit-reached");
}

#[tokio::test]
async fn whoever_does_not_finish_to_connect_is_given_up() {
    let mut escape = start().await;
    // It hears the beginning of the encryption and says nothing.
    let mute = format!("https://{SECRET_NAME}:{}", servers().echo.port());
    let start = Instant::now();
    let answer = escape
        .ask(&format!("net get-connected-in 300 {mute}/"))
        .await;
    assert_eq!(answer, "refused connection-timeout");
    let took = start.elapsed();
    assert!(took > Duration::from_millis(300));
    // There is half a minute for whoever does not say how long it waits.
    assert!(took < WEB_CONNECTING / 4, "{took:?}");
}

#[tokio::test]
async fn a_request_keeps_no_long_words_in_the_memory_of_the_server() {
    let mut escape = start().await;
    for (what, most) in [
        ("method", MAX_WEB_METHOD_LEN),
        ("host", MAX_WEB_HOST_LEN),
        ("path", MAX_WEB_PATH_LEN),
    ] {
        for (len, expected) in [
            (most, "ok"),
            (most + 1, "refused ()"),
            (1 << 20, "refused ()"),
        ] {
            let answer = escape.ask(&format!("net post word {what} {len}")).await;
            let expected = expected.trim_end_matches(" ()");
            assert!(answer.starts_with(expected), "{what} {len}: {answer}");
        }
    }
    let count = MAX_WEB_FIELDS_LEN / 1000;
    let answer = escape.ask("net post fields 1000").await;
    let expected = format!("{} then size-exceeded", count - 1);
    assert_eq!(answer, expected);
}

#[tokio::test]
async fn whoever_has_too_many_sets_of_headers_is_ended() {
    let mut escape = start().await;
    let many = MAX_WEB_RESOURCES.to_string();
    let fits = format!("net post empty {many}");
    escape.expect(&[(&fits, &many)]).await;
    escape.tell(1, "net post empty 1");
    let end = escape.ended().await.0;
    assert!(matches!(end, End::Failed(Failure::Trap(_))), "{end:?}");
}
