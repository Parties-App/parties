//! Where a plugin may connect to: the entries of `network` in its manifest.
//!
//! Only the rule by name is here. Which address a name leads to, and whether
//! that address is on the internet at all, is asked by whoever connects
//! (section 4.2).

use core::fmt;
use core::net::{IpAddr, Ipv6Addr};

/// The most characters of a name, and of a label of it (RFC 1035).
const MAX_HOST_LEN: usize = 253;
const MAX_LABEL_LEN: usize = 63;

/// Why a text names no host.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum HostError {
    /// It has other characters than ASCII.
    #[error(
        "a name with other letters than a to z is written in its ASCII form, which starts with xn--"
    )]
    NotAscii,
    /// It is neither a name nor an address.
    #[error("it is neither a name nor an address")]
    Malformed,
}

/// A host as it is asked for.
///
/// Names are compared in one form: ASCII, lower case, without the dot that
/// may end them. An international name has to come in its ASCII form
/// (`xn--...`); it is not converted here, so the rule and the question cannot
/// be read by two versions of the tables of Unicode.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Host {
    /// A name.
    Name(String),
    /// An address. An IPv4 one inside an IPv6 one is taken out.
    Address(IpAddr),
}

impl Host {
    /// Reads a name, an IPv4 address or an IPv6 address, the last one also in
    /// the brackets it has in a URL.
    ///
    /// # Errors
    ///
    /// A [`HostError`] for everything else. So is what a resolver may take
    /// for an address in an old way of writing: `127.1`, `0x7f000001`.
    pub fn parse(text: &str) -> Result<Self, HostError> {
        if !text.is_ascii() {
            return Err(HostError::NotAscii);
        }
        if let Some(inner) = text
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            let address: Ipv6Addr = inner.parse().map_err(|_| HostError::Malformed)?;
            return Ok(Self::Address(IpAddr::V6(address).to_canonical()));
        }
        if let Ok(address) = text.parse::<IpAddr>() {
            return Ok(Self::Address(address.to_canonical()));
        }
        name(text).map(Self::Name)
    }
}

impl fmt::Display for Host {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Name(name) => formatter.write_str(name),
            Self::Address(IpAddr::V4(address)) => address.fmt(formatter),
            Self::Address(IpAddr::V6(address)) => write!(formatter, "[{address}]"),
        }
    }
}

fn name(text: &str) -> Result<String, HostError> {
    let text = text.strip_suffix('.').unwrap_or(text);
    let whole = !text.is_empty() && text.len() <= MAX_HOST_LEN && text.split('.').all(is_label);
    let last = text.rsplit('.').next().unwrap_or_default();
    if !whole || ends_an_address(last) {
        return Err(HostError::Malformed);
    }
    Ok(text.to_ascii_lowercase())
}

fn is_label(label: &str) -> bool {
    let inside = |byte: u8| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_');
    (1..=MAX_LABEL_LEN).contains(&label.len())
        && label.bytes().all(inside)
        && !label.starts_with('-')
        && !label.ends_with('-')
}

/// Whether a name with this last label is an address to some programs: a
/// number, decimal or hexadecimal. No top-level domain is one.
fn ends_an_address(label: &str) -> bool {
    let hexadecimal = label
        .strip_prefix("0x")
        .or_else(|| label.strip_prefix("0X"));
    label.bytes().all(|byte| byte.is_ascii_digit())
        || hexadecimal.is_some_and(|digits| digits.bytes().all(|byte| byte.is_ascii_hexdigit()))
}

/// How a socket carries its bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transport {
    /// `tcp://`
    Tcp,
    /// `udp://`
    Udp,
}

/// The hosts an entry means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    /// `*`
    Every,
    /// `*.example.org`: every name below this one, and not the name itself.
    Below(String),
    /// This one.
    One(Host),
}

impl Target {
    fn parse(text: &str) -> Result<Self, NetworkRuleError> {
        if text == "*" {
            return Ok(Self::Every);
        }
        let (below, host) = match text.strip_prefix("*.") {
            Some(parent) => (true, parent),
            None => (false, text),
        };
        if host.contains('*') {
            return Err(NetworkRuleError::Wildcard);
        }
        match Host::parse(host)? {
            Host::Name(name) if below => Ok(Self::Below(name)),
            Host::Address(_) if below => Err(NetworkRuleError::Wildcard),
            host => Ok(Self::One(host)),
        }
    }

