//! The life of a page: what the client tells it, and what it makes of that.

use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

use super::handlers::{Done, Handlers};
use super::lay::lay;
use super::{Client, ClientPart, Event, EventOf, Outside};
use crate::message::read;
use crate::wit::client::parties::plugin::ui;
use crate::wit::client::{Context, Input};

/// The least time a client sleeps.
const WAKE_AFTER_AT_LEAST: u64 = 33;

/// A client part and what is kept for it.
pub struct Stage<C: ClientPart> {
    outside: Rc<Outside>,
    running: RefCell<Option<Running<C>>>,
}

struct Running<C: ClientPart> {
    part: C,
    client: Client<C>,
    handlers: Handlers<C::Act>,
}

impl<C: ClientPart> Default for Stage<C> {
    fn default() -> Self {
        Self::new(Rc::default())
    }
}

impl<C: ClientPart> Stage<C> {
    pub(crate) fn new(outside: Rc<Outside>) -> Self {
        Self {
            outside,
            running: RefCell::new(None),
        }
    }

    /// Something happened. Whether there is a new page.
    pub fn update(&self, input: Input) -> bool {
        let mut running = self.running.borrow_mut();
        match (&mut *running, input) {
            (Some(running), input) => running.update(input),
            (none, Input::Context(context)) => {
                let started = none.insert(Running::open(Rc::clone(&self.outside), context));
                started.client.is_new_page
            }
            // The client says where the page is before anything else.
            (None, _) => false,
        }
    }

    /// The page as it is now.
    pub fn page(&self) -> Vec<ui::Node> {
        let mut running = self.running.borrow_mut();
        running.as_mut().map_or_else(Vec::new, Running::page)
    }

    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn with_part<T>(&self, look: impl FnOnce(&C, &Client<C>) -> T) -> Option<T> {
        let running = self.running.borrow();
        running
            .as_ref()
            .map(|running| look(&running.part, &running.client))
    }

    /// Whoever acts next has looked at the page before.
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn see(&self) {
        if let Some(running) = &mut *self.running.borrow_mut() {
            running.handlers.see();
        }
    }
}

impl<C: ClientPart> Running<C> {
    fn open(outside: Rc<Outside>, context: Context) -> Self {
        let mut client = Client {
            outside,
            context,
            outbox: super::Outbox::default(),
            wake_at: None,
            asked_for: None,
            is_new_page: true,
            part: PhantomData,
        };
        let part = C::open(&mut client);
        client.sleep();
        Self {
            part,
            client,
            handlers: Handlers::default(),
        }
    }

    fn update(&mut self, input: Input) -> bool {
        self.client.is_new_page = true;
        let event = self.understand(input);
        let is_heard = event.is_some();
        if let Some(event) = event {
            self.part.update(event, &mut self.client);
        }
        self.client.sleep();
        is_heard && self.client.is_new_page
    }

    /// What the plugin hears of it, if anything.
    fn understand(&mut self, input: Input) -> Option<EventOf<C>> {
        let done = match input {
            Input::Context(context) => {
                self.client.context = context;
                return Some(Event::Context);
            }
            Input::Message(data) => {
                let said = read(&data);
                return Some(said.map_or_else(Event::Garbled, Event::Said));
            }
            Input::Members(members) => return Some(Event::Members(members)),
            Input::Tick => return self.client.tick().then_some(Event::Woke),
            Input::Room => {
                self.client.outbox.go_on(&self.client.outside);
                return None;
            }
            Input::Pressed(key) => Done::Pressed(key),
            Input::Typed((key, text)) => Done::Typed(key, text),
            Input::Entered((key, text)) => Done::Entered(key, text),
            Input::Moved((key, value)) => Done::Slid(key, value),
            Input::Toggled((key, on)) => Done::Turned(key, on),
            Input::MovedTo((key, before)) => Done::MovedTo(key, before),
        };
        self.handlers
            .meant(&done, self.client.now())
            .map(Event::Act)
    }

    fn page(&mut self) -> Vec<ui::Node> {
        let page = self.part.page(&self.client.context);
        let laid = lay(page);
        self.handlers.replace(laid.handlers, self.client.now());
        laid.nodes
    }
}

impl<C: ClientPart> Client<C> {
    /// A time the client was asked for is over, of the plugin or of what
    /// waits. Whether the plugin asked for it.
    fn tick(&mut self) -> bool {
        self.asked_for = None;
        let now = self.now();
        if self.outbox.again_at().is_some_and(|at| at <= now) {
            self.outbox.go_on(&self.outside);
        }
        self.wake_at.take_if(|at| *at <= now).is_some()
    }

    /// Asks the client for the next time something is to be done. It knows
    /// one.
    fn sleep(&mut self) {
        let times = self.wake_at.into_iter().chain(self.outbox.again_at());
        let next = times.min();
        if let Some(at) = next
            && next != self.asked_for
        {
            let ms = at.saturating_sub(self.now()).max(WAKE_AFTER_AT_LEAST);
            self.outside
                .wake_after(u32::try_from(ms).unwrap_or(u32::MAX));
        }
        self.asked_for = next;
    }
}
