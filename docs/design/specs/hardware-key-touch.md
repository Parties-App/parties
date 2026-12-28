# A touch for a party that lacks the key

Source: `design/hardware-key-touch.mazok`, section "Directions", frames:

| Page | Frame | Node id |
|---|---|---|
| Final: the card above the voice block | As it comes / 1280 | `r18sqj` |
| | As it comes beside a stream / 1020 | `6t10zu` |
| | A full room, the start of the list / 1020 | `sdxkll` |
| | A full room, the end of the list / 1020 | `89g6b3` |
| | Every state of the card | `cpivw6` |
| Final: the Keys page | The Keys page after Later / 1280 | `nhd8t7` |
| | Every state of the row | `d8xdx1` |

The card is the set "Key request", members `panel / asks` (`sjcqko`), `more` (`kgxtfj`), `waiting` (`m73s5w`) and `failed`
(`6mx58v`); the row is the set "Key row" (`hip28z`). The page "Not chosen" holds two directions that were turned down; it is
no part of this.

Brief: a hardware key was added while a party was away, and its secret is not at hand any more. A card in the left panel of
the party asks for one touch of the key. It comes by itself, is as short as it can be, takes nothing from the user, and can be
put off until the next start. The Keys page of Settings is the way to do it at any other time.

## When the card stands

All of these hold:

1. The view is a party (`View::Party`, not its settings), and that party is connected.
2. The identity has a key of `KeyKind::HardwareKey` that this party is not known to hold. A party that was asked and never
   answered counts as one that lacks it.
3. The linking that runs by itself at a connection (`Effect::LinkKeys`) is over, and the secret of that key is not at hand in
   this run. While it is at hand nothing is asked: the key is linked silently, as today.
4. This system can ask for a hardware key (`KeyOffer::hardware_keys`).
5. "Later" was not pressed in this run.
6. This party did not refuse this key in this run.

It is **not** on Home, not in Settings, not in the settings of a party, not over a stream on the whole screen (there is no left
panel there), and not on the phones. It makes no sound and no notification of the system.

One touch links every connected party that lacks the key. Counted as "more parties" are only those: connected now, and
lacking this key. The party in view is always the one that is named.

**Two keys missing:** the one that was added first is asked first. There is never a second card. When the first is linked, the
card stays where it is and asks for the second; its words change and its buttons are on again. "Later" puts off both.

## Structure

```text
left-panel, glass, 264 x fill                                      exists
+- Column, fill, padding 8, spacing 8                              exists
   +- ChannelList: header 52, below it the list that scrolls (flex 1)   unchanged
   +- Column "foot", fill x hug, spacing 0, keeps_leaving          new
      +- slot, key "key-request", fill x (card + 8), clips         new, only while the card stands
      |  +- card, id key-request, fill (248) x 82 or 100, at the top of the slot
      +- VoiceBlock, 248 x 142 as today                            mounted by a key now
```

The slot holds the 8 px under the card, so that a card that is gone leaves no gap.

**The card**, `surfaced!(Column, tokens.block)`, padding 10, spacing 10:

```text
+- Stack "words", fill x 18 (or 36), .named(the whole text, see Texts)
|  +- Row, fill, spacing 8, aligned at the start
|     +- Row, 16 x 18, centred: icon 16 (Icon::Key, Icon::Info)
|     +- Column, flex 1, spacing 2
|        +- excerpt(Label), one line of 18            id key-request-title
|        +- the second line, 16, only where needed    id key-request-line
+- Row, fill, spacing 6
   +- the left button, flex 1 (111) x 34, padding 12, centred      id key-request-dismiss    "Later", "Cancel"
   +- the right button, flex 1 (111) x 34, padding 12, centred     id key-request-link       "Link key", "Try again"
```

| | Height | When |
|---|---|---|
| Title alone | **82** | One party, one hardware key: the usual case |
| With the second line | **100** | More parties, more than one hardware key, or a try that did not work |

