# Phone: the room and watching

Source: `design/parties-phone.mazok`, section "A · Tabs" — frames: A2 Room (`rp1io2`), A10 Watching, turned (`5eyfpn`),
and the controls of A12 Connection lost (`8su0lc`); section "D · Full pictures and voice states" — frames: D9 Going into a room
(`jht9sn`), D11 Nobody hears you (`ntw10m`); section "F · Stream volume, camera, own picture", page "Volume of a stream" — frames: F1 the
button (`azkpf2`), F2 open (`f6qjf6`), F3 filled and turned (`rloegy`), F26 filled upright (`d8ui39`), F27 the same, open (`8249z6`), F28 muted
(`wbm5up`), F29 muted and open (`xufddu`), F30 a stream without sound (`0p41h2`), F31 beside the small camera (`xuvml1`), F32 smallest phone
(`lwachc`), F33 the same, turned (`gzpdpp`), F34 the lowest stage (`bybjpp`). Sets: Stream, Person tile, Talk button, Controls, Icon button. The
page "Not chosen" of that section is not built. The frames of the volume show the controls with the button Camera: that one comes with the camera, not
with the volume. Page "The phone's camera" of the same section — frames: F10 before the start (`abm61p`), F11 on, while a screen is watched (`hgk446`),
F12 on, on another page (`167oy6`), F19 not allowed (`erqqgl`), F20 could not be opened (`wp9bgo`), F36 being opened (`typxk4`), F37 the back one
(`46tr1c`), F38 a phone with one camera (`s4qheg`), F39 the own tile (`wrdnhf`), F40 turned off on another page (`alebqb`), F41 a filled stream
(`s5joxy`), F42 the same turned, muted (`qq6sjf`), F43 the sheet on the smallest phone (`jzrb9k`), F44 the same turned (`4egsrb`), F45 the room on the
smallest phone (`khlkog`), F46 the room turned (`lsb4a5`), F47 it went off by itself (`78hvcu`). Sets: Camera sheet (`oaia2l`), Own camera tile
(`bkbah9`), Voice strip, camera on (`wpr042`), Sheet that says why (`vderlk`).

Brief: the page of the voice room the user is in: streams, people, the row of controls; a stream that fills the phone; and the phone's own camera.

Built on `phone-frame.md`: page, head, bottom, tokens, sizes of text, states of buttons, sheets, back, haptics and the
table of places hold here. "**Not drawn**" marks what this spec adds.

## Structure

```text
phone-room                  page; root of the tab Room while me.room, or the room the user is going into, is one of the party in front
+- phone-head               no back; title = the room's name; line = party and people: "Night Shift, 5 people"; action Members
+- ScrollVertical           flex 1
   +- Column                fill, padding 4 12 12 12, spacing 12
      +- phone-stage        the streams, section 1; absent without a stream
      +- phone-people       the tiles, section 2
phone-bottom                (of the frame) phone-voice-notice or phone-held, then phone-controls in the place of the strip, then the tabs
```

The people are laid out in the drawing under the stream, on the backdrop: there is no panel around them.

### 1. Streams

Shown is `voice_rooms[own].streams` of the sources Screen and Camera; Music has a tile of its own (section 2). Streams of the user
themselves, which another device of theirs may send, are neither on the stage nor among the stills: nobody watches their own.

**The stage** is one box, fill x (width x 9 / 16) (366 x 206 at 390), `RADIUS_BLOCK`, clipped, on `well`. In it:

| Part | Place | Look |
|---|---|---|
| picture | fill | not watched: `RoomStream.preview`, fills the box and is cut (`cover`). Watched: the live picture, whole (`contain`) |
| `phone-stream-owner` | left 8, bottom 8 | chip of height 28, padding 0 10, spacing 6, `overlay_chip` with `RADIUS_CHIP`: `Sharing` 16 (or `Camera` 16) `text`, the owner's name `Caption` `text`; one line, at most the box less 68, or less 120 beside `phone-stream-volume`; left out where less than 80 remains for it (section 5) |
| `phone-stream-fill` | right 8, bottom 8, 44 x 44 | `overlay_chip` with `RADIUS_CONTROL`, `Fullscreen` 20; only while the stream is watched |
| `phone-stream-volume` | right 60, bottom 8, 44 x 44 | section 5; only while the stream is watched and `StreamView::has_sound` |
| `phone-stream-watch` | centre, 44 high | `overlay_chip` with `RADIUS_CONTROL`, padding 0 16, `Play` 18 and "Watch" `Control`; only while it is not watched (**not drawn**) |
| `phone-stream-close` | right 8, top 8, 44 x 44 | `overlay_chip` with `RADIUS_CONTROL`, `Close` 20; only while it is watched (**not drawn**) |

The whole box is the press target of "Watch" while it is not watched. A stream is never watched without a tap: it costs
battery and mobile data.

**The number of watchers** of the drawing (a name and "3 watching") is shown only where `watching` is known. A party tells it to
the one who shares and to nobody else, so on the phone the chip has the name alone.

**Which stream is on the stage**: the watched one (`ShellModel::stream_of_phone()`, the first of the canvas); else the first screen, else the first camera, in the
order of `streams`. **Several streams** (**not drawn**): under the stage a row that scrolls sideways, height 76, spacing 8,
one still for each other screen, 120 x 68, `RADIUS_CONTROL`, with the chip of its owner (name `Micro`, height 20, 4 from
the corner). A tap watches that one, which takes the stage. Cameras are not in the row: each is on the tile of its person (section 2), so
that nothing is seen twice. One picture is live at a time: the window
knows several watched streams, the phone draws `stream_of_phone()`, and stills of the others are not renewed while one is watched.

