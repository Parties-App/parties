//! Notifications on a Linux desktop: `org.freedesktop.Notifications` on the
//! session bus, which the desktop or a program of its own serves.
//!
//! - **What people wrote stays text.** The title and the body hold names of
//!   others. A server may read the body as markup, and says so among its
//!   capabilities: then it gets it escaped. The title is plain text for every
//!   server. Line breaks and other control characters become spaces
//!   ([`one_line`]).
//! - **A server that hangs** holds nobody up: a thread makes the calls, each
//!   within [`LIMIT`], and no more than [`WAITING`] notifications wait for
//!   it.
//! - **The connection stays open** while the client runs. GNOME Shell takes
//!   the notifications of a program away when its connection closes (read in
//!   46, `js/ui/notificationDaemon.js`), but only of one it knows by a window
//!   or a desktop file. So [`show_once`], which closes it, names no desktop
//!   file.
//! - **Without a sound**: the client plays its own.

use std::collections::HashMap;
use std::time::Duration;

use tokio::sync::mpsc::{Receiver, Sender, channel};
use zbus::export::serde::Serialize;
use zbus::zvariant::{DynamicType, Value};
use zbus::{Connection, Message};

use crate::services::{Notification, Notifier, ServiceError};

const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";

/// Who shows the notification, for the user to read.
const APP_NAME: &str = "Parties";

/// The capability of a server that reads the body as markup.
const BODY_MARKUP: &str = "body-markup";

/// How long one notification may take, with the connection to the bus and
/// the start of a server that does not run yet.
const LIMIT: Duration = Duration::from_secs(5);

/// How many notifications wait for a server that is slow. One more is an
/// error: it would be old news when it is shown.
const WAITING: usize = 8;

/// The longest title and the longest body, in characters. Names are far
/// shorter; this is for the day one is not.
const MAX_CHARS: usize = 1000;

/// The notifications of the desktop, shown by a thread of their own.
#[derive(Debug)]
pub struct DesktopNotifier {
    waiting: Sender<Notification>,
}

impl DesktopNotifier {
    /// Starts the thread, which ends with this. The bus is not asked before
    /// the first notification.
    ///
    /// # Errors
    ///
    /// When the system gives no thread.
    pub fn start() -> Result<Self, ServiceError> {
        let (waiting, received) = channel(WAITING);
        std::thread::Builder::new()
            .name("parties-notify".to_owned())
            .spawn(move || {
                if let Err(error) = wait_for(serve(received, Connection::session, LIMIT)) {
                    tracing::warn!(%error, "no notification will be shown");
                }
            })
            .map_err(ServiceError::failed)?;
        Ok(Self { waiting })
    }
}

impl Notifier for DesktopNotifier {
    /// Hands the notification over. What the server makes of it is known
    /// later, and goes into the log.
    fn notify(&self, notification: &Notification) -> Result<(), ServiceError> {
        self.waiting
            .try_send(notification.clone())
            .map_err(|_| ServiceError::failed("the ones before it are not shown yet"))
    }
}

/// Shows one notification and waits until the server has it: for a client
/// that ends. That takes [`LIMIT`] at most.
///
/// # Errors
///
/// Why it is not shown.
pub fn show_once(notification: &Notification) -> Result<(), ServiceError> {
    wait_for(within(LIMIT, async {
        show(&Connection::session().await?, notification).await
    }))?
}

/// Runs `work` on this thread, in a runtime of its own.
fn wait_for<T>(work: impl Future<Output = T>) -> Result<T, ServiceError> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map(|runtime| runtime.block_on(work))
        .map_err(ServiceError::failed)
}

/// Shows what comes in, one after the other, over a connection that is made
/// for the first and again after a failure.
async fn serve(
    mut waiting: Receiver<Notification>,
    connect: impl AsyncFn() -> zbus::Result<Connection>,
    limit: Duration,
) {
    let mut bus = None;
    while let Some(notification) = waiting.recv().await {
        let shown = within(limit, async {
            let bus = match &mut bus {
                Some(bus) => bus,
                none => none.insert(connect().await?),
            };
            show(bus, &notification).await
        });
        if let Err(error) = shown.await {
            tracing::warn!(%error, "a notification could not be shown");
            bus = None;
        }
    }
}

/// Waits for `showing` for `limit` at most.
async fn within(
    limit: Duration,
    showing: impl Future<Output = zbus::Result<()>>,
) -> Result<(), ServiceError> {
    match tokio::time::timeout(limit, showing).await {
        Ok(shown) => shown.map_err(|error| reason(&error)),
        Err(_) => Err(ServiceError::failed(format_args!(
            "no answer in {} seconds",
            limit.as_secs_f32()
        ))),
    }
}

/// An error for the log. Of one the server gave only the name: its words may
/// repeat the notification.
fn reason(error: &zbus::Error) -> ServiceError {
    match error {
        zbus::Error::MethodError(name, _, _) => ServiceError::failed(name),
        other => ServiceError::failed(other),
    }
}

/// Has the server on `bus` show `notification`.
async fn show(bus: &Connection, notification: &Notification) -> zbus::Result<()> {
    // Asked each time: another server may have taken the place of the last.
    let answer = call(bus, "GetCapabilities", &()).await?;
    let capabilities: Vec<String> = answer.body().deserialize()?;
    let reads_markup = capabilities.iter().any(|it| it == BODY_MARKUP);

    let title = one_line(&notification.title);
    let body = one_line(&notification.body);
    let body = if reads_markup { escaped(&body) } else { body };
    let new = 0_u32;
    let no_icon = "";
    let no_buttons: [&str; 0] = [];
    let hints = HashMap::from([("suppress-sound", Value::from(true))]);
    let as_long_as_the_server_likes = -1_i32;
    call(
        bus,
        "Notify",
        &(
            APP_NAME,
            new,
            no_icon,
            &*title,
            &*body,
            &no_buttons[..],
            hints,
            as_long_as_the_server_likes,
        ),
    )
    .await
    .map(drop)
}

async fn call(
    bus: &Connection,
    method: &str,
    arguments: &(impl Serialize + DynamicType),
) -> zbus::Result<Message> {
    bus.call_method(Some(NAME), PATH, Some(NAME), method, arguments)
        .await
}

/// `text` on one line and not too long: a name that brings a line break
/// cannot add a sentence of its own.
fn one_line(text: &str) -> String {
    let breaks = |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
    text.chars()
        .take(MAX_CHARS)
        .map(|c| if breaks(c) { ' ' } else { c })
        .collect()
}

/// `text` for a server that reads markup, which then shows it as it is.
fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

#[cfg(test)]
mod tests;
