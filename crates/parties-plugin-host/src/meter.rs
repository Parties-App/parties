//! Lets the code of a plugin run in slices, and only while it has time left.
//!
//! wasmtime gives the thread back when the epoch of the engine moves on. The
//! [`Ticker`] moves it for as long as code runs somewhere, so that a host
//! whose plugins all wait for something does nothing at all.

use std::pin::Pin;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, ready};
use std::time::Instant;

use tokio::time::{Sleep, sleep};
use wasmtime::Engine;

use crate::limits::SLICE;
use crate::processor::{Processor, Turn};
use crate::usage::Count;

/// The clock that interrupts code.
pub(crate) struct Ticker {
    state: Mutex<Ticking>,
    changed: Condvar,
}

#[derive(Default)]
struct Ticking {
    running: usize,
    over: bool,
}

impl Ticker {
    /// Starts the thread of the clock.
    pub(crate) fn start(engine: Engine) -> std::io::Result<Arc<Self>> {
        let ticker = Arc::new(Self {
            state: Mutex::default(),
            changed: Condvar::new(),
        });
        let clock = Arc::clone(&ticker);
        std::thread::Builder::new()
            .name("plugin-clock".into())
            .spawn(move || clock.tick(&engine))?;
        Ok(ticker)
    }

    /// Ends the thread of the clock.
    pub(crate) fn stop(&self) {
        self.lock().over = true;
        self.changed.notify_all();
    }

    fn tick(&self, engine: &Engine) {
        let mut state = self.lock();
        let mut next = Instant::now() + SLICE;
        while !state.over {
            if state.running == 0 {
                let waited = self.changed.wait(state);
                state = waited.unwrap_or_else(PoisonError::into_inner);
                next = Instant::now() + SLICE;
                continue;
            }
            let left = next.saturating_duration_since(Instant::now());
            if left.is_zero() {
                engine.increment_epoch();
                next = Instant::now() + SLICE;
                continue;
            }
            // Whoever begins to run meanwhile must not bring the end of the
            // slice forward for the others, nor put it off.
            let waited = self.changed.wait_timeout(state, left);
            state = waited.unwrap_or_else(PoisonError::into_inner).0;
        }
    }

    /// Moves the epoch until the answer is dropped.
    fn run(&self) -> Running<'_> {
        self.lock().running += 1;
        self.changed.notify_all();
        Running(self)
    }

    fn lock(&self) -> MutexGuard<'_, Ticking> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Code runs.
struct Running<'a>(&'a Ticker);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.lock().running -= 1;
    }
}

/// The place of one plugin among those that share the processor.
pub(crate) struct Share {
    processor: Arc<Mutex<Processor>>,
    ticker: Arc<Ticker>,
    id: u64,
    /// Microseconds it has run.
    ran: Arc<Count>,
}

impl Share {
    pub(crate) fn new(processor: Arc<Mutex<Processor>>, ticker: Arc<Ticker>, percent: u32) -> Self {
        let id = lock(&processor).join(percent, Instant::now());
        Self {
            processor,
            ticker,
            id,
            ran: Arc::default(),
        }
    }

    /// How long the plugin has run, in microseconds.
    pub(crate) fn ran(&self) -> Arc<Count> {
        Arc::clone(&self.ran)
    }
}

impl Drop for Share {
    fn drop(&mut self) {
        lock(&self.processor).leave(self.id);
    }
}

pub(crate) fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Work that is held to a [`Share`].
pub(crate) struct Metered<F> {
    work: Pin<Box<F>>,
    share: Share,
    rest: Option<Pin<Box<Sleep>>>,
}

impl<F> Metered<F> {
    pub(crate) fn new(work: F, share: Share) -> Self {
        Self {
            work: Box::pin(work),
            share,
            rest: None,
        }
    }
}

impl<F: Future> Future for Metered<F> {
    type Output = F::Output;

    fn poll(mut self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<F::Output> {
        loop {
            if let Some(rest) = &mut self.rest {
                ready!(rest.as_mut().poll(context));
                self.rest = None;
            }
            let id = self.share.id;
            let turn = lock(&self.share.processor).ask(id, Instant::now());
            match turn {
                Turn::Now => break,
                Turn::After(wait) => self.rest = Some(Box::pin(sleep(wait))),
            }
        }
        let start = Instant::now();
        let ticker = Arc::clone(&self.share.ticker);
        let running = ticker.run();
        let result = self.work.as_mut().poll(context);
        drop(running);
        let end = Instant::now();
        let took = end - start;
        lock(&self.share.processor).ran(self.share.id, took, end);
        let took = u64::try_from(took.as_micros()).unwrap_or(u64::MAX);
        self.share.ran.add(took);
        result
    }
}