**The camera of the one who shares**: when `camera` of the watched stream is some, it is an inset of 27 % of the width, 16 : 9,
`RADIUS_CONTROL`, in the corner the inset names. It is never lower than 44, so that a finger gets hold of it. It keeps 8 to the left and
the upper edge, 60 to the right and 44 to the lower one: `Close`, `Fullscreen` and the chip stay free in every corner. While the stream has
sound it keeps **60 to the lower edge**, in every corner, so that neither `phone-stream-volume` nor the open slider touches it (F31, F32); on the
lowest stage of 112 that leaves exactly its 44. It does not move when the slider opens or folds up. Upright it is only on
the stage. It can be dragged to another corner by a finger, as on the desktop. A long press on it hides it; the chip then has a button
`Camera` 44 x 44 beside it that brings it back. The same button stands beside the chip of a filled picture.

### 2. People

`phone-people`: three equal columns, spacing 12 both ways; the last row is not stretched. In a wide window the columns are
as many as fit at 112 or more.

**A tile**: 112 high, `RADIUS_BLOCK`, Column centred, spacing 8, on `control`:

- picture 56, round;
- a Row, spacing 4: name `Control` `text_body`, one line, and one sign of 16.

| `RoomActivity` | Sign | Tile |
|---|---|---|
| Speaking | `Speaking` `accent` | `block_lit`, name `text` |
| SharingScreen | `Sharing` `accent` | — |
| Muted | `MicOff` `text_muted` | — |
| Deafened | `SpeakerOff` `text_muted` | — |
| Listening | none | — |

The user's own tile comes first and says "You". The others keep the order of `members`: nobody's place changes because
they speak.

**Camera pictures.** A person whose camera is on has its still as the tile, unless the stage shows it, as its picture or as the inset on
the screen they share; then the tile has the round picture. The still fills the tile and
is cut, name and sign lie on it in a chip `overlay_chip`, height 24, 6 from the bottom left (**not drawn**). It is a
still, not a live picture (see "Several streams"). A tap watches the camera. A person without a still yet keeps the
round picture with `Camera` as the sign. The user's own tile shows their own camera live: section 6.

**Music** (**not drawn**): a Row over the people, fill x 56, `control`, `RADIUS_BLOCK`, padding 0 4 0 12, spacing 12: `Music`
20 `accent`, "{name}" `Label` with "Sharing music" `Caption` under it, and an icon button `Speaker` or `SpeakerOff` that mutes
it for the user. Music of the user themselves has no button: they do not hear it.

### 3. The controls

`phone-controls`: Row, fill x 60, spacing 8, in `phone-bottom`; every button flex 1. A **talk button**: 60 high, `control`,
`RADIUS_CONTROL`, Column centred, spacing 4, icon 20, label `Micro`.

| Button | Icon, label | On | Off |
|---|---|---|---|
| `phone-mic` | `Mic` / `MicOff`, "Mic" | `control_lit`, `accent` | `control_danger`, `danger_label` |
| `phone-sound` | `Headphones` / `SpeakerOff`, "Sound" | `control`, `text` | `control_danger`, `danger_label` |
| `phone-camera` | `Camera`, "Camera" | `control_lit`, `accent` | `control`, `text` |
| `phone-leave` | `Leave`, "Leave" | `control_danger`, `danger_label` | — |

A control that does nothing is not drawn, so:

- the button "Stream your screen" (48 high, over the controls in A2) is not built: the phone cannot send its screen;
- the button Camera is there **only where the platform can send a camera**: four buttons of a quarter each, Camera the third. Elsewhere three, Mic,
  Sound, Leave, of a third each. The platform is asked for it once at the start; it is not a condition on its name. Everything of section 6 hangs on
  the same answer. With four of them "Camera" is whole in every window with texts a quarter larger; with still larger ones it ends in an
  ellipsis where the row is narrow (640 x 360, 360 x 640).

**The line over the controls** (D9, D11). `phone-voice-notice`: Row, fill x 44, 8 over the controls, `panel_reading` with `RADIUS_CONTROL`, padding
0 14, spacing 10, its content in the middle: an icon of 18 and one line `Control` `text`, which ends in an ellipsis. It is no press target. One
stands at a time, the first that holds:

| When | Icon | Text | Border |
|---|---|---|---|
| `me.going_into`, for longer than 300 ms | a ring of 18 that turns, line 2, `accent` over `switch_track`: lurq's `Spinner`, decorative, sized by its `Indicator`. It turns with less motion too (lurq's own rule): standing still it would say nothing | `phone-going-in` "Going into General" | `divider` |
| `unheard`, and the user is not muted, deafened or held | `Warning` `idle` | `voice-unheard` "Nobody hears you yet" | `idle_line` |

The moderator's line (States) stays as it is and never meets the second one: who is held does not read it. Who is held and on the way in reads
"Going into …" first, and the moderator's line once they are in. In a low window the line stands over
the row of controls and tabs, as the moderator's does, 32 high.

### 4. A stream that fills the phone (A10)

`PhoneStream` replaces the whole frame while `model.stream_fullscreen()`. A Stack, fill, on black (`backdrop.base` is not
black: the new token `behind_video` 000000), under the system's bars too.

