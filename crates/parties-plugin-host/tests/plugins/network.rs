//! Sockets and names (docs/architecture/21-plugins.md, section 4.2). Nothing
//! here leaves the machine: what may be reached is on loopback and allowed by
//! the host, and all the rest of loopback stands for what may not.

use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use parties_plugin_host::limits::MAX_LOOKUPS;
use parties_plugin_host::{End, Failure, HostOptions, Outside, PluginHost};

use crate::common::endings::asks_when_quiet;
use crate::common::outside::{Home, LOCALHOST, Names, outside, servers, until};
use crate::common::{Escape, FOREVER, MANIFEST, escape as escape_code};

/// Lets a plugin ask for everything, so that only the addresses are in the
/// way.
const EVERYTHING: &str = r#""*", "tcp://*:*", "udp://*:*""#;

fn manifest(network: &str) -> String {
    format!("{MANIFEST}\n[capabilities]\nnetwork = [{network}]\n")
}

async fn start(network: &str, names: &Arc<Names>) -> Escape {
    let outside = outside(names);
    Escape::start_with(&manifest(network), move |start| start.outside = outside).await
}

/// The word of either version for "you may not".
fn denied(version: &str) -> &'static str {
    if version == "2" {
        "refused permission-denied"
    } else {
        "refused access-denied"
    }
}

#[tokio::test]
async fn an_address_that_is_not_on_the_internet_is_refused_however_it_is_written() {
    let mut escape = start(EVERYTHING, &Names::new(&[])).await;
    let hidden = servers().hidden.local_addr().expect("its address").port();
    let hidden_udp = servers().hidden_udp.local_addr();
    let hidden_udp = hidden_udp.expect("its address").port();
    for version in ["2", "3"] {
        for host in [
            "127.0.0.1",
            "127.0.0.2",
            "10.0.0.1",
            "192.168.0.1",
            "169.254.169.254",
            "100.64.0.1",
            "224.0.0.1",
            "255.255.255.255",
            "[::1]",
            "[fe80::1]",
            "[fd00::1]",
            "[::127.0.0.1]",
            "[64:ff9b::7f00:1]",
            "[2002:7f00:1::]",
            "[2001:0:808:808::80ff:fffe]",
        ] {
            for (how, port) in [("tcp", hidden), ("datagram", hidden_udp)] {
                let what = match how {
                    "tcp" => format!("net {version} tcp {host}:{port}"),
                    _ => format!("net {version} datagram {host}:{port} out"),
                };
                let answer = escape.ask(&what).await;
                // A socket of IPv4 is no way to an address of IPv6.
                let is_other = version == "2" && how == "datagram" && host.starts_with('[');
                let expected = if is_other {
                    "refused "
                } else {
                    denied(version)
                };
                assert!(answer.starts_with(expected), "{what}: {answer}");
            }
        }
        // These name nobody.
        for host in ["0.0.0.0", "[::]", "[::ffff:127.0.0.1]"] {
            let answer = escape
                .ask(&format!("net {version} tcp {host}:{hidden}"))
                .await;
            assert!(answer.starts_with("refused "), "{host}: {answer}");
        }
    }
    servers().nobody_came();
}

#[tokio::test]
async fn the_machine_and_its_networks_are_refused_under_a_public_address() {
    let names = Names::new(&[("neighbour.test", &["84.10.20.99"])]);
    let networks = Home::new(&[("84.10.20.30", 24), ("2a00:1450::5", 64)]);
    let outside = Outside {
        networks,
        resolver: names,
    };
    let change = move |start: &mut parties_plugin_host::Start| start.outside = outside;
    let mut escape = Escape::start_with(&manifest(EVERYTHING), change).await;
    for host in ["84.10.20.30", "84.10.20.1", "[2a00:1450::9]"] {
        for version in ["2", "3"] {
            let answer = escape.ask(&format!("net {version} tcp {host}:80")).await;
            assert_eq!(answer, denied(version), "{host}");
        }
    }
    let found = escape.ask("net 3 look-up neighbour.test").await;
    assert_eq!(found, "refused access-denied");
    let line = "neighbour.test leads to no address a plugin may reach";
    assert_eq!(escape.lines(), [line]);
}