    fn means(&self, host: &Host) -> bool {
        match (self, host) {
            (Self::Every, _) => true,
            (Self::Below(parent), Host::Name(name)) => name
                .strip_suffix(parent.as_str())
                .is_some_and(|below| below.ends_with('.')),
            (Self::Below(_), Host::Address(_)) => false,
            (Self::One(one), host) => one == host,
        }
    }
}

impl fmt::Display for Target {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Every => formatter.write_str("*"),
            Self::Below(parent) => write!(formatter, "*.{parent}"),
            Self::One(host) => host.fmt(formatter),
        }
    }
}

/// Why a text is no entry of `network`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum NetworkRuleError {
    /// The host in it is none.
    #[error(transparent)]
    Host(#[from] HostError),
    /// It starts as another kind of link.
    #[error(
        "only tcp:// and udp:// may stand before a name; without them it is for HTTPS and HTTP"
    )]
    Scheme,
    /// `*` stands somewhere else than alone or before the first dot.
    #[error("* stands alone, or for everything before a name as in *.example.org")]
    Wildcard,
    /// An entry for HTTP is an address.
    #[error("HTTP goes to names; an address is for sockets, as in tcp://192.0.2.1:443")]
    HttpAddress,
    /// An entry for HTTP has a port.
    #[error(
        "HTTP goes to every port of a name; a port is for sockets, as in tcp://example.org:443"
    )]
    HttpPort,
    /// An entry for sockets has no port, or one that is none.
    #[error("a socket needs a port from 1 to 65535, or * for every port")]
    Port,
    /// An IPv6 address without brackets, whose end could be the port.
    #[error("an IPv6 address stands in brackets, as in tcp://[2001:db8::1]:443")]
    Brackets,
}

/// One entry of `network`.
///
/// ```
/// use parties_plugin_api::{Host, NetworkRule, Transport};
///
/// let rule = NetworkRule::parse("*.example.org")?;
/// assert!(rule.allows_http(&Host::parse("api.example.org")?));
/// assert!(!rule.allows_socket(Transport::Tcp, &Host::parse("api.example.org")?, 443));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NetworkRule {
    /// HTTPS and HTTP to these names, on any port. Never to an address.
    Http(Target),
    /// A socket to these hosts.
    Socket {
        /// TCP or UDP.
        transport: Transport,
        /// The hosts.
        target: Target,
        /// The port, or none for every port.
        port: Option<u16>,
    },
}

impl NetworkRule {
    /// Reads one entry.
    ///
    /// # Errors
    ///
    /// A [`NetworkRuleError`] that says what an entry looks like.
    pub fn parse(entry: &str) -> Result<Self, NetworkRuleError> {
        let socket = [("tcp://", Transport::Tcp), ("udp://", Transport::Udp)]
            .into_iter()
            .find_map(|(scheme, transport)| Some((transport, entry.strip_prefix(scheme)?)));
        match socket {
            Some((transport, rest)) => Self::parse_socket(transport, rest),
            None => Self::parse_http(entry),
        }
    }

    fn parse_http(entry: &str) -> Result<Self, NetworkRuleError> {
        if entry.contains("://") {
            return Err(NetworkRuleError::Scheme);
        }
        if let Ok(Host::Address(_)) = Host::parse(entry) {
            return Err(NetworkRuleError::HttpAddress);
        }
        if entry.contains(':') {
            return Err(NetworkRuleError::HttpPort);
        }
        Ok(Self::Http(Target::parse(entry)?))
    }

    fn parse_socket(transport: Transport, rest: &str) -> Result<Self, NetworkRuleError> {
        let (host, port) = rest.rsplit_once(':').ok_or(NetworkRuleError::Port)?;
        // `[2001:db8::1]` was cut inside its brackets.
        if port.ends_with(']') {
            return Err(NetworkRuleError::Port);
        }
        if host.contains(':') && !host.starts_with('[') {
            return Err(NetworkRuleError::Brackets);
        }
        let target = Target::parse(host)?;
        let port = match port {
            "*" => None,
            digits => Some(parse_port(digits).ok_or(NetworkRuleError::Port)?),
        };
        Ok(Self::Socket {
            transport,
            target,
            port,
        })
    }

