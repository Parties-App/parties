# Spike 025: drawing the pages of plugins with lurq

**Date:** 2026-12-31  
**Question:** what does a page of a plugin cost the window's thread as `parties-ui` draws it now, and can lurq 0.90 do what the second half needs: scenes, motion, rings, rows that are moved, and texts that are read out
([21-plugins](../architecture/21-plugins.md), sections 5.2 and 5.7)?  
**Verdict:** confirmed on one PC, without a window — but for reading out: lurq 0.90 has no way to a screen reader. Everything else the second half needs is there, some of it with a detour that is described below.

## Setup

| Component | Version / build |
|---|---|
| Commit of Parties | `ea22f80e`, with the change that brings this report; the costs of a page again on `954d9f7c`, with the change after its first review; many nodes that change (findings 11 and 12) on `aae6a3a6` and with the change that brought them, `e1de3dba`; pictures of the plugin (finding 13) on that and with the change after it; many different members (finding 14) on `8edae100` and with the change after it; members who change seats (finding 15) on that change, `f4a9dfe8`, and with the one after it; fields, sliders and switches (finding 17) on `2a07a562` with the change after it, and what they cost when they settle on `ee0fe2ab` with the change after that |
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
"Made" is what `PageBoard::show` takes, which may be on any thread; "window" is all the passes after it until nothing more is asked for. Then, "share", pages come by the clock, each 33 ms after the last, for four seconds, to boards that take their turns; what is said is how
much of that time the window worked. Each of these pages changes little and costs the window much.
"Kinds" does the same with 1,999 things of each of 23 kinds (`fixtures/plugin_pages/many.rs`; of the fields that are full 251, for a page has no room for more letters) that are another one each time in one of six ways: content, opacity, look, size, order, or nothing of the page before is there. Words behind it choose among them, and `SECONDS` is how long each is measured.
"Crowds" shows pages that stand still, with up to 1,999 members who each have another picture, a PNG of 256 by 256, and lie on each other so that all of them are drawn. It tells when the last picture came, how many were decoded, and how long the window worked until nothing happened for 4 seconds, or for 20 seconds. A number
behind it chooses one of its seven pages.
"Seats" shows 1,999 members who each have another picture, on nodes that have the numbers of seats, and with each page all of them sit one seat further on.

```text
cargo build --release -p parties-ui --example plugin_page_load
plugin_page_load list
plugin_page_load deep
plugin_page_load turns
plugin_page_load texts
plugin_page_load share
plugin_page_load kinds
plugin_page_load kinds Face Opacity 4
plugin_page_load crowds 4
plugin_page_load seats
plugin_page_load moving
plugin_page_load pictures
```

```text
list of 2,000 nodes, 3 change: first page: made 1.16 ms, window 48.48 ms
  300 pages: made median    0.60 longest    1.13
  300 pages: window median    1.21 longest    2.34
list of 2,000 nodes, 30 change: first page: made 1.33 ms, window 48.55 ms
  300 pages: made median    0.95 longest    1.43
  300 pages: window median    5.75 longest    7.97
list of 2,000 nodes, 249 change: first page: made 1.24 ms, window 50.81 ms
  300 pages: made median    1.09 longest    3.52
  300 pages: window median   17.34 longest   35.85
[most memory 62 MiB]
deep Content: first page: made 1.08 ms, window 43.00 ms
  10 pages: window median   15.13 longest   18.25
deep Shares: first page: made 1.22 ms, window 43.85 ms
  10 pages: window median   15.32 longest   17.90
deep Nothing: first page: made 1.26 ms, window 41.40 ms
  10 pages: window median   40.81 longest   42.33
deep Mixed: first page: made 1.34 ms, window 43.64 ms
  10 pages: window median   14.91 longest   18.38
deep Huge: first page: made 1.19 ms, window 42.06 ms
  10 pages: window median   11.23 longest   31.39
deep Looks: first page: made 1.10 ms, window 45.71 ms
  10 pages: window median   16.26 longest   17.47
[most memory 74 MiB]
deep, turns with a list: first page: made 1.07 ms, window 48.08 ms
  10 pages: made median    1.92 longest    2.08
  10 pages: window median   42.57 longest   48.77
[most memory 86 MiB]
256 KiB of texts: first page: made 0.34 ms, window 54.10 ms
  10 pages: window median   32.97 longest   34.40
one new before 1,999 texts: the window works  33 % of its time, longest 100.7 ms
another one before 1,999 symbols: the window works  32 % of its time, longest 83.3 ms
another width for 256 KiB of texts: the window works  30 % of its time, longest 31.0 ms
1,900 texts crowded out and back: the window works  27 % of its time, longest 84.2 ms
1,999 faces of one who speaks: the window works  21 % of its time, longest 15.1 ms
1 full pages, each new all the time: the window works  28 % of its time, longest 53.5 ms
2 full pages, each new all the time: the window works  30 % of its time, longest 56.0 ms
4 full pages, each new all the time: the window works  31 % of its time, longest 90.1 ms
[most memory 205 MiB]
1,999 clocks and bars: first 42.82 ms
  the frame after it: 4.06 ms
  599 frames: median    0.01 longest    4.04
64 pictures of 4,096 x 4,096, 1979307 bytes each
  given: median    0.00 longest    0.03
  40960000 bytes made in 5.4 s
  window meanwhile: median    0.14 longest    1.17
1,999 places of one picture: first 19.43 ms
  given: median    6.71 longest    6.71
  52920 bytes made, window meanwhile: median    7.73 longest   16.01
[most memory 173 MiB]
```