| Part | Place | Look |
|---|---|---|
| picture | fill | live, `contain`, centred: whole, never cut, never stretched |
| `phone-stream-owner` | left E, top T | 44 high, padding 0 14, spacing 8, `overlay_chip` with `RADIUS_CONTROL`; `Sharing` 18, name `Control` |
| `phone-stream-shrink` | right E, top T, 44 x 44 | `FullscreenExit` 20 |
| `phone-stream-volume` | right E + 52, top T, 44 x 44 | section 5; only while `StreamView::has_sound`. The owner's row ends 8 before it |
| `phone-stream-speaker` | left E, bottom B, 44 high | padding 0 14 0 8, spacing 8; picture 28, name `Control`, `Speaking` 16 `accent`; only while somebody speaks |
| `phone-stream-mic`, `-sound` | right E, bottom B, 44 x 44 each, spacing 8 | `Mic` `accent` / `MicOff` `danger_label`; `Headphones` `text` / `SpeakerOff` `danger_label` |
| `phone-stream-own-camera` | in the same row, before `phone-stream-mic`, 44 x 44 | `Camera` 20 `accent`; only while the user's own camera is on (F41, F42). A tap turns it off at once and the button goes; it is turned on in the room |

E is 12 more than the larger of the two safe areas at the sides, the same left and right. T is the larger of 16 and the
safe area's top plus 8. B is the larger of 24 and the safe area's bottom plus 8. For the drawn 844 x 390 with 72 at the
sides that is the drawn 84, 16 and 24.

While nobody hears the user, `phone-stream-speaker`'s place holds `voice-unheard` in the same chip: `Warning` 18 `idle`, the text `Control` `text`, padding
0 14 0 12, border `idle_line`. It does not leave with the other parts, and the speaker gives way to it (**not drawn**).

The speaker shown is the last one in `members` with `Speaking` other than the user; the name stays for 1 s after they
stop, so that it does not flicker.

The camera inset lies over the picture as on the stage, 22 % of the width and no lower than 44, and keeps clear of the parts: E to the
sides, T and B with the 44 of a part and 8 more to the upper and the lower edge. It stays there when the parts have gone.

### 5. The volume of a stream (F1 to F3, F26 to F34)

One part, `StreamVolume`, on the stage and on a filled picture. It is the volume of **the one stream on the stage** for this user alone: apart from
the owner's voice (`ToggleProfileCard`, "Volume for you") and from their music. It stands in the row of the stream, beside `Close`, `Fullscreen` and
`FullscreenExit`; what is about the user themselves (Mic, Sound) stands elsewhere, so that the speaker is not taken for the headphones.

**Closed**: `phone-stream-volume`, a button 44 x 44, `overlay_chip` with `RADIUS_CONTROL`, `Speaker` 20 `text`; muted `SpeakerOff` 20 `text`.

**Open**: `phone-stream-volume-open` takes its place, grown to the left; its right edge stays where the button's was. A Row, height 44, `overlay_chip` with
`RADIUS_CONTROL`, padding 0 14 0 0, children centred:

| Part | Size | Look |
|---|---|---|
| `phone-stream-mute` | 44 x 44 | `Speaker` 20 `text`; muted `SpeakerOff` 20 `text` |
| the slider `phone-stream-volume-slider` | flex 1, 44 high, margin 0 12 0 4 | `slides` of `phone/slider.rs`: track 4 `switch_track`, filled part `accent`, knob 22, 26 under a finger. 0 to `StreamView::VOLUME_MAX` (200): 100 % is the middle, 60 % is 0.3 of the way |
| `phone-stream-volume-value` | 40, more only where larger texts need it; right aligned | `common-percent`, `Control` `text`, figures of one width |

| Where | Width of the open part | At |
|---|---|---|
| stage | the stage less 68: 298 at 390, 268 at 360 | left 8, right 60, bottom 8 |
| filled | the smaller of 320 and the window less 2 E less 52: 314 at 390 x 844 (F27), 320 turned (F3, F33) | right E + 52, top T |

- **Narrower than 220** (a low window, whose stage can be 199 x 112): the value is left out and the slider's margin is 0 0 0 4 (F34, 131 wide). The
  slider then keeps 69. The value is still told by the slider itself (`called`, `a11y`).
- **The chip of the owner gives way**: while the slider is open on the stage, the chip and the button that brings the camera back are not drawn. On a
  filled picture the owner's row keeps what is left of the slider; with less than 96 left (upright, always) it is not drawn, and 52 more are asked
  for while the button that brings the camera back stands beside it. They come back as it folds up.
- **A stage too narrow for a name**: the chip on the stage is left out where less than 80 remains for it, which is its sign and two or three letters.
  On the lowest stage of 199 the closed button leaves it 79, so it has none, with the small camera or without; on the next ones it goes while the
  button that brings the camera back takes 52 more.

A stream without sound (`has_sound` false: a camera, a screen shared without its sound) has **none** of this: no button, not a dimmed one, unlike the
desktop's bar (F30). The chip then has its old width and the small camera its 44.

### 6. The phone's own camera (F10 to F12, F19, F20, F36 to F47)

Turning it **on** always leads through the sheet with the user's own picture; turning it **off** is one tap, wherever the lit button stands. Nothing is
sent before "Start camera".

**The sheet** (`phone-camera-sheet`), open while `camera_menu` is some. Detent Content, padding 24 16 S 16, spacing 16:

```text
sheet
+- Column, spacing 4
|  +- phone-camera-title     camera-title, HeadingLarge, text
|  +- phone-camera-room      camera-everyone-sees, Body, text_secondary, wraps
|  +- phone-camera-still     share-still, Caption, text_muted, wraps
+- phone-camera-preview      Stack, fill x P, behind_video, RADIUS_BLOCK, clipped
|  +- the picture            camera_preview_surface, fills the box and is cut (cover)
|  +- phone-camera-alone     left 8, bottom 8, height 28, padding 0 10, overlay_chip, RADIUS_CHIP: phone-camera-only-you, Caption, text
|  +- phone-camera-turn      right 8, bottom 8, 44 x 44, overlay_chip, RADIUS_CONTROL, CameraRotate 20 text; only with a front and a back camera
+- Column, spacing 8
   +- phone-camera-start     wide button accent, Camera, camera-start
   +- phone-camera-cancel    wide button plain, common-cancel
```