    /// Whether this entry lets HTTPS and HTTP go to `host`.
    #[must_use]
    pub fn allows_http(&self, host: &Host) -> bool {
        match (self, host) {
            (Self::Http(target), Host::Name(_)) => target.means(host),
            _ => false,
        }
    }

    /// Whether this entry lets a socket go to this port of `host`.
    #[must_use]
    pub fn allows_socket(&self, transport: Transport, host: &Host, port: u16) -> bool {
        match self {
            Self::Http(_) => false,
            Self::Socket {
                transport: this,
                target,
                port: only,
            } => *this == transport && only.is_none_or(|only| only == port) && target.means(host),
        }
    }

    /// Whether the name `host` may be looked up for this entry.
    #[must_use]
    pub fn allows_lookup(&self, host: &Host) -> bool {
        match self {
            Self::Http(target) | Self::Socket { target, .. } => target.means(host),
        }
    }
}

fn parse_port(digits: &str) -> Option<u16> {
    // `parse` takes a sign.
    let plain = digits.bytes().all(|byte| byte.is_ascii_digit());
    digits.parse().ok().filter(|port| plain && *port != 0)
}

/// As the owner of a party is shown it, and as [`NetworkRule::parse`] reads
/// it back.
impl fmt::Display for NetworkRule {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Http(target) => target.fmt(formatter),
            Self::Socket {
                transport,
                target,
                port,
            } => {
                let scheme = match transport {
                    Transport::Tcp => "tcp",
                    Transport::Udp => "udp",
                };
                write!(formatter, "{scheme}://{target}:")?;
                match port {
                    Some(port) => port.fmt(formatter),
                    None => formatter.write_str("*"),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(text: &str) -> Host {
        Host::parse(text).expect(text)
    }

    fn rule(text: &str) -> NetworkRule {
        NetworkRule::parse(text).expect(text)
    }

    #[test]
    fn http_goes_to_the_names_of_an_entry() {
        for (entry, asked, allowed) in [
            ("example.org", "example.org", true),
            ("example.org", "EXAMPLE.org.", true),
            ("Example.ORG.", "example.org", true),
            ("example.org", "www.example.org", false),
            ("example.org", "example.org.evil.net", false),
            ("example.org", "notexample.org", false),
            ("*.example.org", "api.example.org", true),
            ("*.example.org", "a.b.example.org", true),
            ("*.example.org", "API.Example.Org.", true),
            ("*.example.org", "example.org", false),
            ("*.example.org", "notexample.org", false),
            ("*", "example.org", true),
            ("*", "localhost", true),
            // Every name is not every address.
            ("*", "192.0.2.1", false),
            ("*", "[2001:db8::1]", false),
            ("xn--mnchen-3ya.example", "XN--mnchen-3ya.example", true),
            ("tcp://example.org:443", "example.org", false),
            ("tcp://*:*", "example.org", false),
        ] {
            assert_eq!(
                rule(entry).allows_http(&host(asked)),
                allowed,
                "{entry} for {asked}"
            );
        }
    }

    #[test]
    fn a_socket_goes_to_the_hosts_and_ports_of_an_entry() {
        use Transport::{Tcp, Udp};
        for (entry, transport, asked, port, allowed) in [
            (
                "tcp://irc.example.org:6697",
                Tcp,
                "irc.example.org",
                6697,
                true,
            ),
            (
                "tcp://irc.example.org:6697",
                Tcp,
                "IRC.example.org.",
                6697,
                true,
            ),
            (
                "tcp://irc.example.org:6697",
                Tcp,
                "irc.example.org",
                6667,
                false,
            ),
            (
                "tcp://irc.example.org:6697",
                Udp,
                "irc.example.org",
                6697,
                false,
            ),
            (
                "tcp://irc.example.org:6697",
                Tcp,
                "example.org",
                6697,
                false,
            ),
            ("udp://*.example.org:53", Udp, "ns.example.org", 53, true),
            ("udp://*.example.org:53", Udp, "example.org", 53, false),
            ("tcp://example.org:*", Tcp, "example.org", 1, true),
            ("tcp://*:25", Tcp, "mail.example.org", 25, true),
            ("tcp://*:25", Tcp, "192.0.2.1", 25, true),
            ("tcp://*:25", Tcp, "192.0.2.1", 26, false),
            ("tcp://*:*", Tcp, "[2001:db8::1]", 65535, true),
            ("tcp://*:*", Udp, "example.org", 80, false),
            ("tcp://192.0.2.1:80", Tcp, "192.0.2.1", 80, true),
            ("tcp://192.0.2.1:80", Tcp, "192.0.2.2", 80, false),
            // The same address inside an IPv6 one.
            ("tcp://192.0.2.1:80", Tcp, "::ffff:192.0.2.1", 80, true),
            ("tcp://[::ffff:192.0.2.1]:80", Tcp, "192.0.2.1", 80, true),
            ("tcp://[2001:DB8:0::1]:80", Tcp, "2001:db8::1", 80, true),
            ("tcp://*.example.org:80", Tcp, "192.0.2.1", 80, false),
            // An entry for HTTP opens no socket.
            ("example.org", Tcp, "example.org", 443, false),
            ("*", Tcp, "example.org", 443, false),
        ] {
            assert_eq!(
                rule(entry).allows_socket(transport, &host(asked), port),
                allowed,
                "{entry} for {asked}:{port}"
            );
        }
    }

    #[test]
    fn a_name_may_be_looked_up_for_either_kind_of_entry() {
        for (entry, asked, allowed) in [
            ("example.org", "example.org", true),
            ("example.org", "a.example.org", false),
            ("*.example.org", "a.example.org", true),
            ("tcp://example.org:80", "example.org", true),
            ("udp://*.example.org:*", "example.org", false),
            ("tcp://192.0.2.1:80", "example.org", false),
            ("*", "example.org", true),
        ] {
            let is_allowed = rule(entry).allows_lookup(&host(asked));
            assert_eq!(is_allowed, allowed, "{entry} for {asked}");
        }
    }

    #[test]
    fn what_is_no_entry_says_why() {
        use NetworkRuleError as E;
        let malformed = E::Host(HostError::Malformed);
        for (entry, error) in [
            ("", malformed),
            (".", malformed),
            ("example..org", malformed),
            (".example.org", malformed),
            ("example.org..", malformed),
            ("-a.example", malformed),
            ("a-.example", malformed),
            ("example.org/path", malformed),
            ("user@example.org", malformed),
            (" example.org", malformed),
            ("127.1", malformed),
            ("2130706433", malformed),
            ("0x7f000001", malformed),
            ("1.2.3.4.5", malformed),
            ("münchen.example", E::Host(HostError::NotAscii)),
            ("https://example.org", E::Scheme),
            ("TCP://example.org:1", E::Scheme),
            ("*example.org", E::Wildcard),
            ("a.*.example.org", E::Wildcard),
            ("*.*", E::Wildcard),
            ("*.192.0.2.1", E::Wildcard),
            ("192.0.2.1", E::HttpAddress),
            ("[2001:db8::1]", E::HttpAddress),
            ("2001:db8::1", E::HttpAddress),
            ("example.org:443", E::HttpPort),
            ("*:443", E::HttpPort),
            ("tcp://example.org", E::Port),
            ("tcp://example.org:", E::Port),
            ("tcp://example.org:0", E::Port),
            ("tcp://example.org:65536", E::Port),
            ("tcp://example.org:+80", E::Port),
            ("tcp://[2001:db8::1]", E::Port),
            ("tcp://2001:db8::1:80", E::Brackets),
            ("tcp://:80", malformed),
            ("tcp://[example.org]:80", malformed),
            ("tcp://[fe80::1%eth0]:80", malformed),
        ] {
            assert_eq!(NetworkRule::parse(entry), Err(error), "{entry:?}");
        }
        let label = "a".repeat(MAX_LABEL_LEN);
        let longest = [label.as_str(); 4].join(".")[..MAX_HOST_LEN].to_owned();
        assert!(Host::parse(&longest).is_ok());
        for long in [format!("{label}a.example"), format!("{longest}a")] {
            assert_eq!(Host::parse(&long), Err(HostError::Malformed), "{long}");
        }
    }

    #[test]
    fn an_entry_is_shown_as_it_is_read() {
        for (entry, shown) in [
            ("*", "*"),
            ("*.Example.org.", "*.example.org"),
            ("tcp://*:*", "tcp://*:*"),
            ("udp://192.0.2.1:53", "udp://192.0.2.1:53"),
            ("tcp://[2001:DB8::0:1]:0443", "tcp://[2001:db8::1]:443"),
        ] {
            assert_eq!(rule(entry).to_string(), shown);
            assert_eq!(rule(shown), rule(entry));
        }
    }
}
