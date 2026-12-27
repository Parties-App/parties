# Phone: where the sound goes

Source: `design/phone-sound-route.mazok`, section "Where the sound goes" — frames: S1 Nothing connected (`gog87w`), S2 A headset in use (`dil2kn`),
S3 Sound turned off (`1nsrwu`), S4 Many, long names, smallest phone (`jx6ev0`), S5 Headphones in the socket, by keyboard (`yg9bvq`), S6 Turned (`k1jx9d`),
S7 Turned, more than fit (`l2up0l`), S8 Over a filled stream (`t8ww1c`), S9 What the button says (`2etvl5`). Sets: Route row, Talk button, Icon.

Brief: a long press on "Sound" in a voice room opens a small sheet: hear the room at the ear, over the loudspeaker, or with a headset that is there.

Built on `phone-frame.md` (sheets, back, haptics, sizes of text) and `phone-room.md` (the controls, a filled stream). Every phone has the same sheet: no name,
condition or text here is about one system. "**Added**" marks what this spec decides where the owner did not say it.

## Structure

```text
phone-controls, or a filled stream
+- phone-sound | phone-stream-sound     as they are; new: the icon, the long press, the menu key

phone-sheets                            the one host; one content more
+- phone-sound-ways                     sheet(frame): Column, fill, padding 24 16 S 16, spacing 16
   +- Column                            fill, spacing 6
   |  +- phone-sound-title              "Sound" (voice-sound), HeadingLarge, text
   |  +- phone-sound-off                only while the sound is off: Detail, text_secondary, fill, wraps
   +- grouped(rows)                     group with a hairline between its rows, one row for each way
      +- phone-sound-way-{n}            group_row: Row, fill x 52, padding 0 16, spacing 12, align Center
         +- icon                        20, text_secondary
         +- name                        flex 1, Label, text; one line, ends in an ellipsis
         +- Check                       20, accent; only on the way that is used now
```

`sheet`, `grouped`, `group_row` are those of `phone/sheet_parts.rs`; the row with its check mark is `option_row` of `phone/join_code.rs` with an icon before the
name. `{n}` is the place in the sheet from 0. A row is keyed by the identity of its device, not by its place.

**The rows**, in this order:

| Way | Icon | Name | When |
|---|---|---|---|
| At the ear | `Ear` | "Phone" | the sound system lists it. With something in the socket it does not, and there is no such row (S5) |
| Loudspeaker | `Speaker` | "Speaker" | it is listed |
| By cable | `Headphones` | its name, else "Headphones" | connected |
| Bluetooth | `Headphones` | its name, else "Bluetooth headset" | connected |
| Other | `Headphones` | its name, else "Another device" | connected |

Everything that is connected comes after the phone's own two, in the order the sound system lists it; one that is connected while the sheet is up goes to
the end. "Phone" is the word telephones use for it, and the ear beside it says which part of the phone. The phone's own two always have our words, never the
ones of the sound system.

**The icon of the button "Sound"** says where the sound goes now (S9): `Ear`, `Speaker`, or `Headphones` for everything that is connected. Label, place, size and
colours stay, so it is the same button; `SpeakerOff` on `control_danger` stays for "off", whatever the way. So nobody has to open the sheet to know whether the room
is heard by everybody around, also after a stream or the user's own camera switched the sound to the loudspeaker by itself. It follows what is used, not what was asked for: with a headset that takes two seconds to answer it
changes after two seconds. While the sound system has not said it yet, the icon is `Headphones`, as today. `phone-stream-sound` has the same icons.

## Where the list comes from

From the sound system of the phone, through the state of the client: each phone fills the same list, and the sheet asks nothing else.

| Of each device | |
|---|---|
| Identity | what the choice names |
| Kind | at the ear, loudspeaker, by cable, Bluetooth, other. A headset on the data socket is "by cable" |
| Name | as the system has it, or none. The names of the phone's own two are not used |

And of the list as a whole: which device is **used now**, or none while that is not known. The list is that of the devices a call can use, so what only plays (a television, a
loudspeaker without a microphone) is not in it. Which microphone goes with a way is the system's business; the sheet does not speak of it.

## Tokens

All from `phone-frame.md`; nothing new in the theme.

| Token | Value (Night) | Used for |
|---|---|---|
| `menu` opaque, `scrim`, `RADIUS_SHEET` | 12171F, 05070A99, 28 | the sheet |
| `divider`, `text_muted` | FFFFFF at 24, A8A8AD | its border, its grabber |
| `control` with its border, `RADIUS_BLOCK` | FFFFFF14, FFFFFF1F, 14 | the group |
| `hairline` | FFFFFF at 14 | between two rows |
| `text`, `text_secondary`, `accent` | F4F4F6, CDCDD0, 8FDCFF | names; icons and the line under the title; the check mark |
| `row_hover`, `focus_ring` | FFFFFF at 0D; accent, lightened | a row under the finger; a row under the keyboard |

