//! Who has the keyboard, which the toolkit does not tell and the X server
//! does.
//!
//! The window manager gives the focus to a window that appears, and does
//! nothing for one that shows already and is covered; it can be asked for
//! the other way. What the toolkit's handle of a window says of the focus is
//! from the moment the handle was made (`WindowHandle::info`, read in lurq
//! 0.88.0).
//!
//! Under Wayland there is nobody to ask: a window has no number there.

use std::sync::{Mutex, PoisonError};

use parties_ui::window::NativeWindow;
use x11rb::connection::Connection;
use x11rb::errors::ReplyError;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ClientMessageEvent, ConnectionExt as _, EventMask, PropMode, Window,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

/// The message has the window manager bring a window to the front. It says
/// that this is an act of the user: a click on the icon, a second start, a
/// link. A manager may refuse a program that asks by itself.
const ACTIVE: &str = "_NET_ACTIVE_WINDOW";
const BY_THE_USER: u32 = 2;

/// The time of the last act of the user in a window. For a window that
/// appears, none says that it was not asked for.
const USER_TIME: &str = "_NET_WM_USER_TIME";
const NONE: u32 = 0;

/// Asks the X server, over a connection of its own that is made when it is
/// first needed: that of the toolkit is not to be had. From any thread.
#[derive(Debug, Default)]
pub struct Front {
    server: Mutex<Option<Server>>,
}

/// The connection, and the window all others are in.
#[derive(Debug)]
struct Server {
    connection: RustConnection,
    root: Window,
}

impl Front {
    /// Whether `window` has the keyboard.
    #[must_use]
    pub fn is(&self, window: NativeWindow) -> bool {
        self.ask(window, |server, window| {
            Ok(server.connection.get_input_focus()?.reply()?.focus == window)
        })
        .unwrap_or(false)
    }

    /// Brings `window`, which shows, to the front.
    pub fn bring(&self, window: NativeWindow) {
        if let Err(error) = self.ask(window, Server::ask_for_the_front) {
            tracing::warn!(%error, "the window may stay behind others");
        }
    }

    /// Has the focus stay where it is when `window`, which is hidden,
    /// shows. The window manager can read that once this returns.
    pub fn leave(&self, window: NativeWindow) {
        if let Err(error) = self.ask(window, Server::refuse_the_focus) {
            tracing::warn!(%error, "the window may take the focus");
        }
    }

    /// The answer to `question`. After an error the next one is asked over
    /// another connection.
    fn ask<T>(
        &self,
        window: NativeWindow,
        question: impl FnOnce(&Server, Window) -> Result<T, ReplyError>,
    ) -> Result<T, String> {
        let window = Window::try_from(window).map_err(|error| error.to_string())?;
        let mut held = self.server.lock().unwrap_or_else(PoisonError::into_inner);
        let server = match held.take() {
            Some(server) => server,
            None => Server::connect(None)?,
        };
        let answer = question(&server, window).map_err(|error| error.to_string())?;
        *held = Some(server);
        Ok(answer)
    }
}

impl Server {
    /// Connects to `display`, or to the one of the session.
    fn connect(display: Option<&str>) -> Result<Self, String> {
        let (connection, screen) = x11rb::connect(display).map_err(|error| error.to_string())?;
        let screens = &connection.setup().roots;
        let root = screens.get(screen).ok_or("there is no such screen")?.root;
        Ok(Self { connection, root })
    }

    fn ask_for_the_front(&self, window: Window) -> Result<(), ReplyError> {
        let what = self.atom(ACTIVE)?;
        let message = ClientMessageEvent::new(32, window, what, [BY_THE_USER, 0, 0, 0, 0]);
        let to_the_manager = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
        self.connection
            .send_event(false, self.root, to_the_manager, message)?
            .check()
    }

    fn refuse_the_focus(&self, window: Window) -> Result<(), ReplyError> {
        let time = self.atom(USER_TIME)?;
        self.connection
            .change_property32(PropMode::REPLACE, window, time, AtomEnum::CARDINAL, &[NONE])?
            .check()
    }

    fn atom(&self, name: &str) -> Result<Atom, ReplyError> {
        let asked = self.connection.intern_atom(false, name.as_bytes())?;
        Ok(asked.reply()?.atom)
    }
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, BufReader};
    use std::process::{Child, Command, Stdio};

    use x11rb::protocol::Event;
    use x11rb::protocol::xproto::{
        ChangeWindowAttributesAux, CreateWindowAux, InputFocus, WindowClass,
    };

    use super::*;

    /// An X server without a screen, until this is dropped.
    struct Display(Child);

    impl Drop for Display {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// Starts one, and connects to it.
    fn display() -> (Display, Server) {
        let mut child = Command::new("Xvfb")
            .args(["-displayfd", "1", "-nolisten", "tcp"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("started");
        let output = child.stdout.take().expect("its output");
        let display = Display(child);
        let mut number = String::new();
        BufReader::new(output)
            .read_line(&mut number)
            .expect("its number");
        let server = Server::connect(Some(&format!(":{}", number.trim())));
        (display, server.expect("connected"))
    }

    #[test]
    #[ignore = "needs Xvfb for a display of its own, and a /tmp/.X11-unix it can write to"]
    fn the_x_server_and_the_window_manager_understand_what_is_asked() {
        let (_display, server) = display();
        let root = server.root;
        let connection = &server.connection;
        let window = connection.generate_id().expect("a number");
        let depth = x11rb::COPY_DEPTH_FROM_PARENT;
        let (kind, visual) = (WindowClass::INPUT_OUTPUT, x11rb::COPY_FROM_PARENT);
        connection
            .create_window(
                depth,
                window,
                root,
                0,
                0,
                9,
                9,
                0,
                kind,
                visual,
                &CreateWindowAux::new(),
            )
            .and_then(|_| connection.map_window(window))
            .expect("sent")
            .check()
            .expect("a window");

        server.refuse_the_focus(window).expect("asked");
        let time = server.atom(USER_TIME).expect("an atom");
        let read = connection
            .get_property(false, window, time, AtomEnum::CARDINAL, 0, 8)
            .expect("sent")
            .reply()
            .expect("a property");
        assert_eq!(read.value32().map(Iterator::collect), Some(vec![0]));

        // The test listens where a window manager does.
        let listen = ChangeWindowAttributesAux::new().event_mask(EventMask::SUBSTRUCTURE_REDIRECT);
        connection
            .change_window_attributes(root, &listen)
            .expect("sent")
            .check()
            .expect("nobody else manages the windows");
        server.ask_for_the_front(window).expect("asked");
        let Event::ClientMessage(message) = connection.wait_for_event().expect("an event") else {
            panic!("another event");
        };
        assert_eq!(message.window, window);
        assert_eq!(message.type_, server.atom(ACTIVE).expect("an atom"));
        assert_eq!(message.data.as_data32()[0], BY_THE_USER);

        // The connection is kept from one question to the next.
        let front = Front {
            server: Mutex::new(Some(server)),
        };
        let native = NativeWindow::try_from(window).expect("a number");
        assert!(!front.is(native));
        front
            .ask(native, |server, window| {
                let to_the_parent = InputFocus::PARENT;
                server
                    .connection
                    .set_input_focus(to_the_parent, window, x11rb::CURRENT_TIME)?
                    .check()
            })
            .expect("the focus");
        assert!(front.is(native));
    }
}