**Before the review** the client reckoned from what differs how long a page would take the window, and told whoever shows pages to wait three times as long. That held only for what it knew of. Measured by the reviewer in the same way: one new text before 1,999 took 86 ms a page and 258 % of the
window's time, had the pages come as often as they were let; another symbol before 1,999 took 155 %, another width for 256 KiB of texts 94 %, texts crowded out and back 106 %. Two pages in one window took 85 % and four 91 %, for each kept its own rest. 1,999 places of one member took 150 to 206 ms each time they
began or ended to speak. So nothing is reckoned any more: what a turn took is measured, and all pages share one rest.

**What the review cost the single page:** one with a few changes takes about twice as long as before (30 changes 2.5 ms then, 249 changes 8.6 ms, a deep page 6 to 7 ms). Each thing in a row or a column that does not stretch it lies in a box of its own now, needed or not, or it would lose the press and
the focus when something beside it changes; these boxes are laid out as well.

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

11. **What is drawn by itself is looked for in the whole window.** *Observed* with lurq's own profiler (`start_recording`, detailed) and *read* in its source. When a signal wakes a component, lurq renders it and then puts it in its place: `refresh_dirty_subtrees` in `src/app/runtime.rs` calls
    `replace_live_component_slot_everywhere` for each, which walks through all that is in the window, and does not end where it found it. So n nodes that changed cost n times all nodes of all pages. Of 1,999 members with another picture this phase, `ui_commit`, took 375 ms of a turn with one page, 714 ms with two and
    about 3 s with four; rendering took 156 ms and the layout 22 ms. Members were the worst because each had `ui::Picture` in it, which is a second component with nodes of its own: more to walk through, rendered anew each time for 66 µs, and with four pages more than the caches of the processor hold (*assumed*: the time
    grew faster than the number of nodes did). Texts have the same fault with less of it: 290 ms with four pages. **When what holds them is woken as well, they are rendered within it and put in their place once.**
    Each half of the change was taken away by itself, 5 seconds each, the longest turn of the members with one page and with four:

    | | 1 page | 4 pages |
    |---|---|---|
    | As it was | 589 ms | 7,581 ms |
    | More than 64 that changed are drawn as one | 247 ms | 304 ms |
    | Members without `ui::Picture` | 174 ms | 474 ms |
    | Both, as it is now | 43 ms | 50 ms |

    *For lurq:* it could note where each component lies, or look for all that were rendered in one pass in one walk. To show it: a window with 8,000 boxes, 2,000 of them components with a signal of their own; set all signals before one pass, and then the same with one signal of what holds them.
12. **A picture drawn from the decoded pixels is the same picture.** *Observed:* 32 members of eight sizes between 16 and 96, with and without a ring, a frame and half the opacity, were drawn by the graphics card in a window nobody saw, with `ui::Picture` and without. No pixel of the 900 by 400 differs, once the picture is cut by
    the round box around it as before. With round corners of its own 798 pixels at the edges did, by up to 48 of 255. The pictures were taken with the profiler's `screenshots`; the program is not kept.
13. **The window waited for the thread that decodes pictures of the plugin.** *Observed:* 1,999 that were another one or of another size each time took 0.3 to 0.4 s, 120 µs for each instead of 12. Each told by itself what it showed and how large, and that woke the thread, which went through all these wishes, and through the files, under the lock
    the next node needed. When that thread was made to wait 100 ms before it looked, the same pages took 41 to 88 ms. **The worst was not among the pages measured at first,** which had two pictures: with 576 different ones, as many as a package and an activity can have together, one turn took 2.5 s and the window worked 79 % of its time, for
    the thread also added up all files for each of them. Now the thread has the wishes for itself, and the window only leaves it what changed (`pictures/wishes.rs`); the thread holds what the window needs for as long as it takes to take the news, to look at one file, or to go once through the files. To wake it once
    after each turn would not have been enough: it also looks after each picture it made and each file that comes.
