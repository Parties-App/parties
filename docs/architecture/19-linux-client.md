# 19 — The Linux desktop client

> Status: plan, 2026-12-27. The owner asked for the client and answered section 9 (D-44); the rest here is proposed.
> The window was tried on virtual displays in Linux ([spike 004](../spikes/004-lurq-on-linux.md)). The client compiles there
> (section 3) and was tried there on such displays, with silent devices and test patterns. "Read" is from sources on disk, "run" says what ran,
> "reported" is from the web, "assumed" is neither.

## 1. In short

- The engine and everything below it already build for Linux, because `partiesctl` stands on them: the packages of the
  server were built and tried on x86-64 and arm64 ([11](11-quality-and-release.md) section 5.3).
- `parties-desktop` compiles for Linux since 2026-12-23 (section 3), without the services Linux has no code for. Since
  2026-12-27 it keeps its key in the keyring of the desktop, so that a build for users starts too (section 2.1).
- lurq says "Linux is not supported", and yet our window opens, draws and takes input there (run). On Wayland it cannot be
  hidden or placed, and freezes while nobody sees it. Under X11, XWayland included, it works, apart from copying text.
- So the window runs under X11, with small mends of our own and no patch of lurq (section 4).
- The long part is video: capture, hardware encoders and decoders have no Linux code at all.

## 2. What each crate lacks

Read, unless it says otherwise.

| Crate | On Linux today | Missing |
|---|---|---|
| `parties-proto`, `-perm`, `-identity`, `-transport`, `-media`, `-l10n` | In the Ubuntu job of `rust.yml` | Nothing |
| `parties-core` | In that job too | `VideoHost::system()` with Linux sources; `patterns()` is what there is |
| `parties-store` | The database works. `OsKeystore` keeps the key in the keyring of the desktop: section 2.1 | A trial with KDE Wallet and on a real desktop |
| `parties-audio` | Devices through `cpal` on ALSA. Opus, noise suppression and echo cancellation are the same code everywhere | A trial on PipeWire; the speed of DeepFilterNet3 (D-47), which came after the trials; the sound of a shared screen (`system_capture/unsupported.rs`); a real-time priority for the worker |
| `parties-video` | Pipelines and test patterns | Screens, windows, cameras, small pictures, the preview of one's own share |
| `parties-encdec` | OpenH264 both ways, `rav1d` for AV1. No H.265 at all, no AV1 encoder | A hardware backend; an own entry in `Platform` instead of `Other` |
| `parties-nvcodec` | Compiles; `Library::open` answers `UnsupportedPlatform`, and frames come in as Direct3D 11 textures only | The names of the Linux libraries, `dlopen`, frames through CUDA |
| `parties-amf` | Compiles as a stub | Nothing planned: section 5.4 |
| `parties-ui`, `parties-shell` | Compile; in the Ubuntu job of `rust.yml` | A card for decoded pictures, texts that name things of Windows |
| `parties-desktop` | Compiles; in that job too. The clipboard and the file dialogs are there | The services below |
| `parties-crash` | Works, native crashes too, as the server needs it there | Nothing: a client built with an address would send reports |
| `parties-update` | `PLATFORM` is "other", so no update is ever offered | A platform name and an installer: section 6 |
| `parties-setup` | Windows only, stays so | — |

What `parties-desktop` has for Linux is in `src/os/linux`: the clipboard (section 4.1), the choice of the display server
(section 4.2), the monitors, what opens links and folders, and a tray that answers `Unsupported`, so that a close of the
window quits. The file dialogs are those of the portal, or of `zenity` where there is none. The other services answer
`Unsupported` or nothing in `src/os/mod.rs`, and the client goes on.

