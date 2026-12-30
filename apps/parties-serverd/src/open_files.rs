//! How many files the server may have open: systems of the unix kind give a
//! program few unless it asks for more, macOS 256 (Windows has no such
//! limit). The server needs some for its members, and plugins open files and
//! connections of their own (`docs/architecture/21-plugins.md` section 4.3).

use std::fmt::Display;

use parties_proto::limits::MAX_PLUGINS;
use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};

/// What the server itself has open at most: the files of the transfers, the
/// database, its sockets and what the operating system adds.
const OWN: u64 = 1024;

/// What a plugin has open beside what counts to its own: the thread it runs
/// on, and what a call opens on its way.
const BESIDE: u64 = 3 + 35;

/// What is asked for when the system refuses more: the most macOS takes by its
/// manual (setrlimit(2): `min(OPEN_MAX, rlim_max)`, and `OPEN_MAX` is this in
/// its `sys/syslimits.h`), also where the most a program may ask for has no
/// bound. Newer systems of Apple take more, as the source of their kernel says.
const NEVER_REFUSED: u64 = 10_240;

/// Asks the system for as many as the server and its plugins need, which may
/// have `of_plugins` open. What the system does not give is told in the log:
/// the server runs with what there is.
pub fn ask_for(of_plugins: u32) {
    let needed = OWN + BESIDE * MAX_PLUGINS as u64 + u64::from(of_plugins);
    let now = getrlimit(Resource::Nofile);
    // `None` is no limit.
    let Some(current) = now.current.filter(|current| *current < needed) else {
        return;
    };
    let allowed = now.maximum.map_or(needed, |maximum| maximum.min(needed));
    let given = raise(current, allowed, |more| {
        let more = Rlimit {
            current: Some(more),
            maximum: now.maximum,
        };
        setrlimit(Resource::Nofile, more)
    });
    if given < needed {
        tracing::warn!(
            given,
            needed,
            "the system lets the server have fewer files open than it and its plugins may need"
        );
    }
}

/// Sets as many as are `allowed`, or fewer when the system refuses that, but
/// never fewer than the `current`. Returns how many there are then.
fn raise<E: Display>(current: u64, allowed: u64, set: impl Fn(u64) -> Result<(), E>) -> u64 {
    let mut before = None;
    for more in [allowed, allowed.min(NEVER_REFUSED)] {
        if more <= current || before == Some(more) {
            break;
        }
        match set(more) {
            Ok(()) => return more,
            Err(error) => {
                tracing::warn!(current, more, %error, "the system refuses more open files")
            }
        }
        before = Some(more);
    }
    current
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    /// What is left, and what was asked for, with a system that takes up to
    /// `most`.
    fn raised(current: u64, allowed: u64, most: u64) -> (u64, Vec<u64>) {
        let asked = RefCell::new(Vec::new());
        let given = raise(current, allowed, |more| {
            asked.borrow_mut().push(more);
            if more <= most {
                Ok(())
            } else {
                Err("invalid argument")
            }
        });
        (given, asked.into_inner())
    }

    #[test]
    fn a_system_that_refuses_is_asked_for_what_macos_takes() {
        assert_eq!(raised(256, 2752, 10_240), (2752, vec![2752]));
        assert_eq!(raised(256, 35_008, 10_240), (10_240, vec![35_008, 10_240]));
        assert_eq!(raised(256, 35_008, 100_000), (35_008, vec![35_008]));
        // It refuses all: nothing is asked for twice, and nothing changes.
        assert_eq!(raised(256, 2752, 0), (256, vec![2752]));
        assert_eq!(raised(256, 35_008, 0), (256, vec![35_008, 10_240]));
        // Never fewer than there are.
        assert_eq!(raised(20_000, 35_008, 10_240), (20_000, vec![35_008]));
        assert_eq!(raised(1024, 1024, 0), (1024, vec![]));
    }

    #[test]
    fn as_many_as_needed_are_asked_for_and_never_fewer_than_before() {
        let before = getrlimit(Resource::Nofile);
        ask_for(512);
        let after = getrlimit(Resource::Nofile);
        assert_eq!(after.maximum, before.maximum);
        let Some(current) = after.current else { return };
        let needed = 1024 + 38 * 32 + 512;
        let possible = before.maximum.map_or(needed, |most| most.min(needed));
        assert_eq!(
            current,
            before.current.map_or(possible, |had| had.max(possible))
        );
    }
}