14. **A store that drops what was asked for longest ago is none for a page that shows more than fits.** *Observed* with the change of findings 11 and 12: the page noted that the picture of a member had come and drew it some turns later, and until then only lurq's store of decoded pictures had it, 128 MiB for the whole window. With more members
    than that holds, the picture was gone again by the time the member was drawn, and was asked for anew. So a page that stood still decoded about 1,100 pictures a second without an end, most places stayed empty, and every other picture of the window was pushed out of that store with them. Now the pages of a window keep the pictures
    themselves while they show them, 64 MiB at most, decode each once and put nothing into lurq's store. What finds no room is letters. *Read* in the source of lurq 0.90 (`src/images/decoded/cache.rs`): `state()` tells what is there without making it newer, and so what the pages take from there does not change what goes next.
15. **What a page shows has to be known as a whole before anything is let go of.** *Observed* with the change of finding 14: each node said for itself what it shows as it was drawn, and the picture that only the node before it had shown was let go of a moment before the next one asked for it. So members who only changed
    nodes went blank for 3 to 4 frames and were decoded anew, and a page on which 1,999 of them move one seat with every page decoded 23,888 in 7.5 s and had none of them at the end. Now the board says what all nodes of the page show as its turn begins, in one step: what is new has its place, then what is gone goes, then
    who waits has the room. Nothing has to be held for a node that is drawn some turns later, because none asks for anything. What was still being decoded when it was let go of and is shown again is waited for and not decoded twice. One thing more follows from it: who shows a picture that counts no more is drawn in
    the same turn, or its pixels would be held beside the 64 MiB for as long as it waits.
16. **The plugin's own pictures do not go blank when they change places, but a size can be made twice.** *Read:* a file and its pixels stay for as long as the page that is drawn or the newest one names it, which is known for the whole page; and no size of a picture goes before all sizes are there that are wished. What goes is a
    size that nothing wishes at the moment in which the thread looks, and that can be between two nodes of the same picture in two sizes. *Observed* with 250 pictures in two sizes each, in reverse order with each page, 29 pages, in release: in all 58,000 places looked at there was a picture, and in its own size; but in each of the
    29 some had been let go of and were made again after it.
17. **The controls of lurq can be given to a page, with four things to know.** *Read* in the source of lurq 0.90 and *observed* in the tests (`tests/plugin_page_fields.rs`, `plugin_page_sliders.rs`), without a window. `on_input` of a text input comes before the change is made and can keep it from being made, so a field can cut what is put into it, and a recovery
    phrase is known before it is there. A slider has places of one length only, so it is given a million and the page's are found beside it. It tells the end of a drag through `on_blur`, while the keyboard stays on it, and does the same when the keyboard leaves it in the middle of a drag; which of the two it is has to be asked of the element. A text
    that is set into a field and is the same as before leaves the caret where it is; with another one a caret at the end stays at the end, and any other at its place.
18. **Scenes are built. A picture of a flight costs by what moves, and by what stands beside it.** *Read* in the source of lurq 0.90: in a picture in which one transform is on its way it goes through every node of the window. *Observed* on 2027-01-01, in release and without a window: with 2,000 nodes a picture of a flight took the window 3.8 to 5.3 ms, with 256 of them moving, and
    24 ms with all 1,999. So there is a bound for what moves, 256 of a page and 512 of all, and another for what is there beside it: nothing sets off with more than 3,000 nodes that are seen together. Without the second, four pages of 1,999 took 56 to 62 % of the time, also when the pictures of a flight counted in the turns.
19. **With a curve that goes too far the toolkit makes no smaller thing of one that shrinks to nothing,** *reasoned, not tried:* a scale that goes below 0 is a mirror. So only the place and half of the turn go too far.
20. **The ring of a progress is a border of dashes,** and not the canvas that was tried before: one line for what is there and one for all of it. It needs no texture, and is laid out once and drawn at every size. *Seen* at seven shares and scales from a quarter to 1.75 in a scene twice as large. At 3.5 times its size its edges are a little soft.
21. **What a seeded model found that no test of one thing did** (`tests/plugin_page_scene_model.rs`): what was in flight set off anew when the window changed its size, for a length of the toolkit was made for the size of the screen; what faded to nothing could not be stopped. A scale of 0 gave buttons a least size without an end, which a page made to hurt found. 1,500 seeds of 60 steps passed then, once. A review found
    more, and the model was too kind for it: nothing in it lay in something else, nobody asked for a hint and the scene always lay in the same thing. With that in it, it found in nearly every seed that a hint stood where its button had been, and in some that the toolkit puts all at its end when what holds the scene
    becomes another kind of element. 2,000 seeds of 60 steps passed on 2027-01-02, once, and 500 of the model of several pages; 800 more after the changes of finding 22, with scrolls beside it that are compared with the same outside of a scene. Measured again on that day in turns with the program of before, three times each and with other work on the computer: what is counted for the layers made no difference that can be told from that between two runs.