## States

| Element | Default | Pressed | Focused by keyboard | Disabled |
|---|---|---|---|---|
| Row | no fill | `row_hover` behind the whole row (S4) | `focus_ring` (S5) | never: what cannot be used is not in the list |
| "Sound" | icon of the way | 72 % | ring | 0.4, deaf, also to the long press |

| Situation | What is drawn |
|---|---|
| Nothing connected (S1) | "Phone", "Speaker"; at first "Phone" has the check mark |
| A headset is connected (S2) | three rows, the headset in use |
| Something in the socket (S5) | "Speaker" and it |
| A stream was opened with the sound at the ear (S8) | "Speaker" has the check mark, and the button has its icon; both show the ear again when the sound goes back ("What holds") |
| A stream was opened with a headset in use | nothing changes: the headset stays in use |
| Sound turned off by the user (S3) | the button is "off"; under the title `phone-sound-off`. The choice works, closes the sheet and turns nothing on |
| Held off by a moderator, or the connection is lost | the button is deaf: no sheet opens. One that is up when a moderator turns the sound off stays, with the line; one that is up when the connection is lost goes, as every sheet about the party does |
| One way only, or a list that is empty or not known yet | no sheet: the long press and the menu key are not heard, and lifting the finger is a tap |
| Used now is not known | no row has the check mark; all can be chosen |
| Two devices with the same name | two rows, or one where the sound system makes one of them |
| Long names (S4) | an ellipsis, 12 before the check mark; the rows keep their height |
| The list changes while the sheet is up | the rows follow at once, without motion of their own, and the sheet takes its new height. A finger that is down chooses the device it came down on, or nothing when that is gone or when so many went at once that the sheet is no longer under it |

## Behaviour

**Opening.** A finger that rests on "Sound" for half a second, with `Haptic::Medium` (`rests` of `phone/rows.rs`); lifting it then presses nothing. A short tap goes on turning the own
hearing off and on. It works also with the sound off, on the way into a room (the button works there), and **in a filled stream**, on `phone-stream-sound`: the same
sheet over the picture (S8). The parts over the picture stay while the sheet is up, and their 3 s begin when it has gone.

There is no hint of the long press on the page and no second button.

**Choosing.** A press chooses at once, with `Haptic::Selection`, and closes the sheet. A press on the way that is in use only closes it. "Off" stays off.

**What holds** (decided):

- The choice holds for this stay in the voice room, but for what a stream or the user's own camera does to it (below). The next room begins with the default again, as each telephone call does. Nothing is stored. **Added**: going back into the
  room after a lost connection is the same stay; changing from one room to another is a new one; a choice made on the way into a room is for that room.
- A phone has no stored output device: the choice under "Sound" is the only one.
- The default is a headset that is connected, else at the ear. **Added**: a phone that has no way to hear at the ear begins with the loudspeaker.
- A headset that is connected takes the sound, whatever was chosen. **Added**: after that "Phone" or "Speaker" can be chosen beside it and holds until something is connected anew
  or, for "Phone", until a stream is opened or the user's own camera is turned on.
- When the headset in use goes, the sound goes to the ear, never loud by itself. **Added**: also when the loudspeaker was chosen before the headset came. Nobody is told by a
  notice: `speakers-fell-back` is not shown for it; the icon of the button says it. A headset that goes while another way is in use changes nothing.
- At the ear the screen goes dark while the phone is held to it. The system does that, and only for the way that is really used; nothing is drawn.
- **Opening a stream switches the sound from the ear to the loudspeaker by itself.** That is the owner's word. Its edges are all **Added**:
  1. Opening is what the user does ("Watch"). The sound goes to the loudspeaker when it is at the ear; a headset in use, by cable or Bluetooth, stays in use.
  2. When the stream is left or ends, the sound goes back to the ear, if it was the stream that switched it and nobody chose since. What the user chose by hand is theirs:
     - "Speaker", chosen before or while watching, stays after the stream;
     - "Phone", chosen while watching, holds for that stream; the next opening switches again;
     - "Phone", chosen before a stream, does not keep the opening from switching.
  3. Shrinking a filled stream, turning the phone, or going to another page while the stream plays on changes nothing. Going from one stream to another is an opening; the way back
     is still the ear.
  4. A stream without sound switches too.
  5. A headset that is connected while watching takes the sound. When it goes while watching, the sound goes to the ear, not loud by itself; the next opening switches again.
  6. A stream that comes back by itself, after a lost connection or a hiccup, is not an opening. **Added**: nor was the break its end, so the sound stays where it was: the
     loudspeaker stays.
  7. The icon on "Sound", the check mark in the sheet and the sensor at the ear follow the way really used.
  8. **The user's own camera does what a stream does**, by the owner's word of 2026-12-27: from the moment it is live in the room (not in the preview) until it is off, for whatever
     reason. Lines 2, 4 and 5 hold for it as for a stream. **Added**: turning to the other camera is neither an end nor a beginning. With a stream and the camera the loudspeaker stays
     until the last of them ends, in either order, and a choice by hand ends both. After a lost connection the camera stays off, so the loss is its end, and the sound goes to the ear.
  9. The rule is one for every phone. It lives in the shared part, beside the choice for the stay, as a pure type with a test for each line above. A desktop knows nothing of it.

