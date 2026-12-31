//! What all plugins have together.

use std::sync::{Arc, Mutex, PoisonError};

/// An amount of which every plugin takes its part.
#[derive(Debug)]
pub(crate) struct Pool {
    limit: u64,
    used: Mutex<u64>,
}

impl Pool {
    pub(crate) fn new(limit: u64) -> Self {
        Self {
            limit,
            used: Mutex::new(0),
        }
    }

    /// What nobody has taken yet.
    #[cfg(any(feature = "server", test))]
    pub(crate) fn free(&self) -> u64 {
        self.limit.saturating_sub(*self.lock())
    }

    /// Takes this much if it is there.
    pub(crate) fn reserve(self: &Arc<Self>, amount: u64) -> Option<Reservation> {
        let mut used = self.lock();
        let after = used.checked_add(amount)?;
        if after > self.limit {
            return None;
        }
        *used = after;
        Some(Reservation {
            pool: Arc::clone(self),
            amount,
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, u64> {
        self.used.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// A part of a [`Pool`]. It goes back when this is dropped.
#[derive(Debug)]
pub(crate) struct Reservation {
    pool: Arc<Pool>,
    amount: u64,
}

#[cfg(all(test, feature = "client"))]
impl Reservation {
    /// What is left beside it and the others.
    pub(crate) fn left(&self) -> u64 {
        self.pool.free()
    }
}

impl Drop for Reservation {
    fn drop(&mut self) {
        let mut used = self.pool.lock();
        *used = used.saturating_sub(self.amount);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_dropped_goes_back() {
        let pool = Arc::new(Pool::new(10));
        let first = pool.reserve(6).expect("room");
        assert!(pool.reserve(5).is_none());
        let second = pool.reserve(4).expect("room");
        assert_eq!(pool.free(), 0);
        drop(first);
        assert_eq!(pool.free(), 6);
        drop(second);
        assert_eq!(pool.free(), 10);
    }
}