22. **What is faded as one takes as much as it is large, and the number of them says nothing of that.** *Read* in the source of lurq 0.90: a layer is a texture of whole pixels of the window in steps of 64, four bytes a pixel, with the shadow and all that lies in it; one layer for each of them, though the client draws a thing in two boxes. *Counted* from the list of what is drawn at 3,840 by
    2,160 (`tests/plugin_page_layers.rs`), not tried on a graphics card: nine faded seats and 52 faded cards of a table with the small shadow take 94 MiB, and the client counts 102 for them. With the large shadow on all of them only 37 of the 61 are faded as one: the edge of the scene goes through the shadow of the others, or there is no room for them in 256 MiB. 64 things as large as the window would take 2 GiB. So there is a bound of 256 MiB for what one picture of the window needs, for all pages together, which is that window eight times.
    **That is not what the card holds.** *Read* in the same source: a texture nothing is drawn into goes only after 120 further pictures. A review played this from the list of what is drawn: 32 things that grow left 1.9 GiB behind, 20 that turn 2.2 GiB, and 14 pages in a row, each with things a little larger, 3 GiB, with no more than 255 MiB counted at any time. So what grows or turns
    is pale in its colours until it is there. **What is cut has another size wherever it is as well,** and a later review found what had been overlooked of that: a scroll or a round holder around the scene cuts it too. 50 things of 1,000 by 1,000 that came into a scroll left 1,512 MiB behind, and 200 were counted. And what stood half under an edge before left that picture behind beside its whole one:
    50 such things that went into view had 337 MiB. So what is cut has no picture, whether it stands or moves and whatever cuts it, and each there is is as large as all of the thing. Where a thing lies between two pixels it covers one more, which can be a step of 64 more: 56 things of 1,020 by 1,020 that went along had 490 MiB, counted with one size. So what has two such sizes is counted with both, also where it stands, and what nobody can say how small it is, for it has no fill and no line of its own, is as well. A window that got larger in each picture left 451 MiB with 16 things of 1,000 by 1,000 in it:
    while the size changes again and again nothing has one. `tests/plugin_page_layer_model.rs` plays all this at 3,840 by 2,160, things on their way into a scroll, into something round and into both in each other, with the person scrolling and with the window growing and shrinking meanwhile, and what the toolkit keeps stays within 256 MiB then.
    Pages that change still leave more behind for those 120 pictures, and so does a window that gets another size once. That is not counted, for what the toolkit takes for which layer it decides in each picture anew.
23. **How large a layer gets cannot be told from what is seen of it.** *Found* by random pages held against the list of what is drawn (`tests/plugin_page_layer_model.rs`, on 2027-01-02): 169 of 600 pages had a layer larger than it was counted. In something turned the toolkit cuts nothing by a round holder that has no fill and no line, nor by a switch or a field; such a holder has a fill now that nobody sees.
    Where several clips leave nothing of a thing, its layer reaches as far as the last of them all the same. So everything counts, cut or not, with the lines of a text that has no room, with paddings wider than their node, and with 2 pixels at each edge, reckoned before the scale. 15,000 such pages at two sizes of the window passed then, once.
24. **A thing drawn at less than a thousandth of its size is pressed where it is laid out.** *Read* in the same source: below that it finds no way back from a transform. A dealt card that waits at a scale of 0 took every press in the middle of a small scene. `tests/plugin_page_vanishing.rs` has that, and random buttons that come from nothing and go there.
25. **A line of text can keep the size of the letters it had,** when a window that changes its size gives it others again and again. *Observed* in 2 of 4,200 random walks: a row with sides of its content was as high or wide as with the letters of an earlier size of the window, also after the window changed once more, and as on a fresh page only when it was made anew. It is the toolkit, lurq 0.90, and not the client: the letters it was given were the right ones, and in a program of rows, columns and texts of the toolkit alone 2,475 of 230,854 walks ended so, tried once on 2027-01-02. The smallest is a column with a box and a text that takes a share of it. Nothing is done about it here.

## Measurements

