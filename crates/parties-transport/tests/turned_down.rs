//! An admission policy learns that a login is turned down before the client
//! does: when the client reads the answer, whoever counts failed logins has
//! counted this one.

mod common;

use core::future::Future;
use core::time::Duration;
use std::sync::{Arc, Mutex};

use common::{
    SERVER, TestServer, USER, client, client_info, connect, key, raw, served, server_config, soon,
};
use parties_proto::v2::AuthRefusalReason;
use parties_transport::handshake::client::{Authentication, Login};
use parties_transport::handshake::server::{
    Admission, AdmissionPolicy, AdmissionRequest, LoginError, ServerHandshakeError,
};
use parties_transport::{Refusal, ServerConfig};

/// A server whose deadline to sign in no stall of the machine reaches.
fn server() -> TestServer {
    let config = ServerConfig {
        auth_deadline: Duration::from_secs(600),
        ..server_config()
    };
    TestServer::with(SERVER, config)
}

/// Refuses everybody, and keeps what it was told.
#[derive(Clone)]
struct Refusing {
    refusal: Refusal,
    told: Arc<Mutex<Vec<ServerHandshakeError>>>,
}

impl Refusing {
    fn new(refusal: Refusal) -> Self {
        Self {
            refusal,
            told: Arc::default(),
        }
    }

    fn told(&self) -> Vec<ServerHandshakeError> {
        self.told.lock().expect("what was told").clone()
    }
}

impl AdmissionPolicy for Refusing {
    fn admit(&mut self, _request: AdmissionRequest) -> impl Future<Output = Admission> + Send {
        core::future::ready(Admission::Refuse(self.refusal))
    }

    fn turned_down(&mut self, error: &ServerHandshakeError) {
        self.told.lock().expect("what was told").push(error.clone());
    }
}

/// Signs in until the connection is good for no other attempt, and looks at
/// what the policy knows each time an answer has arrived.
async fn told_at_each_answer(refusal: Refusal) -> Vec<usize> {
    let server = server();
    let policy = Refusing::new(refusal);
    let task = server.serve(policy.clone());
    let endpoint = client();
    let mut greeted = soon(connect(&endpoint, &server).await.hello(&client_info()))
        .await
        .expect("greeted");
    let mut told = Vec::new();
    loop {
        let answer = soon(greeted.authenticate(&key(USER), &Login::default())).await;
        let Authentication::Refused(refused) = answer.expect("an answer") else {
            panic!("everybody is refused");
        };
        told.push(policy.told().len());
        match refused.retry {
            Some(again) => greeted = *again,
            None => break,
        }
    }
    let error = served(task).await.expect_err("refused");
    assert_eq!(policy.told(), [error], "told what the handshake ends with");
    told
}

#[tokio::test]
async fn a_refusal_is_told_once_and_before_the_client_reads_it() {
    let banned = Refusal::Banned { expires_at_ms: 0 };
    assert_eq!(told_at_each_answer(banned).await, [1]);
    // Two more attempts are allowed: only the last answer ends it.
    assert_eq!(told_at_each_answer(Refusal::JoinRequired).await, [0, 0, 1]);
}

#[tokio::test]
async fn a_login_that_does_not_verify_is_told_before_the_client_reads_it() {
    let server = server();
    let policy = Refusing::new(Refusal::ServerFull);
    let task = server.serve(policy.clone());
    let peer = raw::connect(server.address).await;
    let mut control = raw::Control::open(&peer.connection).await;
    raw::greet(&mut control).await;
    control
        .send(&raw::authenticate_with(&key(USER).public_key(), &[0; 64]))
        .await;
    assert_eq!(
        raw::auth_result(&mut control).await,
        Err(AuthRefusalReason::BadSignature as i32)
    );
    let invalid = ServerHandshakeError::BadLogin(LoginError::InvalidSignature);
    assert_eq!(policy.told(), [invalid]);
    served(task).await.expect_err("refused");
}
