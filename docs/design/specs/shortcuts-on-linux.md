# Shortcuts on Linux

Source: `design/shortcuts-on-linux.mazok`.

Brief: what the page Hotkeys and the choice of push to talk show on Linux. Part 1 is a client that reads no keys at all. Windows and macOS stay as
they are, but for a client started with `--no-hotkeys`, which part 1 is about on every system.

| Part | State on 2026-12-28 |
|---|---|
| 1, no keys are read | Built |
| 2, the X11 row of the table; 2.5; 2.6 for keys heard everywhere and in front only | Built |
| 2.1 to 2.4, and the rest of 2.6: keys kept by the system | To be built. Section 2.9 says where they no longer fit what is built |

## 1. No keys are read

| Frame (section "1 No keys are read") | Node id |
|---|---|
| 1a Hotkeys, not on this system / 1440 | `1h1kbo` |
| 1b Hotkeys, off for this run / 1020 | `g1blcw` |
| 1c Voice, by voice / 1440 | `xkvlrf` |
| 1d Voice, push to talk was chosen / 1440 | `8hgz26` |
| 1e Voice, the narrow column at 1020 | `m3nryw` |

Two reasons, and the words depend on which:

| Reason | When |
|---|---|
| Not on this system | The client has no way to read keys here: a session of Linux without an X server, and a phone. It wins over the other. It stays now that part 2 is begun; "Linux" is not in its words, for on most sessions of Linux the keys are read |
| Off for this run | `--no-hotkeys`, on every system. A client that something drives (`--mcp`) reads no keys either and gives this reason, though nobody typed the option |

Nothing else leads here: a thread for the keys that cannot be started ends the start of the client, as today.

### 1.1 The page Hotkeys

It stays in the navigation. The list of actions, the fields, the crosses and "Clear all" **go**: eight names without a key would look like a page
that did not load. One card is left, with one sentence.

```text
page_header                     "Hotkeys", settings-hotkeys-summary-short
card "settings-shortcuts"       title hotkeys-title, no hint, no action, body_height 17
+- paragraph, fill              Detail, text_secondary     id hotkeys-not-read
```

- 112 high with one line, 129 with two (window of 1020). Nothing to press, so Tab goes from the navigation round to the title bar.
- No sign of a warning: nothing is wrong and nothing can be done here.
- A question of a clash or a capture cannot be there. The keys in the database stay and are neither shown nor changed.

### 1.2 The page Voice and audio: Input mode

| Card | Look |
|---|---|
| Voice activity | As today, in every state |
| Push to talk | Drawn, and cannot be chosen. Made of `still()` as `no_device_field` is, not of `control`: no hand, no hover, no press, no focus; the arrows of the group pass it. Class `inert`, `a11y_disabled` |

There is no card of push to mute on this page. Push to mute is a row of the page Hotkeys and goes with the list.

The card of push to talk is **not dimmed as a whole**, for its line is the reason and has to be read:

| Part | Value |
|---|---|
| Surface | `card`; `block_lit` with `RADIUS_CONTROL` if push to talk is the mode, as today |
| Mark | `radio_mark` as today at opacity `UNAVAILABLE` (0.45) |
| Name | `Label` in `text_muted` instead of `text` |
| Line | `Caption` in `text_muted`: `voice-push-to-talk-not-on-system` or `voice-push-to-talk-off` instead of `voice-push-to-talk-hint` |

**If push to talk is the mode already** (from another start, or before the keys were turned off), the microphone never opens. `never_talks` is true then
whatever keys are set, and its notice under the two cards reads:

| | |
|---|---|
| Sentence | `voice-no-talk-not-on-system` or `voice-no-talk-off` |
| Button, id `voice-use-activity` | `voice-use-activity`: sends `SetInputMode(VoiceActivity)`. It does not lead to the page Hotkeys |

- After the press the notice goes and push to talk cannot be chosen again. If the button was pressed by a key, the keyboard goes to the card
  `voice-mode-activity` (`focus_visible`), for the button is gone.
- Tab stops in the group of the two cards on "Voice activity" then, for the chosen card takes no focus.
- The notice is `notice` with `notice_button`, unchanged: 38 high with one line, 42 with two (window of 1440).
- The mode is **never changed by itself**: a microphone that begins to open by voice without a word is worse than one that stays closed with a notice.
- The settings that belong to voice (level, sensitivity, test) work as today.

### 1.3 The voice block

`no-talk-key` stands where and when it does today (in a room, not muted, `never_talks`), with the sentence of the notice: `voice-no-talk-not-on-system` or
`voice-no-talk-off`. Two lines at most, as today. It has no button, as today.

