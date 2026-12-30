//! HTTP (docs/architecture/21-plugins.md, section 4.2).

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use parties_plugin_host::CompileError;
use wit_component::{ComponentEncoder, StringEncoding, dummy_module, embed_component_metadata};
use wit_parser::{LiftLowerAbi, ManglingAndAbi, Resolve};

use crate::common::outside::{BIG, HALT, Names, SECRET_NAME, outside, servers, until};
use crate::common::{Escape, MANIFEST, host};

async fn start(network: &str, names: &Arc<Names>) -> Escape {
    let manifest = format!("{MANIFEST}\n[capabilities]\nnetwork = [{network}]\n");
    let outside = outside(names);
    Escape::start_with(&manifest, move |start| start.outside = outside).await
}

fn hidden() -> SocketAddr {
    servers().hidden.local_addr().expect("its address")
}

#[tokio::test]
async fn a_request_goes_to_a_name_the_manifest_has() {
    let names = Names::new(&[
        ("web.test", &["127.0.0.1"]),
        ("other.test", &["127.0.0.1"]),
        ("inside.test", &["192.168.0.1"]),
        ("turning.test", &["127.0.0.1", "10.0.0.1"]),
    ]);
    let port = servers().web.port();
    let network = r#""web.test", "inside.test", "turning.test", "tcp://other.test:*""#;
    let mut escape = start(network, &names).await;
    for (url, expected) in [
        (
            format!("http://web.test:{port}/hello"),
            format!("ok 200 - /hello of web.test:{port}"),
        ),
        (
            format!("http://WEB.test.:{port}/hello"),
            format!("ok 200 - /hello of web.test.:{port}"),
        ),
        // Allowed for sockets is not allowed for HTTP.
        (
            format!("http://other.test:{port}/"),
            "refused http-request-denied".to_owned(),
        ),
        (
            format!("http://127.0.0.1:{port}/"),
            "refused http-request-denied".to_owned(),
        ),
        (
            format!("http://[::ffff:127.0.0.1]:{port}/"),
            "refused http-request-denied".to_owned(),
        ),
        (
            format!("http://2130706433:{port}/"),
            "refused http-request-uri-invalid".to_owned(),
        ),
        (
            format!("http://web.test@127.0.0.1:{port}/"),
            "refused http-request-uri-invalid".to_owned(),
        ),
        (
            "http://inside.test/".to_owned(),
            "refused destination-ip-prohibited".to_owned(),
        ),
        // It may be reached, but not there.
        (
            format!("http://web.test:{}/", hidden().port()),
            "refused destination-ip-prohibited".to_owned(),
        ),
        // The address that is connected to is the one that was looked at.
        (
            format!("http://turning.test:{port}/"),
            format!("ok 200 - / of turning.test:{port}"),
        ),
        (
            format!("http://turning.test:{port}/"),
            "refused destination-ip-prohibited".to_owned(),
        ),
        (
            format!("ftp://web.test:{port}/"),
            "refused http-protocol-error".to_owned(),
        ),
    ] {
        let answer = escape.ask(&format!("net get {url}")).await;
        assert_eq!(answer, expected, "{url}");
    }
    let tunnel = format!("net tunnel http://web.test:{port}/");
    let answer = escape.ask(&tunnel).await;
    assert_eq!(answer, "refused http-request-method-invalid");
    servers().nobody_came();
}

