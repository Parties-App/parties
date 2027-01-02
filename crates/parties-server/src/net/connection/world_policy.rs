//! The world as the admission policy of a connection
//! (`docs/architecture/06-server-design.md` section 3).

use core::net::IpAddr;
use std::sync::Arc;

use parties_transport::Refusal;
use parties_transport::handshake::server::{
    Admission, AdmissionPolicy, AdmissionRequest, ServerHandshakeError,
};
use tokio::sync::oneshot;

use crate::net::command::{AdmitReply, Command, SessionGuard};
use crate::net::outbox::Outbox;
use crate::net::{Counters, Shared};

/// The world as the transport's admission policy.
pub(super) struct WorldPolicy {
    shared: Arc<Shared>,
    address: IpAddr,
    /// The session the world admitted.
    pub admitted: Option<(Arc<Outbox>, SessionGuard)>,
    /// The last login was refused for how many members its address has made
    /// ([`crate::net::limits::MAX_NEW_IDENTITIES_PER_ADDRESS`]).
    too_many_newcomers: bool,
    /// The connection was turned down for its login.
    pub is_turned_down: bool,
}

impl WorldPolicy {
    /// The policy for one connection from `address`.
    pub const fn new(shared: Arc<Shared>, address: IpAddr) -> Self {
        Self {
            shared,
            address,
            admitted: None,
            too_many_newcomers: false,
            is_turned_down: false,
        }
    }
}

impl AdmissionPolicy for WorldPolicy {
    async fn admit(&mut self, request: AdmissionRequest) -> Admission {
        let (reply, answer) = oneshot::channel();
        let command = Command::Admit {
            request: Box::new(request),
            reply,
        };
        if self.shared.world.send(command).await.is_err() {
            return Admission::Refuse(Refusal::ServerFull);
        }
        let answer = answer.await;
        self.too_many_newcomers = matches!(answer, Ok(AdmitReply::TooManyNewcomers));
        match answer {
            Ok(AdmitReply::Admitted {
                ok,
                ready,
                outbox,
                guard,
            }) => {
                self.admitted = Some((outbox, guard));
                Admission::admit(ok, ready)
            }
            Ok(AdmitReply::Refused(refusal)) => Admission::Refuse(refusal),
            // A join code is what still admits this newcomer.
            Ok(AdmitReply::TooManyNewcomers) => Admission::Refuse(Refusal::JoinRequired),
            Err(_) => Admission::Refuse(Refusal::ServerFull),
        }
    }

    /// A login that was turned down is counted as one whatever the reason;
    /// only some reasons are held against the address. That others behind
    /// the address joined today is not: a member there signs in without a
    /// delay.
    fn turned_down(&mut self, error: &ServerHandshakeError) {
        self.is_turned_down = true;
        Counters::add(&self.shared.counters.auth_failed);
        if error.is_failed_authentication() && !self.too_many_newcomers {
            let now = self.shared.now_us();
            self.shared.table().login_failed(self.address, now);
        }
    }
}
