//! The keys of the machine on Linux: the state the X server keeps of its
//! keyboard and mouse, asked for over a connection of its own.
//!
//! A [`Key::Code`] is a virtual-key code of Windows, as on macOS, and
//! [`table::KEYS`] says which key has which: by its place on the keyboard,
//! whatever the layout prints on it. The modifiers are what the layout makes
//! of its keys, so that somebody who swapped two of them is understood.
//!
//! The server is asked for the keyboard (`QueryKeymap`) and, with XInput 2,
//! for the pointer and the modifiers (`XIQueryPointer`). The `QueryPointer`
//! of the core protocol tells of the first five buttons, and four and five
//! are the wheel there: the side buttons are eight and nine. A server without
//! XInput 2 is asked in that way, and the side buttons are not read.
//!
//! # A server that is slow or gone
//!
//! The library waits for an answer as long as it takes, and the thread that
//! asks here ([`crate::hotkeys`]) ends with the client. So a worker has the
//! connection, and is waited for no longer than [`ANSWER_WAIT`]. Without an
//! answer there is no reading, and nobody knows what is down
//! ([`KeySource::read`]). A worker whose server failed ends, and another tries again after
//! [`RETRY`]. It does nothing but answer: nothing is asked while no shortcut
//! is in force and nothing is captured.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::time::{Duration, Instant};

use parties_store::settings::{Key, Modifiers};
use parties_ui::model::KeyReader;
use x11rb::connection::{Connection as _, RequestConnection as _};
use x11rb::errors::ReplyError;
use x11rb::protocol::xinput::{self, ConnectionExt as _, DeviceId};
use x11rb::protocol::xproto::{ConnectionExt as _, KeyButMask, Window};
use x11rb::rust_connection::RustConnection;

use crate::hotkeys::{KeySource, KeyState};

mod table;
#[cfg(test)]
mod tests;

use table::{BUTTONS, KEYS};

/// How long an answer is waited for: far longer than a server that works
/// takes, and no longer than push to talk may stay open without one.
const ANSWER_WAIT: Duration = Duration::from_millis(250);

/// How long a server that failed is left alone.
const RETRY: Duration = Duration::from_secs(5);

/// The version of XInput that is asked for. From 2.2 on a finger on a touch
/// screen is no pressed button for a client that says it knows of touches.
const XINPUT: (u16, u16) = (2, 2);

/// What is down at one moment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Reading {
    /// A bit for each key, by the code of the server.
    keys: [u8; 32],
    /// A bit for each button of the mouse, by the number of the server.
    buttons: u32,
    modifiers: Modifiers,
}

impl Reading {
    fn key(&self, code: u8) -> bool {
        self.keys[usize::from(code / 8)] & (1 << (code % 8)) != 0
    }

    fn button(&self, number: u8) -> bool {
        self.buttons & (1 << number) != 0
    }
}

impl KeyState for Reading {
    fn modifiers(&self) -> Modifiers {
        self.modifiers
    }

    fn is_down(&self, key: Key) -> bool {
        match key {
            Key::Mouse(wanted) => BUTTONS
                .iter()
                .any(|(number, button)| *button == wanted && self.button(*number)),
            Key::Code(wanted) => KEYS
                .iter()
                .any(|(code, key)| *key == wanted && self.key(*code)),
        }
    }

    fn all_down(&self, limit: usize) -> Vec<Key> {
        let buttons = BUTTONS
            .iter()
            .filter(|(number, _)| self.button(*number))
            .map(|(_, button)| Key::Mouse(*button));
        let keys = KEYS
            .iter()
            .filter(|(code, _)| self.key(*code))
            .map(|(_, key)| Key::Code(*key));
        let mut down = Vec::new();
        for key in buttons.chain(keys) {
            // Two keys can be one here: Enter, and Enter of the number pad.
            if down.len() < limit && !down.contains(&key) {
                down.push(key);
            }
        }
        down
    }
}