The first round had 118. Give both heights as constants (next to `TOAST_HEIGHTS`): the movement needs them.

The second line is built by what there is to say:

| Case | Second line |
|---|---|
| More parties | `text(Caption)`: "and 2 more parties" |
| The identity has more than one hardware key | `excerpt(Caption)`: the name of the key in quotes |
| Both | Row, spacing 0: `excerpt` with the name, `fixed` with " · 2 more parties". The name gives way, the number does not |
| A try that did not work | `excerpt(Caption)`: takes the place of any of the above |

**The parts and what they are in the client**

| Part | Component | lurq |
|---|---|---|
| Card | `surfaced!` with `tokens.block`, as the voice block | `Column` |
| "Later", "Cancel" | `control(tokens)` with `tokens.control` and `hover_tint(control_hover)`, as `plain_button`; label `Label` | `Button` |
| "Link key", "Try again" | `filled(tokens)`, as `primary_button`; label `LabelStrong` in `on_accent` | `Button` |
| Words | `excerpt`, `text`, `fixed` | `Text` |
| Tooltip of the words | `.named(...)`, which `Stack` has and `Row` has not | `Stack` |
| Slot, foot | as `slot` in `components/notices.rs` | `Row`, `Column` |

**The room that is left for the list**

| Window | Card | Visible part of the list |
|---|---|---|
| 1280 x 800 | 82 / 100 | 426 / 408 |
| 1020 x 640 | 82 / 100 | 266 / 248 |
| 1020 x 640, the voice block with its extra line ("held by a moderator") | 100 | about 222 |

The least height is 220, about seven rows, at the smallest window. The card and the voice block never shrink and never
scroll; only the list does. So every row, also the user's own room of 14 people and the open text channel below it, is
reached by scrolling.

**The row of the Keys page** (`key_row` in `settings_account.rs`): a third line and a button are added.

```text
key-{id}: Row, fill, at least 60, padding 12 / 10, spacing 12      exists
+- tile 32                                                         exists
+- Column, flex 1, spacing 3
|  +- name (Label), detail (Caption, text_muted)                   exist
|  +- paragraph(Caption, text_secondary), fill                     new, id key-{id}-missing
+- Button "Link key", "Cancel" or "Try again", 36 high, `button()` new, id key-{id}-link
+- Button "Remove"                                                 exists
```

The line and the button are there only for a hardware key that a party lacks. The row is 74 high with the line, and more
where the line wraps (two columns from 1360, long names). `list_height` counts 60 for each row today and has to count this
one as high as it is.

## Tokens

Nothing new. All are fields of `Tokens`.

| In the design | In the client | Value |
|---|---|---|
| `color/block`, `block_line`, `radius/block` | `block` | `#FFFFFF0A`, `#FFFFFF1A`, 14 |
| `color/control`, `control_line` | `control` | `#FFFFFF14`, `#FFFFFF1F` |
| `color/control_hover`, `control_hover_line` | `control_hover` | `#FFFFFF1F`, `#FFFFFF29` |
| `color/accent`, `on_accent` | the same | accent of the light (`#8FDCFF` drawn), `#0A0A0C` |
| `color/text`, `text_secondary`, `text_muted` | the same | `#F4F4F6`, `#CDCDD0`, `#A8A8AD` |
| `radius/control` | `RADIUS_CONTROL` | 12 |
| `shadow/focus` | `focus_ring`, by `ringed` | the accent, 23 % lighter; 2 px, inside |
| `color/overlay_panel`, `overlay_line`, `control_danger_line`, `danger_label`, `danger_icon` | the notices, as they are | as they are |

Text roles: `Label` (title, Later, Cancel), `Caption` (second line), `LabelStrong` (Link key).
Opacities: pressed 72 %, `UNAVAILABLE` 45 %. The colours of the drawing that are not listed belong to the background.

## States

### The card