- **P** is what the sheet leaves (`Frame::sheet`), at most 380 and at least 160: 380 at 390 x 844, 334 at 360 x 640 (F43). Buttons and words never give
  way; below 160 the sheet scrolls.
- **In a low window** (F44) the sheet is a Row, spacing 16, padding 24 16 S 16, two halves: the preview on the left, as high as the right half; the words, a space that grows, and the
  buttons on the right. It is 244 high inside, more where the words need it (268 at 640 x 360 with 47 at the
  sides, where they take more lines), and fits.
- **One sheet for all of its states**: when the camera cannot be used, or is tried again, what is in the sheet changes in its place, and no second sheet comes.
  While it goes down it keeps its last picture.
- There is no list of cameras, no size and no frame rate: the phone takes those of its settings as they are.

**The user's own tile** while the camera is on (F11, F39): as the tile of a camera in section 2, with these differences:

| Part | Look |
|---|---|
| picture | live, not a still; fills the tile and is cut |
| chip at the bottom left | "You" and the sign of `RoomActivity`, by the table of section 2: `Speaking`, `MicOff`, `SpeakerOff`, and `Sharing` when another device of the user shares a screen into the room. No sign says that the camera is on: the picture does |
| `phone-tile-turn` | top right; drawn 36 x 36, 6 from both edges, `overlay_chip`, `RADIUS_CONTROL`, `CameraRotate` 20; the target around it is 44 x 44. Only with a front and a back camera |
| border | of `block_lit` while the user speaks, over the picture |
| no picture yet | the round picture, "You" and `Camera` `accent` as the sign |

The tile itself stays no press target. The own camera is never on the stage and never among the stills, also when nobody else shares anything.

**On the other pages** (F12): the voice strip changes while the camera is on.

| Part of the strip | With the camera on |
|---|---|
| picture | 44 x 44, `RADIUS_CONTROL`, the live picture, cut; border `accent`, 2 wide as the ring it stands for, while the user speaks. Until there is one, the round picture; padding of the strip 0 8. Not in a low window, as the round one |
| second line | `room-camera-on` "Camera is on" `accent`, in place of "In General". The lines about a lost connection, a join and "Nobody hears you yet" come before it |
| `phone-strip-camera` | 44 x 44, `control_lit`, `Camera` 20 `accent`, before `phone-strip-mic`. A tap turns the camera off at once |

With the camera off there is no such button (F40): the strip is the plain one again, and the camera is turned on in the room.

**Mirrored or not.** The front camera is mirrored wherever the user sees **themselves**: sheet, tile, strip. The back camera never is. What is sent is never
mirrored: the others read a text held into either camera. The still of the preview service follows what is sent.

## Tokens

All from `phone-frame.md`, and:

| Token | Value | Used for |
|---|---|---|
| `overlay_chip` | 0B0E13 at CC, border FFFFFF1F | everything over a picture (`color/over-video`); 44 high parts take `RADIUS_CONTROL` |
| `well` | 000000 at 59, border FFFFFF1A, radius 14 | the stage without a picture |
| `block_lit` | accent at 14 / 33 | the tile of who speaks (drawn with 26 / 66: use the token) |
| `behind_video` | 000000, **new** | behind a stream that fills the phone (`color/behind-video`) |

## States

| Element | Default | Pressed | Focused | Disabled |
|---|---|---|---|---|
| Talk button | table above | 72 % | `focus_ring` | 0.4, deaf |
| Tile, stage, still | as above | 72 % | ring | — |
| Button over a picture | `overlay_chip` | 72 % | ring | — |
| Slider of the volume | section 5 | knob 26 | ring around the whole of it (`ringed_apart`) | never: it is not drawn then |
| Turning the camera, in the sheet and on the tile | `overlay_chip`, `text` | 72 % | ring | 0.4 and deaf while it turns |
| "Start camera" | accent | 72 % | ring | 0.4 and deaf until the preview has had a picture for 400 ms: "Try again" may have stood there |

| The camera | What it shows |
|---|---|
| off | `phone-camera` in `control`; the own tile with the round picture |
| being opened (F36) | the sheet at once: the preview black with a `Spinner` of 28 and `video-preview-starting` `Control` `text` under it, spacing 12; no chip, no turning; "Start camera" 0.4; Cancel works. Should the system ask whether Parties may use the camera, it asks over this |
| the user's own picture (F10, F37, F38) | the sheet, whole |
| being turned | the last picture at 0.5 until the first one of the other camera, in the sheet, on the tile and on the strip; the button 0.4. In the room the others keep the last picture meanwhile |
| starting | the sheet goes; `phone-camera` is lit from the tap on "Start camera" (`me.streams.camera`); the tile takes the picture as soon as it has one, else "no picture yet" |
| on (F11) | section 6 |
| not allowed, and the system would not ask again, or the phone allows no camera (F19) | "Sheet that says why" in place of the sheet: `CameraOff` 28 `idle`, `phone-camera-refused`, `phone-camera-refused-hint`, "Open settings" accent, Cancel |
| could not be opened: held by another application, or any other failure (F20) | the same sheet: `phone-camera-failed`, `phone-camera-failed-hint`, "Try again" accent, Cancel |
| no camera any more, before the start | as F20 |
| gone while it was on, or ended by the party (F47) | the stream ends; a notice with the sentence of the existing error, which begins with `share-ended-camera`; button and tile as when off |
| refused by the party when it starts | the notice of the existing error (`failed-turn-on-camera`) |
| the connection is lost | the stream has ended, and the party coming back does not bring it (the rule of the engine); the button 0.4 and deaf until then. As long as it is lit it turns the camera off |
| on the way into a room | off: the button 0.4 and deaf, there is nobody to send it to yet. Still on in the room before: lit, and one tap turns it off, in the room as on the strip |

