//! A stand-in for a locked keyring, whose question to the user stays open
//! until a test answers it. A real one needs a screen and somebody to type.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use tokio::runtime::Runtime;
use zbus::object_server::SignalEmitter;
use zbus::{Connection, ObjectPath, OwnedVariant, Variant, connection, interface};

const NAME: &str = "org.freedesktop.secrets";
const SERVICE: &str = "/org/freedesktop/secrets";
const SESSION: &str = "/org/freedesktop/secrets/session";
const COLLECTION: &str = "/org/freedesktop/secrets/collection/one";
const ITEM: &str = "/org/freedesktop/secrets/item";
const PROMPT: &str = "/org/freedesktop/secrets/prompt";

/// What was done to the keyring.
#[derive(Default)]
struct Seen {
    state: Mutex<State>,
    changed: Condvar,
}

#[derive(Default)]
struct State {
    questions: usize,
    writes: usize,
    removals: usize,
    unlocked: bool,
    /// The open question is whether to remove the item.
    removing: bool,
    /// How often a question was taken back.
    taken_back: usize,
}

impl Seen {
    fn change(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.state.lock().unwrap_or_else(PoisonError::into_inner));
        self.changed.notify_all();
    }

    fn read<T>(&self, read: impl FnOnce(&State) -> T) -> T {
        read(&self.state.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

struct Service(Arc<Seen>);

#[interface(name = "org.freedesktop.Secret.Service")]
impl Service {
    /// The public key of the service is the number two.
    fn open_session(
        &self,
        _algorithm: &str,
        _input: Variant<'_>,
    ) -> (OwnedVariant, ObjectPath<'_>) {
        let key = Variant::from(vec![2_u8]).try_into().expect("no descriptor");
        (key, ObjectPath::from_static_str_unchecked(SESSION))
    }

    /// The one item has every name but "new", which nothing has.
    fn search_items(
        &self,
        attributes: HashMap<String, String>,
    ) -> (Vec<ObjectPath<'_>>, Vec<ObjectPath<'_>>) {
        if attributes.get("username").is_some_and(|name| name == "new") {
            return (Vec::new(), Vec::new());
        }
        let item = vec![ObjectPath::from_static_str_unchecked(ITEM)];
        if self.0.read(|state| state.unlocked) {
            (item, Vec::new())
        } else {
            (Vec::new(), item)
        }
    }

    fn read_alias(&self, _name: &str) -> ObjectPath<'_> {
        ObjectPath::from_static_str_unchecked(COLLECTION)
    }

    fn unlock(&self, _objects: Vec<ObjectPath<'_>>) -> (Vec<ObjectPath<'_>>, ObjectPath<'_>) {
        (Vec::new(), ObjectPath::from_static_str_unchecked(PROMPT))
    }
}

struct Collection(Arc<Seen>);

#[interface(name = "org.freedesktop.Secret.Collection")]
impl Collection {
    #[zbus(property)]
    fn locked(&self) -> bool {
        !self.0.read(|state| state.unlocked)
    }

    fn create_item(
        &self,
        _properties: HashMap<String, OwnedVariant>,
        _secret: (ObjectPath<'_>, Vec<u8>, Vec<u8>, String),
        _replace: bool,
    ) -> (ObjectPath<'_>, ObjectPath<'_>) {
        self.0.change(|state| state.writes += 1);
        let nothing = ObjectPath::from_static_str_unchecked("/");
        (ObjectPath::from_static_str_unchecked(ITEM), nothing)
    }
}

struct Item(Arc<Seen>);

#[interface(name = "org.freedesktop.Secret.Item")]
impl Item {
    fn set_secret(&self, _secret: (ObjectPath<'_>, Vec<u8>, Vec<u8>, String)) {
        self.0.change(|state| state.writes += 1);
    }

    /// Asks whether that is meant, as some keyrings do.
    fn delete(&self) -> ObjectPath<'_> {
        self.0.change(|state| state.removing = true);
        ObjectPath::from_static_str_unchecked(PROMPT)
    }
}

struct Prompt(Arc<Seen>);

#[interface(name = "org.freedesktop.Secret.Prompt")]
impl Prompt {
    fn prompt(&self, _window: &str) {
        self.0.change(|state| state.questions += 1);
    }

    fn dismiss(&self) {
        self.0.change(|state| state.taken_back += 1);
    }

    #[zbus(signal)]
    async fn completed(
        emitter: &SignalEmitter<'_>,
        dismissed: bool,
        result: Variant<'_>,
    ) -> zbus::Result<()>;
}

pub struct StandIn {
    runtime: Runtime,
    connection: Connection,
    seen: Arc<Seen>,
    /// The questions [`StandIn::until_asked`] waited for.
    waited_for: Cell<usize>,
}

impl StandIn {
    pub fn start() -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let seen = Arc::new(Seen::default());
        let serve = async {
            connection::Builder::session()
                .serve_at(SERVICE, Service(Arc::clone(&seen)))
                .serve_at(COLLECTION, Collection(Arc::clone(&seen)))
                .serve_at(ITEM, Item(Arc::clone(&seen)))
                .serve_at(PROMPT, Prompt(Arc::clone(&seen)))
                .name(NAME)
                .build()
                .await
        };
        let connection = runtime.block_on(serve).expect("a bus without a keyring");
        Self {
            runtime,
            connection,
            seen,
            waited_for: Cell::new(0),
        }
    }

    /// Waits for the next question to the user.
    pub fn until_asked(&self) {
        let next = self.waited_for.get() + 1;
        let state = self
            .seen
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let (_state, waited) = self
            .seen
            .changed
            .wait_timeout_while(state, Duration::from_secs(10), |state| {
                state.questions < next
            })
            .unwrap_or_else(PoisonError::into_inner);
        assert!(!waited.timed_out(), "no question to the user");
        self.waited_for.set(next);
    }

    /// The user closes the question.
    pub fn dismiss(&self) {
        self.complete(true);
    }

    /// The user types the password.
    pub fn unlock(&self) {
        self.seen.change(|state| state.unlocked = true);
        self.complete(false);
    }

    /// The user says that the item is to go.
    pub fn confirm(&self) {
        self.seen.change(|state| {
            state.removals += usize::from(state.removing);
            state.removing = false;
        });
        self.complete(false);
    }

    fn complete(&self, dismissed: bool) {
        self.runtime
            .block_on(async {
                let emitter = SignalEmitter::new(&self.connection, PROMPT)?;
                Prompt::completed(&emitter, dismissed, Variant::from("")).await
            })
            .expect("said");
    }

    /// The keyring ends, whatever it is doing.
    pub fn end(&self) {
        self.runtime
            .block_on(self.connection.clone().close())
            .expect("closed");
    }

    /// How often the user was asked.
    pub fn questions(&self) -> usize {
        self.seen.read(|state| state.questions)
    }

    /// How often a question was taken back, which GNOME Keyring 46 does not
    /// survive.
    pub fn taken_back(&self) -> usize {
        self.seen.read(|state| state.taken_back)
    }

    /// How often the item was removed.
    pub fn removals(&self) -> usize {
        self.seen.read(|state| state.removals)
    }

    /// How often a secret was written.
    pub fn writes(&self) -> usize {
        self.seen.read(|state| state.writes)
    }
}