| Service | Proposed on Linux |
|---|---|
| Tray | `StatusNotifierItem` over D-Bus without GTK. `ksni` does that (reported: Unlicense, which D-18 does not list yet). GNOME shows such icons only with an extension; without one a close quits, which the shell does already |
| Global shortcuts, push to talk | In an X11 session the keys are polled as on Windows. In a Wayland session the portal `GlobalShortcuts` (reported: it tells press and release; KDE and Hyprland have it, GNOME's state is not settled). There the user picks the keys in a dialog of the system, so our page changes |
| Notifications | `org.freedesktop.Notifications`. Until then the switches in Settings show nothing on Linux: each notification becomes a line in the log. They are off to begin with, and the sounds are apart from them |
| Start at sign-in | A file in `~/.config/autostart` |
| `parties://` | `x-scheme-handler/parties` in the `.desktop` file |
| Staying awake | The portal `Inhibit`, else `logind` |
| Memory, languages, fonts | `/proc/self/smaps_rollup`; `LANGUAGE`, `LC_MESSAGES`, `LANG`; the font is built in (D-46) |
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
- An entry is stored as hexadecimal digits: the store crate says that KDE Wallet keeps text only.
- A keyring may end and start again while the client runs. A call that finds its session gone opens a new one and is made once more.
- A locked keyring asks for its password in its own window. The call waits without a limit, since the user may be typing, but no
  longer than there is somebody to answer: it fails at once when the keyring ends, when the user dismisses the question, and when
  the client quits. It is not asked again by itself. While it waits the client database waits too, and at a start the window.
- The calls that may ask (`Unlock`, `Delete`, `CreateCollection`) we make ourselves (`linux/question.rs`): the interface hands out
  a question before it shows it, which the crate does not pass on.
- When the client quits, it leaves an open question and shows no new one. We do not take the open one back: GNOME Keyring 46
  ends with a failed assertion when asked to (run), and every program of the user loses it. Every other call still goes on, but
  has only 2 seconds. After one that took longer the keystore answers nothing, so a stuck keyring holds a quit up once.
- A call that was given up sends nothing more, but a request the keyring already has it may still carry out. At a quit the error tells
  the two apart: `NoAccess` says that nothing was done, `Platform` that nobody knows. The store keeps its key records after either, so
  an identity whose removal was cut short can be removed again; after a key that could not be added a secret without a record may
  stay.
- A user who signs in without a password may have no keyring at all: then the first key makes one, and the keyring asks for its new
  password.
- Once it is unlocked, every program of the user can read the keyring (run: a second process read an entry, and nobody was asked).
- Without a keyring or a session bus the client ends and says which programs would help, on its error output and in its log. It
  never writes the key in the clear on its own. A window that says so is still to be designed. The bus gets 30 seconds to start the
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
  5.2.0), so one could stay locked. Our own call asks whenever the keyring wants to, which was not tried with several.

**Open:** whether KDE Wallet and KeePassXC list an item of a locked store as locked, as the interface asks, or find nothing. Then
the client would take the key for lost and not ask for the password.

## 3. What kept the client from compiling

Three dependencies, and nothing in our own code. What was done:

- `ab_glyph` is 0.2.33 in our lock file: 0.2.32 does not compile beside `owned_ttf_parser` 0.25.3. Only Linux builds them.
- `rfd` (file dialogs) has the features `xdg-portal` and `tokio`, for Linux alone. Without them it compiles its portal code
  without the crate that code needs. The other runtime it offers, `async-std`, is discontinued. The shell opens dialogs from
  the blocking threads of its own runtime, so the one `rfd` needs is there.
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

lurq 0.88.0 with winit 0.30.13 and wgpu 31.0.1. The trial was with lurq 0.85.0; what is said here of its source was read again
in 0.88.0, which still says that Linux is not supported. winit has X11 and Wayland compiled in and takes Wayland where
`WAYLAND_DISPLAY` is set. lurq offers no switch.

### 4.1 X11 and Wayland

Hiding, the place of the window, staying above others under X11, and the last row were run; the rest is read.

| What the client needs | X11 | Wayland |
|---|---|---|
| Hide the window to the tray and show it again | Yes | **No**: `set_visible` does nothing |
| Bring the window to the front | Asked of the window manager | `focus_window` does nothing |
| The place of the window can be read and set | Yes | **No** |
| A popped-out stream above other windows | Yes | **No**: `set_window_level` does nothing |
| Icon in the task bar | Yes | Only through an application id, which lurq does not set |
| Files dropped into the window | Yes | **No**: winit sends no such event |
| Moving and resizing a window without a frame | Yes | Yes |
| Knowing that nobody can see the window | Yes, when fully covered | Never told |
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

### 4.2 What this suggests

**Decided (D-44): the window of the first version runs under X11, which is XWayland in a Wayland session.** Desktops that
dropped their X11 session keep XWayland (reported for GNOME 50). Capture, shortcuts and notifications go over D-Bus and do
not care. The price is a slightly blurred window at scales such as 125% ([picture](../spikes/assets/004/scale-125.png)).

**How (run in a headless Weston):** the first thing `main` does on Linux is to ask the X server of `DISPLAY` for a
connection. If it gets one, it takes `WAYLAND_DISPLAY` and `WAYLAND_SOCKET` out of the environment of the process, while
there is one thread (`src/os/linux/display.rs`). Programs the client starts for a link or a folder get `WAYLAND_DISPLAY`
back, so that a browser opens under Wayland. `zenity`, where it stands in for the portal, does not. With Wayland alone, or
with a `DISPLAY` nobody answers on, the window is made under Wayland. The log says which it is and why. Under X11 winit
loads `libxkbcommon-x11` and panics where it is not installed (run), so the packages of L4 have to ask for it.

