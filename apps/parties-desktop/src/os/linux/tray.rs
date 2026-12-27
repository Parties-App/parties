//! The icon in the tray of a Linux desktop and its menu.
//!
//! The icon is a `StatusNotifierItem`: the client offers it on the session
//! bus, and a program of the desktop shows it. That program registers with a
//! *watcher*, which the client tells of its icon. KDE Plasma has both, most
//! panels do, and GNOME only with an extension. Ubuntu brings that; without
//! it there is no tray, and a close of the window quits.
//!
//! The client goes by what the watcher says. Those of Plasma and of the
//! extension of GNOME always say that a program shows icons (by a comment in
//! `ksni` 0.3.9, `service.rs`). On Plasma, a panel that ended or has no tray
//! is not noticed for that reason: a hidden window has no icon then, and a
//! second start brings it back.
//!
//! It has the functions of the tray of the other systems (`os/tray.rs`), so
//! that `main` need not know. What differs:
//!
//! - **The icon may go and come while the client runs**: the watcher ends, or
//!   says that nobody shows icons any more, or GNOME locks the screen, which takes its extensions away. The shell is
//!   told ([`TrayEvent::Gone`], [`TrayEvent::There`]), and brings a hidden
//!   window back. [`create`] may fail and the icon still appear later, when
//!   the client started before the panel.
//! - **The events come on a thread of the tray**, not on that of the window.
//! - **Which click opens the window** is up to the desktop: one in Plasma, a
//!   double click in GNOME, where one opens the menu. The menu has the entry
//!   everywhere.
//! - **A bus that hangs holds nobody up**: the start waits for [`LIMIT`], and
//!   the end not at all. The icon goes with the connection, which closes with
//!   the client however that ends.

use std::cell::RefCell;
use std::future::poll_fn;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::mpsc::{SyncSender, sync_channel};
use std::time::Duration;

use ksni::menu::{MenuItem, StandardItem};
use ksni::{Category, Icon, ToolTip, TrayMethods};
use parties_l10n::Language;
use tokio::sync::watch;
use zbus::export::futures_core::Stream;
use zbus::fdo::DBusProxy;
use zbus::names::OwnedUniqueName;
use zbus::{Connection, MessageStream, OwnedVariant};

use super::bus::{wait_for, within};
use crate::os::tray_face::{MUTE, PICTURES, QUIT, entries, event_of};
use crate::services::{ServiceError, TrayEvent};

/// How long one question to the desktop may take. The first ones are asked
/// before the window opens.
const LIMIT: Duration = Duration::from_secs(2);

/// How long until the desktop is asked again without having said anything.
/// It may only have been too busy to answer, as at sign-in.
const AGAIN: Duration = Duration::from_secs(30);

/// How long a start at sign-in, which is to go to the tray, waits for the
/// panel with its window hidden. The two start side by side.
pub const PANEL_STARTS: Duration = Duration::from_secs(5);

/// The watcher: its name on the bus, which is also its interface.
const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";

/// Where the events of the tray go. Called on the thread of the tray.
pub type OnTray = Arc<dyn Fn(TrayEvent) + Send + Sync>;

thread_local! {
    /// The language of the menu, for the thread of the tray, which ends when
    /// this is dropped. Kept as on the other systems: by the thread that
    /// made the tray.
    static TRAY: RefCell<Option<watch::Sender<Language>>> = const { RefCell::new(None) };
}

/// Puts the icon into the tray, and keeps it there until [`remove`]. `on` is
/// also told whether it is there: before this returns, and whenever that
/// changes.
///
/// # Errors
///
/// When nobody shows it now. It appears by itself once somebody does.
pub fn create(on: OnTray) -> Result<(), ServiceError> {
    let (language, languages) = watch::channel(parties_l10n::language());
    let (answer, answered) = sync_channel(1);
    std::thread::Builder::new()
        .name("parties-tray".to_owned())
        .spawn(move || {
            if let Err(error) = wait_for(keep(&on, languages, &answer)) {
                tracing::warn!(%error, "there will be no tray icon");
            }
        })
        .map_err(ServiceError::failed)?;
    TRAY.set(Some(language));
    answered
        .recv_timeout(LIMIT)
        .unwrap_or_else(|_| Err(ServiceError::failed("the desktop did not answer in time")))
}

