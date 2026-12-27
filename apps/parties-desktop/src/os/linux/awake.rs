//! Keeps the computer awake during a call, by asking the desktop.
//!
//! | Whom | For what |
//! |---|---|
//! | The portal, `org.freedesktop.portal.Inhibit` | That the computer does not go to sleep by itself, and for a stream that the session does not become idle |
//! | `org.freedesktop.ScreenSaver` | That the screen stays on, for a stream: the portal of Plasma passes that on from 6.2 only (read in `xdg-desktop-portal-kde`), and Debian 12 and Ubuntu 24.04 have an older one |
//! | `org.freedesktop.PowerManagement`, where a program has that name | That the computer does not go to sleep by itself. That of Plasma takes it for this alone (read in `powerdevilfdoconnector.cpp`); that of Xfce keeps a list of its own (read in `xfpm-inhibit.c`) |
//! | logind, `org.freedesktop.login1` | That the system counts as in use. For a stream, and in a call without one where no power manager said yes |
//!
//! The others are asked whatever the portal says, for **its "yes" proves
//! nothing**: it answers before its backend does, and that one refuses to
//! keep the computer from sleeping on a desktop without the session manager
//! of GNOME (read in `xdg-desktop-portal` 1.18 and
//! `xdg-desktop-portal-gtk`).
//!
//! logind is asked for `idle` and not for `sleep`: that would keep the user
//! from putting the computer to sleep themselves. Plasma takes `idle` for a
//! wish that the screen stays on (read in `powerdevilpolicyagent.cpp`),
//! which a call without a stream does not ask for. Its power manager makes
//! logind needless there.
//! GNOME does not read this lock (read in `gnome-session`,
//! `gnome-settings-daemon` and `mutter`). `swayidle` does: with it, a screen
//! neither turns off nor locks by itself during a call.
//!
//! **Nothing is taken back by a call.** Each wish has a connection of its
//! own, and those of the session forget what a program asked when its
//! connection closes; logind when the descriptor it gave is closed. The
//! system closes both for a client that crashed or was killed, so there is
//! one way for every end, and it is the usual one.
//!
//! A thread makes the calls, each within [`LIMIT`], and nobody waits for it:
//! a bus that hangs holds up neither the shell nor the end of the client.

use std::collections::HashMap;
use std::time::Duration;

use tokio::sync::watch;
use zbus::Connection;
use zbus::zvariant::{OwnedFd, Value};

use super::bus::{wait_for, within};
use crate::policy::Awake;
use crate::services::{ServiceError, Wakefulness};

/// How long one of them may take to answer.
const LIMIT: Duration = Duration::from_secs(5);

/// Who asks and why, for a user who looks what keeps the computer awake.
const WHO: &str = "Parties";
const WHY: &str = "In a voice room";

/// Flags of the portal: the computer does not suspend, the session does not
/// become idle.
const SUSPEND: u32 = 4;
const IDLE: u32 = 8;

/// Asks the desktop, on a thread of its own.
#[derive(Debug)]
pub struct DesktopWakefulness {
    wish: watch::Sender<Awake>,
}

impl DesktopWakefulness {
    /// Starts the thread, which ends with this and lets the computer go.
    /// Nobody is asked before there is a wish.
    ///
    /// # Errors
    ///
    /// When the system gives no thread.
    pub fn start() -> Result<Self, ServiceError> {
        let (wish, wishes) = watch::channel(Awake::No);
        std::thread::Builder::new()
            .name("parties-awake".to_owned())
            .spawn(move || {
                if let Err(error) = wait_for(follow(wishes)) {
                    tracing::warn!(%error, "the computer may go to sleep during a call");
                }
            })
            .map_err(ServiceError::failed)?;
        Ok(Self { wish })
    }
}

impl Wakefulness for DesktopWakefulness {
    /// Hands the wish over. What comes of it goes into the log.
    fn stay(&self, awake: Awake) -> Result<(), ServiceError> {
        self.wish
            .send(awake)
            .map_err(|_| ServiceError::failed("nobody asks the desktop any more"))
    }
}

