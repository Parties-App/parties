//! The way to a server through the impaired relay of the test kit.

use parties_identity::JoinLink;
use parties_testkit::relay::ImpairedRelay;

/// `link` with the address of `relay` in place of the one it names: the
/// server's own, or the relay of whoever made the link.
pub fn through(link: &JoinLink, relay: &ImpairedRelay) -> String {
    let uri = link.to_uri();
    let rest = uri
        .as_str()
        .strip_prefix("parties://")
        .expect("a join link starts with its scheme");
    let end = rest
        .find(['/', '#'])
        .expect("a join link has a path or a key after its address");
    format!("parties://{}{}", relay.front_addr(), &rest[end..])
}