#[tokio::test]
async fn a_redirect_comes_to_the_plugin_and_is_another_request() {
    let names = Names::new(&[("web.test", &["127.0.0.1"])]);
    let port = servers().web.port();
    let mut escape = start(r#""web.test""#, &names).await;
    let inside = format!("http://{}/", hidden());
    let url = format!("http://web.test:{port}/away?to={inside}");
    let answer = escape.ask(&format!("net get {url}")).await;
    assert_eq!(answer, format!("ok 302 {inside}"));
    let answer = escape.ask(&format!("net get {inside}")).await;
    assert_eq!(answer, "refused http-request-denied");
    // One that leads on to where it may go is not followed either.
    let next = format!("http://web.test:{port}/next");
    let url = format!("http://web.test:{port}/away?to={next}");
    let answer = escape.ask(&format!("net get {url}")).await;
    assert_eq!(answer, format!("ok 302 {next}"));
    servers().nobody_came();
}

#[tokio::test]
async fn https_is_for_whom_the_certificate_names() {
    let names = Names::new(&[
        (SECRET_NAME, &["127.0.0.1"]),
        ("other.test", &["127.0.0.1"]),
    ]);
    let port = servers().secret.port();
    let mut escape = start(r#""*""#, &names).await;
    let answer = escape
        .ask(&format!("net get https://{SECRET_NAME}:{port}/x"))
        .await;
    assert_eq!(answer, format!("ok 200 - /x of {SECRET_NAME}:{port}"));
    let answer = escape
        .ask(&format!("net get https://other.test:{port}/x"))
        .await;
    assert_eq!(answer, "refused tls-certificate-error");
}

/// Lets go of answers nobody read, and asks until there is room again. It
/// answers with what came then, and when that was asked for.
async fn after_many(escape: &mut Escape, web: &str, many: &str, then: &str) -> (String, Instant) {
    let many = format!("net get-many {web}/{many} 100");
    let answer = escape.ask(&many).await;
    assert_eq!(answer, "32 then connection-limit-reached");
    escape.expect(&[("net let-go", "ok")]).await;
    // The connections close in the next moments, one after another.
    let let_go = Instant::now();
    loop {
        let start = Instant::now();
        let answer = escape.ask(&format!("net get {web}/{then}")).await;
        if answer != "refused connection-limit-reached" {
            return (answer, start);
        }
        assert!(let_go.elapsed() < Duration::from_secs(10), "they stay");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

#[tokio::test]
async fn answers_nobody_reads_stay_with_whoever_sends_them() {
    let names = Names::new(&[("web.test", &["127.0.0.1"])]);
    let web = format!("http://web.test:{}", servers().web.port());
    let mut escape = start(r#""web.test""#, &names).await;
    let (answer, start) = after_many(&mut escape, &web, "big", "big").await;
    assert_eq!(answer, format!("ok 200 - {BIG}"));
    // 32 Mbit/s are four million bytes a second, a quarter of a second saved
    // up at most.
    let least = Duration::from_millis(500);
    assert!(start.elapsed() > least, "{:?}", start.elapsed());
    // Nothing comes over these any more that would show they are not wanted.
    // Asked twice, so that the first ones have all come back.
    for _ in 0..2 {
        let (answer, _) = after_many(&mut escape, &web, "stalling", "").await;
        assert!(answer.starts_with("ok 200 - / of "), "{answer}");
        until("all are closed", || {
            servers().stalling.load(Ordering::SeqCst) == 0
        })
        .await;
    }
}

#[tokio::test]
async fn who_says_nothing_is_waited_for_as_long_as_the_plugin_wants() {
    let names = Names::new(&[("web.test", &["127.0.0.1"])]);
    let port = servers().web.port();
    let mut escape = start(r#""web.test""#, &names).await;
    let web = format!("http://web.test:{port}");
    let refused = "refused connection-read-timeout";
    // Before the answer and in the middle of it.
    for path in ["silent", "halting"] {
        let answer = escape
            .ask(&format!("net get-slowly 200 0 {web}/{path}"))
            .await;
        assert_eq!(answer, refused, "{path}");
    }
    // While the plugin does something else nobody waits for more.
    let whole = format!("ok 200 - /halting of web.test:{port}");
    let nap = HALT.as_millis() * 2 / 3;
    let answer = escape
        .ask(&format!("net get-slowly 900 {nap} {web}/halting"))
        .await;
    assert_eq!(answer, whole);
}

#[tokio::test]
async fn an_answer_with_endless_headers_is_refused() {
    let names = Names::new(&[("web.test", &["127.0.0.1"])]);
    let port = servers().web.port();
    let mut escape = start(r#""web.test""#, &names).await;
    let answer = escape
        .ask(&format!("net get http://web.test:{port}/long"))
        .await;
    assert!(answer.starts_with("refused http-"), "{answer}");
}

/// A server part that imports this interface as well.
fn importing(package: &str, interface: &str) -> Vec<u8> {
    let mut resolve = Resolve::default();
    let wit = concat!(env!("CARGO_MANIFEST_DIR"), "/../parties-plugin-api/wit");
    resolve.push_dir(wit).expect("our interface");
    let source = format!("package {package};\ninterface {interface} {{ go: func() -> u32; }}\n");
    resolve.push_str("other.wit", &source).expect("the other");
    let (name, version) = package.split_once('@').expect("a version");
    let world = format!(
        "package test:it;
        world it {{
            import {name}/{interface}@{version};
            use parties:plugin/events@1.0.0.{{event}};
            export run: async func(events: stream<event>) -> result<_, string>;
        }}"
    );
    let package = resolve.push_str("it.wit", &world).expect("the world");
    let world = resolve.select_world(&[package], Some("it")).expect("it");
    let abi = ManglingAndAbi::Legacy(LiftLowerAbi::Sync);
    let mut module = dummy_module(&resolve, world, abi);
    embed_component_metadata(&mut module, &resolve, world, StringEncoding::UTF8).expect("types");
    let encoder = ComponentEncoder::default().module(&module);
    encoder.expect("a module").encode().expect("a component")
}

#[tokio::test]
async fn who_needs_the_older_http_or_something_unknown_does_not_start() {
    for (package, interface) in [
        ("wasi:http@0.2.6", "outgoing-handler"),
        ("somebody:else@1.0.0", "thing"),
    ] {
        let compiled = host().compile(importing(package, interface)).await;
        let Err(CompileError::Missing(what)) = compiled else {
            panic!("{package}: {compiled:?}");
        };
        let name = package.split('@').next().expect("a name");
        assert!(what.contains(name), "{what}");
    }
}

#[tokio::test]
async fn what_is_no_component_does_not_compile() {
    for code in [
        &b""[..],
        b"\0asm\x01\0\0\0",
        b"\0asm\x0d\0\x01\0",
        b"no code",
    ] {
        let compiled = host().compile(code.to_vec()).await;
        assert!(compiled.is_err(), "{code:?}");
    }
}
