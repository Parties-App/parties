# Spike 025: drawing the pages of plugins with lurq

**Date:** 2026-12-31  
**Question:** what does a page of a plugin cost the window's thread as `parties-ui` draws it now, and can lurq 0.90 do what the second half needs: scenes, motion, rings, rows that are moved, and texts that are read out
([21-plugins](../architecture/21-plugins.md), sections 5.2 and 5.7)?  
**Verdict:** confirmed on one PC, without a window — but for reading out: lurq 0.90 has no way to a screen reader. Everything else the second half needs is there, some of it with a detour that is described below.

## Setup

| Component | Version / build |
|---|---|
| Commit of Parties | `ea22f80e`, with the change that brings this report |
| Rust toolchain | 1.97.1; the measurements in the profile `release` |
| Key crates | lurq 0.90.0 with the features `canvas`, `image`, `markdown`, `router` |
| Operating system | Windows 11, build 26300 |
| Processor | AMD Ryzen 9 7950X 16-Core Processor |
| GPU, driver | not used by the measurements; the picture below was drawn by an NVIDIA GeForce RTX 5090, driver 32.0.16.1742 |
| Devices (kind, not name) | none |

The PC was in use, and other builds ran at times. Each program was held to 1.5 GiB and 60 s by a job object of Windows.

## What was done

**The cost of a page:** `examples/plugin_page_load.rs`, which is kept. It draws pages without a window (`pass_headless` and `resolve_quads`, so rebuilding, layout and what is to be drawn; not the graphics card, nor the pictures of letters).
A page of a "list" is rows as in a queue of music; a "deep" one has 2,000 nodes, 32 levels and 64 texts at the end of its branches, which change with each page; "Nothing" has all shares 0, "Huge" sizes of 16,384, "Looks" fades, shadows, gradients and round corners.
"Made" is what comparing and `PageBoard::show` take, which may be on any thread; "window" is the pass after it.

```text
cargo build --release -p parties-ui --example plugin_page_load
plugin_page_load list
plugin_page_load deep
plugin_page_load turns
plugin_page_load texts
plugin_page_load moving
plugin_page_load pictures
```

```text
list of 2,000 nodes, 3 change: first page: made 1.28 ms, window 50.32 ms
  300 pages: made median    0.61 longest    1.17
  300 pages: window median    0.86 longest    2.25
list of 2,000 nodes, 30 change: first page: made 1.31 ms, window 47.91 ms
  300 pages: made median    0.66 longest    1.11
  300 pages: window median    2.54 longest    3.44
list of 2,000 nodes, 249 change: first page: made 1.17 ms, window 48.35 ms
  300 pages: made median    0.84 longest    1.39
  300 pages: window median    8.62 longest   10.36
[most memory 59 MiB]
deep Content: first page: made 1.32 ms, window 37.13 ms
  10 pages: window median    6.42 longest    7.66
deep Shares: first page: made 1.16 ms, window 36.95 ms
  10 pages: window median    7.10 longest    8.43
deep Nothing: first page: made 1.55 ms, window 36.98 ms
  10 pages: window median   15.43 longest   16.43
deep Mixed: first page: made 1.27 ms, window 35.15 ms
  10 pages: window median    6.30 longest    7.15
deep Huge: first page: made 1.21 ms, window 34.26 ms
  10 pages: window median    5.48 longest   12.72
deep Looks: first page: made 1.21 ms, window 37.62 ms
  10 pages: window median    7.12 longest    8.22
[most memory 48 MiB]
deep, turns with a list: first page: made 1.23 ms, window 37.27 ms
  10 pages: made median    3.38 longest    3.93
  10 pages: window median   34.57 longest   39.78
[most memory 79 MiB]
256 KiB of texts: first page: made 0.26 ms, window 49.38 ms
  10 pages: window median   28.49 longest   30.75
1,999 clocks and bars: first 38.63 ms
  the frame after it: 37.57 ms
  599 frames: median    0.85 longest    4.32
64 pictures of 4,096 x 4,096, 1979307 bytes each
  given: median    0.00 longest    0.14
  40960000 bytes made in 5.6 s
  window meanwhile: median    0.10 longest    1.17
1,999 places of one picture: first 11.30 ms
  given: median    6.50 longest    6.50
  52920 bytes made, window meanwhile: median    0.33 longest   33.17
[most memory 164 MiB]
```

