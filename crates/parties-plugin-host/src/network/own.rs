//! The networks the machine itself is in. They change while a server runs, so
//! they are read again when the last answer is a minute old.

use std::io;
use std::sync::Arc;
use std::time::Instant;

use super::addresses::Block;
use crate::limits::{MAX_OWN_NETWORKS, OWN_NETWORKS_KNOWN};
use crate::log::Log;

/// The addresses of the machine and what it is directly connected to.
pub trait Networks: Send + Sync + 'static {
    /// Every address of the machine with the length of its network. It is
    /// called on the thread of a plugin.
    ///
    /// # Errors
    ///
    /// When the system does not say. Plugins have no network then.
    fn read(&self) -> io::Result<Vec<Block>>;
}

/// The networks as the system lists them.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemNetworks;

impl Networks for SystemNetworks {
    fn read(&self) -> io::Result<Vec<Block>> {
        let interfaces = if_addrs::get_if_addrs()?;
        let blocks = interfaces.into_iter().map(|interface| {
            let (address, prefix) = match interface.addr {
                if_addrs::IfAddr::V4(own) => (own.ip.into(), own.prefixlen),
                if_addrs::IfAddr::V6(own) => (own.ip.into(), own.prefixlen),
            };
            Block::around(address, prefix).ok_or_else(|| {
                let fault = "the system does not say how large the network of an address is";
                io::Error::other(fault)
            })
        });
        blocks.collect()
    }
}

/// What a run knows of them.
pub(super) struct Own {
    source: Arc<dyn Networks>,
    log: Arc<Log>,
    /// None when they could not be read.
    known: Option<(Instant, Option<Arc<[Block]>>)>,
}

impl Own {
    pub(super) fn new(source: Arc<dyn Networks>, log: Arc<Log>) -> Self {
        Self {
            source,
            log,
            known: None,
        }
    }

    /// The networks, or nothing when nobody knows them.
    pub(super) fn networks(&mut self, now: Instant) -> Option<Arc<[Block]>> {
        if let Some((read, networks)) = &self.known
            && now.saturating_duration_since(*read) < OWN_NETWORKS_KNOWN
        {
            return networks.clone();
        }
        let networks = match self.source.read() {
            Ok(networks) if networks.len() <= MAX_OWN_NETWORKS => Some(networks.into()),
            Ok(_) => self.unknown("there are too many of them"),
            Err(error) => self.unknown(&error.to_string()),
        };
        self.known = Some((now, networks.clone()));
        networks
    }

    fn unknown(&self, reason: &str) -> Option<Arc<[Block]>> {
        let line = format!(
            "the plugin has no network: the networks of this machine cannot be read, {reason}"
        );
        self.log.note(&line);
        None
    }
}

#[cfg(test)]
mod tests {
    use std::net::IpAddr;
    use std::sync::Mutex;
    use std::time::Duration;

    use super::*;

    /// Gives these answers one after another.
    struct Answers(Mutex<Vec<io::Result<Vec<Block>>>>);

    impl Networks for Answers {
        fn read(&self) -> io::Result<Vec<Block>> {
            self.0.lock().expect("the answers").remove(0)
        }
    }

    fn block(last: u8) -> Block {
        Block::around(IpAddr::from([84, 0, 0, last]), 24).expect("a network")
    }

    #[test]
    fn they_are_read_again_after_a_minute_and_not_before() {
        let answers = vec![
            Ok(vec![block(1)]),
            Err(io::ErrorKind::PermissionDenied.into()),
            Ok(vec![block(2); MAX_OWN_NETWORKS + 1]),
            Ok(vec![block(3)]),
        ];
        let log = Arc::new(Log::default());
        let mut own = Own::new(Arc::new(Answers(Mutex::new(answers))), Arc::clone(&log));
        let start = Instant::now();
        let mut at = |seconds| {
            let networks = own.networks(start + Duration::from_secs(seconds));
            networks.map(|networks| networks.to_vec())
        };
        assert_eq!(at(0), Some(vec![block(1)]));
        assert_eq!(at(59), Some(vec![block(1)]));
        // Not known is not the same as none.
        assert_eq!(at(60), None);
        assert_eq!(at(119), None);
        assert_eq!(at(120), None);
        assert_eq!(at(180), Some(vec![block(3)]));
        assert_eq!(log.lines().len(), 2);
    }

    #[test]
    fn this_machine_has_some() {
        let networks = SystemNetworks.read().expect("the system says");
        let loopback = IpAddr::from([127, 0, 0, 1]);
        assert!(networks.contains(&Block::around(loopback, 8).expect("a network")));
    }
}