`Mailbox` is set on Linux all the same, so that a Wayland window can be offered as an experiment. It becomes the default when lurq or winit can hide one.

### 4.3 What the trial could not answer

It ran on virtual displays with a software driver. A real graphics card, GNOME, KDE, sound, the tray, files dropped into the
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

`cpal` uses ALSA by default, which reaches PipeWire through a plugin most desktops install. It has a PipeWire backend too,
which needs `libpipewire` to build. Start with ALSA, measure delay and devices, and change only for a reason. The sound of a
shared screen needs PipeWire in any case, and must leave out our own voices.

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

A spike decides between the first two. Until then a share is H.264 made on the processor, and H.265 streams of others cannot
be shown: the client tells the room what it decodes ([08](08-client-design.md) section 5.3).

## 6. Packages and updates

| Form | Runs on | Who updates it | Costs |
|---|---|---|---|
| AppImage | Every distribution with a recent enough glibc | Our updater from Depot, as on a Mac: one signed file replaced by another | The client writes its own `.desktop` file |
| `.deb`, `.rpm` | Debian, Ubuntu; Fedora, openSUSE | The system, from a repository we would have to run and sign; without one, by hand | The tools are in the server's workflow already |
| Flatpak | Every distribution, through Flathub | Flathub, not Depot | A sandbox around shortcuts and devices, and a second way to release |

**Decided (D-44):** the three forms and their order. **Proposed:** x86-64 only. AppImage first, since it alone has updates from Depot (D-41) at once; `.deb` and `.rpm` with it,
as they cost little, telling of a new version without installing it; Flatpak later. Built on Debian 12 like the server.

Neither the release workflow nor Depot changes before the owner agrees. Depot was not read for how it takes a new platform.

## 7. Steps

Each ends with something to show, and each piece goes through `/dev-loop`.

| # | Step | What is shown |
|---|---|---|
| L1 | Trial of lurq: **done** | [Spike 004](../spikes/004-lurq-on-linux.md) |
| L2 | The client compiles: **done** and tried in a virtual display. The run on GitHub with the built-in font is still to be read; `rust.yml` compiles `parties-ui` and `parties-desktop` on Ubuntu | A green job, and the client against test patterns and silent devices in a virtual display |
| L3 | Shell and voice, in four parts. A, **written and tried on virtual displays**: keystore, one client, the window under X11 and its place, opening links and folders. B: tray, notifications, `parties://`, start at sign-in, staying awake, languages, memory. C: shortcuts. D: sound | Two clients talk, one of them on a real Linux desktop |
| L4 | AppImage, `.deb` and `.rpm`, not published | Installed and removed on clean systems of each family |
| L5 | Watching streams, from memory | A stream of Windows seen on Linux, with processor use measured |
| L6 | Sharing a screen through the portal, encoded on the processor, then its sound | A Linux screen seen on Windows |
| L7 | Hardware encoders and decoders: the spike, then the backend | The same share with figures beside those of Windows |
| L8 | Cameras; updates from Depot; the release, on the owner's word | An update that installs itself |

L4 comes before video on purpose: people can try voice and chat early. Global shortcuts on GNOME may stay open after L3.

## 8. Risks

| Risk | What is done |
|---|---|
| lurq breaks on Linux with any release, and nobody but us notices | The Ubuntu job compiles the client, lints it and runs its tests, which lay the window out and draw nothing. Whether it still draws is tried by hand in a virtual display with every new lurq: no job does that yet |
| Push to talk does not work in games on some Wayland desktops | Said on the page of the shortcuts, which then points to voice activation |
| No keystore on a bare window manager | The client ends, says so and does not write the key in the clear on its own (section 2.1) |
| Drivers differ more than on Windows | The software codecs stay the fallback; a backend that fails is left out, as on Windows |

## 9. Questions for the owner

| # | Question | Proposed |
|---|---|---|
| 1 | Where may the trial run? | **Answered:** in a separate Ubuntu in WSL 2, removed afterwards. Done |
| 2 | Is there a real Linux desktop for L3 and later, and with which graphics card? | Open; L3 is written meanwhile. Without one, voice, scaling, the portals and hardware video stay untried. A live system on a USB stick would do |
| 3 | Which distributions have to work? | **Answered 2026-12-27:** Ubuntu 24.04 and newer, Debian 12 and newer, current Fedora. Others are welcome and not promised |
| 4 | Is a window under XWayland good enough for the first version? | **Answered 2026-12-27:** yes; the trial agrees (section 4.2) |
| 5 | Which packages? | **Answered 2026-12-27:** AppImage with updates from Depot, `.deb` and `.rpm` beside it, Flatpak later |
| 6 | May a first version go out with voice, chat and watching, before sharing with hardware encoders? | **Answered 2026-12-27:** yes, as a beta |
