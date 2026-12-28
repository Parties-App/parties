# Several streams on the canvas

Source: `design/multi-streams.mazok`, sections "Canvas" and "Parts", frames:

| Frame | Node id |
|---|---|
| Two / 1440 ("Watch" and "+ Add" under the pointer in the strip) | `35keh0` |
| Three / 1440 (the second one under the pointer) | `9edizc` |
| Four, one with its diagnostics / 1440 ("Stop watching" under the pointer in the strip) | `4ekla7` |
| Eight, the canvas is full / 1440 | `xwjz80` |
| Mixed proportions / 1440 (16:9, 21:9 and an upright phone) | `t073b1` |
| One in its own window / 1440 | `x06kej` |
| All in windows of their own / 1440 | `sbvq9m` |
| Two / 1020 by 640 | `p9hfjk` |
| Four, one under the pointer / 1920 (with the camera of its owner) | `krcxtp` |
| Strip tile states | `eg3z06` |
| Small pictures (the bar by widths, no picture, a problem, diagnostics, camera, keyboard) | `0c6jgc` |
| A stream comes, leaves, ends | `5i010i` |

Components: sets "Strip tile", "Stream chip", "Stream bar", "Diagnostics short". What is called "Behind / ..." is the
window as it is, in outline, and no design of it; "Picture", "Face" and "Drawing / ..." are only for the drawing.

Brief: the user watches up to eight streams at once in the main window. Each has its own controls and its own chip. In the
strip, "Watch" opens only that stream, "+ Add" puts it beside the others, and "Watching" becomes a button that leaves it.

This changes `stream-strip.md`; the last section lists what no longer holds there. The tiles of the room, which stand
there before anything is watched, do not change: a press on one watches that stream alone, as today.

## Words

- **Canvas**: the area above the strip. Its streams are the ones watched in the main window.
- **Cell**: the place of one stream on the canvas, exactly as large as its picture.
- **Watched**: on the canvas or in a window of its own.

## What stands on the canvas

- The watched streams that are in no window of their own, **in the order they were added**. Nobody moves because somebody
  speaks. One's own streams stand there like the others.
- At most **8 watched streams** (a named bound), those in windows of their own counted: each may bring the camera of its
  owner, and the engine allows 16.
- A stream in a window of its own keeps its place in the order. Its room goes to the others, and when it is brought
  back it stands where it stood.

| Watched | The main window shows |
|---|---|
| Nothing | The tiles of the room, as today |
| One on the canvas | That stream over the whole canvas, as today, whatever is in other windows |
| Two to eight on the canvas | The layout below |
| Only streams in windows of their own | The words of "All in windows of their own" |

## The layout rule

One pure function. No state, no clock, no text; it can be tested without a window.

**Inputs**

| Input | What it is |
|---|---|
| `ratios` | Width / height of each picture, in the order of the canvas. Not known yet: 16:9. A size that was known stays until another one comes. Limited to 1:4 up to 4:1 (`Proportions::of` has the upper one) |
| `W`, `H` | The canvas |
| `g` | The gap, 8 |
| `previous` | The arrangement shown now (rows or columns, and how many pictures each line has), or none |

**Output**: the arrangement, and a rectangle for each picture.

**1. The candidates.** Cut the order into consecutive lines in every way there is: `2^(n-1)` ways for `n` pictures. Take each
once as rows (the lines go from top to bottom) and once as columns (from left to right). Eight pictures have 256 candidates. The order
is never changed.

**2. The size of a candidate.** All rows are equally wide, so the pictures form one block with straight edges. For rows, with
`S` the sum of the ratios in a row, `k` its number of pictures and `R` the number of rows:

```text
w     = min(W, (H - g (R - 1) + sum over rows of g (k - 1) / S) / (sum over rows of 1 / S))
h_row = (w - g (k - 1)) / S
picture = ratio * h_row wide, h_row high
```

Columns are the same with `W` and `H` swapped and every ratio inverted: all columns are equally high. A candidate in which a side
comes out at 1 px or less is left out.

**3. The score**: the geometric mean of the heights of the pictures, `(h1 * h2 * ... * hn) ^ (1/n)`, in pixels. The largest wins.