Two numbers were wrong at first. The clocks cost nothing because their timer never ran, which a test now holds. And 256 KiB of new texts cost 1.35 ms because they were those of the page before in another order, which lurq had laid out already.

**The trials for the second half:** a program beside the crate, not kept, on lurq alone. A place of 800 by 450 with a scene of 1,600 by 900 in it, scaled to a half; the same with 52, 200 and 1,999 things that move; ten rings; a list of forty rows that hear of being dragged.
Then the scene once in a window on a second monitor without the focus, for the picture.

```text
press at 525,185: 1
press at 492,185: 1
press at 558,208: 1
press at 525,157: 0
press at 525,214: 0
press at 1050,370: 0
bounds of card: 1000,300 100x140
half-way: [628.93134, 343.34982, 30.0, 40.0]
turned back: [628.93134, 343.34982, 30.0, 40.0]
125 ms later: [130.8211, 65.68232, 30.0, 40.0]
at rest: [8.182543, -2.4813519, 30.0, 40.0]
asks for frames: false
52 moving things: the change median 0.08 longest 0.13 ms; a frame median 0.03 longest 0.06 ms
200 moving things: the change median 0.45 longest 0.50 ms; a frame median 0.15 longest 0.20 ms
1999 moving things: the change median 6.69 longest 7.42 ms; a frame median 4.02 longest 4.49 ms
10 rings: median 0.30 longest 0.41 ms
10 conic: median 0.01 longest 0.03 ms
  start row 1 at 100,60
  move row 1 at 100,90
  move row 1 at 100,398
  end row 1 at 100,398
  start row 5 at 10,210
  end row 5 at 10,210
  button in a row
```

![A scene at half its size: texts of 26, 22 and 13 as lurq draws them of itself and below each "rasterized", a ring on a canvas, a conic gradient, cards turned by 12 degrees](assets/025/scene.png)

## Findings

1. **A subtree is scaled, turned and placed as a whole.** *Observed.* `.transform(..)` on a stack of 1,600 by 900 takes everything in it along, texts, gradients and canvases too, and transforms in it add up. **It turns and scales about the middle of the element,** so a scene that is to
   begin at a corner is moved back by half of what it lost:

   ```rust
   let back = Transform2D::translate(-(1.0 - s) * width / 2.0, -(1.0 - s) * height / 2.0);
   Stack::new().size(width, height).transform(back.then(&Transform2D::scale_uniform(s)))
   ```

2. **Presses find what they hit in the scaled and turned place.** *Observed:* a card turned by 90 degrees in a scene at half its size is pressed inside its drawn edges and not two pixels outside them, nor where it lies in the layout.
3. **`bounds()` says where something lies in the layout, not where it is drawn** (1000,300 for the card, drawn around 525,185). *Observed.* So what is placed beside something in a scene (a hint, a menu), and what scrolls there, has to put the scene's transform on it by itself. A share
   of a press area that is to be 44 pixels is 44 divided by the scale of the scene.
4. **A text has to be made larger in the scene for 11 pixels on the screen:** `max(size of the role, 11 / scale)`, which the scene knows when it is laid out. *Observed:* 22 at a half is drawn as 11. **`TextTransformMode::Bitmap`, the default, is the sharp one here;** `Rasterized` is blurred at a half
   and when it is turned (the picture). A text that is larger than its node is cut or ends in "…" as everywhere.
5. **Many things move at once by lurq's own animation.** *Observed:* with `.transition(Transition::transform().duration_ms(250))` a thing goes from where it is to its next transform. A page needs one render; the frames after it render and lay out nothing. 52 cards need 0.03 ms of the window's
   thread a frame, 1,999 things 4 ms. A new page half-way begins from where the thing is just then. At rest nothing asks for a frame. *Not measured:* the graphics card, and frames on a screen.
6. **An entrance is a transition too:** drawn once at where it comes from, and then at its place. *Observed* as the change from the first render to the second. The animations with keyframes are no way to it: their names are a `u16` for the whole window, and lurq keeps each, so a page with places of its own
   would fill them up (*read* in `src/animation/keyframes.rs`).