/// The modifiers in a mask of the server. Which bit is Alt and which is Super
/// the layout decides; these are what those of the X.Org project have.
fn modifiers_of(mask: u32) -> Modifiers {
    [
        (KeyButMask::CONTROL, Modifiers::CTRL),
        (KeyButMask::SHIFT, Modifiers::SHIFT),
        (KeyButMask::MOD1, Modifiers::ALT),
        (KeyButMask::MOD4, Modifiers::META),
    ]
    .into_iter()
    .filter(|(bit, _)| mask & u32::from(u16::from(*bit)) != 0)
    .fold(Modifiers::NONE, |all, (_, modifier)| all.with(modifier))
}

/// A connection to the X server, and what is asked over it.
struct Server {
    connection: RustConnection,
    root: Window,
    /// The pointer, as XInput 2 numbers it; `None` without XInput 2.
    pointer: Option<DeviceId>,
}

impl Server {
    /// Connects to the display of the session.
    fn connect() -> Result<Self, String> {
        let (connection, screen) = x11rb::connect(None).map_err(|error| error.to_string())?;
        let screens = &connection.setup().roots;
        let root = screens.get(screen).ok_or("there is no such screen")?.root;
        Self::over(connection, root).map_err(|error| error.to_string())
    }

    fn over(connection: RustConnection, root: Window) -> Result<Self, ReplyError> {
        let pointer = match pointer(&connection) {
            // It does not know the question: XInput 1.
            Err(ReplyError::X11Error(_)) => None,
            answer => answer?,
        };
        if pointer.is_none() {
            tracing::warn!("no XInput 2: the side buttons of the mouse are not read");
        }
        Ok(Self {
            connection,
            root,
            pointer,
        })
    }

    fn read(&self) -> Result<Reading, ReplyError> {
        // Both questions go out before either answer is waited for.
        let keys = self.connection.query_keymap()?;
        let (buttons, modifiers) = if let Some(pointer) = self.pointer {
            let asked = self
                .connection
                .xinput_xi_query_pointer(self.root, pointer)?;
            let told = asked.reply()?;
            // What is held, without what is locked: Caps Lock may be on.
            (told.buttons.first().copied(), told.mods.base)
        } else {
            let told = self.connection.query_pointer(self.root)?.reply()?;
            let mask = u32::from(u16::from(told.mask));
            // The bit of button 1 comes after the eight of the modifiers.
            (Some((mask >> 8 & 0b1_1111) << 1), mask)
        };
        let keys = keys.reply()?.keys;
        // Nothing here wants the events of the server, and it sends some
        // unasked, as that the layout changed. The library keeps them all.
        while self.connection.poll_for_event()?.is_some() {}
        Ok(Reading {
            keys,
            buttons: buttons.unwrap_or_default(),
            modifiers: modifiers_of(modifiers),
        })
    }
}

/// The pointer that all mice move, where the server has XInput 2.
fn pointer(connection: &RustConnection) -> Result<Option<DeviceId>, ReplyError> {
    if (connection.extension_information(xinput::X11_EXTENSION_NAME)?).is_none() {
        return Ok(None);
    }
    let (major, minor) = XINPUT;
    let version = connection.xinput_xi_query_version(major, minor)?.reply()?;
    if version.major_version < major {
        return Ok(None);
    }
    let asked = connection.xinput_xi_query_device(xinput::Device::ALL_MASTER)?;
    let devices = asked.reply()?.infos;
    let pointer = devices
        .iter()
        .find(|device| device.type_ == xinput::DeviceType::MASTER_POINTER);
    Ok(pointer.map(|device| device.deviceid))
}

/// Makes a connection. On the thread of the worker.
type Connect = Arc<dyn Fn() -> Result<Server, String> + Send + Sync>;

/// What came of a question.
enum Answer {
    Now(Reading),
    /// It has not come yet.
    Late,
    /// None will: why.
    Never(String),
}

/// The thread with the connection. It ends when this is dropped, or after an
/// error of the server.
struct Worker {
    questions: Sender<()>,
    answers: Receiver<Result<Reading, String>>,
    /// An answer nobody waited for is still to come.
    owes: bool,
}