### 1.4 What goes with it

- A shortcut that nothing reads is **not in force**: `any_in_force`, `claim` and `claims_button` are false for every key. Otherwise the window would swallow
  a key set earlier (Space, a side button) and nobody would act on it.
- The toast and the text `shortcuts-off` in `l10n/en/desktop.ftl` go: no control asks for a capture any more. A `CaptureHotkey` that comes another way (MCP, a
  test) is answered with `CancelHotkeyCapture`.
- No other part of the window names a shortcut (searched in `crates/parties-ui/src`), so nothing else changes.

The state is one field, `Hotkeys::reader` (`KeyReader`), known at the start and for the whole run. Its values are in section 2.7.

### 1.5 Texts

`l10n/en/ui/settings.ftl`. There are no other languages yet.

| Key | English |
|---|---|
| `settings-hotkeys-summary-short` | Shortcuts for the things you do mid-conversation. |
| `hotkeys-not-on-system` | Shortcuts do not work on your system yet. Until they do, use the buttons in the window, and let your voice open the microphone. |
| `hotkeys-off` | Shortcuts are off for this run, because Parties was started with --no-hotkeys. The keys you have chosen are kept. |
| `voice-push-to-talk-not-on-system` | Not available on your system yet. |
| `voice-push-to-talk-off` | Off for this run. |
| `voice-no-talk-not-on-system` | Push to talk does not work on your system yet, so nobody hears you. |
| `voice-no-talk-off` | Push to talk is off for this run, so nobody hears you. |
| `voice-use-activity` | Use voice activity |

`--no-hotkeys` is named because whoever sees that sentence typed it, or has it in the entry they start Parties with, and has to take it out.

### 1.6 Checks for the builder

- Both reasons on the page Hotkeys: no element `hotkey-*`, no `hotkeys-clear`.
- The card of push to talk: a click and Enter send nothing; Tab and the arrows never stop on it, also when it is the mode.
- The notice at both reasons, with a key set and without; its button sends one command.
- A key set earlier, with nothing reading keys: Space presses a button in a room.
- `glass_shell --open` shows them: `keys-not-on-system` (1a, 1c), `keys-off` (1b), `no-talk-not-on-system` (1d), `no-talk-off` (1e).

## 2. The rest: three kinds of session

What a session is comes from the core. The window never says "Wayland", "X11" or "portal": the words are "your system" and "in front".

| Kind | When | Page Hotkeys |
|---|---|---|
| Heard everywhere | A session that calls itself X11 (`XDG_SESSION_TYPE` is `x11`) | As on Windows, nothing to draw, with the rows below. The other difference is the name of a key: `key-meta-linux`, "Super", where Windows says "Win". It holds for 2.5 too |
| Kept by the system | Wayland with the portal `GlobalShortcuts` | 2.1 to 2.4. **Not built:** such a session is one of the other two today |
| Heard in front only | Every other session with an X server: XWayland, and an X server that does not say what it is, as one started by hand | 2.5 |

Without an X server nobody reads the keys (part 1, "Not on this system").

**Rows, in every kind:** only what the client can do on the system. Which actions have none is one list, `UNAVAILABLE_ACTIONS` in
`apps/parties-desktop/src/platform.rs`. On Linux today it holds "Start or stop screen share", "Share the active window" and "Toggle camera", so
**five rows** are left, in the order of the other systems: Push to talk, Toggle mute, Toggle deafen, Show diagnostics overlay, Push to mute. An
action is taken off the list when the client can do it there, and its row comes by itself.

| Frame | Node id |
|---|---|
| 2a Nothing chosen yet / 1440 | `6enu8i` |
| 2b Some chosen / 1440 | `zti1z7` |
| 2c The window of the system is open / 1440 | `s4kaho` |
| 2d All chosen, long words / the whole card at 1020 | `953bg6` |
| 2e The head of the card in the other states | `5roiuh` |
| 3a Hotkeys, heard in front only / 1440 | `1wjuk2` |
| 3b Heard in front only / the top of the card at 1020 | `mww5we` |
| 4 Input mode, push to talk is chosen | `fse1th` |

### 2.1 Kept by the system: structure

There is no field, no cross, no "Clear all", no capture, no clash and no conflict: the system does all of that.

```text
page_header                       "Hotkeys", settings-hotkeys-summary-short
card "settings-shortcuts"         title hotkeys-title, hint = the state line (2.2), action = head button or none
+- notice, only where 2.2 says    fill; Spacer 10 under it, as today
+- row per action, min height 36  between rows Spacer 9, hairline 1, Spacer 10, as today
   +- Column flex 1, spacing 3    Label title, text; Caption hint, text_muted; as today
   +- keys, hug, at most 280      right-aligned; id hotkey-SLUG-keys
```