> The brief asked for the largest **sum** of the areas. Drawn, it does not hold: with four 16:9 streams at 1440 it gives one
> picture of 825 by 464 over three of 270 by 152, because one large picture outweighs three that cannot be read. The mean of
> the heights is the same as the *product* of the areas (an area is ratio * height^2 and the ratios are given), so
> a picture that shrinks to half costs as much as another one gains by doubling. It gives two rows of two.

**4. Ties.** The candidates are tried in this order, and a later one wins only when its score is more than one thousandth
better: rows before columns; within them, fewer pictures in the first line, then in the second, and so on. So of two equal arrangements
the first streams get the larger places (1 + 2 and not 2 + 1).

**5. It stays.** When `previous` has the same number of pictures, its arrangement is measured with the new sizes and **stays while
the best one is not more than 10 % better**. So a window that is resized, a panel that opens or a picture that changes a little scales the
pictures and does not move them from row to row. When a stream comes or goes there is no `previous`.

**6. The place.** The block is centred in the canvas, both ways. No row is centred by itself: all have the width of the block. Then every
edge is rounded to a whole pixel (edges, not sizes: the gaps stay 8).

**One picture** is not laid out: its cell is the whole canvas and the picture is contained in it, as today.

A picture outside of 1:4 to 4:1 is contained in its cell over `well.fill`. In every other cell the picture fills the cell: nothing is cropped
and there are no bars.

### Canvases

Window less title bar, panels, header 52, padding 16, strip 116 and the gap of 12 above it:

| Window | Members open | Members closed |
|---|---|---|
| 1020 by 640 (the smallest) | 412 by 364 | 688 by 364 |
| 1440 by 900 | 832 by 624 | 1108 by 624 |
| 1920 by 1080 | 1312 by 804 | 1588 by 804 |

### Worked numbers

Calculated by hand and checked by the code (`model/canvas/tests.rs`). `x, y, width, height` after rounding; the score before it.

| Canvas | Pictures | Arrangement | Score | Cells |
|---|---|---|---|---|
| 832 by 624 | 2 of 16:9 | rows 1 + 1 | 308.0 (one row: 231.8) | 142,0,548,308 / 142,316,548,308 |
| 832 by 624 | 3 of 16:9 | rows 1 + 2 | 257.8 | 50,0,732,412 / 50,420,362,204 / 420,420,362,204 |
| 832 by 624 | 4 of 16:9 | rows 2 + 2 | 231.8 (rows 1 + 3: 200.7) | 0,76,412,232 / 420,76,412,232 / 0,316,412,232 / 420,316,412,232 |
| 832 by 624 | 5 of 16:9 | columns 2, 3 | 217.4 (rows 2 + 3: 180.6) | 497 by 280 twice, 327 by 184 three times |
| 832 by 624 | 6 of 16:9 | rows 2 + 2 + 2 | 202.7 | 360 by 203 each |
| 832 by 624 | 7 of 16:9 | rows 2 + 2 + 3 | 191.3 | 228.6 high four times (229 in the first row, 228 in the second, by their edges), 151 high three times |
| 832 by 624 | 8 of 16:9 | rows 2 + 3 + 3 | 169.7 (2 + 2 + 4: 162.3) | y 35: 412 by 232 at x 0, 420; y 275 and y 436: 272 by 153 at x 0, 280, 560 |
| 832 by 624 | 16:9, 21:9 (3440 by 1440), phone (1080 by 2340) | columns 2, 1 | 348.1 (rows 1 + 2: 276) | 0,31,565,318 / 0,357,565,236 / 573,31,259,562 |
| 412 by 364 | 2 of 16:9 | rows 1 + 1 | 178.0 | 48,0,316,178 / 48,186,316,178 |
| 412 by 364 | 8 of 16:9 | rows 2 + 2 + 2 + 2 | 85.0 | 151 by 85 each |
| 412 by 364 | 8 phones | rows 4 + 4 | 178.0 | 82 by 178 each |
| 1312 by 804 | 2 of 16:9 | rows 1 + 1 | 398.0 | 708 by 398 each |
| 1312 by 804 | 4 of 16:9 | rows 2 + 2 | 366.8 | 652 by 367 at x 0, 660 and y 31, 406 |
| 1312 by 804 | 8 of 16:9 | rows 2 + 3 + 3 | 248.9 | 339 high twice, 224.5 high six times (224 in the second row, 225 in the third, by their edges) |