| The volume | What it shows |
|---|---|
| heard, closed (F1, F26) | `Speaker` |
| heard, open (F2, F3, F27) | filled part `accent`, value `text` |
| muted, closed (F28) | `SpeakerOff`; nothing else says it, no colour of danger: it is the user's own choice about one stream |
| muted, open (F29) | `SpeakerOff`; filled part and value `text_muted`; the knob stays where it was and can be moved: it says how loud the stream is once it is heard again. Moving it does not end the mute, as on the desktop |
| 0 % and not muted | `Speaker`, the knob at the left end |
| picture on its way, or a `problem` of the stream | the same as with a picture: the sound may be there before it |
| the volume of the phone itself | not shown and not changed; its keys turn everything at once |
| the user's own sound is off (`me.deafened`) | the same as heard: this part follows the stream alone |

**Held by a moderator**: `server_muted` puts Mic to its off look at 0.4 and deaf, `server_deafened` does it to Sound. A line
`voice-held-*` stands over the controls: `Caption` `text_secondary`, centred, 8 above them (**not drawn**).

| The page | What it shows |
|---|---|
| alone in the room | one tile, "You"; under it `phone-alone` `Body` `text_muted`, centred |
| 2 to 9 people | up to three rows |
| more | the page scrolls; over 60 tiles the grid is virtualized; the controls never move |
| no stream | no stage: the people start at the top |
| own microphone not allowed | the notice of the existing error; Mic is off |
| going into a room (D9) | the head with the room's name; the tiles of `members` as the party tells them, without the user's own; "Going into …" over the controls; section "Going into a room" |
| nobody hears the user (D11) | the page as it is; the line over the controls; Mic in its plain look, `control` and `text`, not lit: a lit microphone says "you are heard" |
| no room | No room yet, `phone-frame.md` |
| lost connection | Connection lost, `phone-frame.md`: the panel takes the place of the stage; tiles at 0.5 and deaf; Mic and Sound 0.4 and deaf, Leave works |

| The stage | What it shows |
|---|---|
| no still yet | `well`, `Sharing` 28 `text_faint` in the middle, "Watch" under it |
| watched, no picture yet | the last still at 0.5, and `phone-stream-starting` `Caption` in the middle |
| a `problem` of the stream | that sentence, `Detail` `text`, centred, at most 280 wide, on `overlay_panel`; the picture that was last there stays behind it |
| the stream ends | the stage goes by `Exit::Fade` and the people move up; a filled phone goes back to the room; a notice of the engine says it where there is one |

## Behaviour

**Watching.** Tap on a stage or a still: it is watched, in place. `Fullscreen`, or the phone turned sideways: it fills the phone.
`Close`, or back: it is not watched any more. The room keeps its tiles while a stream is watched, unlike the desktop,
where the stream takes their place: the state is the same, only the drawing differs.

**The sound of a stream** goes on when the user goes to another tab, and its pictures are not fetched then. That is the
existing rule of `wanted_stream` and follows from the table of places. It ends with `CloseStream`, with the stream, or with
the room.

**The volume** (section 5). A tap on the button only opens the slider; it never mutes. Where the
button was then stands the value, which takes no press, so a second tap in the same place changes nothing. A drag from anywhere on the track sets the
volume; it is heard at once. A tap alone sets nothing: the toolkit lets a finger take the knob from where it is, and only a mouse brings it under itself.

- **It folds up 3 s after the last touch** (`FULLSCREEN_BAR_LINGER`). A finger on the slider holds it for as long as it rests (`is_held`), and the 3 s
  begin when it is lifted or lost. A press on `phone-stream-mute` begins them anew. It never folds up under a finger, nor while the keyboard is in it.
- **It folds up at once** with a tap on the picture beside it (such a tap does nothing else, on the stage and on a filled picture), when the phone fills or shrinks the
  stream, when another stream comes onto the stage, when `has_sound` goes, and when the tab is left.
- **On a filled picture one clock runs, not two**: an open slider keeps all parts there (a new reason in `Stays`), and as it folds up the parts begin
  their own 3 s. While a finger holds it, neither a swipe down nor two fingers reach the picture under it.
- **Motion**: it grows out of the button to the left in `duration::BASE` and folds back in the same; the chip goes by `Exit::Fade` and comes by
  `Enter::Fade`. With less motion both are a fade in place. The button comes by `Enter::Fade` when the party tells that a stream has sound.
- **Keyboard**: Enter or Space on the button opens it, and the focus goes to the slider; the arrows move it as every slider here, Shift+Tab goes back to `phone-stream-mute`,
  Tab on to the next button. Escape, and the phone's way back, fold it up first and give the focus back to the button; the stream stays. One place
  decides both, `Navigation::back`.
- **Haptics**: `Haptic::Selection` as the slider comes to 100 %, as on both sliders of a member (`tick_unchanged` of `phone/slider.rs`).
- `Haptic::Selection` with a tap on `phone-stream-mute`, as on Mic, Sound and the mute of the music.
- **Names**: the button is `control-stream-volume` and says that it is not open (`expanded`), for it is not there while it is; the slider has the same name and its value; the speaker is a
  switch called `control-mute-stream`, on while muted.

