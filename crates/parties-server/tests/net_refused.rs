//! A refused login is held against its address from the moment the server
//! refuses it (`docs/architecture/04-connection-security.md` section 6.1),
//! whether or not the client is still there to take the answer.

mod wire;

use core::time::Duration;

use parties_proto::v2::{self, client_frame::Body};
use parties_server::net::limits::NetLimits;
use parties_server::outcome::Outcome;
use parties_transport::{ConnectError, ServerConfig, ServerTrust};
use wire::{
    TempDir, TestServer, claim, client_endpoint, code, sign_in, soon, start_with, transport,
};

/// Longer than the test may take: what waits for this never ends in it.
const NEVER: Duration = Duration::from_secs(600);

const BANNED: u8 = 2;

/// The value of a metric without labels, or with the labels in `name`.
fn metric(server: &TestServer, name: &str) -> u64 {
    let text = server.server.metrics_text();
    let value = text
        .lines()
        .find_map(|line| line.strip_prefix(name)?.strip_prefix(' '));
    value.expect("the metric").parse().expect("a number")
}

/// A program that signs in and ends before it is answered: nothing tells the
/// server that it is gone. The world must be held up meanwhile.
fn dies_unanswered(server: &TestServer) {
    let program = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    program.block_on(async {
        let asked = async {
            while metric(server, "parties_world_queue") == 0 {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        };
        tokio::select! {
            answer = sign_in(server, BANNED, None) => panic!("answered: {:?}", answer.err()),
            () = soon(asked) => {}
        }
    });
}

/// Whether the server refuses the next connection of this address.
async fn is_refused(server: &TestServer) -> bool {
    let trust = ServerTrust::pinned(server.key.public_key());
    match soon(client_endpoint().connect(server.address, &trust)).await {
        Ok(_) => false,
        Err(ConnectError::Refused) => true,
        Err(error) => panic!("neither connected nor refused: {error}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_refused_login_counts_although_its_client_never_takes_the_answer() {
    let dir = TempDir::new("refused");
    let limits = NetLimits {
        auth_backoff_base: NEVER,
        auth_backoff_max: NEVER,
        ..NetLimits::default()
    };
    // The server waits for the client to take the answer, and waits on.
    let patient = ServerConfig {
        auth_deadline: NEVER,
        refusal_linger: NEVER,
        ..transport()
    };
    let server = start_with(dir.path(), limits, patient);
    let mut owner = claim(&server, 1).await;
    let text = owner.create_code().await;
    let member = sign_in(&server, BANNED, Some(code(&text))).await;
    let mut member = member.expect("admitted");
    // The server goes on with a session after the client has its answer.
    // Once it answers a request, all it had to ask the world for this one is
    // asked, and the next that waits for the world is the login below.
    let report = Body::LinkReport(v2::LinkReport::default());
    member.ok(report).await;
    let ban = v2::BanMember {
        user_id: member.me(),
        ..v2::BanMember::default()
    };
    owner.ok(Body::BanMember(ban)).await;
    assert!(!is_refused(&server).await, "nothing was refused yet");

    let (held, is_held) = tokio::sync::oneshot::channel();
    let (release, released) = std::sync::mpsc::channel::<()>();
    let world = server.server.with_world(move |_, _| {
        let _ = held.send(());
        let _ = released.recv();
        ((), Outcome::default())
    });
    let client = async {
        is_held.await.expect("the world is held up");
        tokio::task::block_in_place(|| dies_unanswered(&server));
        drop(release);
    };
    let (world, ()) = tokio::join!(world, client);
    world.expect("the world goes on");

    soon(async {
        while !is_refused(&server).await {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    let refused = metric(
        &server,
        "parties_admission_total{decision=\"refused_backoff\"}",
    );
    assert_eq!(refused, 1, "for the delay, and for nothing else");
    soon(server.server.shutdown()).await.expect("stopped");
}