| State | Icon | Title | Second line | Left button | Right button |
|---|---|---|---|---|---|
| As it comes | `Key`, `accent` | Link your key to Night Shift | none, or as above, `text_muted` | "Later", on | "Link key", on |
| Windows is asking | `Key`, `accent` | Windows is asking for your key | as it was before the press, `text_muted` | **"Cancel", on** | as it was, off |
| The client itself is asking | `Key`, `accent` | Waiting for your key | the same | **"Cancel", on** | as it was, off |
| The key answered, the parties are being asked | as while it was asked | | | "Cancel", off | as it was, off |
| The user cancelled in the client | everything as it was before the press, also a failed try | | | as before | as before |
| A try did not work | `Info`, `text_secondary` | Not linked to Night Shift | Plug in and touch "YubiKey desk". `text_secondary` | "Later", on | "Try again", on |
| The next key | as it comes, with the name of that key in the second line | | | | |

- **Off** is `.opacity(UNAVAILABLE).waits()`: it does nothing and keeps the keyboard. Not `.off()`.
- **Our Cancel is no failed try.** The client knows who ended the request. It never makes a failed try of one that was none, and there is
  no notice "Cancelled. ...", on no system. Only what Windows ends (its own Cancel, another key, none plugged in, the five
  minutes it waits) is a failed try.
- **The height does not change** at the press: the second line stays as it is, also the advice after a failed try. It changes
  only when an answer comes: a first failed try makes 82 into 100. The card grows upwards, so its buttons stay where they are.
- **A failed try is not red.** Nothing broke, and Windows does not say whether its dialog was closed, another key was touched or
  none was plugged in: it reports "cancelled" for all of them. The card gives the one advice that fits all.
- There is no notice (`ToastKind::Failed`) beside it: the card says it. Where Windows does tell a reason (`KeyFault`), no
  `KeyDialog::Problem` opens for this task either: the card shows the same failed try.
- Another task that asks for a key (adding one, for example), or this key being removed: both buttons off with the words as
  they are, until it is over.

### Its buttons

| State | Later, Cancel | Link key, Try again |
|---|---|---|
| Default | `control` | `accent` |
| Hovered | `control_hover` | no change, the hand pointer: as every `filled` button of the client |
| Pressed | 72 % | 72 % |
| Focused by keyboard | 2 px ring in `focus_ring`, inside | 2 px ring in `on_accent`, inside |
| Disabled | 45 %, waits | 45 %, waits |

### How it ends

| What happens | The card | What is said |
|---|---|---|
| Every asked party took the key | goes, or asks for the next key | Notice, Done: "YubiKey desk" is linked to Night Shift. |
| The same, and parties that lack it are not connected | the same | The notice adds: Raiders is offline and links next time. |
| A party refused the key | goes for this party; stays only if there is a next key | Notice, Failed: Could not link the key to Night Shift. and the reason |
| Some took it, some refused | the same | Both notices |
| The connection broke after the touch | goes with the connection | Nothing. The secret is at hand now: the party gets the key at the next connection |
| "Later" | goes, in every party and for every key that is missing | Nothing |
| "Cancel" | stays, as it was before the press | Nothing |
| The key was removed, or linked from the Keys page | goes at once, or asks for the next key | Nothing from the card |
| The party disconnects or is left | goes; it comes again with the connection, unless "Later" was pressed | Nothing |
| The view changes to another party that lacks it too | is there from the first frame, with that party's name | |

A party that is offline gets the key silently when it connects **in this run**. If the client was closed before, the card asks
again there: the secret is not kept. A party that refused is not asked by the card again until the next start; the Keys page
still offers it.

### Names and languages

- Party and key names have up to 64 characters. The title is one line and ends in an ellipsis; so does the name of the key.
- The whole text is in the tooltip of the words and in the accessible name of the card, always, not only when it is cut.
- A text that is 40 % longer: the title is cut by design, so it is an `excerpt`. The two buttons have 87 px for their labels,
  which is about 13 characters. That holds for all four words: Later, Cancel, Link key, Try again. Note them as tight in the
  `.ftl` files and add them to the list of `tests/translated.rs`.