**It stays, in numbers**: two 16:9 streams at 1440 with members open stand one over the other. Members close, the canvas is 1108 by 624, and
one row would now score 309.4 against 308.0. That is not 10 % better: they stay.

**Tests that follow from the rule**: every rectangle is inside the canvas; none overlap; each has its ratio within a
pixel; neighbours are 8 apart; the order reads by lines; the same input gives the same output; a canvas that grows and shrinks by a few
pixels never changes the arrangement; 8 pictures of any ratios fit 412 by 364.

## Structure

Sizes are logical pixels.

```text
stream-view                     Stack, FILL by flex 1
+- cell, one per stream         Stack, absolute, the rectangle of the rule, clipped, RADIUS_MENU, keyed by {owner}-{source}
|  +- well.fill                 the ground; all there is while there is no picture
|  +- the picture               fills the cell
|  +- the camera of its owner   absolute, in its corner; only in a large cell
|  +- the problem               centred, only without a picture
+- stream-canvas-stops          one stop for the keyboard on each cell; only with two streams or more; takes no pointer
+- overlays, one per stream     Stack, absolute, the same rectangle; pointer passes where nothing is
   +- chip                      top left
   +- diagnostics card          top right
   +- bar                       bottom, as wide as the cell less the insets
stream-strip                    as in stream-strip.md
```

The stops of the keyboard lie in a layer of their own because a group with `one_stop(true)` lets Tab out of it at once: the bars must
be outside of that group to be reached.

### Two sizes of what lies on a picture

| | Large: from **350 by 160** | Small: narrower or lower |
|---|---|---|
| Inset | 12 | 6 |
| Chip | as today: 34 high, avatar 22, name (Label), "Live", quality (Code), `RADIUS_CONTROL` | 26 high, padding 4 and 8, spacing 6, avatar 18, name (Label), quality (Code), no "Live"; `RADIUS_CHIP` |
| Bar | as today: 46 high, buttons 34, `RADIUS_BLOCK` | 36 high, padding 4, spacing 4, buttons 28 with icons of 16, `RADIUS_CONTROL` |
| Volume | slider and number | slider of 56 to 112, no number |
| "3 watching" | yes | no |

Colours are those of today: `overlay_chip` for the chip, `overlay_panel` for the bar and the card. With one stream on the canvas the large size holds
at every window size.

### What gives way

**Chip**, in both sizes: first the quality, then the name gets its ellipsis. In a cell **lower than 78** there is no chip:
it and the bar do not fit above each other. The picture in the strip says who it is.

**Large bar**, as today: first who watches, then the number of the volume, then the slider narrows down to 56.

**Small bar**, by the width of the cell:

| Cell | Back | Mute | Slider | Diagnostics | Own window | Full screen |
|---|---|---|---|---|---|---|
| 244 to 349 | yes | yes | yes | yes | yes | yes |
| 176 to 243 | yes | yes | - | yes | yes | yes |
| 144 to 175 | yes | yes | - | - | yes | yes |
| 112 to 143 | yes | yes | - | - | - | yes |
| 80 to 111 | - | yes | - | - | - | yes |
| under 80 | no bar at all | | | | | |

A cell lower than 48 has no bar either. What went is one step away: the bar of the whole screen has everything, and the strip
leaves the stream. A double click works at every size.

**The camera of the owner** is drawn from a cell of **480 by 210**: its least size is 160 by 90, and on less it covers more than a third of the
width. In a smaller cell it is not drawn **and not received**, and the bar has no button for it. It is also left out while that
camera is watched as a stream of its own. Its size and its corners are those of `model/inset.rs`, measured on the cell.

**The diagnostics card**, top right:

| The cell | The card |
|---|---|
| From 796 wide and 302 high | two columns, as today |
| From 545 wide and 302 high | one column, scrolled, as today |
| From 258 wide, with room for two lines | the short card |
| The same, where it would lie over the line that says why there is no picture | none: the line goes first. The card comes back when the line goes or there is room beside it |
| Anything smaller | none; the diagnostics stay on, and the card comes back when there is room for it |

