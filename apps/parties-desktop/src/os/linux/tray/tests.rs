//! The icon as a panel sees it: the test plays the watcher and the program
//! that shows icons, on a bus of its own.

use std::collections::HashMap;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;

use futures_util::StreamExt as _;
use tokio::sync::mpsc::{UnboundedSender, unbounded_channel};
use zbus::connection::Builder;
use zbus::{OwnedVariant, Structure, Variant};

use super::super::tests::on_a_bus;
use super::*;
use crate::l10n::msg;

/// A limit no test waits for.
const LONG: Duration = Duration::from_secs(30);

/// What the test has the panel do.
enum Do {
    /// Says from now on whether it shows icons.
    ShowIcons(bool),
    /// Says that nobody shows icons any more, and is back at once: only the
    /// icon itself asks early enough to hear that. Tells when it did.
    Blink(Sender<()>),
    /// Clicks the icon.
    Click,
    /// Clicks the entry of the menu with this text.
    Choose(String),
    /// Reads the menu: the texts, and "-" for a line.
    ReadMenu(Sender<Vec<String>>),
    /// Reads a property of the icon.
    Read(&'static str, Sender<OwnedVariant>),
}

/// The watcher and the program that shows icons, until it is dropped.
struct Panel {
    orders: UnboundedSender<Do>,
    /// Gets each icon the panel is told of.
    icons: Receiver<String>,
}

impl Panel {
    /// Starts one that answers, and waits until it can be found.
    fn start() -> Self {
        let (orders, mut ordered) = unbounded_channel();
        let (told, icons) = channel();
        let (runs, running) = channel();
        std::thread::spawn(move || {
            wait_for(async {
                let bus = Builder::session().name(WATCHER).build().await?;
                let mut calls = MessageStream::from(&bus);
                runs.send(()).expect("somebody waits");
                let (mut icon, mut shows) = (String::new(), true);
                let (mut offered_by, mut blinks) = (None, None::<Sender<()>>);
                loop {
                    tokio::select! {
                        call = calls.next() => {
                            let call = call.expect("a bus")?;
                            let caller = call.header().sender().map(ToString::to_string);
                            let asks = call.header().member().is_some_and(|it| it == "Get");
                            if asks && caller == offered_by
                                && let Some(heard) = blinks.take()
                            {
                                answer(&bus, &call, false).await?;
                                let _ = heard.send(());
                                continue;
                            }
                            if let Some(new) = answer(&bus, &call, shows).await? {
                                icon.clone_from(&new);
                                offered_by = caller;
                                let _ = told.send(new);
                            }
                        }
                        order = ordered.recv() => match order {
                            Some(Do::ShowIcons(now)) => {
                                shows = now;
                                say(&bus, if now { "Registered" } else { "Unregistered" }).await?;
                            }
                            Some(Do::Blink(heard)) => {
                                blinks = Some(heard);
                                say(&bus, "Unregistered").await?;
                            }
                            Some(order) => use_icon(&bus, &icon, order).await?,
                            None => return zbus::Result::Ok(()),
                        }
                    }
                }
            })
            .expect("a runtime")
            .expect("a panel that works");
        });
        running.recv_timeout(LONG).expect("the panel runs");
        Self { orders, icons }
    }

    fn order(&self, order: Do) {
        assert!(self.orders.send(order).is_ok(), "the panel runs");
    }

    /// The next icon it is told of.
    fn icon(&self) -> String {
        self.icons.recv_timeout(LONG).expect("an icon")
    }

    fn menu(&self) -> Vec<String> {
        let (tell, told) = channel();
        self.order(Do::ReadMenu(tell));
        told.recv_timeout(LONG).expect("a menu")
    }