### No voice room

The voice block is there then too: the place line says "Online", there is no latency, "Leave" and "Stream" are off. The card
stands above it in the same place. Joining or leaving a room does not move it.

### The Keys page

| State | Line | Button |
|---|---|---|
| One party lacks it | Not linked to Night Shift yet. One touch of the key links it. | Link key |
| Two | Not linked to Night Shift and Raiders yet. One touch of the key links it. | Link key |
| Three or more | Not linked to Night Shift and 2 more yet. One touch of the key links it. | Link key |
| This key is being asked | Windows is asking for your key (or: Waiting for your key) | **"Cancel", on**, in the place of Link key; Remove off |
| This key answered, the parties are being asked | the same | "Cancel" off; Remove off |
| The user cancelled in the client | as it was before the press | as before the press |
| Another key is being asked, or this one is being removed | as it was | Link key off |
| The try did not work | Not linked to Night Shift. Plug in this key and touch it. | Try again |
| None of the parties that lack it is connected | Not linked to Raiders yet. It can be linked while you are connected there. | none |
| No party lacks it | no line | none |

Connected parties are named first. The button links those that are connected; the others follow. The state is one and the same
for the card and the row: a try that failed here shows as failed there. "Later" changes nothing here, and a try from here does
not bring the card back. No party at all, or no hardware key: the page is as today. The passkey rows are as today.

## Behaviour

**Nothing is asked of the key before "Link key" is pressed.** Not at the start, not at a connection.

**Pointer.** The list keeps its scroll offset when the card comes and goes: `ScrollState` is kept, and only the lower edge of
the list moves. No row under the pointer moves. One exception that cannot be avoided: a list that was scrolled to its very end
has rows moved down when the card goes, by at most its height, because there is nothing below them. The list is not scrolled
by the client to bring something into view.

**Focus.** The card never takes the keyboard. What is being typed in the composer goes on, also in the frame in which the card
comes. Tab order in the left panel: the list (one stop), the left button, the right button, the voice block. If the card goes
while the keyboard is on it, no other control is given the focus with a ring; the next Tab goes to the first control of the
voice block.

**The keyboard while a key is asked, in the card.** After Enter on "Link key" or "Try again" the focus stays on that button,
through the wait and after it. It is off and waits: a second Enter, or Space, does nothing. **Shift+Tab** goes from it to
"Cancel", and Enter there ends the request. After a failed try the focus is still on the right button, which is on again and
says "Try again".

**The keyboard while a key is asked, in the row.** There the pressed button itself becomes "Cancel" and keeps the focus. The next
rule keeps a second Enter from cancelling by accident; after it, Enter cancels.

**A button that gets another word where it was pressed** takes no press for `SLOWER`, 480 ms: it is off and waits, then comes
on. Otherwise a double click or a second Enter would do the opposite of the first. It holds in three places:

| Where | The word changes | Without the rule |
|---|---|---|
| Row | Link key or Try again to Cancel | Asks and cancels at once |
| Row | Cancel to Link key or Try again | Cancels and asks again |
| Card, left button | Cancel to Later | Cancels, and the card is gone until the next start |

A key that is held down (its repeats) never presses such a button. It does not concern "Cancel" of the card as it comes: another
button was pressed, so it is on at once.

**Keys.** Enter and Space press the focused button, as everywhere. Escape does nothing to the card or the row, also while a key
is asked: they are not layers.

**While Windows asks.** Windows shows its own dialog and takes the focus itself. Our window gets no dialog of its own for this:
`KeyDialog::Waiting` is not opened. The wait ends when Windows answers, or by our "Cancel", which closes the dialog of Windows
too (document 13, section 7.5). So a dialog that is lost behind a game can be ended from the client. What Windows still says of
a request that was cancelled changes nothing: requests are told apart by their id. A new try waits until the cancelled one has
let go of the key. The credential of the key is named in the request, so another key does not work.