**The short card** (`xxngz0`): 184 wide, padding 8, spacing 4, `RADIUS_CONTROL`, `overlay_panel` with the blur of the card.
The first line is 20 high: the dot of the health 8, "0 freezes" (Caption, `text_secondary`), the close button (icon 12, pressed over 20 by 20). Under it
the graphs of the card as lines of label (Code, `text_muted`) and value (Code, `text`), each 16 high: fps, bitrate, playout delay,
frames lost. It has as many lines as fit between the inset at the top and the bar: `36 + 20 * lines` high. The last ones go first. The room of
the bar is kept free when the bar is away too, so the card never changes size under the pointer.

When the chip and the card stand side by side they are 6 apart and the chip gives way.

### The tile of a stream in the strip

As in `stream-strip.md` (206 by 116, chips, plate, edge), with these parts in the middle, 28 high, 8 apart, all `RADIUS_CHIP`:

| Part | Padding | Icon, 14 | Word | Colours |
|---|---|---|---|---|
| Watch | 12 | `Icon::Screen` | "Watch", LabelStrong | `accent`, `on_accent` |
| Add | 10 left, 12 right | `Icon::Plus` | "Add", LabelStrong | `overlay_chip.fill`, edge `control_hover.border`, `text` |
| Watching | 10 | `Icon::Watching` in `accent` | "Watching", Label | `overlay_chip.fill`, edge `control_lit.border`, `accent_text` |
| Stop watching | 10 left, 12 right | `Icon::Close` | "Stop watching", LabelStrong | as Add |
| In its own window | as Watching | `Icon::PopOut` in `accent` | "In its own window", Label | as Watching |
| Bring it back | as Stop watching | `Icon::PopIn` | "Bring it back", LabelStrong | as Add |

"Watch" and "Add" together are about 162 wide; the tile has 190 for them. A translation that is longer than that loses the icons first.

## Tokens

No new token. New in this use:

| In the design | In the client | Value |
|---|---|---|
| `color/control_hover` over `color/overlay_chip` | `control_hover.fill` over `overlay_chip.fill` | `#FFFFFF1F` over `#0B0E13CC` |
| `color/control_hover_line` | `control_hover.border` | `#FFFFFF29` |
| `color/control_lit`, `control_lit_line` | `control_lit` (a button of the bar that is on) | accent at 15 % and 40 % |
| `shadow/focus` | `ringed` (`focus_ring`, 2 px, inside) | `#A9E4FF` |
| `shadow/focus_dark` | the ring of `filled`, in `on_accent` | `#0A0A0C` |
| `radius/menu`, `block`, `control`, `chip` | `RADIUS_MENU`, `_BLOCK`, `_CONTROL`, `_CHIP` | 16, 14, 12, 8 |
| `motion/fast`, `base`, `slower` | `duration::FAST`, `BASE`, `SLOWER` | 140, 220, 480 |

The others are those of `stream-strip.md`. `color/ground`, `panel*`, `wash_*`, `base` and `clear` are only in the drawing.
Text roles: Title, Label, LabelStrong, Detail, Caption, CaptionStrong, Code.

## States

### A cell

| State | What it looks like |
|---|---|
| Default | Only the picture. No edge, no name |
| Under the pointer | Its chip and its bar; the other cells stay clean. Whatever lies on the picture counts as the picture |
| The slider is held | They stay, wherever the pointer went |
| The keyboard is on it | The ring of 2 px, 2 inside the cell, `RADIUS_BLOCK`, over the chip and the bar; chip and bar are there |
| The keyboard is in its bar | Chip and bar are there; the ring is on the control |
| Diagnostics on | The card stays without the pointer; its button is lit |
| No picture yet | `well.fill`, edge `block.border`. It has the size of 16:9 until the first picture says another. No sign of loading, as today |
| A problem | `well.fill`, edge `block.border`, the line in Detail, `text_muted`, centred, padding 24 (small: 12) |
| A problem, under the pointer | The line keeps to the room between the chip and the bar; where it does not fit it goes while they are there |
| Pressed, disabled | Do not exist: a single press on a picture does nothing |

The controls of the bar keep the states they have. Volume, mute, diagnostics, the camera and its corner are of the one stream.

### The tile of a stream in the strip