    fn property(&self, name: &'static str) -> OwnedVariant {
        let (tell, told) = channel();
        self.order(Do::Read(name, tell));
        told.recv_timeout(LONG).expect("a value")
    }
}

/// Has the watcher say what became of the program that shows icons.
async fn say(bus: &Connection, what: &str) -> zbus::Result<()> {
    let signal = format!("StatusNotifierHost{what}");
    bus.emit_signal(None::<&str>, WATCHER_PATH, WATCHER, &*signal, &())
        .await
}

/// Answers a program that offers its icon, whose name it gives.
async fn answer(
    bus: &Connection,
    call: &zbus::Message,
    shows: bool,
) -> zbus::Result<Option<String>> {
    let header = call.header();
    let member = header.member().map(ToString::to_string);
    match member.as_deref() {
        Some("RegisterStatusNotifierItem") => {
            bus.reply(&header, &()).await?;
            Ok(Some(call.body().deserialize()?))
        }
        Some("Get") => {
            bus.reply(&header, &Variant::from(shows)).await?;
            Ok(None)
        }
        // What the bus itself says.
        _ => Ok(None),
    }
}

/// Does with `icon` what a program that shows icons does.
async fn use_icon(bus: &Connection, icon: &str, order: Do) -> zbus::Result<()> {
    const ITEM: &str = "org.kde.StatusNotifierItem";
    let item = "/StatusNotifierItem";
    match order {
        Do::ShowIcons(_) | Do::Blink(_) => unreachable!("the panel does it"),
        Do::Click => {
            bus.call_method(Some(icon), item, Some(ITEM), "Activate", &(7, 7))
                .await?;
        }
        Do::Read(name, tell) => {
            let properties = Some("org.freedesktop.DBus.Properties");
            let answer = bus
                .call_method(Some(icon), item, properties, "Get", &(ITEM, name))
                .await?;
            tell.send(answer.body().deserialize()?).expect("read");
        }
        Do::ReadMenu(tell) => {
            let menu = read_menu(bus, icon).await?;
            tell.send(menu.into_iter().map(|(_, text)| text).collect())
                .expect("read");
        }
        Do::Choose(wanted) => {
            let menu = read_menu(bus, icon).await?;
            let (id, _) = menu
                .iter()
                .find(|(_, text)| *text == wanted)
                .expect("the entry");
            let clicked = (*id, "clicked", Variant::from(0), 0_u32);
            bus.call_method(Some(icon), MENU_PATH, Some(MENU), "Event", &clicked)
                .await?;
        }
    }
    Ok(())
}

const MENU_PATH: &str = "/MenuBar";
const MENU: &str = "com.canonical.dbusmenu";

/// The entries of the menu of `icon`: the number and the text of each.
async fn read_menu(bus: &Connection, icon: &str) -> zbus::Result<Vec<(i32, String)>> {
    let everything = (0, -1, Vec::<String>::new());
    let answer = bus
        .call_method(Some(icon), MENU_PATH, Some(MENU), "GetLayout", &everything)
        .await?;
    type Layout = (i32, HashMap<String, OwnedVariant>, Vec<OwnedVariant>);
    let body = answer.body();
    let (_, (_, _, entries)): (u32, Layout) = body.deserialize()?;
    let mut menu = Vec::new();
    for entry in entries {
        let entry = Structure::try_from(entry)?;
        let (id, properties, _) =
            <(i32, HashMap<String, OwnedVariant>, Vec<OwnedVariant>)>::try_from(entry)?;
        let text = match properties.get("label") {
            Some(label) => <&str>::try_from(label)?.to_owned(),
            None => "-".to_owned(),
        };
        menu.push((id, text));
    }
    Ok(menu)
}

/// Where the tray of a test reports, and what it said.
fn reports() -> (OnTray, Receiver<TrayEvent>) {
    let (tell, told) = channel();
    (
        Arc::new(move |event| tell.send(event).expect("the test listens")),
        told,
    )
}

/// The next report.
fn told(reports: &Receiver<TrayEvent>) -> TrayEvent {
    reports.recv_timeout(LONG).expect("a report")
}

#[test]
#[ignore = "needs dbus-run-session, for a bus of its own"]
fn a_panel_shows_the_icon_and_reports_the_clicks() {
    let name = "os::linux::tray::tests::a_panel_shows_the_icon_and_reports_the_clicks";
    on_a_bus(name, || {
        let panel = Panel::start();
        let (on, reported) = reports();
        assert_eq!(create(on), Ok(()));
        // Before `create` returns, for whoever decides how to start.
        assert_eq!(reported.try_recv(), Ok(TrayEvent::There));
        let first = panel.icon();

        let text = |name| String::try_from(panel.property(name)).expect("a text");
        assert_eq!(text("Id"), "parties");
        assert_eq!(text("Title"), "Parties");
        assert_eq!(text("Category"), "Communications");
        let pictures = Vec::<(i32, i32, Vec<u8>)>::try_from(panel.property("IconPixmap"));
        let pictures = pictures.expect("pictures");
        assert_eq!(pictures.len(), PICTURES.len());
        for ((side, rgba), (width, height, argb)) in PICTURES.iter().zip(&pictures) {
            assert_eq!((*width, *height), (side.cast_signed(), side.cast_signed()));
            let same = |(rgba, argb): (&[u8], &[u8])| {
                [argb[1], argb[2], argb[3], argb[0]] == [rgba[0], rgba[1], rgba[2], rgba[3]]
            };
            assert!(rgba.chunks_exact(4).zip(argb.chunks_exact(4)).all(same));
        }

        let texts = || {
            [
                msg::tray_open(),
                "-",
                msg::tray_mute(),
                msg::tray_deafen(),
                "-",
                msg::tray_quit(),
            ]
        };
        assert_eq!(panel.menu(), texts());
        panel.order(Do::Click);
        assert_eq!(told(&reported), TrayEvent::Open);
        for (entry, event) in [
            (msg::tray_open(), TrayEvent::Open),
            (msg::tray_mute(), TrayEvent::ToggleMute),
            (msg::tray_deafen(), TrayEvent::ToggleDeafen),
            (msg::tray_quit(), TrayEvent::Quit),
        ] {
            panel.order(Do::Choose(entry.to_owned()));
            assert_eq!(told(&reported), event, "{entry}");
        }

        // Another language, in the same icon.
        let english = texts();
        parties_l10n::set_language(Language::PSEUDO);
        follow_language();
        assert_ne!(texts(), english);
        let asked = Instant::now();
        while panel.menu() != texts() {
            assert!(asked.elapsed() < LONG, "the menu stays in English");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(panel.icons.try_recv().is_err(), "it is {first} still");
        assert!(reported.try_recv().is_err());
    });
}

#[test]
#[ignore = "needs dbus-run-session, for a bus of its own"]
fn the_icon_goes_and_comes_with_the_panel() {
    let name = "os::linux::tray::tests::the_icon_goes_and_comes_with_the_panel";
    on_a_bus(name, || {
        let (on, reported) = reports();
        let made = create(on);
        assert!(matches!(made, Err(ServiceError::Failed(_))), "{made:?}");
        assert!(reported.try_recv().is_err(), "there was none to lose");

        let panel = Panel::start();
        assert_eq!(told(&reported), TrayEvent::There);
        let first = panel.icon();
        drop(panel);
        assert_eq!(told(&reported), TrayEvent::Gone);

        let panel = Panel::start();
        assert_eq!(told(&reported), TrayEvent::There);
        assert_ne!(panel.icon(), first);
        panel.order(Do::Click);
        assert_eq!(told(&reported), TrayEvent::Open);
        // The watcher stays, and what shows the icons ends.
        panel.order(Do::ShowIcons(false));
        assert_eq!(told(&reported), TrayEvent::Gone);
        panel.order(Do::ShowIcons(true));
        assert_eq!(told(&reported), TrayEvent::There);
        panel.icon();

        // The end of the client is no loss to report.
        remove();
        assert!(reported.recv_timeout(Duration::from_millis(500)).is_err());
    });
}

#[test]
#[ignore = "needs dbus-run-session, for a bus of its own"]
fn the_icon_outlives_a_panel_that_is_back_before_the_client_asks() {
    let name = "os::linux::tray::tests::\
                the_icon_outlives_a_panel_that_is_back_before_the_client_asks";
    on_a_bus(name, || {
        let panel = Panel::start();
        let (on, reported) = reports();
        assert_eq!(create(on), Ok(()));
        assert_eq!(told(&reported), TrayEvent::There);
        panel.icon();

        let (hear, heard) = channel();
        panel.order(Do::Blink(hear));
        heard.recv_timeout(LONG).expect("the icon asks");
        // Time enough for an icon that gives up.
        std::thread::sleep(Duration::from_millis(300));
        panel.order(Do::Click);
        assert_eq!(told(&reported), TrayEvent::Open);
    });
}