- Row: `Row`, fill, spacing 13, centred. The keys are **text, not a field**: no surface, hand, hover or focus, for a click there could do nothing.
- Keys given: `CodeBody` in `text`, a paragraph that wraps. None: `Caption` in `text_muted`, `hotkeys-not-set`.
- `card` takes its own two heads: line 34 and gap 32 with the button, line 20 and gap 19 without. The card is 571 high with eight rows, button and no
  notice. The page scrolls, as today, where it does not fit.
- Head button: `icon_text_button`, id `hotkeys-choose`. Notice button: `notice_button`. Both as today in every state: hover `control_hover`, pressed 0.72,
  focus the ring, disabled `UNAVAILABLE` and `off()`.

**The words of the system are foreign text.** The core takes out control characters and marks of direction, makes one space of any run of spaces, and cuts at
80 characters with "…" (named bound). The window shows the rest as it came: it may be in another language and in any form ("Press Control + Shift + E").
Nothing is parsed from it.

| What came for an action | Shown |
|---|---|
| Words | The words |
| The action, with empty words | "Not set", until the action was triggered once in this run; from then on `hotkeys-set`, "Set". KDE keeps a refused shortcut with empty words (read in its source) |
| No such action | "Not set" |

### 2.2 Kept by the system: states of the card

One state at a time.

| State | Line under the title | Head button | Notice | Keys |
|---|---|---|---|---|
| Asking, at the start, 5 s at most | `hotkeys-system-asking` | "Choose keys", disabled | none | blank |
| At rest: none, some or all chosen (2a, 2b, 2d) | `hotkeys-system-keeps` | "Choose keys", `Keyboard` | none | as given |
| The window of the system is open (2c) | `hotkeys-system-open` | "Stop waiting", `Close` | none | as before |
| Its user closed or refused it | `hotkeys-system-closed` | "Choose keys" | none: nothing went wrong | as before |
| No answer, or an error | `hotkeys-system-keeps` | "Choose keys" | `hotkeys-system-failed`, no button | as before |
| Keys from an earlier run, not in use yet | `hotkeys-system-keeps` | none | `hotkeys-system-not-in-use`, button `hotkeys-system-use` | as given, in `text_muted` |
| The system takes no further question | `hotkeys-system-elsewhere` | none | none | as given |

- **Asking** that ends without an answer is "No answer".
- **Closed** and **No answer** last until the next press or until another page is opened.
- **Not in use yet** is only for a system where the client cannot take the keys into use without a window that nobody asked for. Parties never opens that
  window at the start. The button sends the same command as "Choose keys". If the core finds that the system gives known keys without asking, as KDE does
  (read), this state never comes.
- **Takes no further question** is the older portal (version 1) after the one time a run may ask. The core says whether it can still ask; the window does not
  know versions. If a closed window can be opened again there, the state is "closed" and the button stays.
- On a portal of version 2 a press after the first opens the settings of the system, which tells no end. There is **no waiting state** then: the card stays at
  rest and the keys change when the system reports it.
- "Stop waiting" gives up the request and goes back to rest. Keys that come after all are shown. It ignores presses in its first 500 ms, so that a double
  click on "Choose keys" does not undo itself. The waiting has no other end by time: people take long to choose.
- "Choose keys" and "Stop waiting" are one element in one place (same id, other label and command), so the keyboard stays on it. If the button goes (no further
  question), the keyboard goes to the entry "Hotkeys" of the navigation.

### 2.3 Kept by the system: behaviour

- Keyboard order: navigation, head button, notice button. The rows take no focus and are read as text: title, hint, keys.
- `a11y_live` = `polite` on the line under the title and on the notice. The keys are not announced one by one.
- No new motion.
- The window claims no key: `claim` and `claims_button` are false, for the system keeps the keys from it or the key is not ours.
- Leaving the page while the window of the system is open changes nothing: the request goes on.
- Actions the client cannot do on this system have no row and are not asked for (`UNAVAILABLE_ACTIONS`). The layout takes any number.

### 2.4 Kept by the system: the smallest window

At 1020×640 the card is 720 wide and its inside 664. Nothing stacks. Hints and keys wrap, and a row grows (2d: three lines of keys make it 51 high). The line
of "takes no further question" takes two lines.

### 2.5 Heard in front only

The page of today with everything in it (fields, crosses, "Clear all", clash), and a notice **always** first in the list, also with no key set:

