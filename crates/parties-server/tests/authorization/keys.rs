//! The keys of an account: linking one, removing one, and how many there may
//! be.

use parties_identity::LinkStatement;
use parties_proto::bytes::Bytes;
use parties_proto::v2::{self, StatusCode, client_frame::Body, response::Payload};

use super::common::{self, Client, Harness, exporter, key, public_key};
use super::{Fixture, SPARE_KEY, fixture};

impl Fixture {
    pub fn link_key_request(&self, seed: u8) -> Body {
        let statement = LinkStatement::new(
            &exporter(self.actor.seed),
            &self.h.world.config().server_identity,
            &public_key(self.actor.seed),
            &public_key(seed),
        )
        .expect("two different keys");
        let proof = statement
            .sign_with_new_key(&key(seed))
            .expect("the new key signs");
        Body::LinkKey(v2::LinkKey {
            key: Some(identity_key(seed)),
            proof: Bytes::copy_from_slice(proof.as_bytes()),
            webauthn: None,
            label: "spare".to_owned(),
        })
    }
}

pub fn identity_key(seed: u8) -> v2::IdentityKey {
    v2::IdentityKey {
        algorithm: v2::KeyAlgorithm::Ed25519 as i32,
        public_key: Bytes::copy_from_slice(public_key(seed).as_bytes()),
    }
}

#[test]
fn a_key_is_linked_with_a_proof_for_this_connection_and_the_last_key_stays() {
    let mut f = fixture();
    let list = |h: &mut Harness, client: Client| match h.ok(client, Body::ListKeys(v2::ListKeys {}))
    {
        Some(Payload::ListKeys(result)) => result.keys,
        other => panic!("not a list of keys: {other:?}"),
    };
    let keys = list(&mut f.h, f.actor);
    assert_eq!(keys.len(), 1);
    assert!(keys[0].current);
    assert_eq!(keys[0].last_used_at_ms, f.h.now.0);

    // A proof made by another key, or for another connection, or for
    // another server, does not verify.
    let good = f.link_key_request(SPARE_KEY);
    let Body::LinkKey(good_request) = &good else {
        unreachable!()
    };
    let mut wrong_key = good_request.clone();
    wrong_key.key = Some(identity_key(51));
    f.h.refused(f.actor, Body::LinkKey(wrong_key), StatusCode::Invalid);
    f.h.refused(f.target, good.clone(), StatusCode::Invalid);
    let mut short = good_request.clone();
    short.proof = Bytes::from_static(&[0; 10]);
    f.h.refused(f.actor, Body::LinkKey(short), StatusCode::Invalid);

    f.h.ok(f.actor, good.clone());
    // A key belongs to one account.
    f.h.refused(f.actor, good, StatusCode::Conflict);
    let keys = list(&mut f.h, f.actor);
    assert_eq!(keys.len(), 2);
    assert_eq!(keys[1].label, "spare");
    assert!(!keys[1].current);
    // A member's own keys are not the audit log's business.
    assert!(
        f.h.world
            .storage()
            .audit_log(100)
            .expect("audit log")
            .iter()
            .all(|entry| entry.actor != Some(f.actor.user)),
    );

    // The linked key signs in as the same member.
    let spare = f.h.join(SPARE_KEY, "Actor");
    assert_eq!(spare.user, f.actor.user);
    assert!(list(&mut f.h, spare)[1].current);

    // Removing a key closes the other sessions that signed in with it.
    f.h.ok(
        f.actor,
        Body::UnlinkKey(v2::UnlinkKey {
            key: Some(identity_key(SPARE_KEY)),
        }),
    );
    assert_eq!(
        f.h.closed,
        [(
            spare.session,
            parties_proto::codes::CloseCode::SessionReplaced
        )]
    );
    assert_eq!(f.h.world.user_of_key(&public_key(SPARE_KEY)), None);
    // The last key cannot be removed, and a key of someone else is not
    // found.
    f.h.refused(
        f.actor,
        Body::UnlinkKey(v2::UnlinkKey {
            key: Some(identity_key(f.actor.seed)),
        }),
        StatusCode::FailedPrecondition,
    );
    f.h.refused(
        f.actor,
        Body::UnlinkKey(v2::UnlinkKey {
            key: Some(identity_key(f.target.seed)),
        }),
        StatusCode::NotFound,
    );
    f.h.check();
}

/// Finding C-3: the key the configuration names as the owner's cannot be
/// unlinked, and the refusal names the setting the host changes first.
/// Where the configuration names no key, the same key goes as any other.
#[test]
fn the_key_the_configuration_names_cannot_be_unlinked() {
    let mut f = fixture();
    // The owner links a second key, so that the configured one is not the
    // last of the account.
    let owner = f.owner;
    f.actor = owner;
    let link = f.link_key_request(SPARE_KEY);
    f.h.ok(owner, link);

    let configured = Body::UnlinkKey(v2::UnlinkKey {
        key: Some(identity_key(common::OWNER_SEED)),
    });
    let status =
        f.h.refused(owner, configured.clone(), StatusCode::FailedPrecondition);
    assert_eq!(status.message, parties_server::world::CONFIGURED_OWNER_KEY);
    assert!(
        status.message.contains("`key` under `[owner]`")
            && status.message.contains("PARTIES_OWNER_KEY"),
        "the refusal names the setting: {}",
        status.message
    );
    assert_eq!(
        f.h.world.user_of_key(&public_key(common::OWNER_SEED)),
        Some(owner.user)
    );
    f.h.check();

    // The host removes the line: the key is a key like any other.
    let mut config = f.h.world.config().clone();
    config.owner_key = None;
    let mut h = f.h.restart_with(config);
    let owner = h.join(SPARE_KEY, "Owner");
    assert_eq!(h.durable().owner, Some(owner.user));
    h.ok(owner, configured);
    assert_eq!(h.world.user_of_key(&public_key(common::OWNER_SEED)), None);
    h.check();
}

#[test]
fn an_account_holds_a_bounded_number_of_keys() {
    let mut f = fixture();
    let bound = parties_server::bounds::MAX_KEYS_PER_ACCOUNT;
    // The account has the key it signed in with; the rest are linked.
    for seed in 51..51 + u8::try_from(bound - 1).expect("a small bound") {
        let link = f.link_key_request(seed);
        f.h.ok(f.actor, link);
    }
    assert_eq!(f.h.durable().members[&f.actor.user].keys.len(), bound);
    let one_more = f.link_key_request(90);
    f.h.refused(f.actor, one_more, StatusCode::LimitExceeded);
    f.h.check();
}