| What | Value | How often measured, how to repeat |
|---|---|---|
| 2,000 nodes, a few changes, 30 times a second | 1.2 ms of the window's thread a page with 3 changes, 5.8 ms with 30: 4 and 17 % of its time | 300 pages each, `plugin_page_load list` |
| 2,000 nodes, all new | 41 to 51 ms, once | six kinds of pages and a list |
| The same each time | 43 ms a page | 10 pages, `turns` |
| Whatever changes, one page or four | 21 to 33 % of the window's time, 15 % for one who speaks; a single turn up to 91 ms. Before finding 11 up to 153 ms | the twelve of `share`, 4 seconds each, in the table below |
| The opacity, the fill or the ink of 1,999 nodes, or all buttons off | 27 to 31 %. While colours blended it was 52 to 60 % for the first three, for the frames of the blend were not counted | 4 seconds each, `share` |
| 1,999 members who have pictures, another member or opacity each time | 28 to 31 %, a single turn up to 59 ms. Before finding 11 35 to 84 % and up to 8 s | 20 seconds each, in the table below, `kinds Face` |
| 1,999 of any kind, in any way another one | at most 37 %, a single turn up to 0.15 s, and 0.23 s where every node is new (links of a word and a number; the next row has long ones). Before finding 13 up to 0.41 s with two pictures of the plugin, and 2.5 s with 576 | 4 to 8 seconds each, one page and four, `kinds` |
| 1,999 fields, sliders or switches, in any way another one | 26 to 34 %, a single turn up to 0.16 s, and up to 0.26 s where every node is new | 4 seconds each, one page and four, once; the table at the end of this section |
| 1,999 links of 95 letters with a fill, a border and a shadow, each new each time | 32 to 34 %, a single turn up to 214 ms with one page and 235 ms with four. Another run with a program of its own, while other builds ran, had 279 and 271 ms | 5 to 8 seconds each, three times, `kinds LongLink All` |
| 1,999 members with another picture each, 20 wide | All there after 2.2 s with one page and 17 s with four, which is how long it takes to draw 64 at a time in the turns there are | once, in the table below, `crowds` |
| 256 KiB of new texts | 33 ms | 10 pages, `texts` |
| A table of nine seats and 52 cards, all dealt anew with each page | 1.6 to 2.4 ms a page, 0.3 to 0.4 ms for each picture of the flight (0.9 at most); 3 % of the time with a page every 33 ms, 2 to 3 % every 264 ms. The first page 20 to 29 ms, once | 10 pages and 4 seconds each, `scenes`, several times |
| 200 things, each elsewhere with each page | 3.3 to 3.5 ms a page, 0.7 to 0.9 ms a picture; 4 to 5 % | the same |
| 1,999 things, each elsewhere with each page | 42 ms a page, 4 to 5 ms a picture with 256 of them on their way; 24 to 32 %, a single turn up to 57 ms; on each of four pages 28 to 32 % and 106 ms, and none of them moves. With no bound one page took 75 to 91 %, and a picture 24 ms | the same; without the bound once |
| Rings that run out | Ten 0 % of the time, 64 1 to 2 %, a single turn up to 2.7 ms. 64 of them with 64 clocks, 64 bars and 64 members who begin or end to speak every 33 ms: 7 %, a single turn up to 5.4 ms | 4 seconds each, `scenes`; the last once |
| Decoding a picture of 4,096 by 4,096 | 85 ms on its own thread, and 1.2 ms at most of the window's meanwhile | 64 in a row, `pictures` |

Members with pictures, 20 seconds each: the part of the window's time, the longest turn, and the most memory of the program.

| 1,999 members | Before | | | Now | | |
|---|---|---|---|---|---|---|
| Another member, 1 page | 37 % | 580 ms | 124 MiB | 30 % | 52 ms | 76 MiB |
| 2 pages | 51 % | 1,028 ms | 212 MiB | 31 % | 58 ms | 116 MiB |
| 4 pages | 84 % | 8,050 ms | 385 MiB | 29 % | 59 ms | 208 MiB |
| Another opacity, 1 page | 35 % | 542 ms | 123 MiB | 31 % | 47 ms | 80 MiB |
| 2 pages | 47 % | 872 ms | 212 MiB | 29 % | 50 ms | 117 MiB |
| 4 pages | 70 % | 2,053 ms | 391 MiB | 28 % | 53 ms | 210 MiB |

Pictures of the plugin before finding 13 and after, 8 seconds each (the 576 different ones before: 6), once:

| 1,999 of | Another one each time, 1 page | 4 pages | Another size, 1 page | 4 pages | Another opacity, 1 page | 4 pages |
|---|---|---|---|---|---|---|
| One of two pictures, before | 33 %, 318 ms | 31 %, 313 ms | 34 %, 297 ms | 33 %, 309 ms | 30 %, 100 ms | 29 %, 211 ms |
| now | 20 %, 42 ms | 24 %, 58 ms | 29 %, 49 ms | 29 %, 56 ms | 29 %, 51 ms | 29 %, 66 ms |
| Button with one of two, before | 35 %, 323 ms | 33 %, 324 ms | 31 %, 126 ms | 31 %, 241 ms | 31 %, 126 ms | 30 %, 227 ms |
| now | 26 %, 65 ms | 30 %, 96 ms | 30 %, 83 ms | 30 %, 78 ms | 30 %, 92 ms | 30 %, 86 ms |
| One of 576 pictures, before | 79 %, 2,474 ms | 67 %, 2,458 ms | not measured | not measured | not measured | not measured |
| now | 30 %, 45 ms | 28 %, 55 ms | 31 %, 44 ms | 29 %, 69 ms | not measured | 27 %, 51 ms |

Members with pictures did not change with it: three times each in turn, 50 to 53 ms before and 51 to 58 after with one page, 59 to 60 and 53 to 66 with four. One run of 8 seconds had a turn of 98 ms, which did not come again.

Pages that stand still and show members with another picture each, before finding 14 and now, each once in a program of its own: how many pictures were drawn in the end and when the last one came, how many were decoded, how long the window worked for it, its longest turn, and the most memory of the program.

| Members | | Pictures | Decoded | The window worked | Longest turn | Memory |
|---|---|---|---|---|---|---|
| 400, 96 wide, 1 page | before | 400 after 0.4 s | 400 | 0.02 s | 4 ms | 103 MiB |
| | now | 400 after 0.4 s | 400 | 0.03 s | 6 ms | 103 MiB |
| 999, each 20 and 30 wide, 1 page | before | 1,998 after 2.0 s | 1,998 | 0.25 s | 23 ms | 133 MiB |
| | now | 1,998 after 2.2 s | 1,998 | 0.32 s | 23 ms | 134 MiB |
| 1,999, 20 wide, 1 page | before | 1,999 after 1.9 s | 1,999 | 0.23 s | 25 ms | 183 MiB |
| | now | 1,999 after 2.2 s | 1,999 | 0.33 s | 26 ms | 184 MiB |
| The same on 4 pages | before | 7,996 after 17.0 s | 1,999 | 3.3 s | 45 ms | 294 MiB |
| | now | 7,996 after 17.4 s | 1,999 | 3.3 s | 69 ms | 299 MiB |
| 1,999, 96 wide, 1 page | before | 589, and no more after 0.6 s | 22,338 in 20 s, without an end | 2.3 s of 20 | 21 ms | 393 MiB |
| | now | 455 after 0.8 s, 1,544 are letters | 455 | 0.15 s | 60 ms | 244 MiB |
| 999, each 96 and 64 wide, 1 page | before | 1,998 after 4.1 s | 4,135 | 0.5 s | 21 ms | 327 MiB |
| | now | 630 after 0.9 s, 1,368 are letters | 630 | 0.16 s | 52 ms | 185 MiB |
| The same on 2 pages | before | 2,323, and no more after 5.7 s | 11,974 in 20 s, without an end | 3.4 s of 20 | 39 ms | 509 MiB |
| | now | 1,260 after 2.2 s, 2,736 are letters | 630 | 0.4 s | 51 ms | 228 MiB |

The pages that change did not change with it, 5 seconds each, once before and once now: members with pictures 47 and 43 ms with one page and 53 and 55 with four, the 576 pictures of the plugin 47 and 42, and 57 and 52, buttons with one of two with four pages 78 and 85.

Members on other seats with every page, before finding 15 and now, 12 seconds each and once, in programs of their own: how many pictures there were in the end, and how many were decoded for it.

| 1,999 members who move one seat with every page | | Pictures at the end | Decoded | Part of the time | Longest turn |
|---|---|---|---|---|---|
| 1 page | before | 386 | 47,531 | 30 % | 39 ms |
| | now | 1,999 | 1,999 | 30 % | 42 ms |
| 4 pages | before | 7,996 | 2,055 | 29 % | 70 ms |
| | now | 7,996 | 1,999 | 29 % | 69 ms |