| State | The middle | Scrim | Edge | What a press does |
|---|---|---|---|---|
| Not watched | - | - | `block.border` | |
| Not watched, pointer on the tile, **nothing on the canvas** | Watch | yes | `control_hover.border` | Anywhere on the tile: watches it. As today |
| Not watched, pointer on the tile, **others on the canvas** | Watch, Add | yes | `control_hover.border` | Only the two buttons answer. Beside them nothing happens: a press that missed "Add" must not clear the canvas |
| The same, 8 are watched | Watch, Add at 45 % | yes | `control_hover.border` | "Add" does nothing and says why (tooltip) |
| Watched | Watching | yes | `control_lit.border` | |
| Watched, pointer on the tile | Stop watching | yes | `control_lit.border` | Only the button leaves it: a press beside it does nothing |
| In its own window | In its own window | yes | `control_lit.border` | |
| In its own window, pointer on the tile | Bring it back | yes | `control_lit.border` | Only the button brings it back |

Each button:

| State | What it looks like |
|---|---|
| Hover | `control_hover.fill` over its fill; "Watch" as every `filled` button. The pointer is a hand, on the button only |
| Pressed | dims as every `pressable` |
| Focused | the ring on the button: in `focus_ring`, on "Watch" in `on_accent`. The tile looks as with the pointer on it |
| Disabled | only "Add" (and "Watch", see below): icon and word at 45 %. It stays a stop of the keyboard, or nobody there would learn why (`waits`) |

- The words change in place, so the button "Stop watching" is under the pointer that came for "Watching".
- **"Watch" is disabled** in one case only: all 8 are in windows of their own, so there is nothing to replace. It gives the same reason.
- "Bring it back" is never disabled: the stream is counted already.
- "Bring it back" and "Bring them back" show the room of the stream when the main window is on Home, on Settings or on another party.
- The button does not say "Leave": beside the room that would read as leaving the room.
- Right button and menu key: the card of the owner, as today.

### Only streams in windows of their own

The place of today's words (`well.fill`, `block.border`, `RADIUS_MENU`, centred, spacing 8): `Icon::PopOut` 28 in `text_muted`, a Title, a Detail, the
primary button.

| | One | Several |
|---|---|---|
| Title | This stream is in its own window | 2 streams are in their own windows |
| Hint | It stays on top of your other windows. | They stay on top of your other windows. |
| Button | Bring it back | Bring them back |

**The windows themselves** look as they do with one: the picture and the two buttons, nothing else. There may be one for each
stream. One that opens while others are open lies on none of them: above, 12 apart, then a new column to the left, inside the main
window; with no room left 32 down and right of the last one. Of the main window only the part on the working area of its screen
counts, and where that is too small for a window the whole working area does, so that a window always opens in reach. Its title is
the words of the tile in the strip ("Screen of Ivan").

## Behaviour

**Pointer**

- Double click on a cell: that stream on the whole screen; a double click there goes back. As in the window today, a double click on the chip, the bar or
  the card is none.
- "Watch" puts away every stream **on the canvas** and shows only this one. Streams in windows of their own stay: the user put
  them there to keep them.
- "Add" puts it at the end of the order.
- "Stop watching", and the back button of the bar, take off that one. With the last one the tiles of the room come back, or the words above when others
  are in windows of their own.
- The pointer and a layout that changes: after a stream came or went, the cell that is now under the pointer shows its chip and bar only when the
  pointer moves. Otherwise a double press on the back button would take off two streams.

**Whole screen**: shows one. The others stay on the canvas and are heard; their pictures are not received meanwhile. Back shows the
canvas as it was. When the stream on the whole screen ends, the window comes back with the others.

**Sound**: every watched stream is heard, on the canvas and in windows of their own, each with its volume. One that is taken off is not heard.

**Keyboard**

| Where | Key | What it does |
|---|---|---|
| Canvas, two streams or more | Tab | Enters at the picture the keyboard was on last, else the first |
| On a picture | Arrows | The nearest picture to that side; does not go round |
| | Home, End | The first and the last picture |
| | Enter, Space | Full screen, as the double click |
| | Tab | Into the bar of this picture, control by control; after the last one to the strip |
| | Shift+Tab | Out of the canvas |
| In a bar | as today | The arrows belong to the slider there |
| Canvas, one stream | as today | Tab goes straight to its bar |
| Strip | Tab | One stop. Enters at the first watched stream, else at the first tile |
| | Left, Right | The next button: "Watch", "Add", then the tile after it; does not go round |
| | Home, End | The first button of the first tile, the last button of the last |
| | Enter, Space | Presses the button that has the ring |
| | Menu key, Shift+F10 | The card of the owner |
| Anywhere | Escape | Whole screen: back to the window. Canvas: back to the tiles of the room, all streams of the canvas are left, as today |

