//! Lets the code of a plugin run in slices, and only while it has time left.
//!
//! wasmtime gives the thread back when the epoch of the engine moves on. The
//! [`Ticker`] moves it for as long as code runs somewhere, so that a host
//! whose plugins all wait for something does nothing at all.

use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, ready};
use std::time::Instant;

use tokio::time::{Sleep, sleep};
use wasmtime::Engine;

use crate::limits::SLICE;
use crate::processor::{Processor, Turn};

/// The clock that interrupts code.
pub(crate) struct Ticker {
    state: Mutex<Ticking>,
    changed: Condvar,
    ticks: Arc<Count>,
}

#[derive(Default)]
struct Ticking {
    running: usize,
    over: bool,
}

/// The slice in which the code of a plugin runs.
///
/// wasmtime looks at its epoch where a function or a round of a loop begins,
/// and nowhere between them: a function that only calls the host, again and
/// again, runs in one slice however long that takes. So a function of the host
/// can look here.
#[derive(Debug, Default)]
pub(crate) struct Slice {
    /// How often the clock moved the epoch.
    ticks: Arc<Count>,
    /// What that was when the plugin was given the thread.
    began: Count,
}

impl Slice {
    /// The plugin is given the thread.
    pub(crate) fn begin(&self) {
        self.began.set(self.ticks.get());
    }

    /// Whether the plugin is to give the thread back.
    #[cfg(feature = "client")]
    pub(crate) fn is_over(&self) -> bool {
        self.ticks.get() != self.began.get()
    }

    /// Ends it, as the clock does.
    #[cfg(all(test, feature = "client"))]
    pub(crate) fn end(&self) {
        self.ticks.add(1);
    }
}

impl Ticker {
    /// Starts the thread of the clock.
    pub(crate) fn start(engine: Engine) -> std::io::Result<Arc<Self>> {
        let ticker = Arc::new(Self {
            state: Mutex::default(),
            changed: Condvar::new(),
            ticks: Arc::default(),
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
                self.ticks.add(1);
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

/// What the plugins of a host share: the processor and the clock.
pub(crate) struct Machine {
    processor: Arc<Mutex<Processor>>,
    ticker: Arc<TickerGuard>,
}

/// The clock goes on for as long as something may run.
struct TickerGuard(Arc<Ticker>);

impl Drop for TickerGuard {
    fn drop(&mut self) {
        self.0.stop();
    }
}

impl Machine {
    /// Starts the clock of this engine. All its plugins together have `percent`
    /// of one core.
    pub(crate) fn start(engine: Engine, percent: u32) -> std::io::Result<Self> {
        let processor = Processor::new(percent, Instant::now());
        Ok(Self {
            processor: Arc::new(Mutex::new(processor)),
            ticker: Arc::new(TickerGuard(Ticker::start(engine)?)),
        })
    }

    pub(crate) fn processor(&self) -> Arc<Mutex<Processor>> {
        Arc::clone(&self.processor)
    }

    /// The place of another plugin, with `percent` of one core.
    pub(crate) fn share(&self, percent: u32) -> Share {
        let id = lock(&self.processor).join(percent, Instant::now());
        Share {
            processor: self.processor(),
            ticker: Arc::clone(&self.ticker),
            id,
            ran: Arc::default(),
            slice: Arc::new(Slice {
                ticks: Arc::clone(&self.ticker.0.ticks),
                began: Count::default(),
            }),
        }
    }
}

/// The place of one plugin among those that share the processor.
pub(crate) struct Share {
    processor: Arc<Mutex<Processor>>,
    ticker: Arc<TickerGuard>,
    id: u64,
    /// Microseconds it has run.
    ran: Arc<Count>,
    slice: Arc<Slice>,
}

impl Share {
    /// How long the plugin has run, in microseconds.
    pub(crate) fn ran(&self) -> Arc<Count> {
        Arc::clone(&self.ran)
    }

    /// The slice in which it runs, for what the host does for it.
    #[cfg(feature = "client")]
    pub(crate) fn slice(&self) -> Arc<Slice> {
        Arc::clone(&self.slice)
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

/// A number a plugin changes on its thread and others read.
#[derive(Debug, Default)]
pub(crate) struct Count(AtomicU64);

impl Count {
    pub(crate) fn set(&self, value: u64) {
        self.0.store(value, Ordering::Relaxed);
    }

    pub(crate) fn add(&self, more: u64) {
        self.0.fetch_add(more, Ordering::Relaxed);
    }

    pub(crate) fn get(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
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
        self.share.slice.begin();
        let running = ticker.0.run();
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