The others did not change with it. The pages that stand still (the table above), again once each: the same numbers of pictures and of decoded ones, the last after 0.4, 2.1, 2.0, 16.5, 0.7, 0.9 and 2.0 s, and a longest turn of 4, 21, 22, 47, 55, 55 and 54 ms. Members who change, 12 seconds each, the longest turn before and now: another member 56 and 46 ms with one page, 66 and 57 with four; another size 51 and 58, 60 and 64; nothing of the page before 157 and 168 with one page, 171 and 197 with four. The last was measured three times more, in turn: 163 to 169 before, 164 to 167 now.

The twelve of `share`, 4 seconds each, once before and once after finding 11:

| Page | Before | | Now | |
|---|---|---|---|---|
| One new before 1,999 texts | 33 % | 92 ms | 33 % | 91 ms |
| Another one before 1,999 symbols | 31 % | 75 ms | 31 % | 74 ms |
| Another width for 256 KiB of texts | 32 % | 32 ms | 31 % | 31 ms |
| 1,900 texts crowded out and back | 27 % | 80 ms | 21 % | 26 ms |
| Opacity of 1,999 nodes | 28 % | 23 ms | 29 % | 24 ms |
| Off of 1,999 nodes | 30 % | 65 ms | 31 % | 47 ms |
| Fill of 1,999 nodes | 33 % | 153 ms | 30 % | 56 ms |
| Ink of 1,999 nodes | 31 % | 86 ms | 27 % | 23 ms |
| 1,999 faces of one who speaks | 16 % | 12 ms | 15 % | 10 ms |
| 1 full page, each new all the time | 28 % | 38 ms | 28 % | 36 ms |
| 2 full pages | 25 % | 42 ms | 24 % | 40 ms |
| 4 full pages | 29 % | 83 ms | 25 % | 46 ms |

The page that is crowded out and back was another one at each change before, and is now at some: with the shorter turns it would else have come back to what was drawn each time there was a turn, and nothing would have been measured.

The longest turn of each kind, in the worst of its ways but the one in which every node is new, which takes each of them 0.13 to 0.23 s now. Four seconds each, once, so a single number can be a tenth off or more. Before, the pages of another order only went to and fro between two orders. The 576 pictures were measured before finding 13 and not before 11, and only with another one each time:

| 1,999 of | 1 page before | 4 pages before | 1 page now | 4 pages now |
|---|---|---|---|---|
| Row, column, stack | 99 ms | 450 ms | 99 ms | 70 ms |
| Scroll | 140 ms | 475 ms | 82 ms | 91 ms |
| Text | 94 ms | 327 ms | 76 ms | 78 ms |
| One of two pictures of the plugin | 393 ms | 653 ms | 77 ms | 79 ms |
| One of 576 pictures of the plugin | 2,474 ms | 2,458 ms | 78 ms | 79 ms |
| Symbol | 118 ms | 418 ms | 82 ms | 74 ms |
| Member without a picture | 212 ms | 533 ms | 80 ms | 104 ms |
| Member with a picture | 556 ms | 2,845 ms | 83 ms | 82 ms |
| Button with words | 158 ms | 472 ms | 76 ms | 89 ms |
| Button with a symbol | 536 ms | 473 ms | 78 ms | 83 ms |
| Button with a picture of the plugin | 348 ms | 604 ms | 92 ms | 96 ms |
| Link | 222 ms | 520 ms | 102 ms | 149 ms |
| Bar | 146 ms | 447 ms | 72 ms | 81 ms |
| Clock | 148 ms | 324 ms | 68 ms | 70 ms |
| Divider | 114 ms | 344 ms | 66 ms | 74 ms |

Fields, sliders and switches, 4 seconds each, with the priority below normal. The longest turn in the worst of the ways in which the nodes stay (another content, opacity, look, size or order), then that in which every node is new each time, then the most of the window's time and of the program's memory in any of them:

| A page of | 1 page | 4 pages | All new, 1 page | All new, 4 pages | Time | Memory |
|---|---|---|---|---|---|---|
| 1,999 fields with a word and a number | 86 ms | 107 ms | 169 ms | 191 ms | 33 % | 278 MiB |
| 1,999 fields with 110 letters, a symbol and the cross | 162 ms | 160 ms | not measured | not measured | 33 % | 496 MiB |
| The same with 95 letters | 147 ms | 156 ms | 236 ms | 259 ms | 34 % | 518 MiB |
| 251 fields with 1,024 letters | 61 ms | 20 ms | 15 ms | 19 ms | 23 % | 105 MiB |
| 1,999 sliders | 78 ms | 89 ms | 171 ms | 183 ms | 33 % | 345 MiB |
| 1,999 switches | 93 ms | 118 ms | 195 ms | 214 ms | 34 % | 402 MiB |

With 110 letters in each, a page whose nodes are all new has more text than a page can have, so there are no numbers for it.