/// Writes the menu in the language in use, if it is in another.
pub fn follow_language() {
    TRAY.with_borrow(|tray| {
        if let Some(tray) = tray {
            let now = parties_l10n::language();
            tray.send_if_modified(|language| std::mem::replace(language, now) != now);
        }
    });
}

/// Takes the icon out of the tray, without waiting for that.
pub fn remove() {
    TRAY.set(None);
}

/// What follows once the desktop or the client changed something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    /// The icon is offered, again or for the first time.
    TryAgain,
    /// There is no bus any more.
    BusEnded,
    /// [`remove`] was called.
    ClientEnds,
}

/// Has the icon shown whenever somebody shows icons. `answer` gets what came
/// of the first try.
async fn keep(
    on: &OnTray,
    mut language: watch::Receiver<Language>,
    answer: &SyncSender<Result<(), ServiceError>>,
) {
    let mut desktop = match within(LIMIT, Desktop::watch()).await {
        Ok(desktop) => desktop,
        Err(error) => {
            let _ = answer.try_send(Err(error));
            return;
        }
    };
    let mut there = false;
    let mut said = None;
    loop {
        let shown = match within(LIMIT, desktop.shows_icons()).await {
            Ok(watcher) => put_up(on).await.map(|icon| (watcher, icon)),
            Err(error) => Err(error),
        };
        if there != shown.is_ok() {
            there = shown.is_ok();
            on(if there {
                TrayEvent::There
            } else {
                TrayEvent::Gone
            });
        }
        // Only the first is waited for: there is room for one. Whoever gets
        // it says so in the log.
        let logged = answer
            .try_send(shown.as_ref().map(drop).map_err(Clone::clone))
            .is_ok();
        let next = match shown {
            Ok((watcher, icon)) => {
                let next = desktop.shows(&watcher, &icon, &mut language).await;
                drop(icon.shutdown());
                next
            }
            Err(error) => {
                if !logged && said.as_ref() != Some(&error) {
                    tracing::info!(%error, "nobody shows a tray icon");
                }
                said = Some(error);
                desktop.changes(&mut language).await
            }
        };
        match next {
            Next::TryAgain => {}
            Next::BusEnded => break,
            Next::ClientEnds => return,
        }
    }
    if there {
        on(TrayEvent::Gone);
    }
}

/// Offers the icon to the watcher. It ends when [`keep`] says so and not by
/// itself: `ksni` asks the watcher on its own whether somebody shows icons,
/// and a panel that starts again may tell the two of them different things.
async fn put_up(on: &OnTray) -> Result<ksni::Handle<Item>, ServiceError> {
    let item = Item { on: Arc::clone(on) };
    match tokio::time::timeout(LIMIT, item.spawn()).await {
        Ok(spawned) => spawned.map_err(ServiceError::failed),
        Err(_) => Err(ServiceError::failed("the watcher did not answer in time")),
    }
}

/// What the session bus says of the programs that show icons.
struct Desktop {
    bus: Connection,
    /// The watcher comes or goes.
    watcher: MessageStream,
    /// What it says itself, that it has a program to show icons among it.
    hosts: MessageStream,
}

impl Desktop {
    async fn watch() -> zbus::Result<Self> {
        let bus = Connection::session().await?;
        let told = async |rule: String| MessageStream::for_match_rule(&*rule, &bus, None).await;
        let watcher = told(format!(
            "type='signal',sender='org.freedesktop.DBus',interface='org.freedesktop.DBus',\
             member='NameOwnerChanged',arg0='{WATCHER}'"
        ))
        .await?;
        let hosts = told(format!(
            "type='signal',interface='{WATCHER}',path='{WATCHER_PATH}'"
        ))
        .await?;
        Ok(Self {
            watcher,
            hosts,
            bus,
        })
    }

    /// Waits for news of the watcher; `false` when the bus is gone.
    async fn changed(&mut self) -> bool {
        tokio::select! {
            more = arrives(&mut self.watcher) => more,
            more = arrives(&mut self.hosts) => more,
        }
    }