- `notice`, id `hotkeys-held-back`, sentence `hotkeys-held-back-linux`, **no button**: there is nothing to allow. Padding right 12 instead of 5. So `notice` takes
  an optional button.
- 38 high at 1440, 42 at 1020. With five rows the card is 430 high at 1440 and 434 at 1020; without the notice (heard everywhere) 382.
- The Mac keeps its own sentence, button and rule for when it is shown.
- `glass_shell --open keys-in-front` shows 3a and 3b, `keys-on-linux` the page of an X11 session.

### 2.6 Push to talk on the page Voice and audio

Both cards are as today. The notice under them (frame 4; its id is `voice-no-talk-key` in every case), and the sentence in the voice block. The first case
and the last two are built (`glass_shell --open talks-in-front`, `no-talk-in-front`):

| Case | Notice | Button | Voice block |
|---|---|---|---|
| Heard everywhere, no key | `voice-no-talk-key` | "Choose key", as today | same sentence, as today |
| Kept by the system, no key | `voice-no-talk-key` | "Choose key": opens the page Hotkeys and sends `ChooseSystemKeys` | same sentence |
| … and it takes no further question | `voice-no-talk-key` | `voice-see-how`: opens the page Hotkeys, whose line says where to go | same sentence |
| … a key, not in use yet | `voice-key-not-in-use` | `voice-use-key`: opens the page Hotkeys and sends `ChooseSystemKeys` | same sentence |
| … still asking, or its window is open | none until it is known | | none |
| In front only, a key | `voice-key-in-front` | "Use voice activity" | nothing: in front the key works |
| In front only, no key | `voice-no-key-in-front` | "Use voice activity" | `voice-no-talk-key` |

"Use voice activity" is the button of 1.2, with the same way of the keyboard. In the last case it leads there and not to choosing a key, because the key would leave
the user unheard in a game. Whoever wants one finds the page Hotkeys in the navigation.

`never_talks` is true with no key and with one that is not in use; not with one heard in front only, for which the notice has a rule of its own
(`Hotkeys::talk_notice`).

Push to talk and push to mute are held, the others are pressed once. The page says so only in the hints ("Hold to talk…"), as today, and that is enough here
too. There are no keys of moderation on the page, and none are added.

### 2.7 Commands and the model

| Action | Command |
|---|---|
| "Choose keys", "Use these keys", "Choose key", "Use this key" | `ChooseSystemKeys` (new) |
| "Stop waiting" | `StopWaitingForSystemKeys` (new) |
| "Use voice activity" | `SetInputMode(VoiceActivity)` |
| "See how" | `ShowSettingsPage(Hotkeys)`, as the first half of "Choose key" today |

The model says who reads the keys in one value, `Hotkeys::reader`, which `clear()` leaves alone:

| `KeyReader` | Who |
|---|---|
| `Everywhere` | Windows, a Mac that allows it, an X11 session |
| `InFront` | A Mac that does not allow it yet. The one value that changes in a run |
| `InFrontForGood` | 2.5 |
| `Nobody(NotOnThisSystem)`, `Nobody(OffForThisRun)` | Part 1 |
| To be added | Kept by the system, with the words per action and the state of 2.2 |

### 2.8 Texts

`l10n/en/ui/settings.ftl`, and `key-meta-linux` in `hotkeys.ftl`. The texts of 1.5 `settings-hotkeys-summary-short` and `voice-use-activity` are used here too.

| Key | English |
|---|---|
| `key-meta-linux` | Super |
| `hotkeys-choose` | Choose keys |
| `hotkeys-stop-waiting` | Stop waiting |
| `hotkeys-set` | Set |
| `hotkeys-system-asking` | Asking your system for your keys. |
| `hotkeys-system-keeps` | Your system asks for the keys in a window of its own, and keeps them. |
| `hotkeys-system-open` | Choose the keys in the window your system opened. If you do not see it, it may be behind this one. |
| `hotkeys-system-closed` | The window of your system was closed, so nothing was changed. |
| `hotkeys-system-failed` | Your system did not answer, so nothing was changed. Try again in a moment. |
| `hotkeys-system-not-in-use` | These keys are not in use yet, because your system may want to ask you first. |
| `hotkeys-system-use` | Use these keys |
| `hotkeys-system-elsewhere` | Your system keeps these keys. To choose or change one, open the settings of your system, go to its shortcuts and look for Parties. |
| `hotkeys-held-back-linux` | Shortcuts work while Parties is in front. In other apps and games they often do not, because your system does not pass the keys on. |
| `voice-see-how` | See how |
| `voice-key-not-in-use` | The key of push to talk is not in use yet, so nobody hears you. |
| `voice-use-key` | Use this key |
| `voice-key-in-front` | In other apps and games your key often does not work, and nobody hears you. |
| `voice-no-key-in-front` | Push to talk has no key yet, so nobody hears you. In other apps and games a key often does not work. |