So eight streams are nine stops of Tab at most (one picture, up to seven controls, the strip) and not fifty.

Where the keyboard goes when the thing under it goes:

| What went | The keyboard is on |
|---|---|
| Its picture, taken off or ended | the picture that has its place in the order now, else the last one |
| "Add" was pressed | "Stop watching" on the same tile |
| "Watch" was pressed | "Stop watching" on the same tile |
| "Stop watching" was pressed | "Watch" on the same tile; nothing watched any more: the tile of that stream in the room |

**Back and forward**: the place is the canvas with its streams. "Add" and "Stop watching" change that place and make no new one; "Watch" makes a
new one, so Back brings the four streams back that it replaced. A stream that ended is left out.

**Names for a screen reader**: the canvas is a group "Streams you watch". A picture is "Screen of ivan", "Camera of ivan", "Your screen", "Your camera". The controls of a
bar keep their names. The buttons of the strip name what they act on: "Watch only the screen of ivan", "Add the screen of ivan",
"Stop watching the screen of ivan", "Bring back the screen of ivan". A disabled "Add" adds its reason. They are buttons; the strip is no list of tabs any
more.

**Motion**

| What | Enter | Leave |
|---|---|---|
| Chip and bar, each cell by itself | `Enter::Fade`, 220 | `Exit::Linger`, 480 |
| A cell that comes | `Enter::Tile`: grows from 94 % and fades in, 220 | - |
| A cell that goes or ends | - | `Exit::Fade`, 140, at its old place, **under** the others |
| The cells that stay | stand in their new places at once | |
| The middle of a strip tile | `Enter::Fade` | `Exit::Fade` |

The cells that stay do not glide: it is the rule of the client for tiles, and eight live pictures that all change size for a
quarter of a second are restless. Resizing the window moves them with it, without an animation. With reduced motion cells come and go at once and fades take 140.

**A stream ends** by itself: its cell goes, the others take the room, no message. If it was the last one the tiles of the room come back; the next
stream does not start by itself.

**Resizing**: the rule runs on every size. The smallest window with both panels has a canvas of 412 by 364; eight 16:9 streams are 151 by 85 there,
each with chip and a bar of back, mute, own window and full screen.

**The strip scrolls** by itself to a tile whose stream came on the canvas, by the shortest way, unless the pointer is over the strip.

## Texts

| Key | English | |
|---|---|---|
| `room-watch`, `strip-watching`, `strip-own-window`, `stream-bring-back` | Watch, Watching, In its own window, Bring it back | exist |
| `stream-own-window`, `stream-own-window-hint` | the two lines for one stream | exist |
| `stream-line-freezes`, `reading-fps`, `reading-bitrate`, `reading-playout-delay`, `reading-frames-lost` | the short card | exist |
| `strip-add` | Add | new |
| `strip-stop` | Stop watching | new |
| `strip-full` | You watch { $count } streams. Stop one to add this. | new; `$count` is the bound |
| `stream-own-windows` | { $count } streams are in their own windows | new |
| `stream-own-windows-hint` | They stay on top of your other windows. | new |
| `stream-bring-all-back` | Bring them back | new |
| `control-canvas` | Streams you watch | new |
| `control-strip-watch-*` | Watch only the screen of { $member } / the camera of { $member } / your screen / your camera | new, four |
| `control-strip-add-*` | Add the screen of { $member } / ... | new, four |
| `control-strip-stop-*` | Stop watching the screen of { $member } / ... | new, four |
| `control-strip-return-*` | Bring back the screen of { $member } / ... | new, four |

`control-back-to-room` ("Back to the room") is right only for the last stream. With two or more the back button is called "Stop watching" (`strip-stop`).

## Commands

What each has to mean; the names are the implementer's.