    /// The connection of the watcher, if it has a program that shows icons.
    async fn shows_icons(&self) -> zbus::Result<OwnedUniqueName> {
        let names = DBusProxy::new(&self.bus).await?;
        let watcher = names.get_name_owner(WATCHER.try_into()?).await?;
        let answer = self
            .bus
            .call_method(
                Some(WATCHER),
                WATCHER_PATH,
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &(WATCHER, "IsStatusNotifierHostRegistered"),
            )
            .await?;
        let has_a_host: OwnedVariant = answer.body().deserialize()?;
        if bool::try_from(has_a_host)? {
            Ok(watcher)
        } else {
            Err(zbus::Error::Failure(
                "the watcher has no program that shows icons".to_owned(),
            ))
        }
    }

    /// Waits while `watcher` has `icon` shown, whose menu follows `language`.
    async fn shows(
        &mut self,
        watcher: &OwnedUniqueName,
        icon: &ksni::Handle<Item>,
        language: &mut watch::Receiver<Language>,
    ) -> Next {
        loop {
            tokio::select! {
                more = self.changed() => {
                    if !more {
                        return Next::BusEnded;
                    }
                    if within(LIMIT, self.shows_icons()).await.as_ref() != Ok(watcher) {
                        return Next::TryAgain;
                    }
                }
                other = language.changed() => {
                    if other.is_err() {
                        return Next::ClientEnds;
                    }
                    // The entries are read anew, in the language in use.
                    let _ = tokio::time::timeout(LIMIT, icon.update(|_| ())).await;
                }
            }
        }
    }

    /// Waits until it is worth trying again, while there is no icon: for
    /// news, or for [`AGAIN`].
    async fn changes(&mut self, language: &mut watch::Receiver<Language>) -> Next {
        let again = tokio::time::sleep(AGAIN);
        tokio::pin!(again);
        loop {
            tokio::select! {
                () = &mut again => return Next::TryAgain,
                more = self.changed() => {
                    return if more { Next::TryAgain } else { Next::BusEnded };
                }
                other = language.changed() => {
                    if other.is_err() {
                        return Next::ClientEnds;
                    }
                }
            }
        }
    }
}

/// Waits for the next message; `false` when the connection is gone.
async fn arrives(messages: &mut MessageStream) -> bool {
    let message = poll_fn(|context| Pin::new(&mut *messages).poll_next(context)).await;
    matches!(message, Some(Ok(_)))
}

/// The icon as the desktop asks for it.
struct Item {
    on: OnTray,
}

impl ksni::Tray for Item {
    fn id(&self) -> String {
        "parties".to_owned()
    }

    fn title(&self) -> String {
        parties_ui::l10n::APP.to_owned()
    }

    fn category(&self) -> Category {
        Category::Communications
    }

    fn icon_pixmap(&self) -> Vec<Icon> {
        PICTURES.map(|(side, rgba)| icon(side, rgba)).into()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            title: parties_ui::l10n::APP.to_owned(),
            ..ToolTip::default()
        }
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let mut menu = Vec::new();
        for (id, text) in entries() {
            if matches!(id, MUTE | QUIT) {
                menu.push(MenuItem::Separator);
            }
            menu.push(MenuItem::Standard(StandardItem {
                // One underscore would mark the key of the entry.
                label: text.replace('_', "__"),
                activate: Box::new(move |item: &mut Self, _token| {
                    if let Some(event) = event_of(id) {
                        (item.on)(event);
                    }
                }),
                ..StandardItem::default()
            }));
        }
        menu
    }

    fn activate(&mut self, _x: i32, _y: i32, _token: Option<String>) {
        (self.on)(TrayEvent::Open);
    }
}

/// A picture as the interface has it: the opacity first.
fn icon(side: u32, rgba: &[u8]) -> Icon {
    let mut data = rgba.to_vec();
    for pixel in data.chunks_exact_mut(4) {
        pixel.rotate_right(1);
    }
    Icon {
        width: side.cast_signed(),
        height: side.cast_signed(),
        data,
    }
}

#[cfg(test)]
mod tests;