**Whose volume it is.** The open part belongs to the stream on the stage, by its owner and its source: it is mounted under that key, so another stream
begins with it closed and with its own value. Nothing here may read "the" volume of the window without naming the stream where a name can be given:
`Command::SetStreamVolume`, `Command::SetStreamMuted` and `stream_volume_signal` take the name of a stream, because the desktop
watches several. The phone goes on showing one, `OwnRoom::on_stage`, and hands on that one's name.

**The camera** (section 6).

- **On**: a tap on `phone-camera` brings the sheet, and the camera opens. The first time it is the front one; later the one that was used last, by the
  existing setting. "Start camera" sends and closes the sheet. Cancel, a tap beside, a drag down and back close it, and **the camera is off again at
  once**: its light on the phone must not stay on.
- **The right to use it** is asked by the system at the first tap, not at the start of Parties. Refused just now: the sheet goes down without a word, the
  user has only then said no. At the next tap the system asks again if it still does; if not, F19 comes at once. "Open settings" opens the page of Parties
  in the phone's settings and closes the sheet. Coming back changes nothing by itself: the next tap tries.
- **Off**: a tap on the lit button, in the room, on the strip or over a filled picture. At once, without a question, without a notice.
- **Nothing is offered that would do nothing yet**: until what is sent has begun, there is no camera to turn to, and `phone-tile-turn` comes with it.
- **Turning** goes from front to back and back again, in the sheet and while it is on. A phone with several cameras at the back takes the first the system
  names. A camera that cannot be turned to keeps the one that runs; the notice is `failed-turn-camera`.
- **Watching goes on.** The camera and a watched stream have nothing to do with each other: the stage, a filled picture, its volume and its sound stay as
  they are when the camera comes on or goes off (F11, F41).
- **Another application comes to the front, or the phone is locked: the camera stops, the voice goes on.** The stream simply ends: the others see the round
  picture again. There is no paused state. When Parties is back in front, the notice `share-ended-camera` says it once and the button is off. The camera does
  not start again by itself: that is a tap, through the sheet. An open sheet closes the same way, without a notice. What only covers Parties for a moment
  (the drawer of notices, the question of the system about the camera, a call that is not taken) does not count: only Parties no longer being shown does.
- **It ends** with the room, with a change of room, with the connection, and when the photo for the own picture is taken (`phone-people-and-you.md`,
  section 11). It is not started in the next room.
- **Turning the phone** keeps the camera on. The picture stays upright for everybody; its shape may change from high to wide. The sheet changes to its low
  form and keeps its picture.
- **The screen stays on** while the camera is on, as while a stream is watched.
- **Pressed twice**: the sheet hears no press for the first 400 ms, as every sheet; "Start camera" is deaf after its first press,
  and for the first 400 ms of a picture, also of one that comes back. The lit button in the room turns the camera off, and for 400 ms after that it hears
  nothing, so that the second tap of two does not open the camera again. It looks as it does when off.
- **Over a filled picture** `phone-stream-own-camera` leaves with the other parts after 3 s. With it gone nothing says that the camera is on; the phone's own
  sign for a camera in use is there (both systems draw one; not tried here). When the camera goes off, the row closes up in `duration::BASE`.
- **Where Parties shows no sign of its own**: while the bars are not drawn (the keyboard is up in the chat, the viewer of a picture, a page of the whole
  window) the camera goes on and nothing of Parties says so. The system's own sign stands then (Android 12 and later, iOS 14 and later; read, not seen).
  That is enough (decided by the owner on 2026-12-27): Parties draws none of its own there.
- **Motion**: the picture on the tile comes by `Enter::Fade` and goes by `Exit::Fade`; so do the parts of the strip, whose words take the new width at once.
- **Focus**: in the sheet turning, "Start camera", Cancel; back to `phone-camera` after it. On the own tile `phone-tile-turn` stands where the tile would.
- **Names**: `phone-camera`, `phone-strip-camera` and `phone-stream-own-camera` are switches called `room-your-camera`, on while it is sent. Turning is called
  `phone-turn-camera`. The preview is a picture called `phone-camera-only-you`; the own picture on the tile belongs to the tile and has no name.

**A party that is lost** has nothing to watch: the stage is not drawn, "back" does not close it, and a stream that filled the phone goes
back to the room (`SetStreamFullscreen(None)`). It does not fill the phone again by itself when the party is back. Nor does "back" close a
stream whose owner has left the room, in the moment before the state lets go of it.

**Turning.** The window is told of it (`AppEvent::Rotated`, and its size). One rule: *when the window becomes wider than high
while the tab Room is shown and a stream is watched, the stream fills the phone; when it becomes higher than wide, it goes
back.* It is sent once on the change, never held:

- filled by the button while upright: it stays filled upright (the picture small in the middle, the parts at the edges) and
  still when the phone is turned; turning back upright ends it;
- shrunk by the button while sideways: the room is shown sideways, and is not filled again before the phone was turned
  upright and sideways once more;
- turned sideways without a watched stream: nothing is filled; the page is laid out low (`phone-frame.md`), with the stage
  at most 60 % of the width at the left and the people beside it;
- the system's lock of turning is respected by itself: the window is not told then, and the button is the way.

The change of size is the system's animation. The parts over the picture fade in (`Enter::Fade`) when it is over; nothing
else moves.

The state answers a little later than it is asked. A phone that is turned again before that goes by what was asked for last, so that it
ends as it is held.

**The page behind it** is kept while a stream fills the phone, not drawn: the room is where it was scrolled to when it is seen again. The
upright and the low page have a scroll of their own each.

**The parts over a filled picture** stand for 3 s (`FULLSCREEN_BAR_LINGER`), then leave by `Exit::Linger`. A tap on the picture
brings them, or sends them away. While a microphone is off, `phone-stream-mic` stays: nobody should talk to a room that does
not hear them. A press on a part starts the 3 s anew. They stay while the keyboard is in one of them, and the 3 s begin when it leaves; Tab
brings them where they are gone, and goes to the first.

