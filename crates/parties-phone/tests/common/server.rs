//! A server in the process of the test, and how long a step with it may take.

use std::net::Ipv4Addr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use parties_identity::{Host, JoinCode, JoinLink, SigningKey};
use parties_server::net::limits::NetLimits;
use parties_server::net::{NetConfig, Server, server_transport, wall_clock};
use parties_server::settings::{PublicAddress, WorldConfig};
use parties_server::{Storage, World};
use parties_transport::CongestionControl;
use tokio::runtime::Runtime;

/// The longest a step may take: far above what loopback needs.
pub const STEP: Duration = Duration::from_secs(20);

/// A new server on the loopback interface with the key of `seed`, and the join
/// code of its owner.
pub fn server(runtime: &Runtime, dir: &Path, seed: u8) -> (Server, String) {
    let (server, code) = started(runtime, dir, seed, 0);
    let link = JoinLink::new(
        Host::parse("127.0.0.1").expect("a host"),
        server.local_addrs()[0].port(),
        Some(code.expect("a new server has a join code")),
        SigningKey::from_seed(&[seed; 32]).public_key(),
    )
    .expect("a join code");
    (server, link.to_uri().as_str().to_owned())
}

/// The server of `dir` on `port`, 0 for one that is free; and the code of its
/// owner while it has none.
pub fn started(runtime: &Runtime, dir: &Path, seed: u8, port: u16) -> (Server, Option<JoinCode>) {
    let _entered = runtime.enter();
    let key = Arc::new(SigningKey::from_seed(&[seed; 32]));
    let mut storage = Storage::open(&dir.join("parties.db")).expect("the database opens");
    storage.migrate().expect("the database migrates");
    let mut config = WorldConfig::new(key.public_key());
    // What a join code of the party leads to.
    config.public_address = Some(PublicAddress {
        host: Host::parse("127.0.0.1").expect("a host"),
        port: None,
    });
    let mut world = World::open(storage, config, wall_clock()).expect("the world opens");
    let (code, _) = world.issue_owner_code(wall_clock());
    let server = Server::start(
        world,
        Arc::clone(&key),
        NetConfig {
            listen: vec![(Ipv4Addr::LOCALHOST, port).into()],
            transport: server_transport(CongestionControl::default()),
            limits: NetLimits::default(),
            files_dir: dir.join("files"),
            uploads_dir: dir.join("tmp"),
            plugins: Some(parties_server::net::PluginConfig::new(dir.join("plugins"))),
            owner_code_file: None,
        },
    )
    .expect("the server starts");
    (server, code.ok())
}