| What the user does | Meaning |
|---|---|
| Watch; a tile of the room | Watch only this one: it replaces the streams of the canvas, not those in windows of their own. `WatchStream { owner, source }` as it is |
| Add | Add this stream to the end of the canvas. Refused at the bound |
| Stop watching, the back button | Leave this one stream |
| Escape on the canvas | Leave every stream of the canvas. `CloseStream` as it is |
| Full screen, double click | This stream on the whole screen; or none |
| Own window, Bring it back | This stream in, or out of, a window of its own |
| Bring them back | All of them |
| Volume, mute, diagnostics, camera, its corner | As today, with the stream they are for |

Only the view changes: what is under the pointer, the keyboard, how far the strip is scrolled, and the arrangement of the layout with its
`previous`.

## What the engine has to be asked

- Pictures: of the streams on the canvas and in windows of their own, and of the cameras that are drawn. At most 16, so
  `MAX_SHOWN_STREAMS` (2) grows to the 8 streams and their 8 cameras. `MAX_WATCHED_STREAMS` (16) is enough.
- On the whole screen: the picture of that stream and its camera, and those in windows of their own. The sound of all.
- Stills: as in `stream-strip.md`, of all picture streams of others, whichever are watched.

## Assets

Icons that `icon.rs` has: `Screen`, `Watching`, `PopOut`, `PopIn`, `Close`, `Back`, `Speaker`, `SpeakerOff`, `Speaking`, `Camera`, `CameraOff`,
`Fullscreen`, `CaretLeft`, `CaretRight`, `Plus`. No new one. The pictures and faces in the design are examples.

## Needs new lurq component

None is known to be missing. To check in lurq before building on it, none of it was tried here:

- a stop of the keyboard that takes no pointer, in a group with `one_stop(true)`, and arrows that go to the nearest one in two directions
  when the cells are not in a regular grid;
- a node that leaves (`Exit::Fade`) painted under its siblings and at its old place;
- "the pointer has to move first" after the layout changed: whether `on_mouse_enter` fires for a cell that came under a pointer at rest;
- a disabled button that keeps the focus and shows its tooltip on the focus too.

## What of `stream-strip.md` no longer holds

- "Whoever watches a stream ... switches with one press" and "Another stream on show": a press on a tile switches only while the canvas is empty; else the
  buttons decide.
- "Watch" as no button of its own: it is one as soon as "Add" stands beside it, and for the keyboard always.
- "On show: no hover, the usual pointer; a press does nothing": it is "Stop watching" now.
- "On show, in its own window" without a hover: it is "Bring it back" now.
- "Disabled does not exist": "Add" can be.
- Keyboard: one stop per tile, "Enter puts the focused stream on show", entering at the one on show.
- The tile as a tab for a screen reader, and its ring around the whole tile: the ring is on the button.
- "The stream on show ends: the tiles of the room come back": only with the last one.
- "A press on another tile shows that stream in the same window of its own": each window keeps its stream; "Watch" and "Add" go to the canvas.
- "No new command", and `MAX_SHOWN_STREAMS` stays 2.

Document 08 says the same in its paragraphs on the strip, a watched stream, the camera in the corner, Escape and the keys (section 6.7): they
change with the code.

All else there holds: what stands in the strip and in which order, sizes, the tiles of people, the arrows, the stills. Only the place of
the arrows changed (decided 2026-12-26, because the tiles have buttons now): 28 by 28 in the top corner of their side, so they never lie over a button.

## Decided in the design

- The product of the areas instead of their sum (see the layout rule).
- The bound of 8 counts the streams in windows of their own.
- "Watch" leaves the windows of their own alone.
- "Stop watching" and "Bring it back" appear with the pointer anywhere on the tile, but only the button acts.
- No name on a picture without the pointer: the owner asked for clean pictures, and the strip has the names.
- No camera in a cell under 480 by 210.

## Open questions

1. With three streams the first one is the large one. There is no way to make another one large but to take streams off and add them again. Is a way to change the
   order wanted (dragging a picture onto another)? Not drawn.
2. Escape leaves the whole canvas at once, as it leaves the one stream today; Back brings it back. Or should Escape do nothing with two streams or more?
3. The brief asked for the largest sum of areas. Is "every picture as large as can be" what is meant by "as compact as possible", or should one picture be allowed to be
   much larger than the others?