**Two fingers** on a filled picture make it larger, 1 to 4 times, and move it; a double tap goes to 2 at that point and back
(lurq `ZoomScroll`). One finger moves a larger picture. A new stream or shrinking sets it to 1. (**Not drawn**: text on a
computer's screen cannot be read at this size otherwise.) Nothing is copied for it: `ZoomScroll` lays the picture out once and draws it
with a transform (lurq `components/zoom.rs`), and the picture on the graphics card is handed on as it is (`QuadContent::Video` in
`layout/layout_engine.rs`).

**A swipe down** on a filled picture at size 1 shrinks it. Back does the same.

**The screen stays on** while a stream is watched. The shell does that; the layout only says that one is watched.

**Mic and Sound** act at once; the look follows the state. Unmuting while the sound is off turns the sound on as well (the
existing rule). **Leave** asks nothing: the page becomes No room yet by `Enter::View`, and joining again is one tap.

**Going into a room** (D9). The tab Room opens at once with the head, the tiles that are known and the controls: nothing of the page waits for the
answer of the party.

- **Leave** is there from the first moment, with its look, its name and its place, and gives the join up (`GiveUpRoom`). It is not called "Stop":
  the word would change under the finger at the moment the join goes through.
- The line over the controls comes after 300 ms, so that a join that is quick shows nothing of itself.
- **Mic and Sound** work: who mutes now goes in muted. Mic is in its plain look until the user is in.
- No sign says that somebody speaks: the user hears nobody yet. The other signs stand as the party tells them. A tile leads to the sheet as always;
  a stream is a still without "Watch".
- **In**: the line goes by `Exit::Fade`, Mic lights up, the own tile comes by `Enter::Tile` at its first place, `Haptic::Light`.
- **Given up, or it failed**: No room yet by `Enter::View`; a failure also says why, by the notice of the existing error.
- **From one room into another**: the new room is shown from the tap on. Giving up leaves both: there is one voice room, and one Leave.
- **A room of another party**: the strip says it (`phone-frame.md`); this page is about the party in front.

Which room it is stands in `SelfState::going_into`, as a `RoomRef`, from the moment `JoinRoom` is sent until the engine answers. **Without it**, when the
room was taken out of the party meanwhile, the page is No room yet with the strip under it, whose Leave ends the join: nothing is lost but the name.

**Nobody hears you** (D11). The party has no microphone of the user, and for longer than a join takes (`RoomRef::unheard`). The line comes and goes by
itself: the engine goes on asking, and there is nothing to press. It is left out while the user is muted, deafened or held by a moderator, by the rule of
`SelfState::place`. Nobody else is told that the user speaks, so their own tile has no light then.

**Motion**: the line over the controls comes by `Enter::Fade` and goes by `Exit::Fade`, and the page over it takes its new height at once. A person or a stream comes by `Enter::Tile` and leaves by `Exit::Fade`; the light of a speaker is `glow`. Filling and
shrinking by the button is a fade of `duration::BASE`.

**Focus order**: Members, stage with its buttons (close, volume, fill), stills, tiles, controls, tabs. In a filled stream: shrink, volume, own camera, mic, sound. The
line over the controls takes no focus. When the join ends, the focus stays on the button it is on.

**What a screen reader is told** (names are set, nothing is heard yet: `phone-frame.md`): the line over the controls is a status, to be said once when it
comes: "Going into General", "Nobody hears you yet". Mic is a switch called `voice-mic`, on unless muted, also while nobody hears the user. Leave is
called `voice-leave`, also during a join.

**Sizes**: 360 x 640: stage 336 x 189, tiles 104 wide, one row of people is seen without scrolling. 390 x 844: as drawn.
430 x 932: stage 406 x 228. In a low window of 844 x 390 with 47 at the sides the controls are 114 wide each and the tabs
88, with 59 they are 110 and 85; at 640 x 360 with 47 they are 90 and 55, with nothing at the sides 96 and 75. With the button Camera there are four: 78
each at 360 x 640, 84 at 844 x 390 with 59 (F46), about 66 at 640 x 360 with 47, still enough for the word under each. The people give way first,
then the stage: in a low window it is as high as the page leaves it with the stills under it, and never lower than 112, which its two
buttons need over each other. The controls never.

## Commands

| What the user does | Sent |
|---|---|
| Watch a stream or a camera | `WatchStream(owner, source)` |
| Close the watched stream | `CloseStream` |
| Fill, shrink, turn | `SetStreamFullscreen(Some(stream))`, `SetStreamFullscreen(None)` |
| Open or fold up the volume | view only |
| Move the volume | `stream_volume_signal(stream)` and `SetStreamVolume(stream, percent)`, which `StageSound` alone writes and sends: each time it is open the slider has a value of its own, so that a finger left on it sets nothing later |
| The speaker beside the slider | `SetStreamMuted(stream, !muted)` |
| Hide, show, move the camera inset | `SetStreamCameraShown(stream, bool)`, `MoveStreamCamera(stream, corner)` |
| Tap a person's tile, long press on a camera's tile | `ToggleProfileCard(user)` |
| Tap one's own tile | nothing: it is no press target |
| Mute the music of somebody | `SetMusicMuted(user, bool)` |
| Mic, Sound, Leave | `ToggleMute`, `ToggleDeafen`, `GiveUpRoom`; the same three on the way into a room, where Leave ends the join |
| Camera, off | `ToggleStream(StreamSource::Camera)`: opens `camera_menu`, as on the desktop. On the phone the preview begins with it, by the rule of `SetCameraPreview`, which today knows only the page of the settings |
| Camera, on: in the room, on the strip, over a filled picture | `ToggleStream(StreamSource::Camera)`: stops it |
| Turn, in the sheet | `SelectCamera(id)` with the camera of the other side; the preview follows |
| Turn, while it is on | **new**: a command that turns the camera that runs, without ending the stream |
| Start camera, Cancel | `StartCamera`, `CloseCameraMenu`; both end the preview, the first by handing the camera on |
| Try again | `RefreshCameras`, and the preview once more |
| Open settings | **new**: asks the shell for the page of Parties in the phone's settings, then `CloseCameraMenu` |
| Members | view only |
| Parts over the picture, zoom | view only |

`SetStreamFullscreen(Some(stream))` also asks the shell for the whole screen (`LiveOptions::full_screen`); on a phone the shell
hides the system's bars for it, if it can.

**State shown**: `voice_rooms` (the one of `me.room`), `stream_of_phone()` (with `volume`, `muted`, `has_sound`), `stream_surface(owner, source)`, `me` (`muted`, `deafened`,
`server_*`, `going_into`, `room.unheard`), `music_heard(owner)`, `reconnecting`. For the camera: `me.streams.camera`, `camera_menu`, `camera_preview_surface`.

**The camera needs of the state and the platform** (new): that this phone can send a camera; front, back or unknown for each `CameraChoice` (unknown ones
are not turned between); which of them runs, for the mirror; why the preview failed, told apart: not allowed, not allowed and not asked again, held by
another application, gone while it ran; and the user's own live picture while it is sent, for tile and strip.

**Texts that exist**: `voice-mic`, `voice-sound`, `voice-leave`, `stream-camera`, `voice-held-mute`, `voice-held-deafen`,
`voice-held-both`, `voice-unheard`, `room-watch`, `room-sharing-music`, `home-people`, `control-fullscreen`, `control-leave-fullscreen`,
`control-show-camera`, `control-stream-camera`, `control-mute-music`, `control-members`, `common-close`,
`microphone-not-allowed`, and for the volume `control-stream-volume`, `control-mute-stream`, `common-percent`: it needs no new text. For the camera
`camera-title`, `camera-everyone-sees`, `share-still`, `camera-start`, `common-cancel`, `common-try-again`, `video-preview-starting`, `room-camera-on`,
`room-your-camera`, `share-ended-camera`, `failed-turn-on-camera`, `failed-turn-off-camera`.

**New texts** in `l10n/en/ui/phone.ftl`:

| Key | Text |
|---|---|
| `phone-you` | You (the user's own tile) |
| `phone-room-line` | { $party }, { $people } — `$people` is `home-people` |
| `phone-alone` | Nobody else is here yet. |
| `phone-stream-starting` | The picture is on its way. |
| `phone-camera-only-you` | Only you see this |
| `phone-turn-camera` | Turn the camera around |
| `phone-camera-refused` | Parties may not use the camera |
| `phone-camera-refused-hint` | Allow the camera in the settings of your phone. Until then everything else goes on as before. |
| `phone-open-settings` | Open settings |
| `phone-camera-failed` | The camera could not be opened |
| `phone-camera-failed-hint` | Another app may be using it. Close that app, then try again. |
| `failed-turn-camera` (`errors.ftl`) | Could not turn the camera around. |

`phone-going-in`, `phone-going-in-party` and `phone-going-in-room` are in `phone-frame.md`.

## Assets

Icons that exist: `Sharing`, `Camera`, `Music`, `Fullscreen`, `FullscreenExit`, `Close`, `Play`, `Mic`, `MicOff`, `Headphones`,
`Speaker`, `SpeakerOff`, `Speaking`, `Leave`, `Members`, `Warning`, `CameraOff`. **New**: `CameraRotate`, the Phosphor icon `camera-rotate`, for turning the
camera. No pictures: the ones in the drawing, faces too, are samples.

## Needs new lurq component

None. The volume is lurq's `Slider` as `phone/slider.rs` has it; `slides` takes the colour of its filled part as well, for a muted stream. `ZoomScroll`, `on_swipe` and `on_long_press` of lurq 0.85.0 are used and tried in headless tests: the picture that is drawn larger
is the one the window was given, with a transform. Not tried: the same with a picture of a real decoder on a phone. A turned phone is
noticed by the size of the window, so `AppEvent::Rotated` is not needed.

The mirrored own picture is `Transform2D::scale(-1.0, 1.0)` on the picture alone of lurq 0.88.0. Read in its source: a live picture follows the
transform, the renderer drops nothing that is turned over, and the clip with round corners around it stays where it is. The tests find it so among what is
painted; **not looked at** on a phone. It lies on the element of the picture and not on one around it: an animation (`Enter::Fade`) takes the place of the
transform of its element. What is sent is never turned over.

lurq has no call that turns the window by itself (`with_orientations` is set before it runs), so the button upright gives an
upright filled picture, as described.

## Open questions

1. **"Watch" as a tap of its own**: the drawing shows a live picture at once. This spec asks for a tap, as on the desktop, for
   the sake of battery and mobile data. Say if a room with one stream should show it by itself.
2. **The phone's own camera**: answered by the owner on 2026-12-26, a sheet with the own picture before, the own tile after (section 6). It turns between
   front and back in both.
3. **The volume of a stream** and its mute: answered by the owner on 2026-12-26, a button on the picture that opens a slider (section 5).
4. **Several live pictures at once** are named in step 7 of `docs/architecture/18-ios-client.md`; the window
   can watch several, the phone draws `stream_of_phone()`. Version one shows one live picture and stills.
5. **The room the user is going into**: answered by `SelfState::going_into`.