**When a way cannot be taken** (a headset that does not answer), the sound stays where it is or goes to the ear, the button shows that, and the existing notices of the sound
system say what they say today.

**Closing** without a choice: a tap beside the sheet, a drag down, back, Escape. One layer for one press; under it a filled stream stays filled. It goes also when
the stay in the room ends.

**Keyboard.** The button is a `has_menu` (`components/control.rs`), as a message of the chat is today: the menu key and Shift+F10 on the focused button open the sheet, and so does the right
button of a mouse. Enter and Space stay the tap. Opened by a key, the focus is on the way in use; the arrows go from row to row (one stop), Enter and Space choose, Escape closes, and
the focus is on "Sound" again.

**Screen reader.** What is so today: the card of a member opens by a plain press, so a screen reader needs nothing special there; the sheet of a message opens by the long press and
the menu key alone, and "Sound", whose press is taken, is of that second kind. lurq hands nothing to the screen reader of a phone yet, so on a phone this sheet is out of its reach, like the rest
of the window. Set all the same, and read by tests: the switch is called `phone-sound-with` ("Sound, Speaker") on `phone-sound` and on `phone-stream-sound`, which says in words what the icon shows; the rows are radios
(`Said::radio`), checked for the one in use. When lurq can feed a screen reader, the button needs an action beside its press, "Choose where the sound goes" (section "Needs new lurq component").

**Motion**: the sheet as every sheet (`Enter::Sheet`, `Exit::Sheet`); the icon of the button changes at once. **Focus order**: the rows, top down.

**Sizes.** Height: 68 over the group, 53 for each row less 1, S under it; 26 more with the line of S3 where that takes one line.

| Window | The sheet |
|---|---|
| 390 x 844, 34 at the bottom | two rows 207 high, three 260, two with the line 233 |
| 360 x 640 | six rows 401 high, without scrolling |
| 640 x 360 | 560 wide, in the middle; at most 352 high: five rows fit, more scroll, title and all (S7). It opens with the way in use in view |

The controls are drawn with four buttons, the tightest case; with three nothing changes here.

## Commands

| What the user does | Sent |
|---|---|
| Rests on "Sound"; menu key; right button | **new**: one that opens this menu, a layer of `ShellState::layers()` as the other popups are |
| A way | **new**: one that sends the sound of this stay to a device, by its identity; and the menu closes as in `chosen` |
| Puts the sheet away | the way out of its layer |
| Taps "Sound" | `ToggleDeafen`, as before |
| Opens or closes a stream | `WatchStream`, `CloseStream`, as before: the switch follows from them, the window sends nothing for it |

It is not `ListField::OutputDevice` of the settings: that one is the desktop's, is stored and holds for every room, and this choice does neither. Nothing here is view state only.

**State shown**: the list above, `me.deafened`, `me.server_deafened`.

**Texts that exist**: `voice-sound`.

**New texts** in `l10n/en/ui/phone.ftl`:

| Key | Text |
|---|---|
| `phone-sound-ear` | Phone |
| `phone-sound-speaker` | Speaker |
| `phone-sound-cable` | Headphones |
| `phone-sound-bluetooth` | Bluetooth headset |
| `phone-sound-other` | Another device |
| `phone-sound-off` | Your sound is off. Choosing here does not turn it on. |
| `phone-sound-with` | Sound, { $way } |

## What it changes in what is written

Before this the client had the opposite default: without a headset the loudspeaker, and the ear only when it was chosen. `CallDevices::default_device` (`crates/parties-audio/src/device/call.rs`)
and documents 18 and 20 of `docs/architecture/` changed with it.

One rule of today may work against the user: when the system takes the sound from the device that was chosen, the client brings it back up to three times. A user who changes the way in the
system's own view of the call does just that. **Added**: a change the user made there counts as a choice made here. Whether the client can tell the two apart was not tried.

## Assets

Icons that exist: `Speaker`, `SpeakerOff`, `Headphones`, `Check`. To add from the same family (Phosphor, regular): `Ear` = `EAR`; its file is in the `phosphor-svgs` 0.5.0 that is used. No pictures.

## Needs new lurq component

Nothing to build this. `Sheet`, `on_long_press` and the menu key are in use already. Missing in lurq, and not only for this sheet: a way to the screen reader of a phone, and with it named actions on an
element beside its press.

## Open questions

None that change the layout.
