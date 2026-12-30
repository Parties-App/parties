//! Looking up names, and which addresses they led to lately
//! (docs/architecture/21-plugins.md, section 4.2).

use std::collections::VecDeque;
use std::io;
use std::net::{IpAddr, ToSocketAddrs};
use std::sync::Arc;
use std::time::Instant;

use tokio::sync::{OwnedSemaphorePermit, Semaphore, oneshot};

use crate::limits::{MAX_ADDRESSES, MAX_KNOWN_NAMES, MAX_LOOKUPS, NAME_KNOWN};
use crate::open::Connection;

/// Says which addresses a name has.
pub trait Resolver: Send + Sync + 'static {
    /// Every address of this name, which is written in lower case and without
    /// a dot at its end. It is called on a thread of its own and may wait.
    ///
    /// # Errors
    ///
    /// When the name has none, or nobody could be asked.
    fn resolve(&self, name: &str) -> io::Result<Vec<IpAddr>>;
}

/// The resolver of the system.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemResolver;

impl Resolver for SystemResolver {
    fn resolve(&self, name: &str) -> io::Result<Vec<IpAddr>> {
        // The port is only there because the call wants one.
        let found = (name, 0).to_socket_addrs()?;
        Ok(found.map(|address| address.ip()).collect())
    }
}

/// Asks for the names of one plugin. A lookup cannot be taken back: a thread
/// waits until the system answers, whoever still wants to know. So its place
/// goes back only then.
pub(super) struct Lookups {
    resolver: Arc<dyn Resolver>,
    own: Arc<Semaphore>,
    all: Arc<Semaphore>,
}

/// What a lookup under way takes.
struct Underway {
    _place: Arc<Connection>,
    _own: OwnedSemaphorePermit,
    _all: OwnedSemaphorePermit,
}

impl Lookups {
    /// `all` counts the lookups of all plugins.
    pub(super) fn new(resolver: Arc<dyn Resolver>, all: Arc<Semaphore>) -> Self {
        Self {
            resolver,
            own: Arc::new(Semaphore::new(MAX_LOOKUPS)),
            all,
        }
    }

    /// The first addresses of a name. Whoever comes while too many others are
    /// being looked up waits.
    pub(super) async fn resolve(
        &self,
        name: String,
        place: Arc<Connection>,
    ) -> io::Result<Vec<IpAddr>> {
        let permit = |semaphore: &Arc<Semaphore>| Arc::clone(semaphore).acquire_owned();
        let underway = Underway {
            _place: place,
            _own: permit(&self.own).await.map_err(io::Error::other)?,
            _all: permit(&self.all).await.map_err(io::Error::other)?,
        };
        let (sender, answer) = oneshot::channel();
        let resolver = Arc::clone(&self.resolver);
        std::thread::Builder::new()
            .name("plugin-lookup".into())
            .spawn(move || {
                // A fault of ours that shows here ends this thread alone. Its
                // places go back, and whoever waits hears that nobody answers.
                let found = resolver.resolve(&name).map(|mut addresses| {
                    addresses.truncate(MAX_ADDRESSES);
                    addresses
                });
                drop(underway);
                // Nobody may want to know any more.
                let _ = sender.send(found);
            })?;
        answer.await.map_err(io::Error::other)?
    }
}

/// The names that were looked up in the last minutes, with what came of it.
#[derive(Debug, Default)]
pub(super) struct Known(VecDeque<(Instant, String, Vec<IpAddr>)>);

impl Known {
    pub(super) fn remember(&mut self, name: String, addresses: Vec<IpAddr>, now: Instant) {
        self.forget(now);
        // An answer that came again only becomes younger. Another answer
        // stands beside the one before: that was one of the last minutes too.
        self.0
            .retain(|(_, known, before)| (known, before) != (&name, &addresses));
        if self.0.len() == MAX_KNOWN_NAMES {
            self.0.pop_front();
        }
        self.0.push_back((now, name, addresses));
    }

    /// The names that led to this address.
    pub(super) fn names(&mut self, address: IpAddr, now: Instant) -> impl Iterator<Item = &str> {
        self.forget(now);
        self.0
            .iter()
            .filter(move |(_, _, addresses)| addresses.contains(&address))
            .map(|(_, name, _)| name.as_str())
    }

    fn forget(&mut self, now: Instant) {
        self.0
            .retain(|(at, _, _)| now.saturating_duration_since(*at) < NAME_KNOWN);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn ip(last: u8) -> IpAddr {
        IpAddr::from([1, 1, 1, last])
    }

    #[test]
    fn the_system_knows_this_machine() {
        let found = SystemResolver.resolve("localhost").expect("it is known");
        assert!(found.iter().all(IpAddr::is_loopback), "{found:?}");
    }

    #[test]
    fn an_address_is_known_for_five_minutes() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut known = Known::default();
        known.remember("a".into(), vec![ip(1), ip(2)], at(0));
        known.remember("b".into(), vec![ip(2)], at(100));
        // The name moved on, and who holds the old answer may still use it.
        known.remember("a".into(), vec![ip(3)], at(200));
        let mut names = |last, seconds| {
            let names = known.names(ip(last), at(seconds)).collect::<Vec<_>>();
            names.join(" ")
        };
        assert_eq!(names(2, 299), "a b");
        assert_eq!(names(1, 299), "a");
        assert_eq!(names(2, 300), "b");
        assert_eq!(names(1, 300), "");
        assert_eq!(names(3, 499), "a");
        assert_eq!(names(3, 500), "");
    }

    #[test]
    fn only_so_many_names_are_remembered() {
        let now = Instant::now();
        let mut known = Known::default();
        for _ in 0..3 {
            known.remember("first".into(), vec![ip(1)], now);
        }
        for number in 1..MAX_KNOWN_NAMES {
            known.remember(number.to_string(), vec![ip(2)], now);
        }
        assert_eq!(known.names(ip(1), now).count(), 1);
        known.remember("last".into(), vec![ip(2)], now);
        assert_eq!(known.names(ip(1), now).count(), 0);
        assert_eq!(known.0.len(), MAX_KNOWN_NAMES);
    }
}
