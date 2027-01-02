# 19 — The Linux desktop client

> Status: plan, 2026-12-27. The owner asked for the client and answered section 9 (D-44); the rest here is proposed.
> The window was tried on virtual displays in Linux ([spike 004](../spikes/004-lurq-on-linux.md)). The client compiles there
> (section 3) and was tried there on such displays, with silent devices and test patterns. Its packages belong to the release since
> 2026-12-28 (section 6), and no release was made since. "Read" is from sources on disk, "run" says what ran,
> "reported" is from the web, "assumed" is neither.

## 1. In short

- The engine and everything below it already build for Linux, because `partiesctl` stands on them: the packages of the
  server were built and tried on x86-64 and arm64 ([11](11-quality-and-release.md) section 5.3).
- `parties-desktop` compiles for Linux since 2026-12-23 (section 3), without the services Linux has no code for. Since
  2026-12-27 it keeps its key in the keyring of the desktop, so that a build for users starts too (section 2.1).
- lurq says "Linux is not supported", and yet our window opens, draws and takes input there (run). On Wayland it cannot be
  hidden or placed, and freezes while nobody sees it. Under X11, XWayland included, it works, apart from copying text.
- So the window runs under X11, with small mends of our own and no patch of lurq (section 4).
- The long part is video: capture, hardware encoders and decoders have no Linux code at all. Streams of others are shown all the same,
  decoded on the processor; nothing can be shared, and the client offers no share (section 5.5).

## 2. What each crate lacks

Read, unless it says otherwise.

| Crate | On Linux today | Missing |
|---|---|---|
| `parties-proto`, `-perm`, `-identity`, `-transport`, `-media`, `-l10n` | In the Ubuntu job of `rust.yml` | Nothing |
| `parties-core` | In that job too | `VideoHost::system()` with Linux sources; `patterns()` is what there is |
| `parties-store` | The database works. `OsKeystore` keeps the key in the keyring of the desktop: section 2.1 | A trial with KDE Wallet and on a real desktop |
| `parties-audio` | Devices through the sound server of the desktop, PipeWire or PulseAudio: section 5.1. Opus, noise suppression and echo cancellation are the same code everywhere | A trial with real devices; the speed of DeepFilterNet3 (D-47), which came after the trials; the sound of a shared screen (`system_capture/unsupported.rs`); a real-time priority for the worker |
| `parties-video` | Pipelines and test patterns | Screens, windows, cameras, small pictures, the preview of one's own share |
| `parties-encdec` | OpenH264 both ways, `rav1d` for AV1. No H.265 at all, no AV1 encoder | A hardware backend; an own entry in `Platform` instead of `Other` |
| `parties-nvcodec` | Compiles; `Library::open` answers `UnsupportedPlatform`, and frames come in as Direct3D 11 textures only | The names of the Linux libraries, `dlopen`, frames through CUDA |
| `parties-amf` | Compiles as a stub | Nothing planned: section 5.4 |
| `parties-ui`, `parties-shell` | Compile; in the Ubuntu job of `rust.yml` | A card for decoded pictures, texts that name things of Windows |
| `parties-desktop` | Compiles; in that job too. The clipboard and the file dialogs are there | The services below |
| `parties-crash` | Works, native crashes too, as the server needs it there | Nothing: a client built with an address would send reports |
| `parties-update` | No client on Linux counts as installed, so none has an updater; and `PLATFORM` is "other" | A platform name and an installer: section 6 |
| `parties-setup` | Windows only, stays so | — |

What `parties-desktop` has for Linux is in `src/os/linux`: the clipboard (section 4.1), the choice of the display server
(section 4.2), the monitors, what opens links and folders, the notifications, the start at sign-in and the handler of links
(section 2.2), the tray, who has the focus, what keeps the computer awake, the languages, the memory and the icon of the windows
(section 2.3). The file dialogs are those of the portal, or of `zenity` where there is none.

**Shortcuts and push to talk** work through the X server (section 2.4), and the pages say where the keys are heard. In an X11 session that is
everywhere. In a Wayland session it is the client's own window: the X server there learns of a key only while one of its windows has the
keyboard, and the page "Hotkeys" and "Voice and audio" say so. Without an X server no key is read, and those pages say "not on your system
yet", with the way around it ([08](08-client-design.md) section 7, "Nobody reads the keys").

