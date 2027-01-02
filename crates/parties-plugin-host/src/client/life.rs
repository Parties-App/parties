//! A page from its first moment to its last, on its own thread.

use std::sync::Arc;
use std::time::Instant;

use parties_plugin_api::page::Page;
use tokio::time::sleep_until;
use wasmtime::{Engine, Store};

use super::calls::{CallTime, Calls, TooLong};
use super::desk::Input;
use super::given;
use super::imports::look;
use super::open::{PageEnd, Shared};
use super::{PageCode, PartyTime, Sending, Sounding};
use crate::bindings::client::ClientPart;
use crate::engine;
use crate::limits::{MAX_PAGE_FAULTS, PAGE_CALL, PAGE_EVERY};
use crate::memory::{Limiter, Memory};
use crate::meter::{Metered, Share};
use crate::words;

/// All a page needs.
pub(super) struct Life {
    pub(super) engine: Engine,
    pub(super) code: PageCode,
    pub(super) now: PartyTime,
    pub(super) sending: Sending,
    pub(super) sounding: Sounding,
    pub(super) share: Share,
    pub(super) memory: Arc<Memory>,
    pub(super) shared: Arc<Shared>,
}

impl Life {
    /// Runs the page. What it held is gone when this answers.
    pub(super) fn live(self) -> PageEnd {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build();
        let Ok(runtime) = runtime else {
            return PageEnd::Host;
        };
        let memory = Arc::clone(&self.memory);
        let mut end = runtime.block_on(self.run());
        if let PageEnd::BrokeOff(reason) = &mut end {
            memory.explain(reason);
        }
        end
    }

    async fn run(self) -> PageEnd {
        let shared = Arc::clone(&self.shared);
        let calls = Calls::new(
            self.shared,
            (self.sending, self.sounding),
            self.now,
            Limiter::new(self.memory),
            self.share.slice(),
        );
        let running = Running {
            store: store(&self.engine, calls),
            shared: Arc::clone(&shared),
            pages: Pages::new(Instant::now()),
        };
        let work = async {
            match running.run(self.code).await {
                Ok(end) => end,
                Err(error) if error.is::<TooLong>() => PageEnd::NoAnswer,
                Err(error) => PageEnd::BrokeOff(words::of(&error)),
            }
        };
        // In this order: code that never waits must not keep the other from its
        // turn.
        tokio::select! {
            biased;
            () = closed(&shared) => PageEnd::Closed,
            end = Metered::new(work, self.share) => end,
        }
    }
}

/// Ends when nobody wants the page any more.
async fn closed(shared: &Shared) {
    while !shared.is_closed() {
        shared.closing.notified().await;
    }
}

fn store(engine: &Engine, calls: Calls) -> Store<Calls> {
    let mut store = Store::new(engine, calls);
    store.limiter(|calls| &mut calls.limiter);
    store.epoch_deadline_callback(Calls::slice_ended);
    store.set_epoch_deadline(1);
    engine::bound(&mut store);
    store
}

/// A page whose code is there.
struct Running {
    store: Store<Calls>,
    shared: Arc<Shared>,
    pages: Pages,
}

/// When the next page is drawn, and how many of them broke a rule.
struct Pages {
    /// The code said that it looks different now.
    are_wanted: bool,
    /// The time of the next one.
    next_at: Instant,
    faults: u32,
}

impl Pages {
    fn new(now: Instant) -> Self {
        Self {
            are_wanted: false,
            next_at: now,
            faults: 0,
        }
    }

    /// The time of the next one, if it is wanted.
    fn due_at(&self) -> Option<Instant> {
        self.are_wanted.then_some(self.next_at)
    }

    /// Whether one is drawn now. All that changed before this are one page.
    fn begins(&mut self, now: Instant) -> bool {
        let is_due = self.due_at().is_some_and(|at| at <= now);
        if is_due {
            self.are_wanted = false;
            self.next_at = now + PAGE_EVERY;
        }
        is_due
    }

    /// Another one broke a rule. Whether that was once too often.
    fn is_too_often(&mut self) -> bool {
        self.faults += 1;
        self.faults >= MAX_PAGE_FAULTS
    }
}

/// What a page does next.
#[derive(Debug, PartialEq)]
enum Step {
    /// It is asked how it looks.
    Draw,
    /// It is told this.
    Hear(Input),
    /// Nothing, until this time or until there is something to tell it.
    Wait(Option<Instant>),
}

impl Running {
    async fn run(mut self, code: PageCode) -> wasmtime::Result<PageEnd> {
        let part = code.part.instantiate_async(&mut self.store).await?;
        let mut is_first = true;
        loop {
            match self.next(Instant::now()) {
                Step::Draw => {
                    if let Some(end) = self.draw(&part).await? {
                        return Ok(end);
                    }
                }
                Step::Hear(input) => {
                    // The start and the first call have their time together.
                    if !std::mem::take(&mut is_first) {
                        self.begin_call();
                    }
                    let input = given::input(input);
                    self.pages.are_wanted |= part.call_update(&mut self.store, &input).await?;
                }
                // What came since the look at the desk is remembered there.
                Step::Wait(until) => wait(until, self.shared.told.notified()).await,
            }
        }
    }

    /// What is done now. A page and a tick come before what waits, or a plugin
    /// that says much to its page would keep both from it.
    fn next(&mut self, now: Instant) -> Step {
        if self.pages.begins(now) {
            return Step::Draw;
        }
        if self.store.data_mut().wakes(now) {
            return Step::Hear(Input::Tick);
        }
        if let Some(input) = self.shared.next() {
            return Step::Hear(input);
        }
        let until = [self.pages.due_at(), self.store.data().wake_at];
        Step::Wait(until.into_iter().flatten().min())
    }

    /// The end of the slice stays where it is. Many short calls behind each
    /// other are interrupted by that as well as a long one, or they would keep
    /// the thread for themselves.
    fn begin_call(&mut self) {
        self.store.data_mut().time = CallTime::of(PAGE_CALL);
    }

    /// Asks for the page. An end when it broke the rules once too often.
    async fn draw(&mut self, part: &ClientPart) -> wasmtime::Result<Option<PageEnd>> {
        self.begin_call();
        let nodes = part.call_page(&mut self.store).await?;
        let nodes = nodes.into_iter().map(given::node).collect();
        let page = Page::check(nodes);
        // To take it out of the memory of the page and to look at it is part of
        // the call too.
        look(&mut self.store).await?;
        match page {
            Ok(page) => {
                self.shared.say(|desk| desk.publish(page));
                Ok(None)
            }
            Err(fault) if self.pages.is_too_often() => Ok(Some(PageEnd::Faults(fault))),
            Err(fault) => {
                self.shared.say(|desk| desk.fault(fault));
                Ok(None)
            }
        }
    }
}

/// Waits until that time or until the page was told something.
async fn wait(until: Option<Instant>, told: impl Future<Output = ()>) {
    let time = async {
        match until {
            Some(until) => sleep_until(until.into()).await,
            None => std::future::pending().await,
        }
    };
    tokio::select! {
        () = told => {}
        () = time => {}
    }
}

#[cfg(test)]
mod tests;