### 2.9 Where 2.1 to 2.4 no longer fit what is built

These sections and the frames 2a to 2e are as they were drawn. What was built since says something else in these places:

| Place | Now |
|---|---|
| Frames 2a, 2b, 2c and 2d show eight rows; 2.1 says 571 high, 2.4 has the long words on "Toggle mute" and "Share the active window" | Five rows, as in 2.5. The card is 403 high then, with button and without notice (by calculation: 56 for each row that goes). The rest of the drawing holds |
| 2.2, "Asking, at the start" | `reader` is known before the window opens and stays for the run, but for the Mac. Here it is known up to 5 s later, and may turn out to be another kind: question 3 |
| 2.3, "The window claims no key" | In a session with XWayland the client reads keys itself while it is in front. With both ways at once one press could count twice: question 3 |
| 2.1, "There is no field" | A user of 2.5 may have chosen keys in Parties before their system had the portal: question 4 |
| 2, the table: Wayland with the portal | Without an X server the client says "Not on this system" and asks nobody. The portal needs no X server, so it has to be asked first; that reason is then for a session with neither |

## Tokens

All exist in `parties-ui`; the design adds none. Colours: `panel_reading`, `card`, `block_lit`, `field`, `control`, `control_hover`, `hairline`, `text`,
`text_secondary`, `text_muted`, `idle` (sign of a notice), `accent`, `focus_ring`. Radii: `RADIUS_CONTROL` 12, `RADIUS_CHIP` 8. Text roles: `HeadingLarge`,
`HeadingPage`, `Body`, `Detail`, `Label`, `Caption`, `CaptionStrong`, `CodeBody`. Opacity: `UNAVAILABLE` 0.45.

## Assets

Icons of `Icon`: `Keyboard`, `Close`, `Warning`, `Trash`, `Plus`. No new files.

## Needs new lurq component

None.

## Not verified

What is built was compared with the frames 3a, 3b and 4 in pictures of `glass_shell` (2026-12-28). The keys were tried on virtual displays
([19](../../architecture/19-linux-client.md) section 2.4). Nothing here was tried on a desktop with GNOME or KDE, and nothing of the portal at all. The layout
depends on none of these:

- What GNOME does with a single key, a button of the mouse, the release of a key and a second request in one run. If it tells no release, push to talk cannot
  work there: then the notice of 2.6 needs one more sentence, with the button "Use voice activity". The layout has the place for it.
- What words GNOME gives for the keys, and in which language.
- Whether the settings of a system list the shortcuts under the name "Parties". `hotkeys-system-elsewhere` says so. If it is another name, only that text changes.
- Whether a system puts its window above ours. The text says that it may be behind.
- Whether giving up a request closes the window of the system.
- How lurq breaks 80 characters without a space in 280 px. In 2d every word has a place to break.
- The heights of 2.1 to 2.4 are of the drawing in Mazok, not of a built page.

**A fault beside this, not mended:** at 1020×640 the list of the settings pages ends 8 px above the voice block (seen in the built page). A sentence in the
block makes it 42 higher, and the list does not scroll: "Storage" is then out of sight (by calculation, no picture yet). It comes with push to talk that
nobody hears, in a room, on every system: no key, or no keys read. The list should scroll like the page, with the entry that has the keyboard brought into view.

## Decided while building

1. Which actions have a row on Linux: only what the client can do on the system, and only that is to be asked of the portal (section 2, "Rows").
2. The client proposes no keys to the system, as on Windows, where a new installation has none.

## Open questions

They come before 2.1 to 2.4 are built.

3. Who reads the keys in a Wayland session while the portal has not answered, and beside it? **Recommended:** the portal alone, once it is there. The page shows
   "Asking" until it is known, and in that time no key works. A session whose portal is missing becomes 2.5, or part 1 without an X server. One whose portal is
   there and does not answer stays "Kept by the system", with the notice of 2.2: the pages then do not change their kind during a run.
4. What becomes of keys that were chosen in Parties, once the system keeps them? **Recommended:** they stay in the database, are neither shown nor in force, and are
   not proposed to the system (2). They are back if the client runs in an X11 session again.
5. What if a system tells no release of a key? **Recommended:** try it on KDE and on GNOME before anything is built. Where no release comes, "Push to talk" and "Push
   to mute" are not asked of the system and have no row, and "Voice and audio" needs a sentence for it that is not written yet.