**Where the client asks for the PIN itself** (macOS): the key dialog of `hardware-key-on-mac.md` opens, with a new task "Link"
that goes as "Unlock" does:

| Keys plugged in | It opens with |
|---|---|
| None | Step 1, "Plug in your security key"; its note: It links your key to Night Shift. |
| One | The check of it, then step 3, "Enter the PIN of your key" (or 9, the finger) |
| Several | Step 2, "Touch the key you want to use" |

Then step 8, one touch, and the dialog closes. The card behind it says "Waiting for your key".

- Cancel closes the dialog, and the card is as it was before the press, as on Windows. The notice "Cancelled. ...", which
  `cancel_key` shows today where the window asks, is not shown for this task.
- The card has its "Cancel" here too. The dialog lies over it, so in practice the one of the dialog is used.
- A problem (another key, no answer in time, a locked key) is said by the dialog. Closed from there, the card shows the failed
  try. The left button of the problem is `common-close`.

**Motion.** By the durations of `theme::motion`, as a new pair `Enter::KeyRequest(lines)` and `Exit::KeyRequest(lines)`:

| | Duration, curve | What moves |
|---|---|---|
| Comes | `SLOW` 320 ms, `SPRING` | The slot from 0 to card + 8; the card from clear, 8 px lower, into place |
| Goes | `SLOW` 320 ms, `STANDARD` | The card fades in its place for the first 45 % (as `Exit::Row`), then the slot closes to 0 |
| 82 to 100, new words, the next key | at once | Colours blend by themselves (`tint`, 140 ms) |
| Buttons go off and on | `FAST` 140 ms | Opacity; a changed word is there at once |
| Reduced motion | none | The card is there or gone at once |

A view that opens with the card in it opens complete: the card has no entrance of its own then. The fade comes first because
the exits of all parts are played when a whole view leaves.

**Semantics.** The card is a group named by its whole text. Its title is announced as it changes (`a11y_live`, `polite`),
once as the card comes. The ids do not change with the state.

**Resizing.** The width is always 248. The card has the same height at every window size.

## Commands

| Action | Command | Effect |
|---|---|---|
| Link key, Try again (card and row) | **new** `LinkKey(u32)`, the id of the key | Ask for the key once, then link it to every connected party that lacks it |
| Later | **new** `PutOffKeyLink` | Only the view: no card until the next start, for every key and every party. Nothing is saved |
| Cancel (card and row) | `KeyDialogCancel` (exists) | End the request, also the dialog of Windows (`Effect::CancelKey`). Card and row go back to how they were |
| Remove | `RemoveKey(u32)` | As today |
| Continue, Use the PIN instead, Cancel in the dialog on a Mac | `KeyDialogAccept`, `KeyDialogAlternative`, `KeyDialogCancel` | As in `hardware-key-on-mac.md` |
| A click on a notice | `DismissToast(u32)` | As today |