impl Worker {
    fn start(connect: Connect) -> Self {
        let (questions, asked) = channel();
        let (answer, answers) = channel();
        let refused = answer.clone();
        let started = std::thread::Builder::new()
            .name("parties-x11-keys".to_owned())
            .spawn(move || work(&connect, &asked, &answer));
        if let Err(error) = started {
            let _ = refused.send(Err(error.to_string()));
        }
        Self {
            questions,
            answers,
            owes: false,
        }
    }

    fn ask(&mut self) -> Answer {
        if self.owes {
            match self.answers.try_recv() {
                // It is about a moment that has passed.
                Ok(Ok(_)) => self.owes = false,
                Ok(Err(error)) => return Answer::Never(error),
                Err(TryRecvError::Empty) => return Answer::Late,
                Err(TryRecvError::Disconnected) => return Answer::Never(ENDED.to_owned()),
            }
        }
        // A worker that ended has left the reason among its answers.
        let _ = self.questions.send(());
        match self.answers.recv_timeout(ANSWER_WAIT) {
            Ok(Ok(reading)) => Answer::Now(reading),
            Ok(Err(error)) => Answer::Never(error),
            Err(RecvTimeoutError::Timeout) => {
                self.owes = true;
                Answer::Late
            }
            Err(RecvTimeoutError::Disconnected) => Answer::Never(ENDED.to_owned()),
        }
    }
}

const ENDED: &str = "the thread that asks it has ended";

/// The thread of a [`Worker`].
fn work(connect: &Connect, questions: &Receiver<()>, answers: &Sender<Result<Reading, String>>) {
    let server = match connect() {
        Ok(server) => server,
        Err(error) => {
            let _ = answers.send(Err(error));
            return;
        }
    };
    while questions.recv().is_ok() {
        let answer = server.read().map_err(|error| error.to_string());
        let failed = answer.is_err();
        if answers.send(answer).is_err() || failed {
            return;
        }
    }
}

/// The keyboard and the mouse of the X server.
pub struct SystemKeys {
    reader: KeyReader,
    connect: Connect,
    worker: Option<Worker>,
    /// Until when no other worker is started.
    rests_until: Option<Instant>,
    /// The log has a line about a server that does not answer.
    told: bool,
    /// What the last question was answered with.
    reading: Option<Reading>,
}

impl core::fmt::Debug for SystemKeys {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SystemKeys").finish_non_exhaustive()
    }
}

impl SystemKeys {
    /// The keys as far as `reader` says. Connects to nothing before the first
    /// reading.
    #[must_use]
    pub fn new(reader: KeyReader) -> Self {
        Self::over(reader, Arc::new(Server::connect))
    }

    fn over(reader: KeyReader, connect: Connect) -> Self {
        Self {
            reader,
            connect,
            worker: None,
            rests_until: None,
            told: false,
            reading: None,
        }
    }

    /// What is down now; `None` if the server does not say.
    fn ask(&mut self) -> Option<Reading> {
        if self.worker.is_none() && self.rests_until.is_some_and(|until| Instant::now() < until) {
            return None;
        }
        let worker = self
            .worker
            .get_or_insert_with(|| Worker::start(Arc::clone(&self.connect)));
        let why = match worker.ask() {
            Answer::Now(reading) => {
                if std::mem::take(&mut self.told) {
                    tracing::info!("the X server tells of the keys again");
                }
                return Some(reading);
            }
            Answer::Late => "no answer yet".to_owned(),
            Answer::Never(why) => {
                self.worker = None;
                self.rests_until = Some(Instant::now() + RETRY);
                why
            }
        };
        if !std::mem::replace(&mut self.told, true) {
            tracing::warn!(%why, "the X server does not tell of the keys: no shortcut works");
        }
        None
    }
}

impl KeySource for SystemKeys {
    fn reader(&self) -> KeyReader {
        self.reader
    }

    fn read(&mut self) -> Option<&dyn KeyState> {
        self.reading = self.ask();
        self.reading.as_ref().map(|reading| reading as _)
    }
}