/// Asks for each wish. One that another replaced meanwhile is passed over.
async fn follow(mut wishes: watch::Receiver<Awake>) {
    let mut held = None;
    while wishes.changed().await.is_ok() {
        let screen = match *wishes.borrow_and_update() {
            Awake::No => {
                held = None;
                continue;
            }
            Awake::System => false,
            Awake::Screen => true,
        };
        let session = within(LIMIT, Connection::session()).await;
        match Held::ask(session, Connection::system, screen, LIMIT).await {
            // The one before ends only here.
            Ok(new) => held = Some(new),
            Err(error) => tracing::warn!(%error, "the computer may go to sleep during a call"),
        }
    }
    drop(held);
}

/// The computer stays awake while this lives.
struct Held {
    /// What those of the session know the client by.
    _session: Option<Connection>,
    /// What logind gave.
    _logind: Option<OwnedFd>,
}

impl Held {
    /// Asks over the bus of the `session`, and over that of the `system`; with `screen`, that the screen stays on too.
    async fn ask(
        session: Result<Connection, ServiceError>,
        system: impl AsyncFnOnce() -> zbus::Result<Connection>,
        screen: bool,
        limit: Duration,
    ) -> Result<Self, ServiceError> {
        let [portal, screen_saver, power_manager] = match &session {
            Ok(bus) => [
                within(limit, ask_portal(bus, screen)).await,
                if screen {
                    within(limit, ask_screen_saver(bus)).await
                } else {
                    Err(ServiceError::failed("not asked"))
                },
                within(limit, ask_power_manager(bus)).await,
            ],
            Err(error) => [(); 3].map(|()| Err(error.clone())),
        };
        let logind = if screen || power_manager.is_err() {
            within(limit, async { ask_logind(&system().await?).await }).await
        } else {
            Err(ServiceError::failed("not asked"))
        };
        let answers = format!(
            "portal: {}, screen saver: {}, power manager: {}, logind: {}",
            in_words(&portal),
            in_words(&screen_saver),
            in_words(&power_manager),
            in_words(&logind)
        );
        let by_session = portal.is_ok() || screen_saver.is_ok() || power_manager.is_ok();
        if !by_session && logind.is_err() {
            return Err(ServiceError::Failed(answers));
        }
        tracing::info!(screen, %answers, "the desktop was asked to keep the computer awake");
        Ok(Self {
            _session: session.ok().filter(|_| by_session),
            _logind: logind.ok(),
        })
    }
}

/// An answer, for the log.
fn in_words<T>(answer: &Result<T, ServiceError>) -> String {
    match answer {
        Ok(_) => "yes".to_owned(),
        Err(error) => error.to_string(),
    }
}

async fn ask_portal(bus: &Connection, screen: bool) -> zbus::Result<()> {
    let no_window = "";
    let flags = if screen { SUSPEND | IDLE } else { SUSPEND };
    bus.call_method(
        Some("org.freedesktop.portal.Desktop"),
        "/org/freedesktop/portal/desktop",
        Some("org.freedesktop.portal.Inhibit"),
        "Inhibit",
        &(
            no_window,
            flags,
            HashMap::from([("reason", Value::from(WHY))]),
        ),
    )
    .await
    .map(drop)
}

async fn ask_screen_saver(bus: &Connection) -> zbus::Result<()> {
    bus.call_method(
        Some("org.freedesktop.ScreenSaver"),
        "/org/freedesktop/ScreenSaver",
        Some("org.freedesktop.ScreenSaver"),
        "Inhibit",
        &(WHO, WHY),
    )
    .await
    .map(drop)
}

/// Asks a power manager with a list of its own. One that does not run is
/// not started for this.
async fn ask_power_manager(bus: &Connection) -> zbus::Result<()> {
    const NAME: &str = "org.freedesktop.PowerManagement";
    let runs = bus
        .call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "NameHasOwner",
            &NAME,
        )
        .await?;
    if !runs.body().deserialize::<bool>()? {
        return Err(zbus::Error::Failure("not there".to_owned()));
    }
    bus.call_method(
        Some(NAME),
        "/org/freedesktop/PowerManagement/Inhibit",
        Some("org.freedesktop.PowerManagement.Inhibit"),
        "Inhibit",
        &(WHO, WHY),
    )
    .await
    .map(drop)
}

async fn ask_logind(bus: &Connection) -> zbus::Result<OwnedFd> {
    let answer = bus
        .call_method(
            Some("org.freedesktop.login1"),
            "/org/freedesktop/login1",
            Some("org.freedesktop.login1.Manager"),
            "Inhibit",
            &("idle", WHO, WHY, "block"),
        )
        .await?;
    answer.body().deserialize()
}

#[cfg(test)]
mod tests;