`LinkKey` while a key is being asked, for an unknown id, for a passkey or with no party to link does nothing. Hovering,
focusing and scrolling send nothing. `KeyDialogCancel` fits as it is: it ends the one request that is under way, with a dialog
in our window or without, and does nothing once the answer is being stored. Its comment in `commands.rs` ("Close the dialog
about a key") should name this use too.

What the state has to tell the view: for each key the names of the parties that lack it, those that are connected apart from
the others; whether it is being asked now, and by whom (`KeyAsker`); whether it answered and the parties are being asked; whether
the last try failed, which a cancel leaves as it was; and which key the card asks for, if any.

## Texts

Names of new messages are proposals.

| Message | English |
|---|---|
| `key-touch-title` | Link your key to { $party } |
| `key-touch-more` | and { $count } more parties (one: and 1 more party) |
| `key-touch-key` | “{ $key }” |
| `key-touch-key-more`, after the name | · { $count } more parties (one: · 1 more party) |
| `key-touch-whole`, tooltip and accessible name | Link “{ $key }” to { $parties } |
| `key-touch-later` (tight) | Later |
| `key-touch-link` (tight) | Link key |
| `common-try-again` (exists; tight here) | Try again |
| `common-cancel` (exists; tight here) | Cancel |
| `key-touch-windows-asks` | Windows is asking for your key |
| `key-touch-waiting` | Waiting for your key |
| `key-touch-failed` | Not linked to { $party } |
| `key-touch-failed-line` | Plug in and touch “{ $key }”. |
| `key-touch-failed-whole`, tooltip and accessible name | “{ $key }” is not linked to { $parties }. Plug it in and touch it. |
| `key-touch-linked`, notice | “{ $key }” is linked to { $parties }. |
| `key-touch-linked-later`, added to it | { $party } is offline and links next time. (more: { $count } more parties are offline and link next time.) |
| `failed-link-key`, notice, with the reason as `failed-remove-key` | Could not link the key to { $party }. |
| `key-missing` | Not linked to { $parties } yet. One touch of the key links it. |
| `key-missing-failed` | Not linked to { $parties }. Plug in this key and touch it. |
| `key-missing-offline` | Not linked to { $parties } yet. It can be linked while you are connected there. |
| `key-touch-dialog-note`, step 1 on a Mac | It links your key to { $parties }. |

`$parties`: one name; two with `common-list-last` ("Night Shift and Raiders"); from three on a new `key-touch-parties-more`,
"{ $party } and { $more } more". Only in the two tooltips up to four names are written out before "and { $more } more".

## Assets

Icons of the client: `Key`, `Info`; in the notices `CheckCircle`, `Warning`. No pictures.

## Needs new lurq component

Nothing. Used are `Column`, `Row`, `Stack`, `Button`, `Text`, `ScrollVertical`, `Svg`, all in lurq 0.88.0 and in use in the client.
The list was read from the source of that version, not from the website.

To check while building:

1. The entrance of a slot keeps its last pose (`AnimationFillMode::Forwards`). A card that goes from 82 to 100 later must get its
   new height, and must not come in a second time.
2. `VoiceBlock` is mounted after something that comes and goes: mount it with `mount_keyed`, or it is made anew and its menus
   close.
3. Where lurq puts the next Tab after the focused element was removed, and whether the repeats of a held Enter press a button.
4. The presence and Stream menus open upwards from the voice block: they lie over the card, which must not take their presses.

## Tests this design asks for

- `tests/layout_sizes.rs`: the card at 1020 x 640 in both heights; the list at least 220 high; the first and the last row
  reachable by scrolling; the voice block whole.
- `tests/translated.rs` and `with_long_names`: the card, the row, the notices.
- The composer keeps focus and text as the card comes; the scroll offset is the same before and after.
- "Later" holds across a reconnect and in another party, and with two keys missing the second does not ask either.
- While the key is asked, Cancel in the card and in the row sends `KeyDialogCancel`. Then card and row are as before the press:
  as it comes, and also after a failed try. There is no notice, with `KeyAsker::System` and with `KeyAsker::Window`.
- A "cancelled" that Windows sends for the ended request changes nothing afterwards. One that nobody asked for is a failed try.
- Enter twice on "Link key" of the card: one request, not cancelled, the focus still on that button. Shift+Tab, Enter: cancelled.
- Two presses within 480 ms in the row ask once and do not cancel. Two on "Cancel" of the card do not put it off.
- Remove is off while the key is asked, and on again after Cancel.

## Not verified

- Nothing here was tried in the running client. Heights and widths are those of the drawing.
- That Windows reports the same "cancelled" for a wrong key, a missing key and a press on its own Cancel, that it waits five
  minutes, and that our Cancel closes its dialog, is taken from document 13, section 7.5, and not from a trial.
- The step on a Mac is taken from `hardware-key-on-mac.md`, not from a trial.

## Open questions

None. Settled: "Later" with two keys missing puts off both until the next start, and "Cancel" ends the wait, also on Windows.