7. **A ring that empties is a `Canvas` with an arc,** drawn anew when its `key` changes: ten rings of 60 pixels take 0.3 ms each time, by the processor. *Observed.* A conic gradient costs nothing, but fills the disc: lurq has no mask and no gradient for a border, so it only does where something round lies on
   its middle, as the picture of a member does. The beats of clocks and bars (`moving.rs`) can wake either. What a canvas costs on the graphics card was not measured.
8. **Rows can be moved by the pointer.** *Observed:* `.on_drag_start/_move/_end` on a row, with `.drag_autoscroll(true)` in a scroll, are told of the pointer, also after the list was rendered anew in between, and at the edge the list scrolls on. **`on_drag_start` comes with the press and not with the first
   pixel,** so the client needs a distance of its own before it takes a press for a drag. A button in the row is still pressed. `lurq::ui::SortableList` does all of it with keys, but in its own look and with its own rows, which cannot be nodes of a page. Alt with the arrows is a handler for keys
   on a row that can have the focus; that was not tried here, but the client has such handlers (`components/control.rs`, `dragged()`).
9. **Texts cannot be read out.** *Read* in the source of lurq 0.90: there is no AccessKit, no UI Automation and no other way to a screen reader on Windows, macOS or Linux; roles and names are kept for the tree that tests and the MCP interface read, and only with the feature `mcp`.
   The smallest example is any at all: `Text::new("Frost raises").role("status")` in a window, and Narrator is told nothing (*assumed* from the source; a screen reader was not started). What is missing is, first, the tree of what is on show given to the system, and for `said` a call such as `ctx.announce("Frost raises")`
   (UI Automation has `UiaRaiseNotificationEvent` for it, macOS `NSAccessibilityAnnouncementRequested`). Until then `said` can only be held ready.
10. **What gives a button another identity** is that it lies in another parent. *Observed* and held by tests: a press, the pointer, the keyboard and the place of a scroll outlast any number of pages within one press as long as the key stays where it is.

## Measurements

| What | Value | How often measured, how to repeat |
|---|---|---|
| 2,000 nodes, a few changes, 30 times a second | 0.86 ms of the window's thread a page with 3 changes, 2.5 ms with 30: 3 and 8 % of its time | 300 pages each, `plugin_page_load list` |
| 2,000 nodes, all new | 34 to 50 ms, once | six kinds of pages and a list |
| The same each time | 35 ms a page, which `show` spreads to about a third of the window's time | 10 pages, `turns` |
| 256 KiB of new texts | 28 ms | 10 pages, `texts` |
| Decoding a picture of 4,096 by 4,096 | 87 ms on its own thread, and 1.2 ms at most of the window's meanwhile | 64 in a row, `pictures` |

What `PageBoard::show` reckons with is taken from these: 20 µs for a node that is new or moved, 40 µs for one that changed and 6 µs for each level it lies in, 110 µs for a kilobyte of text, all of it three times.

## Trial on a real machine

| Check | Result | Notes |
|---|---|---|
| A scaled and turned scene looks right | pass | One picture of a window, looked at |
| Two pages in the window, dark and light, wide and small | pass | `glass_shell --open page-music` and `page-poker`, looked at |
| Movement at the refresh rate | not checked | Only the work of the window's thread was measured |
| A finger, a phone, macOS, Linux | not checked | |
| A screen reader | not checked | |

Pictures: `docs/spikes/assets/025/scene.png`

## Issues observed

- A timer made with `ctx.create_timeout` does nothing until `.start()`, and says nothing about it.
- lurq draws a group with an opacity into a layer of its own. Thousands of them were not tried on a graphics card; the client draws 64 of a page at most.

## What this settles

- Section of the documents or open decision affected: 21, sections 5.2 and 5.7; the second half of P4 can be built as designed, without reading out.
- Does the result contradict a document? yes — section 5.2 says that a text can be `said`. The page can ask for it, and nobody will hear it with lurq 0.90. The document says so now.
- Next step: the owner decides whether reading out is asked of lurq. The scene, the rings and the rows do not wait for that.