| Service | Proposed on Linux |
|---|---|
| Tray | **Done.** `StatusNotifierItem` over D-Bus with `ksni`, without GTK. GNOME shows such icons only with an extension; without one a close quits: section 2.3 |
| Global shortcuts, push to talk | **Through the X server, tried on virtual displays**: section 2.4. **Proposed, not begun:** for a Wayland session the portal `GlobalShortcuts` (reported: it tells press and release; KDE and Hyprland have it, GNOME's state is not settled). There the user picks the keys in a dialog of the system, so our page changes |
| Notifications | **Done.** `org.freedesktop.Notifications`: section 2.2 |
| A start that fails | **Done.** A notification says why: section 2.2 |
| Start at sign-in | **Done.** A file in `~/.config/autostart`: section 2.2 |
| `parties://` | **Done.** `x-scheme-handler/parties` in a `.desktop` file of the client's own: section 2.2 |
| Staying awake | **Done.** The portal `Inhibit`, a power manager and `logind`, and for the screen `org.freedesktop.ScreenSaver`: section 2.3 |
| Memory, languages, the icon | **Done.** Section 2.3. The font is built in (D-46) |
| One client per data directory | **Done.** As on macOS, but not in the temporary directory, which on Linux all users share. The socket and its lock lie in `$XDG_RUNTIME_DIR`, else in `/run/user/<uid>`, which is the same place for a program started without the variable, else in the data directory. A directory others can enter is passed over |
| Passkeys, hardware keys | None at first: the client has nobody to ask for one on Linux, and what a system has not is not offered ([13](13-profiles-access-and-hardware-keys.md) section 7.5) |
| The place of the window | **Done.** Used at the next start if RandR has a monitor there. Without an X server it is not used. Run on Xvfb under openbox and xfwm4: the window comes back to the same pixel. Weston draws a frame around it all the same, and it moves by that frame at each start |
| Full screen | lurq's, on the monitor the window is on. What the client adds for a maximised window is for Windows alone. Not tried on Linux |
| Opening a link or a folder | **Done.** `xdg-open`, started by us and not by lurq, with the `WAYLAND_DISPLAY` the client itself does without (section 4.2). Run with a program in its place; not tried with a browser |
| Light and dark | lurq cannot tell on Linux. The portal `Settings` can |

### 2.1 The keystore

The Secret Service over D-Bus, which GNOME Keyring and KDE Wallet offer (`crates/parties-store/src/keystore/linux.rs`), through the
crate `secret-service`. The keyring project we use elsewhere has a store crate on top of it, `zbus-secret-service-keyring-store`. We
do not take it: it keeps its connection to itself, so a call that waits for the user cannot be given up.

- A thread of the keystore makes all calls, in a runtime of its own: the client calls from threads of another runtime, where one
  cannot wait for D-Bus.
- The session with the keyring is always the encrypted one (read). An item names our service and the entry, the public key in it,
  as readable attributes; nothing else of it is readable while the keyring is locked.
- The key the client opens that session with always has its full length since `secret-service` 6.0.0. Before, about one start in 256
  sent a shorter one, which KDE Wallet refuses (both by a comment in its source; not run).
- An entry is stored as hexadecimal digits: the store crate says that KDE Wallet keeps text only.
- A keyring may end and start again while the client runs. A call that finds its session gone opens a new one and is made once more.
- A locked keyring asks for its password in its own window. The call waits without a limit, since the user may be typing, but no
  longer than there is somebody to answer: it fails at once when the keyring ends, when the user dismisses the question, and when
  the client quits. It is not asked again by itself. While it waits the client database waits too, and at a start the window.
- The calls that may ask (`Unlock`, `Delete`, `CreateCollection`) we make ourselves (`linux/question.rs`): the interface hands out
  a question before it shows it, which the crate does not pass on. `CreateItem` is the exception: it needs the key of the
  session, which the crate keeps to itself, and the crate shows its question by itself (read).
- When the client quits, it leaves an open question and shows no new one, but for that exception: a keyring that wants a new item
  confirmed can still ask in the last 2 seconds. We do not take the open one back: GNOME Keyring 46
  ends with a failed assertion when asked to (run), and every program of the user loses it. Every other call still goes on, but
  has only 2 seconds. After one that took longer the keystore answers nothing, so a stuck keyring holds a quit up once.
- A call that was given up sends nothing more, but a request the keyring already has it may still carry out. At a quit the error tells
  the two apart: `NoAccess` says that nothing was done to this item, `Platform` that nobody knows. If another program made several
  items of one name, those before it are gone when a removal says so. A removal whose keyring ends while it asks says `Platform`
  too. The store keeps its key records after either, so
  an identity whose removal was cut short can be removed again; after a key that could not be added a secret without a record may
  stay.
- A user who signs in without a password may have no keyring at all: then the first key makes one, and the keyring asks for its new
  password.
- Once it is unlocked, every program of the user can read the keyring (run: a second process read an entry, and nobody was asked).
- Without a keyring or a session bus the client ends and says which programs would help, on its error output, in its log and, where
  there is a bus, in a notification (section 2.2). It never writes the key in the clear on its own. A window that says so is still
  to be designed. The bus gets 30 seconds to start the
  keyring.

**Run (2026-12-27, Ubuntu 24.04 in WSL 2, GNOME Keyring 46, virtual displays):**

- Stored, read, replaced, removed, read by a second process, from every kind of thread of a runtime. Unlocked by a typed password,
  dismissed, made anew. With a blank password GNOME Keyring warns, and then keeps the secret in the clear in its file.
- The keyring killed and started again between two calls: the next call works.
- The client with the question of GNOME Keyring open: the keyring killed, the window says that the keystore refused, and a second
  try asks again and works. The window closed, the client ends in 0.3 to 1.6 s; without the call in `main` that gives the question up it
  still ran after 20 s. The question stays on the screen: a password typed then unlocks the keyring and stores nothing of ours,
  Cancel closes it, and the keyring lives on after both.
- Read, stored anew, replaced and removed while the client ends: with an unlocked keyring all are done, with a locked one all are
  refused and nothing changes, without one all fail at once. A keyring that was stopped in the middle of a call is waited for 2 s.
- Without a bus or a keyring the answer comes in less than 0.1 s; a bus that never answers is given up after 30 s.

**Not tried:** KDE Wallet, KeePassXC, and a real desktop. So it is not known:

- whether they confirm `CreateItem` or `Delete` with a question of their own. One that is open at a quit stays on the screen, and a
  later yes would carry it out. The error then says that nobody knows;
- what happens to entries of one name in several locked keyrings. The crate asks only if `Unlock` unlocked nothing at all (read in
  6.0.0), so one could stay locked. Our own call asks whenever the keyring wants to, which was not tried with several.

The code also takes it that `Prompt()` answers at once and only `Completed` comes late, as in GNOME Keyring 46 (run). A keyring
that answers `Prompt()` only after the user did would cut off somebody who types for more than 30 seconds.

**Open:** whether KDE Wallet and KeePassXC list an item of a locked store as locked, as the interface asks, or find nothing. Then
the client would take the key for lost and not ask for the password.

### 2.2 Notifications, the start at sign-in and links

**Notifications** (`src/os/linux/notifications.rs`) go over the `zbus` that is in the lock file already; no further crate.

- The title and the body hold names of others. The body is escaped for a server that says it reads markup (`body-markup`), and for
  no other, which would show the escapes. The title is plain text by the interface. Line breaks and other control characters
  become spaces, and each text ends after 1000 characters.
- A thread makes the calls, with 5 seconds for each. At most 8 notifications wait; one more is dropped with a line in the log.
- Each brings the icon of the client as pixels (`image-data`), since a named one has to be installed. They have no `desktop-entry`
  yet: that names an installed file, which only the packages bring (section 6).
- The connection stays open while the client runs, because GNOME Shell takes the notifications of an application it knows away
  when its connection closes (read in 46). It knows it by its window or its desktop file.

**A start that fails** is told in a notification as well, on Linux alone: somebody who started the client from a menu sees no error
output. There is a text for a keyring that is missing, one for a keyring that did not open and one for data of a newer version;
everything else says what to try (`src/failed_start.rs`). It never repeats the error, which may name paths. Nothing is shown with
`--no-notifications`, for `--forget-identity`, which a program calls, and for a line of arguments the client does not take, a
broken link among them: a web page could otherwise cause notifications.

One failure is not told: when no window can be made, lurq panics and the client ends there (run without a display: exit 101, no
notification). On a real desktop that is a missing `libxkbcommon-x11` (section 4.2), which the packages see to.

**Two desktop files** are written, both by a client that may register with the system
([08](08-client-design.md) section 7), and nothing else but one line:

| File | What it does |
|---|---|
| `$XDG_CONFIG_HOME/autostart/org.parties.client.desktop` | Starts the client at sign-in with `--autostart`, while the setting is on |
| `$XDG_DATA_HOME/applications/org.parties.client.links.desktop` | Opens `parties://` links with `--open-link %u`; not in menus |
| `$XDG_CONFIG_HOME/mimeapps.list`, one line | Makes that file the default for the scheme. The list belongs to all programs: every other line stays, and a list that cannot be read is left alone, and so is a link to a list that is not there at the moment |

- They are written beside the old file and take its place in one step, and only when something changes.
- The path is quoted in `Exec` when it holds a character the specification reserves, and bare otherwise. A path that is not UTF-8 or has an equals sign, which the
  specification rules out, is an error, and nothing is written.
- `TryExec` names the program too, so an entry whose program is gone does nothing.
- A tool of the desktop switches an autostart entry off with `Hidden=true` or `X-GNOME-Autostart-enabled=false`. A start of the
  client leaves such an entry alone, also when it names an older place of the client. The switch in Settings writes it anew or
  removes it. Until then that switch still shows the client's own setting, which is on. An entry that was deleted is missing, not
  switched off: while the setting is on, the next start writes it again.

**How an AppImage is named.** The client runs from a mount that is gone when it ends, so both files name the AppImage itself.
Its runtime puts the path into `APPIMAGE` and the mount into `APPDIR`, also when it unpacks instead of mounting (read in
`type2-runtime`). Programs started from an AppImage inherit the two, so they count only if the running executable lies in `APPDIR`:
a client from a package that is started in the terminal of another AppImage names itself (`src/os/linux/program.rs`). An update
that replaces the file keeps its path. An AppImage that was moved writes its new place at its next start by hand; until then
neither file starts anything.

**Beside the desktop file of a package.** Of two files with one name the user's hides the one of the system. With the name of the
package's file ours would take its entry out of the menu, or start the AppImage from it. So ours has a name of its own, which no
package may use, and stays out of menus. What follows:

- the entry of a package is there and starts what the package installed, whatever else was run before. The packages (section 6) call it
  `org.parties.client.desktop` and give it `MimeType=x-scheme-handler/parties;`, so that links work before the first start;
- links go to the client that was started last, as on Windows;
- once that program is removed, a desktop passes over our file, by its `TryExec`, and takes the package's;
- an AppImage has no entry in the menu yet: it carries the file and the icon, and nobody puts them where a desktop looks (section 6).

**Run (2026-12-27, Ubuntu 24.04 in WSL 2, private session buses, a home of its own, a virtual display):**

- The client without a keyring: a small server of notifications gets the text. The client ends after 0.04 s, with a server that
  never answers after 5.1 s, and without one after 0.04 s. Text with markup and line breaks was sent by a test, not by the client,
  and arrived as text.
- The client wrote both files from paths with spaces, `"`, `$`, `` ` ``, `'`, `;`, `&`, `*`, `\` and letters outside of ASCII.
  `gio open` and `gio launch` (GLib 2.80) started the program there with the link as one argument, a link with quotes, `$(...)`
  and a line break too. The generator of systemd 255, which GNOME and KDE start entries with (reported), made the right line of
  each but the one with `\`.
- **A `%` in the path does not work** in either of the two: they look for the program before they turn `%%` into `%`. A `\` does
  not work in the generator of systemd. We write what the specification asks for.
- `gio open` started the client itself, from a path with a space, with the link as its argument. After a second link there was
  still one client. It had no identity yet, so what the window makes of the link was not seen.
- `--no-autostart-change` and a data directory of its own wrote neither file nor the line.
- Beside a desktop file of a package: GLib took ours for the default and not for the menu, where the package's stayed. That
  became the default once our program was gone. The generator of systemd passed over the autostart entry then.
- An autostart entry with either key stayed as it was after a plain start, one with `--start-with-system` and one from another
  place. systemd's generator makes no unit for `Hidden=true`, but it does for `X-GNOME-Autostart-enabled=false`: whether that key
  keeps the client from starting is up to the desktop.
- A `mimeapps.list` that is a link to nowhere stayed one, with a line in the log.
- An AppImage was only played, with the two variables and a copy of the client in a folder of that name.

**Tried later, with the packages (section 6):** a real AppImage, and the join form a link opens.

**Not tried:** a real sign-in, GNOME Shell, KDE, `dunst` and `xfce4-notifyd`; `xdg-open`, which is not in that Ubuntu.

**Known gap (read in `xdg-utils` 1.2.1):** on a desktop it does not know, a bare window manager for one, `xdg-open` splits `Exec` at
the spaces and takes no quotes away. An ordinary path stands bare and should work. A program whose path needs quotes is not found there,
so a browser that opens links through `xdg-open` (Chromium, reported) opens none. GNOME, KDE and Xfce have openers of their own, which it calls (reported).

### 2.3 The tray, staying awake, languages, memory and the icon

What asks over D-Bus does so on a thread of its own, and every call has a limit (`src/os/linux/bus.rs`). Each thread has a runtime of
Tokio, without which `zbus` 6 makes no connection. The end of the client waits
for none of them: what they hold goes with their connections.

**The tray** (`src/os/linux/tray.rs`) has the entries and pictures of the other systems (`src/os/tray_face.rs`).

- `ksni` offers the icon to the *watcher* of the desktop (`org.kde.StatusNotifierWatcher`). Without one, or with one that has no program
  to show icons, there is no tray, and a close quits. That is GNOME without an extension. The same without an X server, whatever the
  desktop shows: a window under Wayland cannot be hidden (section 4.1).
- **Known gap:** the watchers of Plasma and of the extension of GNOME always say that there is such a program (by a comment in `ksni`
  0.3.9, `service.rs`, which 0.4.0 no longer has). On Plasma a panel that ended, or one without the tray, is therefore not noticed, and a hidden window has no icon.
  A second start brings it back.
- The icon may go and come while the client runs. When it goes, a hidden window comes back, without the focus; when it returns, such a window
  is hidden again, unless its user has been in it. That is for GNOME: the extension that Ubuntu brings ends with every lock of the
  screen (read), and nobody should find the window open after each.
- A watcher that comes after the client gets the icon too. Without news the client asks again every 30 seconds, since a desktop may be too
  busy to answer at sign-in.
- The start waits 2 seconds for an answer of the desktop at most. After that the window opens, and a close quits until the icon is there.
- A start at sign-in that is to go to the tray ("Start minimised") keeps its window hidden for 5 seconds more without an icon, since
  the panel starts beside the client. A second start or a link shows it meanwhile. Then it comes without the focus, and is hidden as soon
  as there is an icon, unless its user has been in it.
- The language of the entries follows that of the client. Which click opens the window is up to the desktop; the menu has the entry.
- `ksni` 0.4.0 asks the watcher as well whenever a program that shows icons comes or goes, and may hear something else than the client a
  moment later. It ends no icon by itself for that: the client alone does (run, with a watcher that says no to the one and yes to the other).
- A connection to the bus that ends takes the tray with it for the rest of the run.
- A click reaches the client up to 20 ms late: `ksni` 0.4.0 waits that long for the token a Wayland window needs to come to the front (read).
  Our window runs under X11 and does without it.

**The focus** (`src/os/linux/front.rs`) is asked of the X server. lurq's handle of a window keeps what was true when the handle
was made (`WindowHandle::info`, read in 0.88.0), so the client took itself for the window in front whenever it showed, and would
have told of no message. "Open" asks the window manager for the front (`_NET_ACTIVE_WINDOW`), since a window that shows and is
covered stays so otherwise. A window that comes back by itself says that nobody asked for it (`_NET_WM_USER_TIME` of 0), or the
manager gives it the focus. **Open:** the client still does not see that its window is minimised.

**Staying awake** (`src/os/linux/awake.rs`):

| Asked | For what |
|---|---|
| The portal `Inhibit` | Voice: the computer does not suspend by itself. A stream: nor does the session become idle, which turns the screen off |
| `org.freedesktop.ScreenSaver` | A stream, besides the portal: that of Plasma passes the second wish on from 6.2 only (read), and Debian 12 and Ubuntu 24.04 have an older one |
| `org.freedesktop.PowerManagement`, if a program has that name | Both: the computer does not suspend by itself. That of Xfce keeps a list of its own (read in `xfpm-inhibit.c`) |
| `logind`, the lock `idle` | A stream; voice where no power manager said yes: none is there, it refused or did not answer in 5 seconds. Not `sleep`: the user can still put the computer to sleep |

- Each wish has a connection of its own, and the new one is asked for before the old one ends. It ends when the connection closes, or
  the descriptor `logind` gave. The system closes both for a client that crashed or was killed, so no way out leaves the computer awake.
- The others are asked whatever the portal says. It answers before its backend does (read in 1.18), and that of GTK refuses everything
  but "idle" on a desktop without the session manager of GNOME (read), which nobody would notice.
- One line in the log says who was asked and what each answered, which is no proof. Without any of them the call goes on.
- A power manager that says yes makes `logind` needless in a call without a stream, and that is for Plasma. It takes the lock `idle` for
  a wish that the screen stays on (read in `powerdevilpolicyagent.cpp`). Its power manager, PowerDevil, has the name above, takes the
  same call for "does not suspend" alone (read in `powerdevilfdoconnector.cpp`, 5.27.5 and the main branch), and forgets it when the
  caller leaves the bus (read in the first file, main branch).
- GNOME does not read the lock `idle` (read in `gnome-session`, `gnome-settings-daemon` and `mutter`), so its screen turns off as usual.
  `swayidle` does read it: with it, a screen neither turns off nor locks by itself during a call. Nothing else would keep that computer
  awake, so the lock stays.

**Languages** (`src/os/linux/languages.rs`): the locale is the first of `LC_ALL`, `LC_MESSAGES` and `LANG` that is not empty. `LANGUAGE`
goes before it, but not where the locale is missing, `C` or `POSIX`, as in gettext. The text of a start that fails is in that language
too, since the one the user chose is in the database.

**Memory** (`src/os/linux/memory.rs`) is `Private_Dirty` of `/proc/self/smaps_rollup`: the pages the process wrote to and shares with nobody,
which are in physical memory now. The private working set of Windows and the footprint of macOS leave out what is only read from a file,
as the code; the resident set and the proportional one of Linux count it.

**The icon** (`src/os/linux/window_icon.rs`) is the picture of 128 pixels out of the icon of Windows, given to the window as `_NET_WM_ICON`,
and to every stream that is popped out. The class (`WM_CLASS`) is `parties`: winit takes it from the name the client was started by. A
desktop looks for a desktop file by that class first and takes its icon and name. Without one, as for an AppImage or an unpacked client, it
has the picture of the window. The packages bring that file: section 6.

**Run (2026-12-27, Ubuntu 24.04 in WSL 2, Xvfb, private buses, a home of its own, debug builds):**

- The client under openbox 3.6.1 and xfwm4 4.18, with a watcher of our own that a script plays. The entries, a click and "Quit"
  (the client ends after 0.2 to 0.3 s). A close hides the window. The watcher killed then: the window comes back and the focus
  stays in another program; the watcher started again: it is hidden again, and stays when its user had been in it. "Open" and a
  second start bring a hidden window to the front, "Open" a covered one too. Without a watcher, after one that was killed and with
  `--no-tray` a close quits. A watcher that never answers delays the start by 2 s.
- A start at sign-in that is to go to the tray, under both window managers, with another program in front. The watcher 0.8 s after the
  client: the window never shows. After 8 s: it shows after 5 s behind the other program, and is hidden with the icon. A second
  start after 2 s brings it to the front at once.
- Under headless Weston without an X server a close quits as well, though a watcher is there.
- Two clients on a server on the loopback interface, with a portal and a screen saver that a script plays: asked for as a client
  enters a voice room, for more as it watches a stream, the old connection closed only after that. All let go at the way out of
  the room, at the end of the client and after `SIGKILL`. Without a portal the `logind` of systemd 255 lists the lock, and no more
  after the way out of the room and after `SIGKILL`. With nobody to ask there is one line in the log and the call goes on.
- A portal that says yes and then sends the signal of a refusal: a power manager is asked as well, and `logind` where there is none.
  All were let go at the way out of the room (with a power manager) and after `SIGKILL` (without one).
- The bus stopped in a call: the client ends 0.2 s after its window is closed.
- `xprop` shows the class and the picture of 128 pixels for the main window and for a popped-out stream.
- `gettext` 0.21 with catalogues of our own: the same rules for `LANGUAGE`, `C.UTF-8` and an entry `C` in the list included.

These runs of the client, and those of sections 2.1 and 2.2, were with `zbus` 5, `ksni` 0.3.9 and `secret-service` 5.2.0.

**Run with `zbus` 6.9.0, `ksni` 0.4.0 and `secret-service` 6.0.0 (2026-12-28, the same Ubuntu, Xvfb under openbox, twice):** the tests, and
two clients on a server on the loopback interface, with GNOME Keyring 46, a watcher and a server of notifications that scripts play, and
the virtual devices of PipeWire 1.0.5.

- Both keep their key in the keyring, unlocked before. The second start of each signs in with it, and the data directory holds no key.
- One closes its window, and the icon stays. The other comes into its room: the notification "Ben joined General" arrives, with the icon.
- A click on the icon shows the window. The watcher killed: the hidden window comes back. A new watcher: the icon is there again and the
  window hidden. "Open Parties" shows it, "Quit" ends the client after 0.4 s with exit code 0. The other ends as its window is closed.
- A tone into each microphone comes out of the speakers of the other at its pitch. It had up to 4 holes of 10 to 20 ms in 8 s and more
  short breaks, on a computer that other builds kept at full load; the logs say that the speakers ran dry. Not repeated on an idle one.
- The logs have no error. They warn of the breaks, of nobody to ask for staying awake (there was neither a portal nor `logind`), and of
  what Xvfb lacks.
- The client of that day read no keys. Its Hotkeys page and "Voice and audio" said so, and the button there took "Voice activity". What reads
  them now is in section 2.4.

**Not tried:** a real desktop, so neither Plasma nor GNOME with its extension, nor a lock of the screen; a real portal or power
manager; whether a computer stays awake. After a lock, GNOME may give the window that came back the focus before the extension
returns, and it would stay then. A watcher that takes more than 2 seconds to answer counts as gone until its next signal, or for 30
seconds.

### 2.4 The keys

`src/os/linux/keys.rs` asks the X server for the state of its keyboard and mouse, every 8 ms while a shortcut is in force or one is being chosen,
and never otherwise. The connection is one of its own, made at the first question. The crate is the `x11rb` the client had already.

- **The keys** come from `QueryKeymap`, by their place: the letter Q of an American keyboard is Q whatever the layout prints there, as on a Mac.
  The numbers are those of the X.Org keyboards (`/usr/share/X11/xkb/keycodes/evdev`). Every key the pages have a name for is there, up to F24; two
  pairs are one key here (Enter and = of the number pad). A server that numbers its keys in another way, as some remote ones may, gives wrong
  names.
- **The modifiers** are those the layout makes, held and not locked: somebody who swapped two of them is understood. Alt is Mod1 and Super Mod4,
  as X.Org's layouts have it. AltGr is none.
- **The buttons of the mouse** come from `XIQueryPointer` of XInput 2, as they are after the user's own order of the buttons. `QueryPointer` of the
  core protocol has bits for the first five, of which four and five are the wheel; the side buttons are 8 and 9 (read in the X server). Without
  XInput 2 it is asked all the same, the side buttons are not read, and the log says so (tested against a
  server made for the test, not run against a real one).
- **A server that is slow or gone.** `x11rb` waits for an answer without a limit. So a thread of its own asks, and is waited for 250 ms. An
  answer that comes later is thrown away. After an error or a lost connection the next try is 5 seconds later. The log has one line when it
  begins and one when it is over.
- **No answer is not "no key is down".** A window manager that holds the server for half a second is enough for one. The source then says that
  it does not know (`KeySource::read` gives `None`), and nothing opens a microphone on that:
  - *push to talk* closes as if its key went up, with its release delay, and opens again only as it opens at first;
  - *push to mute* stays in force until an answer shows its key up, also when the server is gone for good. The user is muted then as by the
    button, so the button "Mic" in the window opens the microphone. So does taking the shortcut away. With the input mode "Push to talk"
    the mute ends too, and that mode keeps the microphone closed;
  - *a toggle* does not fire again for the same press: an answer has to show one of its keys up first, whatever its modifiers do;
  - *the choice of keys on the page* skips such a reading. If a key of the chord went up meanwhile, the user presses the keys again: what was
    seen of them may be half.
- **Events.** The server sends some to every client unasked, as that the layout changed. Nobody here wants them and the library keeps them all,
  so they are taken out after each reading.
- **Where the keys are heard** is decided once at the start (`display.rs`), from what section 4.2 chose and `XDG_SESSION_TYPE`. Everywhere is said
  only where the session calls itself `x11`. An X server started by hand from a terminal has `tty` there, or nothing: the keys are heard
  everywhere in it all the same, and the page promises less than that.
- **What has a row.** Screen, window and camera cannot be shared on Linux, so their three shortcuts have none.
- **A program that grabs the keyboard**, as some games do, changes who gets the events and not this state (run once, below).

**What was run** on 2026-12-28: Ubuntu 24.04 in WSL 2, a debug build of the client, a server and three clients, virtual sound devices, keys and
buttons pressed through XTEST. No real keyboard or mouse, and no desktop with GNOME or KDE. That the microphone was open was seen twice: in the
sound another client played, which was recorded, and in the word under the name in a third client.

| Where | What was done | What was seen |
|---|---|---|
| X11 session: Xvfb and openbox, another window with the keyboard | Push to talk on V, held for 4 s, release delay 300 ms | "Speaking" after the press, "Listening" after the release and its delay; the sound the same |
| the same | V while another program had grabbed the keyboard | The same |
| the same | Push to talk on the first side button | The same; the second side button and the wheel did nothing |
| the same | Mute on Ctrl+Shift+M, pressed briefly and held for 4 s (the other window got the auto-repeat) | One change for each press; M alone does nothing |
| the same | Super+M chosen on the page "Hotkeys", then pressed with the other window in front | The page shows "Super + M", and the mute changes |
| the same | The client killed while the button is held | The others stop hearing the user; the next start is silent |
| the same | Another client grabs the X server (`XGrabServer`) for 400 ms while Ctrl+Shift+M is held, once and three times | One change for each press; two lines in the log for each grab |
| the same | The same twice, and once for 3 s, while V is held as push to mute with the input mode "Voice activity" | "Muted" from the press to the release, without a gap |
| the same | The same for 400 ms while V is held as push to talk | The microphone closes, and opens again after the answer |
| the same | The X server stopped for 3 s while V is held, then goes on | The microphone closes, and opens again when the server answers; two lines in the log |
| the same | The X server killed while V is held | The microphone closes, and the client ends too: "X connection broken", exit code 1 |
| Wayland session: Weston 13 and Xwayland 23.2.6, the client in front | V held | The microphone opens and closes |
| the same, a Wayland window in front | V, and Super+M | Nothing: the X server is not told |
| the same | V held while a Wayland window comes to the front | The microphone closes when that window takes the keyboard |
| Weston without Xwayland | The two pages opened | "Shortcuts do not work on your system yet", and at push to talk that nobody hears the user |

While V was watched, the thread that compares the shortcuts took 1.7 % of a processor core and the one that asks the server 3.5 % (debug build,
measured once). With no shortcut set the second one is not started.

### 2.5 The end of the session

What reaches the client is a signal: `SIGTERM` from whoever ends its service or its scope or all processes, `SIGHUP` from a terminal that closes,
`SIGINT` from Ctrl-C. Each is the user's "Quit" (`src/os/signals.rs`; [08](08-client-design.md) section 7). One that the client was started to
ignore stays ignored, as `nohup` wants it for `SIGHUP`; `/proc/self/status` says which those are.

**Not covered:** a desktop that takes the X server or XWayland away before it sends a signal. The window then ends the process with an error, which
is an end nobody wanted as far as the client knows, so the next start asks about a page of a plugin that was open. The desktops say before that the
session ends, over D-Bus or to clients of the X session manager, and the client does not listen to any of them. Which desktop does what was not
looked at.

**Not tried:** any of this on a real desktop, and how long systemd waits there. The tests send the signals to a process of their own, on GitHub.
The AppImage was not tried either: a session that ends may send the signal to the process that serves its mount as well. If that one goes first, the
client loses the file it runs from, could crash before it has heard anything, and the note would stay.

## 3. What kept the client from compiling

Three dependencies, and nothing in our own code. What was done:

- `ab_glyph` is 0.2.33 in our lock file: 0.2.32 does not compile beside `owned_ttf_parser` 0.25.3. Only Linux builds them.
- `rfd` (file dialogs) has the feature `xdg-portal`, for Linux alone, where it wants one back end named; the others are GTK.
  It speaks to the portal through the D-Bus library of the system, `libdbus-1.so.3`, which it opens at the first dialog.
  Without that library, a session bus or a portal it starts `zenity`; without that too nothing is chosen. A call waits as
  long as the dialog is open, so the shell opens dialogs from the blocking threads of its runtime. A portal that takes the
  question and never answers it is given up after 25 seconds, and `zenity` started; one that goes away with its dialog open is
  waited for until the client ends (run in Ubuntu 24.04, 2026-12-27, against a played portal and a played `zenity`).
- `tray-icon` is not built for Linux. It brings GTK 3 and `libappindicator` and needs a GTK event loop on the thread of the
  window, where winit runs its own. With it two crates of D-18 left what is built
  (`option-ext`, `target-lexicon`); `cargo deny` still asks for their exceptions.

**Run (2026-12-23, Ubuntu 24.04 in WSL 2):** clippy over all targets of `parties-ui` and `parties-desktop`, and the tests of the
system services, of the one client per data directory, of the paths and of the command line. A dialog on a session bus
without a portal chose nothing, and a text copied under Xvfb through another clipboard of the process stayed. Two clients in
virtual displays joined a server, wrote, entered a voice room and watched a test pattern
([spike 004](../spikes/004-lurq-on-linux.md)).

**Run on GitHub (2026-12-23, Ubuntu):** the whole suite. What failed: nine test files of `parties-ui`, and one test of the server
that lost the first bytes of a download, a fault of that test. The window named no font on Linux, so text was drawn in whatever was
found, there in DejaVu Sans, which is wider than Segoe UI: sizes were off, and one English line was cut in the smallest window. The
font that is built into every client since (D-46) ended that: with it all window tests about sizes passed on Ubuntu in WSL.

## 4. lurq on Linux

lurq 0.90.0 with winit 0.30.13 and wgpu 31.0.1. The trial was with lurq 0.85.0; what is said here of its source was read again
in 0.88.0, and in what 0.90.0 changed of it. lurq still says that Linux is not supported. winit has X11 and Wayland compiled in
and takes Wayland where `WAYLAND_DISPLAY` is set. lurq offers no switch.

### 4.1 X11 and Wayland

Hiding, the place of the window, staying above others and moving and resizing it under X11, and the last row were run.
The rest is read.

| What the client needs | X11 | Wayland |
|---|---|---|
| Hide the window to the tray and show it again | Yes | **No**: `set_visible` does nothing |
| Bring the window to the front | Asked of the window manager | `focus_window` does nothing |
| The place of the window can be read and set | Yes | **No** |
| A popped-out stream above other windows | Yes | **No**: `set_window_level` does nothing |
| Icon in the task bar | Yes, and set (section 2.3) | Only through an application id, which lurq does not set |
| Files dropped into the window | Yes | **No**: winit sends no such event |
| Moving and resizing a window without a frame | Yes | Yes |
| Knowing that nobody can see the window | Yes, when fully covered | Never told |
| Keys and side buttons while another window has the keyboard | Yes, by asking the X server (run, section 2.4) | **No**, and XWayland is not told of them either (keys run in Weston, side buttons not run) |
| Copy and paste | Yes; without our mend copied text is lost at once | Only through XWayland |
| Sharp at 125% | Yes in an X11 session, blurred under XWayland | Yes |
| Going on while nobody sees the window | Yes | **No**: the interface freezes, see below |

On both: lurq draws on the thread of the interface, not on one of its own as on Windows and macOS. Pictures of a stream go through
memory: lurq takes no texture by handle on Linux. It also takes a texture of wgpu in RGBA, which may serve
later (L7). Rounded corners are not made by the system.

**The freeze (run):** on Wayland a compositor takes no frames of a window that is minimised or on another workspace. The driver
then waits inside `present`, on the thread of the interface, for as long as that lasts. The present mode `Mailbox`, which lurq
lets us choose, ended that with Mesa's software driver. Real drivers were not tried. The client asks for it on Linux
(`crates/parties-ui/src/window/renderer.rs`).

**The clipboard (run):** lurq opens a clipboard for each copy and closes it, and under X11 the text goes with it. The client
keeps one open of its own on Linux for as long as it runs (`src/os/linux/clipboard.rs`), and copies through it.

**The title bar and streams with lurq 0.90.0 (run, 2026-12-28, Ubuntu 24.04 in WSL 2, Xvfb with openbox 3.6.1, software renderer).**
The pointer was that of the X server, played through XTEST; place and size were read from the X server before and after.

- A drag of an empty place moves the window by exactly the drag: the first one right after the start, the first one while another program
  has the focus, later and quick ones, with a dialog open, and after the window was maximised and minimised. A press on Home, Settings
  or a party does its own and moves nothing; nor does a double press on the last two, or a drag that starts on Home. The three buttons
  work, and so do all four edges and two corners. With a menu open a press on the bar closes it, and a drag that begins there also moves
  the window.
- **Open: a double press on the bar does nothing.** lurq keeps the first press in what it builds with the frame
  (`src/components/window_chrome.rs`, line 502), so a frame that was built again in between has forgotten it. Openbox takes the focus for
  as long as it moves a window, which a press alone begins, and our frame is built again at every change of the focus, since `Shell` and
  `WindowLook` follow all of the window. With a copy of lurq that asks for the number of the press (`click_count`) instead, `glass_shell`
  was maximised by one double press and restored by the next. The button of the bar maximises. Other window managers were not tried.
- **Open: a press that is let go very soon may keep the window on the pointer** until the next click. lurq asks for the move at the press,
  not at the first motion (line 533), and when the button is up before the window manager gets to it, no release ends the move. On a
  computer that was busy with other work: 8 of 8 presses of 0 ms, 4 of 8 of 5 and of 20 ms, none of 8 of 50 ms.
- A client joined, entered a room and watched a test stream, then two at once on the canvas. One of them went into a window of its own:
  that is moved by its picture and resized by its edge and corner. It does not keep the proportions of the stream, as it does on Windows
  and macOS, so the picture gets bars.

### 4.2 What this suggests

**Decided (D-44): the window of the first version runs under X11, which is XWayland in a Wayland session.** Desktops that
dropped their X11 session keep XWayland (reported for GNOME 50). Capture and notifications go over D-Bus and do not care, nor will
shortcuts through the portal; those of today need the X server (section 2.4).
The price is a slightly blurred window at scales such as 125% ([picture](../spikes/assets/004/scale-125.png)).

**How (run in a headless Weston):** the first thing `main` does on Linux is to ask the X server of `DISPLAY` for a
connection. If it gets one, it takes `WAYLAND_DISPLAY` and `WAYLAND_SOCKET` out of the environment of the process, while
there is one thread (`src/os/linux/display.rs`). Programs the client starts for a link or a folder get `WAYLAND_DISPLAY`
back, so that a browser opens under Wayland. `zenity`, where it stands in for the portal, does not. With Wayland alone, or
with a `DISPLAY` nobody answers on, the window is made under Wayland. The log says which it is and why. Under X11 winit
loads `libxkbcommon-x11` and panics where it is not installed (run), so the packages ask for it and the AppImage carries it (section 6).

`Mailbox` is set on Linux all the same, so that a Wayland window can be offered as an experiment. It becomes the default when lurq or winit can hide one.

### 4.3 What the trial could not answer

It ran on virtual displays with a software driver. A real graphics card, GNOME, KDE, real sound devices, the tray, files dropped into the
window and a game in front need a real desktop (L3).

### 4.4 If a later lurq stops working on Linux

| Choice | Cost |
|---|---|
| Mend it: a patch we carry, as `packaging/macos/patch-lurq.sh` does, offered to lurq | Small for single faults. We test every new lurq on Linux ourselves, since its author does not |
| A window shell of our own under lurq's tree and renderer, as its iOS shell is one | Larger; it also opens the way to a Wayland window that can be hidden |
| Wait until lurq supports Linux | Nothing to do and nobody to wait for: its author plans none |

Another interface framework is not a choice (AGENTS.md).

## 5. Media

### 5.1 Voice

**Written, and run on virtual devices alone** ([spike 021](../spikes/021-voice-on-linux.md)). `parties_audio::device::pulse_backend`
talks to the sound server of the desktop in the protocol of PulseAudio, through the crate `pulseaudio`, which speaks it without a
library of the system. PipeWire answers the same protocol through `pipewire-pulse`, so one backend serves both. `cpal` is not
in the Linux build, and neither is ALSA.

| Way that was measured | Why not |
|---|---|
| `cpal` on ALSA | It lists a dozen names of plugins and no device a user knows. A change of the default is invisible. On PulseAudio a stream was dead after its first gap |
| `cpal` on PulseAudio | Real names, but it asks for a buffer PulseAudio cannot keep full: hundreds of gaps a minute with short blocks, long delay with long ones |
| `cpal` on PipeWire | It links `libpipewire`, so the client would not start without it, lists the streams of other programs as devices, and leaves out systems that run PulseAudio |

- **Devices.** Names and the default are those the desktop shows. What the speakers play (a "monitor") and the stand-in of a
  computer without speakers are no devices to us. Where the desktop's default is one of those, the first device takes
  its place. A device that went away and a default that changed are found by the list the core reads anyway, and the stream is opened
  again. A user's choice comes back when the device does.
- **A stream stays where the client put it** (`no_move`), so **it cannot be moved in the mixer of the desktop**: the choice of a device is the
  client's, and its page shows what is used. Left to itself, either server takes the streams of the default device along when the
  default changes, a device chosen by name too, and tells nobody. A microphone went to the monitor of the speakers that way, and the
  room would have heard what the computer plays. A stream whose device goes away ends.
- **Filters.** The server's answer to a new stream says where it is, and that may be another device: WirePlumber 0.5 puts a "smart
  filter" the user set up in front of the device a program asked for. The client then reads the list again and stays there, as every
  other program does, and still names the device that was chosen. When the filter or the device goes, the stream is opened again. A stream
  that ends up on something that is in no list is refused, whatever put it there: for a microphone that is the monitor of the speakers.
  Programs that pull the streams of others through themselves by moving them do not reach ours (EasyEffects; read, not tried). Their own
  device can be chosen in our settings where they offer one.
- **A device that goes while it is opened** is asked for once more, within the same three seconds. When it goes again, the stream counts as
  lost, and the client opens it anew at its next look, a second later. What stays, on every system: a device that is away just when the
  list for its opening is read, and back before the next look, counts as missing until something else changes. An interface sound whose device went is given up, and the next one
  opens the speakers again; so is one whose device took nothing for three seconds, on every system.
- **No server.** The client starts, joins and says that the microphone and the speakers cannot be used. It asks again every second,
  and a server that starts later is found. A window manager without a sound server, with ALSA alone, stays without sound.
- **A server that hangs** is no server. A list, an open stream, a start or a stop has three seconds, the connection and the greeting
  included, and a server whose queue is full is given up at once. So it holds neither the thread of the devices nor the end of the client.
- **Trust.** The server is the user's own, and what it says is not held to be hostile: `pulseaudio` has no bound for the length of
  a message.
- **Delay.** 10 ms blocks and 40 ms of buffer for the speakers, that of the device included. The worker keeps 27 ms ready before
  that, 7 more than elsewhere: PipeWire may take 1024 frames at once and does not say so.
- **Cookie.** PulseAudio lets in who shows its cookie. The backend finds it where `libpulse` would, and tries the next place when one
  is refused. When none is taken, the client says that the devices cannot be used, and not that the user should allow the microphone. It
  then tries again when a room is joined or a device is chosen, not every second.
- **The thread of the callbacks** is the crate's. Our part of it neither allocates nor waits, and the crate's does not keep to the rule of
  [02](02-target-architecture.md) section 6: it holds a mutex and writes the socket.
- **Priority.** The callbacks and the worker of the client run as ordinary threads. A desktop gives an ordinary user no right to
  more, and asking for it fails without harm. What the system's `RealtimeKit` would bring is open: section 2.

The sound of a shared screen (L6) is not settled by this. It must leave out our own voices.

### 5.2 Capture

The portal `ScreenCast` with PipeWire, in X11 sessions too, where the desktop has one. A program cannot list screens and
windows there: the system shows its own picker. Our picker with small pictures therefore becomes one button on Linux, which is
work for the designer. X11 without a portal would need a second capture. It is left out.

### 5.3 Cameras

V4L2, or the camera portal inside a sandbox.

### 5.4 Encoders and decoders

| Way | For | Against |
|---|---|---|
| Vulkan Video | One wrapper for all three makers; takes the buffers of the capture; wgpu draws with Vulkan as well | Reported: on Intel it is from this summer, on AMD it was behind a switch at first. State per driver not checked |
| VAAPI, and NVENC with our own wrapper | VAAPI is the older way on AMD and Intel; most of `parties-nvcodec` is written | Two backends; NVENC needs the captured picture brought into CUDA |
| AMF | We have the wrapper | Assumed to need AMD's own driver package, which few install. Not planned |

A spike decides between the first two. Until then a share (L6) is H.264 made on the processor, and streams of others are decoded there.

### 5.5 Streams in the first beta

**Sharing is not offered.** Nothing captures a screen, a window, a camera or the sound of the system here, so the client has no Stream button, no
page Video and sharing in the settings and no shortcut for a share, and no command begins one
([08](08-client-design.md) section 6.4, "A client that captures nothing offers no share"). One list says it, `UNAVAILABLE_ACTIONS` in
`apps/parties-desktop/src/platform.rs`: the two lines about screens and windows go with L6, the one about the camera with L8. Whichever comes first
brings the whole Stream menu back, so from then on its rows have to be chosen one by one. Test patterns are shared only by a client started with
`--video patterns` or `--video none`, and by the driven one. **Seen** on the virtual display below, without and with `--video none`.

**Watching works, as far as it was tried (run, 2026-12-28).** Ubuntu 24.04 in WSL 2, Xvfb with openbox, no graphics card: Mesa's software
driver drew. A second client in the same system shared 1920x1080 with 30 pictures a second, in H.264 from OpenH264 and in AV1 as a clip that
`aomenc` had made. The client entered the room and pressed "Watch". No sound was shared.

| Release build | H.264 | AV1 |
|---|---|---|
| Watched for | 88 s | 64 s |
| Pictures shown, dropped, freezes | 2634, 0, none | 1921, 0, none |
| One picture decoded, longest | 2.6 ms, 4.9 ms | 5.9 ms, 17.6 ms |
| Processor use without the drawing, in one processor of 32 | about 60 % | about 95 % |
| The drawing, which a graphics card would do: with the diagnostics open, closed | about 610 %, 410 % | about 630 %, 370 % |

In a room without a stream the client took 14 % of one processor. The figures hold for this computer, whose processor is a fast one; the pictures were
simple. In a debug build AV1 froze 32 times in a minute: its decoder takes 120 ms for a picture there.

**H.265 cannot be shown**, and the client tells the room so ([08](08-client-design.md) section 5.3). What came of it:

- A share that ran in H.265 went on in AV1 when the Linux client entered the room, before "Watch" was pressed. A share that was asked for in H.265
  while it was there began in AV1.
- A stream that comes in H.265 all the same shows "This device cannot decode H.265 right now. The stream will switch." in place of the
  picture. For that a publisher was made to ignore what the room decodes.

**Not tried:** a stream of the client for Windows or macOS, a real graphics card or screen, the window under XWayland with a stream, 60 pictures a second
or 4K, several streams at once in a release build, the sound of a stream, a slow processor. That is what L5 is still for.

## 6. Packages and updates

| Form | Runs on | Who updates it | Costs |
|---|---|---|---|
| AppImage | Every distribution with a recent enough glibc | Our updater from Depot, as on a Mac: one signed file replaced by another. **Not written** | The client writes its own `.desktop` file. For links it does (section 2.2); the entry in the menu, with the icon, is missing |
| `.deb`, `.rpm` | Debian, Ubuntu; Fedora, openSUSE | The system, from a repository we would have to run and sign; without one, by hand | The tools are those of the server's packages |
| Flatpak | Every distribution, through Flathub | Flathub, not Depot | A sandbox around shortcuts and devices, and a second way to release |

**Decided (D-44):** the three forms and their order. **Proposed:** x86-64 only. AppImage first, since it alone has updates from Depot (D-41) at once; `.deb` and `.rpm` with it,
as they cost little, telling of a new version without installing it; Flatpak later. Built on Debian 12 like the server.
In the first beta none of the three updates itself or tells of a new version (step L8).

### 6.1 What is made

The three packages go onto the page "Releases" with every release, and not into Depot ([11](11-quality-and-release.md) section 5.9).
**No release was made with them yet.** `packaging/client/linux/packages.sh <version>` makes them out of one build of
`parties`, which it says how to make: `Parties-<version>-linux-x86_64.AppImage`, `.deb` and `.rpm`. Test versions are numbered as in the
packages of the server ([11](11-quality-and-release.md) section 5.3), and the debug information is taken out by the same script.
The package is called `parties`: neither Debian (12, 13, unstable), Ubuntu 24.04 nor Fedora 45 has a package or a program of that name (looked up on
2026-12-28).

| In all three | Where |
|---|---|
| The program, under the name `parties` | `/usr/bin` |
| `org.parties.client.desktop`, with `StartupWMClass=parties` and the scheme `parties` | `/usr/share/applications` |
| The icon, 16 to 512 pixels and as a drawing, which `packaging/icons/make.py` makes | The theme `hicolor` |
| `LICENSE` and the notices | `/usr/share/doc/parties`; in the `.rpm` `/usr/share/licenses/parties` |

**What the packages ask for.** The tools find the C and C++ libraries. What the client opens while it runs is named by hand
(`apps/parties-desktop/Cargo.toml`), from what a running client had open (`/proc/<pid>/maps`) and from the sources of `winit`, `wgpu` and `rfd`:

| Library | For what |
|---|---|
| `libX11`, `libX11-xcb`, `libXcursor`, `libXi`, `libxkbcommon`, `libxkbcommon-x11` | The window. Without one of them there is none, and nobody is told (section 2.2) |
| `libvulkan` | The renderer: the loader, which finds the driver. The driver is recommended |
| `libdbus-1` | The file dialogs (section 3). The `.deb` takes `zenity` in its place |

Recommended, so that a system may leave them out: a sound server that speaks PulseAudio's protocol, a portal or `zenity`, a keyring, `xdg-utils`
and the certificates of the web. **A keyring is only recommended although the client does not start without one** (section 2.1): it
says so in a notification, and a package cannot tell whether a KeePassXC or another program plays that part.

**The AppImage** is of type 2 with the static runtime of the project, so nobody needs `libfuse2`. `appimagetool` 1.9.1 and the runtime 20251108 are
pinned by their SHA-256 (`packaging/client/linux/appimage.sh`).

- It carries `libXcursor`, `libXi`, `libxkbcommon`, `libxkbcommon-x11` and what those need (`libXext`, `libXfixes`, `libXrender`,
  `libxcb-xkb`), each with its licence.
- It leaves to the system what the
  [exclude list](https://github.com/AppImageCommunity/pkg2appimage/blob/master/excludelist) of the project names: the C and C++ libraries, `libX11`,
  `libX11-xcb`, `libxcb`. Two are not on that list and are left out as well: `libvulkan`, whose loader belongs to the drivers, and
  `libdbus-1`, which every desktop has and which would bring `libsystemd` along. The build ends when a library is in neither list.
- The program finds them by a path in itself (`DT_RPATH`) and not by `LD_LIBRARY_PATH`, which the browser of a link would inherit.
- `AppRun` starts `usr/bin/parties`, so the class of the windows stays. It sets `APPDIR` to its own folder, and takes `APPIMAGE` away when
  that belongs to another AppImage: the client would otherwise have the desktop start that one.
- It needs FUSE and `fusermount` (the package `fuse3`) to start by itself. Without them the runtime says so and names `--appimage-extract`;
  with `--appimage-extract-and-run` it runs.

**Leaving.** A package leaves nothing behind when it is removed. What stays is the user's: the data of the client, its key in the keyring, and the two
desktop files the client wrote (section 2.2), which a desktop passes over.

**Updates.** A build with a feed (`PARTIES_UPDATE_FEED`) has no updater on Linux, from a package or as an AppImage, and its window says
nothing of updates: only a client that an installer put in its place has one, and what tells so is the record of the installer for Windows
(`parties_update::desktop::is_installed`). Nothing had to be changed for that. If one had an updater all the same, no manifest names its platform, "other".

The names of the files, the platform `linux-x86_64` and its target are unknown to `parties_update::release_files`, and so to Depot. An
update of the AppImage needs a platform name, a rule for what counts as an installed AppImage (`APPIMAGE`) and an installer
that replaces one file; the packages, a word that there is a new version.

### 6.2 What was tried

**Run (2026-12-28, x86-64).** The program was built once, in Debian 12. Each system was a new folder inside a virtual Ubuntu 24.04 (WSL 2),
with nothing in it but its smallest installation, and shared the kernel of that Ubuntu. No desktop, no real screen, sound device or graphics card:
Xvfb, no window manager, the software driver of Mesa, GNOME Keyring unlocked by the script. `packaging/client/linux/try.sh` does all of it and was
run with these files:

| Package | Size | In | What was seen |
|---|---|---|---|
| `.deb` | 35.1 MB | Debian 12 and 13, Ubuntu 24.04 and 26.04 | Installed with `apt` and only what the package asks for; every library above is there. `gio open parties://...` starts the client through the desktop file of the package, with the link; a second link starts no second client. Its entry in the menu starts it too. Pictures of the window. After the removal no file or folder of that name is left, and the data is |
| `.rpm` | 37.5 MB | Fedora 45, its container image unpacked | The same with `dnf` |
| AppImage | 45.7 MB | Debian 12 and Ubuntu 24.04 | Started unpacked (`--appimage-extract-and-run`) and mounted, without `libfuse2`. `libXcursor`, `libXi`, `libxkbcommon`, `libxkbcommon-x11` and `libxcb-xkb` were not in the system, and the client had those of the AppImage open. It names the AppImage for links |

**Run again the same day, for the job on GitHub,** with the same files in new systems (Debian 12, Ubuntu 24.04, Fedora 45) and as root, which the job is too:

| `HOME` | What came of it |
|---|---|
| A folder of another user, as the containers of GitHub have | The keyring of the trial cannot write there and ends, and the client is never started. `try.sh` now stops with that reason |
| `/root` | Good in Debian and Ubuntu. In Fedora the same failure: its `/root` may not be written to |
| A folder made for it, which the job does | All five: installed, started, and removed without a rest |

Then the steps of the job that builds were done by hand in a Debian 12 with only what `packages.sh` names: a version, a channel, a feed and an
address for crash reports, all made up. The client named its version and its data, there was one bill of materials, and the packages went
through the same five trials.

**The first run on GitHub** (52342759929, 2026-12-28): the AppImage passed in both systems. The `.deb` in Debian 12 and Ubuntu 24.04 and the `.rpm` in Fedora were
installed, a link started the client and its window was drawn, and then the trial said that a second link had started a second client. The first process
of such a container is `tail`, which never asks after the processes it is left with, so one that has ended stays in the list. Repeated in new systems of the
three with a first process of that kind, the old script stopped with the same words in each: the second start had ended, and `try.sh` counted it. That it was
so on GitHub is concluded from this; the log there does not name the processes. The script counts only those that run now, and names what it saw when it
fails. It goes through to the removal in all three, and stops when a second client is really started beside the first (that one in Debian only).
**The second run on GitHub** (52359872396, 2026-12-28, commit 05f7b898), with the corrected script: all five trials passed, the `.deb` in Debian 12 and
Ubuntu 24.04, the `.rpm` in Fedora and the AppImage in Debian 12 and Ubuntu 24.04.

Besides, once, in Ubuntu 24.04 with openbox: an identity made in the window after a link had started the client. The join form then opened with that link in
it. "Join" was not pressed. And a build with a made-up feed, 25 seconds from `/usr/bin` and as an AppImage runs it: no word of updates in the log. The
same program beside a record of the installer for Windows asked the feed at once, so the build had one.
The unpacked AppImage, started with the `APPDIR` and `APPIMAGE` of another one, named its own program for links.

That a plain installation, with what is recommended, finds all its packages was asked of `apt` and `dnf` in Debian 12, Ubuntu 24.04 and Fedora 45, and
not carried out.

**Not tried:** a real desktop, so neither how the menu shows the entry and the icon, nor its window under the icon of the package; a real driver; installing over
an older version; openSUSE; an AppImage in a system without the C++ library.

### 6.3 What the first part left open

- The notifications may name the desktop file of a package (`desktop-entry`). They do not yet.
- The entry of the AppImage in the menu.
- Updates from Depot, a repository for the packages, signatures of them. Depot was not read for how it takes a new platform.

## 7. Steps

Each ends with something to show, and each piece goes through `/dev-loop`.

| # | Step | What is shown |
|---|---|---|
| L1 | Trial of lurq: **done** | [Spike 004](../spikes/004-lurq-on-linux.md) |
| L2 | The client compiles: **done** and tried in a virtual display. `rust.yml` compiles `parties-ui` and `parties-desktop` on Ubuntu | A green job, and the client against test patterns and silent devices in a virtual display |
| L3 | Shell and voice, in four parts. A, **written and tried on virtual displays**: keystore, one client, the window under X11 and its place, opening links and folders. B: notifications, a start that fails, `parties://` and the start at sign-in are **written and tried without a desktop** (section 2.2), and so are the tray, staying awake, languages, memory and the icon of the windows (section 2.3). C: shortcuts and push to talk through the X server are **written and tried on virtual displays** (section 2.4); the portal for Wayland sessions is **not begun**. D: voice and sounds are **written and tried on virtual devices** (section 5.1) | Two clients talk, one of them in a virtual Ubuntu |
| L4 | AppImage, `.deb` and `.rpm`: **made and tried on virtual displays**, and **written into the release**, which was not run since (section 6) | Installed and removed on clean systems of each family |
| L3, left over | The buffer against jitter of the voice at its edge: with devices that take 512 frames, sound lost at the microphone may leave it there, and a few packets of every eight then come too late until the sender pauses. **Simulated, not traced in a live client** ([spike 021](../spikes/021-voice-on-linux.md), "Issues"). `JitterDepth::VOICE` never makes room again after late packets (`recenter_after_late`) | The simulation repeated against a recording of a live client, and a tone under load without holes that go on |
| L5 | Watching streams, from memory: **works with test streams on a virtual display** (section 5.5). The first beta has that. A stream of the client for Windows and one on a graphics card are **not tried**: they come after it | A stream of Windows seen on Linux, with processor use measured |
| L6 | Sharing a screen through the portal, encoded on the processor, then its sound | A Linux screen seen on Windows |
| L7 | Hardware encoders and decoders: the spike, then the backend | The same share with figures beside those of Windows |
| L8 | Cameras; updates of the AppImage from Depot; a release that is no beta, on the owner's word | An update that installs itself |

L4 comes before video on purpose: people can try voice and chat early. Global shortcuts in Wayland
sessions through the portal come after the packages: the client is to reach users first.

## 8. Risks

| Risk | What is done |
|---|---|
| lurq breaks on Linux with any release, and nobody but us notices | The Ubuntu job compiles the client, lints it and runs its tests, which lay the window out and draw nothing. Whether it still draws is tried by hand in a virtual display with every new lurq: no job does that yet |
| In a Wayland session push to talk is heard only while the client is in front, so not in a game; with the portal that may stay so on some desktops | The pages say so with every key that is set and point to voice activity. Whether the portal ends it is tried after the packages (L4) |
| Another X server, layout or tool behaves in another way than Xvfb and Weston: nothing of this ran on a desktop with GNOME or KDE, or with a real keyboard and mouse | The page promises "everywhere" only in a session that calls itself X11. No trial on a real desktop comes before the release (section 9, question 2): users will tell |
| An X server inside another session (gamescope, Xephyr) may have `XDG_SESSION_TYPE=x11` around it and still not hear every key; the page would promise too much there. Not checked | None yet. To look at when somebody runs the client in one |
| No keystore on a bare window manager | The client ends, says so in a notification too and does not write the key in the clear on its own (section 2.1) |
| The D-Bus session ends while a file dialog of the portal is open: the client ends at once with it, exit code 1 (run). The D-Bus library does that, and `rfd` 0.18.0 does not switch it off | Proposed: live with it, as such a session seldom ends before the desktop does. The setting belongs into `rfd` |
| Drivers differ more than on Windows | The software codecs stay the fallback; a backend that fails is left out, as on Windows |

## 9. Questions for the owner

| # | Question | Proposed |
|---|---|---|
| 1 | Where may the trial run? | **Answered:** in a separate Ubuntu in WSL 2, removed afterwards. Done |
| 2 | Is there a real Linux desktop for L3 and later, and with which graphics card? | **Answered 2026-12-28:** no, and the client is released without such a trial; what users report is corrected. Voice, scaling, the portals and hardware video stay untried there, and the text of the release says so |
| 3 | Which distributions have to work? | **Answered 2026-12-27:** Ubuntu 24.04 and newer, Debian 12 and newer, current Fedora. Others are welcome and not promised |
| 4 | Is a window under XWayland good enough for the first version? | **Answered 2026-12-27:** yes; the trial agrees (section 4.2) |
| 5 | Which packages? | **Answered 2026-12-27:** AppImage with updates from Depot, `.deb` and `.rpm` beside it, Flatpak later |
| 6 | May a first version go out with voice, chat and watching, before sharing with hardware encoders? | **Answered 2026-12-27 and 28:** yes, as a beta, as soon as the packages are in the release, and without waiting for anything else (D-44) |