What a person left in the controls gives way to the page after a while (21, section 5.7). On a page of 1,999 each of them was turned over or moved, nobody answered, and the clock of the window was set past the moment. Without a window and in release, the passes in which that was drawn, twice each; beside it the same passes for a page on which all of them are others. In a
job with a limit of 1.5 GiB, of which 139 MiB were used. It was a program of its own and is not kept; that they are drawn as one is held by `many_of_them_settle_as_one` in `tests/plugin_page_settling.rs`:

| A page of | They settle | Another page |
|---|---|---|
| 1,999 switches | 89 and 97 ms, 1 thing drawn by itself | 110 and 108 ms |
| 1,999 sliders, 1,818 of them moved | 52 and 57 ms, 1 thing drawn by itself | 50 and 62 ms |

Pages that go on changing cost what they did: the longest turn of 1,999 switches with another content was 94 ms on one page and 119 on four, of sliders 60 and 66, of fields with 110 letters 158 and 154, once each. A key in a field of 1,024 letters took 5 to 7 µs with its search for a recovery phrase, and 20 to 25 µs where all the words are of the list; 8,100
letters of those that are pasted, 6 ms with the passes after it.

## Trial on a real machine

| Check | Result | Notes |
|---|---|---|
| A scaled and turned scene looks right | pass | One picture of a window, looked at |
| Two pages in the window, dark and light, wide and small | pass | `glass_shell --open page-music` and `page-poker`, looked at |
| Movement at the refresh rate | not checked | Only the work of the window's thread was measured |
| A field with words and its cross, a slider, switches on, off and turned off, and what is said of a recovery phrase | pass | Two pictures of a window, looked at, with keys and clicks the program made itself |
| The window goes on while the page of the poker opens | pass | See below the table |
| The writing of Chinese or Japanese with an input method of the system | not checked | Only what the toolkit makes of its events, in a test |
| A finger, a phone, macOS, Linux | not checked | |
| A screen reader | not checked | |

**Opening the page of the poker** was measured on 2027-01-02 in the client on a real server, both on one PC, in a window off every screen, with lurq's times of each picture (`timings`) and a second program that asked the thread of the window all the time whether it answers. In release, three times at 1440 by 900 and once at 1020 by 640:

| From the press | The first time | Opened again in the same run |
|---|---|---|
| The question is gone; it fades meanwhile | 228 to 234 ms | none is asked |
| The page is open: fetched, compiled, connected | 465 to 500 ms | 382 to 513 ms; its code is compiled again |
| The table is drawn | 526 to 546 ms | 444 to 572 ms |
| The longest work of the window's thread for one picture | 3.5 ms | 1.7 ms |
| The picture with the table: layout, its list, its letters; then the render thread | 2.3, 0.3 and 0.8 ms at most; 1.8 ms | 1.2, 0.3 and 0.1 ms at most; 1.6 ms |
| The thread of the window held for more than 8 ms | never | never |

A debug build, once, needed 789 and 638 ms, with 4.7 ms for the longest picture. With `LURQ_RENDER_THREAD=0`, where the window's thread draws too as it does on Linux, it was held for 15 ms at most. The window itself is another matter: for its first picture lurq makes the device of the graphics card and its shaders, 2.1 to 2.8 s in either build, and holds the window's thread for the first 2 s of that (`FIRST_FRAME_TIMEOUT`). What is pressed by a program in that time is seen only afterwards.

Pictures: `docs/spikes/assets/025/scene.png`

## Issues observed

- A timer made with `ctx.create_timeout` does nothing until `.start()`, and says nothing about it.
- lurq draws whatever has an opacity and more than one thing in it into a layer, a texture as large as that. For 1,999 buttons as large as the page, which were off, the list of what is drawn had 1,999 of them, 5,982 MiB at 1,108 by 708 (counted from the list, not tried on a graphics card). So the client lets no
  page have one: it fades the colours. `ui::Picture` draws more than one thing, so the picture of a member is drawn without it, and its opacity is on the pixels alone (finding 11 has the other reason).
- A text with `max_lines` that has all the room it wants still begins a line at each break in it, and one that does not wrap does too. The client takes the breaks out.
- A timer has the length it was made with, and making one costs a pass. The board has one for each power of two.

## What this settles

- Section of the documents or open decision affected: 21, sections 5.2 and 5.7; the second half of P4 can be built as designed, without reading out.
- Does the result contradict a document? yes — section 5.2 says that a text can be `said`. The page can ask for it, and nobody will hear it with lurq 0.90. The document says so now.
- Next step: the owner decides whether reading out is asked of lurq. The rows do not wait for that; the scene and the rings are built (findings 18 to 21).