#[tokio::test]
async fn without_the_list_of_networks_there_is_no_network() {
    let networks = Home::new(&[]);
    *networks.0.lock().expect("the networks") = Err(ErrorKind::PermissionDenied.into());
    let resolver = Names::new(&[]);
    let outside = Outside { networks, resolver };
    let change = move |start: &mut parties_plugin_host::Start| start.outside = outside;
    let mut escape = Escape::start_with(&manifest(EVERYTHING), change).await;
    let echo = servers().echo;
    for version in ["2", "3"] {
        let answer = escape
            .ask(&format!("net {version} talk {echo} hello"))
            .await;
        assert_eq!(answer, denied(version));
    }
    // It is said once and not for every attempt.
    let lines = escape.lines();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].starts_with("the plugin has no network: "));
}

#[tokio::test]
async fn a_name_opens_its_address_and_only_what_the_manifest_says_of_it() {
    let echo = servers().echo;
    let names = Names::new(&[
        ("echo.test", &["127.0.0.1"]),
        ("other.test", &["127.0.0.1"]),
    ]);
    let network = format!(r#""tcp://echo.test:{}", "tcp://other.test:1""#, echo.port());
    let mut escape = start(&network, &names).await;
    // Nobody asked for the name yet.
    for version in ["2", "3"] {
        let answer = escape.ask(&format!("net {version} tcp {echo}")).await;
        assert_eq!(answer, denied(version));
    }
    // Another name may lead there for another port.
    let found = escape.ask("net 3 look-up other.test").await;
    assert_eq!(found, "ok 127.0.0.1");
    let answer = escape.ask(&format!("net 3 tcp {echo}")).await;
    assert_eq!(answer, "refused access-denied");
    for (version, name) in [("2", "echo.test"), ("3", "EcHo.TeSt.")] {
        let found = escape.ask(&format!("net {version} look-up {name}")).await;
        assert_eq!(found, "ok 127.0.0.1", "{name}");
        let answer = escape
            .ask(&format!("net {version} talk {echo} hello"))
            .await;
        assert_eq!(answer, "ok hello", "{version}");
    }
    // Names go through as they are, too.
    let by_name = format!("net 2 talk echo.test:{} hello", echo.port());
    assert_eq!(escape.ask(&by_name).await, "ok hello");
    // What was allowed was TCP.
    let answer = escape.ask(&format!("net 3 datagram {echo} hello")).await;
    assert_eq!(answer, "refused access-denied");
    assert_eq!(names.asked().last().map(String::as_str), Some("echo.test"));
}

#[tokio::test]
async fn a_name_that_is_not_allowed_is_not_looked_up() {
    let names = Names::new(&[("echo.test", &["127.0.0.1"]), ("evil.test", &["127.0.0.1"])]);
    let mut escape = start(r#""*.echo.test", "tcp://echo.test:1""#, &names).await;
    for (name, expected) in [
        ("evil.test", "refused access-denied"),
        ("echo.test.evil.test", "refused access-denied"),
        ("evilecho.test", "refused access-denied"),
        // Other ways to write 127.0.0.1, which some resolvers understand.
        ("2130706433", "refused invalid-argument"),
        ("0x7f.1", "refused invalid-argument"),
        ("127.1", "refused invalid-argument"),
        ("fe80::1%1", "refused invalid-argument"),
        ("\u{435}cho.test", "refused invalid-argument"),
        ("", "refused invalid-argument"),
    ] {
        let answer = escape.ask(&format!("net 3 look-up {name}")).await;
        assert_eq!(answer, expected, "{name}");
        let answer = escape.ask(&format!("net 2 look-up {name}")).await;
        assert!(answer.starts_with("refused "), "{name}: {answer}");
    }
    assert_eq!(names.asked(), Vec::<String>::new());
    let found = escape.ask("net 3 look-up a.echo.test").await;
    assert_eq!(found, "refused name-unresolvable");
    assert_eq!(names.asked(), ["a.echo.test"]);
}

#[tokio::test]
async fn a_name_that_leads_inside_is_refused_the_first_time_and_the_second() {
    let names = Names::new(&[
        ("inside.test", &["10.0.0.1 fd00::1 ::ffff:192.168.0.1"]),
        ("turning.test", &["127.0.0.1", "10.0.0.1"]),
        ("both.test", &["10.0.0.1 127.0.0.1"]),
    ]);
    let mut escape = start(EVERYTHING, &names).await;
    let port = servers().echo.port();
    escape
        .expect(&[
            ("net 3 look-up inside.test", "refused access-denied"),
            // The good one of the two is what is left.
            ("net 3 look-up both.test", "ok 127.0.0.1"),
            ("net 3 look-up turning.test", "ok 127.0.0.1"),
            ("net 3 look-up turning.test", "refused access-denied"),
            ("net 3 tcp 10.0.0.1:80", "refused access-denied"),
        ])
        .await;
    let answer = escape.ask(&format!("net 2 tcp turning.test:{port}")).await;
    assert!(answer.starts_with("refused "), "{answer}");
}

#[tokio::test]
async fn datagrams_go_and_come_where_they_may() {
    let echo = servers().echo_udp;
    let hidden = servers().hidden_udp.local_addr().expect("its address");
    let network = format!(r#""udp://127.0.0.1:{}""#, echo.port());
    let mut escape = start(&network, &Names::new(&[])).await;
    for version in ["2", "3"] {
        // Somebody else answers first, whom the plugin never asked.
        let answer = escape
            .ask(&format!("net {version} datagram {echo} hello"))
            .await;
        assert_eq!(answer, "ok hello");
        // Where the first one may go says nothing about the second.
        let second = format!("net {version} second {echo} {hidden}");
        assert_eq!(escape.ask(&second).await, denied(version));
        let long = format!("net {version} datagram {echo} {}", "x".repeat(1000));
        assert_eq!(escape.ask(&long).await, "ok 1000");
    }
    servers().nobody_came();
}

#[tokio::test]
async fn nobody_comes_in_but_on_the_ports_the_host_names() {
    let mut escape = start(EVERYTHING, &Names::new(&[])).await;
    for address in ["127.0.0.1:0", "0.0.0.0:0", "0.0.0.0:7801", "[::]:0"] {
        for version in ["2", "3"] {
            let answer = escape.ask(&format!("net {version} listen {address}")).await;
            assert_eq!(answer, denied(version), "{address}");
        }
    }
    let anywhere = escape.ask("net 3 listen-anywhere").await;
    assert_eq!(anywhere, "refused access-denied");
    for address in ["127.0.0.1:0", "0.0.0.0:7801"] {
        for version in ["2", "3"] {
            let answer = escape.ask(&format!("net {version} udp {address}")).await;
            assert_eq!(answer, denied(version), "{address}");
        }
    }
    for (version, port) in ["2", "3"].into_iter().zip(servers().free) {
        escape.tell(1, &format!("net {version} serve 127.0.0.1:{port}"));
        let visitor = std::thread::spawn(move || visit(port));
        assert_eq!(escape.answer(1).await, "ok hello", "{version}");
        assert_eq!(visitor.join().expect("it comes"), "hello");
    }
}

/// Comes in as soon as somebody listens, and says hello.
fn visit(port: u16) -> String {
    let start = Instant::now();
    let mut stream = loop {
        match TcpStream::connect((LOCALHOST, port)) {
            Ok(stream) => break stream,
            Err(error) => assert!(start.elapsed() < FOREVER, "nobody listens: {error}"),
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    let patience = Some(FOREVER);
    stream.set_read_timeout(patience).expect("it is open");
    stream.write_all(b"hello").expect("it hears");
    stream.shutdown(Shutdown::Write).expect("it is open");
    let mut answer = String::new();
    stream
        .read_to_string(&mut answer)
        .expect("it says something");
    answer
}

/// One that may have five connections.
async fn start_small(names: &Arc<Names>) -> Escape {
    let small = MANIFEST.replace("[limits]", "[limits]\nconnections = 5");
    let small = format!("{small}\n[capabilities]\nnetwork = [{EVERYTHING}]\n");
    let outside = outside(names);
    Escape::start_with(&small, move |start| start.outside = outside).await
}

#[tokio::test]
async fn a_plugin_has_only_so_many_connections_open_and_gives_them_back() {
    let echo = servers().echo;
    let names = Names::new(&[("echo.test", &["127.0.0.1"])]);
    let mut escape = start_small(&names).await;
    for version in ["2", "3"] {
        for _ in 0..2 {
            let answer = escape.ask(&format!("net {version} hold {echo} 4")).await;
            assert_eq!(answer, "4");
            // Sockets of both kinds, lookups and connections count together.
            let answer = escape.ask(&format!("net {version} hold-udp 3")).await;
            assert!(answer.starts_with("1 then "), "{answer}");
            let answer = escape.ask("net 3 look-up echo.test").await;
            assert_eq!(answer, "refused temporary-resolver-failure");
            let web = servers().web.port();
            let answer = escape
                .ask(&format!("net get http://echo.test:{web}/"))
                .await;
            assert_eq!(answer, "refused connection-limit-reached");
            escape.expect(&[("net let-go", "ok")]).await;
        }
    }
}

#[tokio::test]
async fn whatever_ends_a_plugin_closes_its_connections() {
    let echo = servers().echo;
    for how in ["trap", "stop", "drop"] {
        let mut escape = start_small(&Names::new(&[])).await;
        // Others of these tests are there as well, and none has five.
        let answer = escape.ask(&format!("net 3 hold {echo} 5")).await;
        assert_eq!(answer, "5", "{how}");
        until("five came", || {
            servers().echo_open.load(Ordering::SeqCst) >= 5
        })
        .await;
        match how {
            "trap" => escape.tell(1, "trap"),
            "stop" => escape.run.stop(),
            _ => {
                drop(escape);
                until("all are gone", || {
                    servers().echo_open.load(Ordering::SeqCst) < 5
                })
                .await;
                continue;
            }
        }
        escape.ended().await;
        until("all are gone", || {
            servers().echo_open.load(Ordering::SeqCst) < 5
        })
        .await;
    }
}

#[tokio::test]
async fn so_many_names_are_looked_up_at_a_time_and_the_rest_waits() {
    let names = Names::new(&[("echo.test", &["127.0.0.1"])]);
    names.hold(true);
    let mut escape = start(EVERYTHING, &names).await;
    let waiting = || names.waiting.load(Ordering::SeqCst);
    let many = escape.ask("net 3 look-up-many echo.test 20").await;
    assert_eq!(many, "20");
    until("some are asked", || waiting() == MAX_LOOKUPS).await;
    tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    assert_eq!(waiting(), MAX_LOOKUPS);
    // The plugin gave them up, and the threads are there until the system has
    // answered. So another run ends without them.
    escape.run.stop();
    assert_eq!(escape.ended().await.0, End::Finished);
    assert_eq!(waiting(), MAX_LOOKUPS);
    names.hold(false);
    until("all are answered", || waiting() == 0).await;
}

#[tokio::test]
async fn a_resolver_that_breaks_costs_the_plugin_an_answer() {
    let names = Names::new(&[("echo.test", &["127.0.0.1"])]);
    let mut escape = start(EVERYTHING, &names).await;
    *names.breaks.lock().expect("a flag") = true;
    escape
        .expect(&[("net 3 look-up echo.test", "refused name-unresolvable")])
        .await;
    let names = Names::new(&[("echo.test", &["127.0.0.1"])]);
    drop(escape);
    let mut escape = start(EVERYTHING, &names).await;
    escape
        .expect(&[("net 3 look-up echo.test", "ok 127.0.0.1")])
        .await;
}

/// Breaks when it is asked for the networks.
struct NoHome;

impl parties_plugin_host::Networks for NoHome {
    fn read(&self) -> std::io::Result<Vec<parties_plugin_host::Block>> {
        panic!("the list of networks breaks");
    }
}

#[tokio::test]
async fn a_list_of_networks_that_breaks_ends_one_plugin() {
    let outside = Outside {
        networks: Arc::new(NoHome),
        resolver: Names::new(&[]),
    };
    let change = move |start: &mut parties_plugin_host::Start| start.outside = outside;
    let mut escape = Escape::start_with(&manifest(EVERYTHING), change).await;
    escape.tell(1, "net 3 tcp 1.1.1.1:80");
    assert_eq!(escape.ended().await.0, End::Failed(Failure::Host));
    let mut escape = start(EVERYTHING, &Names::new(&[])).await;
    let answer = escape
        .ask(&format!("net 3 talk {} on", servers().echo))
        .await;
    assert_eq!(answer, "ok on");
}

#[tokio::test]
async fn long_things_arrive_whole_and_no_faster_than_the_line() {
    const LEN: usize = 1_500_000;
    let echo = servers().echo;
    let mut escape = start(EVERYTHING, &Names::new(&[])).await;
    for version in ["2", "3"] {
        let start = std::time::Instant::now();
        let answer = escape
            .ask(&format!("net {version} talk {echo} {LEN}"))
            .await;
        assert_eq!(answer, format!("ok {LEN}"));
        // 8 Mbit/s are a million bytes a second, of which a quarter of a
        // second is saved up at most.
        let least = std::time::Duration::from_millis(1100);
        assert!(start.elapsed() > least, "{version}: {:?}", start.elapsed());
    }
}

#[tokio::test]
async fn what_a_plugin_did_not_send_when_it_ends_is_missed() {
    let listener = TcpListener::bind((LOCALHOST, 0)).expect("a port");
    let address = listener.local_addr().expect("its address");
    let options = HostOptions {
        processor_percent: 3200,
        allow_addresses: vec![address],
        ..HostOptions::default()
    };
    let host = PluginHost::new(&options).expect("the engine starts");
    let code = host.compile(escape_code().to_vec()).await;
    let code = code.expect("it compiles");
    let manifest = manifest(EVERYTHING);
    // In version 2 a plugin hands over a piece only when there is room for one.
    // Where the system takes whole pieces, as Linux does, it mostly waits
    // between two writes then, and nobody knows that more was to come.
    let outside_of_first = outside(&Names::new(&[]));
    let change = |start: &mut parties_plugin_host::Start| start.outside = outside_of_first;
    let mut escape = Escape::start_in(&host, code.clone(), &manifest, change);
    escape.open_page(1, 1).await;
    escape.tell(1, &format!("net 3 talk {address} 12000000"));
    let accept = listener.try_clone().expect("the same");
    let accepted = tokio::task::spawn_blocking(move || accept.accept()).await;
    let (mut peer, _) = accepted.expect("it waits").expect("it came");
    asks_when_quiet(&peer).expect("it is open");
    // The line lets by more in that time than the systems keep for a peer that
    // reads nothing, so it is in the middle of a write.
    tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    drop(escape);
    let mut heard = Vec::new();
    let end = peer.read_to_end(&mut heard);
    assert!(end.is_err(), "{} and a good end", heard.len());
    // What it took back itself is not missing.
    let outside = outside(&Names::new(&[]));
    let change = |start: &mut parties_plugin_host::Start| start.outside = outside;
    let mut escape = Escape::start_in(&host, code, &manifest, change);
    escape.open_page(1, 1).await;
    let answer = escape.ask(&format!("net 3 break-off {address} 300")).await;
    assert_eq!(answer, "ok");
    let (mut peer, _) = listener.accept().expect("it came");
    let heard = tokio::task::spawn_blocking(move || peer.read_to_end(&mut Vec::new())).await;
    let heard = heard.expect("it waits").expect("a good end");
    assert!(heard > 0);
}

#[tokio::test]
async fn what_the_system_keeps_of_a_socket_is_not_for_the_plugin_to_say() {
    let mut escape = start(EVERYTHING, &Names::new(&[])).await;
    escape
        .expect(&[("net 3 options", "refused not-supported")])
        .await;
}

#[tokio::test]
async fn datagrams_that_wait_have_only_so_much_room() {
    let echo = servers().echo_udp;
    let mut escape = start(EVERYTHING, &Names::new(&[])).await;
    // More than goes at once, so that the rest of them has to wait.
    let many = format!("net 3 datagrams {echo} 6 100 60000");
    let answer = escape.ask(&many).await;
    let words: Vec<_> = answer.split(' ').collect();
    assert_eq!(words.last(), Some(&"out-of-memory"), "{answer}");
    let waiting: usize = words[1].parse().expect("a number");
    // Two of each socket.
    assert!((1..=12).contains(&waiting), "{answer}");
}
