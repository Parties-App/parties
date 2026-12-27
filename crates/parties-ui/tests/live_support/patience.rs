//! How long the tests wait, and what the engine and the servers of the
//! tests are told about waiting.

use core::future::Future;
use core::time::Duration;

use parties_core::{EngineConfig, ReconnectPolicy};
use parties_transport::{ClientConfig, ServerConfig};

/// The longest any step of a test may take. Far above what loopback needs,
/// so that a slow machine does not fail a test, and far below forever.
///
/// A minute: the tests of a file run side by side, each with a server, an
/// engine and a runtime of four threads, and a build may run next to
/// them. A step that takes 50 ms alone was seen to take more than ten
/// seconds then, and nothing a test asserts is about how long a step
/// took: this only bounds a wait for something that has to happen.
///
/// The sign-in has clocks of its own at both ends, which end it when they
/// run out. No test here is about them, and a process that gets no processor
/// for a while met them: the server's ten seconds were over before the client
/// had read its key. So they are set to this bound ([`patient_server`],
/// [`config`]), and a sign-in takes what it takes.
pub const STEP: Duration = Duration::from_secs(60);

/// Awaits `future`, and fails the test when it does not finish in time,
/// with the line that waited for it.
#[track_caller]
pub fn soon<T>(future: impl Future<Output = T>) -> impl Future<Output = T> {
    let step = core::panic::Location::caller();
    async move {
        match tokio::time::timeout(STEP, future).await {
            Ok(done) => done,
            Err(_) => panic!("the step at {step} did not finish in time"),
        }
    }
}

/// How often a test looks at the window again while it waits.
pub const POLL: Duration = Duration::from_millis(5);

/// A reconnect policy with waits short enough for a test and no flap
/// guard in the way.
fn quick_reconnect() -> ReconnectPolicy {
    ReconnectPolicy {
        first_delay: Duration::from_millis(20),
        backoff_base: Duration::from_millis(20),
        max_delay: Duration::from_millis(200),
        flap_window: Duration::ZERO,
        max_flaps: 4,
        rate_limited_delay: Duration::from_millis(100),
    }
}

/// A server that waits for the sign-in as long as a test does ([`STEP`]).
pub fn patient_server() -> ServerConfig {
    ServerConfig {
        auth_deadline: STEP,
        ..ServerConfig::default()
    }
}

/// An engine that waits for a server as long as a test does ([`STEP`]), and
/// reconnects quickly.
pub fn config() -> EngineConfig {
    EngineConfig {
        transport: ClientConfig {
            handshake_timeout: STEP,
            ..ClientConfig::default()
        },
        reconnect: quick_reconnect(),
        ..EngineConfig::default()
    }
}
