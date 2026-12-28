# Reports

Source: design/reports.mazok — frames: see the table below.
Brief: a member reports a message or a person; whoever holds `ManageReports` reads the reports, acts on them and
settles them. Desktop window and phone. An addition to what is built: no new style.

| Frame | Node |
|---|---|
| Message menu / 1440 | `5o9oez` |
| Card of a member / 1020 | `24z802` |
| Report a message, just opened / 1440 | `xs2nui` |
| Report a person, ready to send / 1020 | `d1w0b8` |
| Report sent / 1020 | `pcw1zz` |
| Reports, one opened / 1440 | `vpk9xy` |
| Reports / 1020 | `xd4zdt` |
| Reports, one opened / 1020 | `i900el` |
| States of the dialog / 1440 | `422o5f` |
| States of an opened report / 1440 (also the menus of the party and of a member) | `xf8xun` |
| States of the page / 1440 | `8ru0lp` |
| Message sheet / 390 | `72vooa` |
| Member sheet / 390 | `3o502h` |
| Report sheet, just opened / 390 | `gw1q00` |
| Report sheet, refused / 390 (about a person) | `c7xwhy` |
| Report sent / 390 | `yyoxo6` |
| Report sheet / 320 | `vpxp1d` |
| Report sheet, the whole of it at 200 % text / 390 | `kk7b9u` |
| Party menu / 390 | `7bng6l` |
| Reports / 390 | `va17sq` |
| Reports / 320 | `qk00wr` |
| States of the list / 390 | `xvex49` |
| Reports, the old list loads anew / 390 | `4itaes` |
| Reports, the old list did not load again / 390 | `bctau3` |
| Reports, the whole of it at 200 % text / 390 | `78ue5c` |
| One report / 390 | `5mv27y` |
| One report, scrolled to the end / 390 | `v0lxbj` |
| Ban, the question / 390 | `biwzkn` |
| One report, settled / 390 | `gvxbzt` |
| One report, the whole of it with long texts / 320 | `dllkex` |
| One report, a person / 390 | `40vze6` |
| One report, the whole of it at 200 % text / 390 | `66d5wi` |

The chats, channel lists, tabs, the volume slider and the emoji of the sheets are drawn in outline, to show the place.
They are no design of those parts: the application stays as it is there.

## Structure

Sizes in px. "Role" is a `TextRole`; texts take size and weight only from it. What is said to be "as today" is the
component that exists, unchanged.

### 1. "Report" in the menus

| Where | Place | Who sees it |
|---|---|---|
| Menu of a message, desktop (`message_menu`, 224 wide, rows 34) | after "Pin", before the rule | see below |
| Sheet of a message, phone | after "Pin", before "Delete message"; row 52 with an arrow at its end | see below |
| Card of a member, desktop (`profile_card`, 310 wide) | beside "Mute for me", both 135 wide, gap 8 | not on one's own card |
| Menu of a member on the page Members, desktop | after "Server mute", before the rule | not on one's own row |
| Sheet of a member, phone | a group of its own under "Mute for me"; row 52 with an arrow | not on one's own sheet |

- "Report" on a message stands only on a message of somebody else that was sent and that a person wrote. Not on one's
  own, not on what the server wrote, not on one that is still on its way.
- A server that does not name the feature of reports: no "Report" anywhere, and nothing of sections 3 to 5.
- It is a plain row, not a red one. Sign: `Icon::Report`.
- The height of the menu of a message and of a member is counted by hand today: add 34.
- On the card the line takes no height more: the card already fills the smallest window with music on. "Muted for me"
  fits into its half as well.

### 2. Reporting

Desktop, the one dialog of the application (`dialog.rs`: centred, scrolls inside when the window is lower):

```text
Column 440, padding 24
  Text title — HeadingPage
  Row about, fill, margin-top 14, padding 10 12, radius block, gap 10    (only for a message)
    Avatar 32
    Column fill
      Text name — LabelStrong
      Text excerpt — Caption, text_muted, two lines at most, then an ellipsis
  Text "What is wrong with it?" — Control, text_secondary, margin 14 0 4 0
  Column reasons, fill, margin 0 -8
    4 x Row 36, padding 0 8, gap 10, radius chip, a radio button as in the settings (`.radio(current)`)
      radio_mark 16 (settings_voice.rs)
      Text — Body
  Row note head, space between, margin 10 0 6 0
    Text "Note, if you like" — Control, text_secondary
    Text "0 of 500" — Caption, text_muted
  TextInput multi-line, fill x 72, padding 9 12, radius control, scrolls inside — Body
  Text who sees it — Detail, text_secondary, margin-top 14
  Row refused, margin-top 12, gap 8                                       (only when refused)
    Icon::Warning 16, danger_icon
    Text — Detail, danger_label
  Row end, gap 8, margin-top 20
    Button plain 36 "Cancel"
    Button primary 36 "Send report"
```

Phone, a sheet as the others (radius 28, grabber, padding 8 16 30 16, scrolls inside when higher than the room):

```text
Column fill, gap 14
  Grabber 40 x 4
  Text title — HeadingLarge
  Row about, gap 12                                                       (only for a message)
    Avatar 40
    Column fill, gap 2: name — CaptionStrong; excerpt — Caption, text_muted; each two lines at most
  Column reasons, fill, padding 0 16, radius block, control fill and line, hairlines between
    4 x Row at least 48: Text — Label, fill; Icon::Check 20 accent on the one taken
  Column, gap 6
    Row: "Note, if you like" — Control; "0 of 500" — Caption
    TextInput multi-line, fill x 72 — Body (16)
  Text who sees it — Detail, text_secondary
  Row refused, gap 10: Icon::Warning 20; Text — Detail, danger_label
  Column, gap 10: Button accent 52 "Send report"; Button plain 52 "Cancel"
```

A message that is only a file shows the name of the file as the excerpt; several files show "3 files".

### 3. The way to the reports

Everything here is drawn only for whoever holds `ManageReports`. At 0 open reports there is no number and no dot.

| Where | What |
|---|---|
| Party settings, desktop, panel on the left | row "Reports" (36) between "Join codes" and "Bans", number at its end |
| Menu of the party, desktop (262 wide, rows 34) | row "Reports" between "Create a join code" and "Party settings", number at its end |
| More of the party, desktop (28 x 28) | dot 8 in `accent` at the top right |
| Sheet of the party, phone | a group of its own above the join code: row 52, sign, "Reports", number, arrow |
| More of the party, phone (44 x 44) | dot 9 in `accent` at the top right |

- The number is a chip: `chip_mine` fill and line, `accent_text`, radius round, Micro on the phone and CaptionStrong on
  the desktop. Above 99 it says "99+".
- The dot has a text for a screen reader (`party-more-reports`).
- Phone: More is drawn only when its sheet has a row. "Reports" counts as one (`has_rows` in `party_menu.rs`).

### 4. The page of the reports

Desktop, a page of the party settings (`PartySettingsPage::Reports`, slug `reports`), width as the other pages:

```text
Column fill, gap 12
  Page head as today: "Reports" and a line under it
  Row beside, gap 12, align start                  (window from 1360 wide: list and report side by side)
    Column fill, gap 12
      Card "Open": padding 24 16 16 16, radius panel, panel_reading
        Row head, padding 0 12 10 12: Text — HeadingPage; number — Caption, text_muted
        rows, gap 2
        "Load older" 32, centred                   (when there is more)
      Card "Settled": the same, and at the end of its head "Settled reports are removed after 30 days." — Caption
    Report panel 340                               (when one is opened, section 5)
```

One row, desktop: `Row` fill x 56, padding 0 12, gap 12, radius control.

```text
  Avatar 32
  Column fill, clips
    Row gap 8:  name — LabelStrong, gives way first;  reason — Detail, text_secondary
    Row gap 6:  Icon 14 (Chat for a message, Profile for a person);  excerpt — Caption, text_muted, one line, ellipsis
  Column hug, align end
    time — Caption, text_secondary
    "Reported by Sara" / "Dealt with by IceTroll" / "Nothing to do, says tuxick" — Caption, text_muted, 200 wide at most
```

Phone, a page of its own in the tab Parties, opened from the sheet of the party: head 60 ("Reports", the name of the
party under it, back), one panel that scrolls, the tabs below.

```text
Scroll fill, margin 4 12 8 12, padding 8 16, radius panel, panel fill
  Row 32: "Open" and the number — Control, text_muted
  rows
  Row 32, margin-top 8: "Settled, removed after 30 days" — Control, text_muted
  rows
  Button plain 52 "Load older"                     (under the part that has more)
```

One row, phone: `Row` fill x 80, gap 12.

```text
  Avatar 40
  Column fill, gap 2, clips
    Row: name — LabelStrong, fill, ellipsis;  time — Caption, text_muted
    reason — Detail, text_secondary, one line
    excerpt, or for a settled one what became of it — Caption, text_muted, one line, ellipsis
  Icon::Next 16, text_muted
```

- The excerpt of a report about a person is the note. Without a note that line stays away, and the words stand in the
  middle of the row.
- The time of a row is when the report was made, in open and in settled ones. The server lists both by it, newest first.
- Times are said as elsewhere in the application: in a row "18:52", "Yesterday 22:14", "24 Dec 2026"; in a report
  "Today 18:52", "Member since 12 Mar 2026", "IceTroll, Today 19:04". With large texts a row of
  yesterday says only "Yesterday"; see "Large texts on the phone", which goes before the frame `78ue5c` there.
- The two parts are two listings, and each loads its own pages of 25.

### 5. One report

Desktop: a panel of 340 beside the list, or, in a window narrower than 1360, a card above the list in two halves: on
the left what was reported (fill), on the right what to do (260), gap 24. Same parts, same order. Phone: a page of its
own behind the list, head "Report", in three panels with a gap of 12.

| Part | Desktop | Phone |
|---|---|---|
| Head | "Report" — HeadingPage, Close 28 | the head of the page |
| Person | Avatar 40, name — BodyStrong, standing — Caption | Avatar 48, name — Heading, standing — Caption |
| Facts | names 84 wide, Caption, text_muted; values Detail | names 88 wide, Detail, text_muted; values Detail |
| Note | under the facts, name and text | the last line of the facts |
| The message | block, radius block, padding 12; text Detail | block, padding 12 14; text Body |
| Files | Icon::File 14 and the name, one line each | Icon::File 16 and the name |
| About the message | "Go to message" and "Delete message" in one line (one under the other in the narrow card) | "Go to message" 52 in the first panel, "Delete message" the first row of the second |
| Moderation | "Kick" and "Ban", 36, in halves | rows 52 "Kick", "Ban" |
| Settle | a line, then "Nothing to do" plain and "Dealt with" primary in halves | a line, then "Dealt with" accent and "Nothing to do" plain, 52 |

- Facts: Reason, Reported by, When, Channel. "Channel" is absent when the report is about a person.
- Names break into a second line; they are not cut here.
- Desktop: the text of the message scrolls inside its block above 220 of height. Phone: it stands whole, the page
  scrolls.
- The text is the kept copy with its mentions as names (`mentions` of the report). Links in it are no links, and
  the files are names only: nothing of them is kept.

## Tokens

The same as the built client, theme Night. Names in the `.mazok` are those of the theme where there is one.

| Token | Value |
|---|---|
| base | 090B0F |
| text / text_body / text_secondary / text_muted | F4F4F6 / E6E6E9 / CDCDD0 / A8A8AD |
| accent / accent_text / on_accent | 8FDCFF / A9E4FF / 0A0A0C |
| danger_label / danger_icon | FF938D / FF7A73 |
| scrim | 05070A at 60 % |
| hairline | FFFFFF at 8 % |
| menu / menu_line | 1D222A / FFFFFF at 14 % |
| the ground of a sheet of the phone: `menu.opaque().fill_bottom` (in the `.mazok` `sheet`) | 191E26 |
| overlay_panel | 0B0E13 at 92 % |
| chip_mine fill / line | 8FDCFF at 12 % / 40 % |
| radius panel / menu / block / control / chip / sheet / round | 20 / 16 / 14 / 12 / 8 / 28 / 999 |
| motion quick | 120 ms, standard easing |

Panels, blocks, buttons, fields and rows take the glass of the theme, as the pages beside them do.

## States

### Elements

| Element | Hover | Pressed | Focused | Off |
|---|---|---|---|---|
| Menu row, page row, buttons, Close | as today | as today | as today | as today |
| Reason, desktop | row_hover | the same, 0.7 | focus ring | 0.45, deaf |
| Reason, phone | none | row_hover | none | 0.4, deaf |
| Note | field a little lighter | – | accent line of 1 | 0.45, deaf |
| Report row, desktop | row_hover | 0.7 | focus ring | – |
| Report row, desktop, opened | block_lit fill and line, lighter on hover | 0.7 | focus ring | – |
| Report row, phone | none | row_hover | none | – |

### The dialog and the sheet

| State | What changes |
|---|---|
| Just opened | no reason is taken, "Send report" is off |
| Ready | one reason is taken, "Send report" is on. The note is never needed |
| Note full | the count says "500 of 500", and more is not taken in |
| On its way | everything is off and dimmed, "Cancel" too. The text who sees it stays readable |
| Sent | the dialog closes, a notice says "Report sent." The same when the member had reported it before |
| Refused | the line stands over the buttons, everything can be changed again, nothing written is lost |
| About the owner of the party | the sentence says that they can see it too |

### The page

| State | Desktop | Phone |
|---|---|---|
| Loading | "Loading reports…" in one card, after 600 ms | the panel fills the page; after 600 ms the words in its middle, Body, text_muted |
| None at all | "No reports" and a line, in place of both cards | a panel as high as its words, padding 28 20 20 20, aligned left: title HeadingLarge, line Body, text_secondary |
| None open | card "Open" without a number, "Nothing is open." | the same under "Open", in a row of 48: Body, text_muted |
| None settled | the card "Settled" is absent | that part is absent |
| Failed, with nothing to show | "The reports did not load.", "Try again" | a panel, padding 16, gap 12, aligned left: the sentence HeadingLarge, text; "Try again" 52 |
| Old, loading anew | dimmed, takes nothing; see below | the same |
| Old, did not load again | the list stays, over it the sentence and "Try again"; see below | the same |
| More to load | "Load older" under the part; while it loads it is off | the same |
| Loading more failed | a notice, the button is on again | the same |
| The permission went | "You may not see this", as on the other pages | back to the party |

#### The old list while it loads anew

`4itaes`, and `8ru0lp` for the desktop. For whoever comes back from another tab or page, or after the connection was
lost: the page shows the list it had, and the client holds nothing of it any more until it has loaded.

| | Desktop | Phone |
|---|---|---|
| Dimmed from the start, 0.5 | what is in the cards "Open" and "Settled" | what is in the panel of the list |
| Not dimmed | the glass of the cards, the page head, an opened report | the glass of the panel, the head of the page |
| Taps and keys | nothing in the two cards takes them (`inert`), nor does "Load older" | the same for what is in the panel; it still scrolls: `inert` is on the content and not on the scroll |
| After 600 ms | "Loading reports…" at the right end of the head of "Open": Caption, text_secondary, not dimmed | the same words float over the list |

```text
Phone, over the scroll and not in it: 12 under the upper edge of the panel, centred
Row at least 36 high, padding 8 14, radius round, fill and line overlay_panel, takes no taps
  Text "Loading reports…" — Control, text_secondary
```

- 0.5 is what a page has under "Connection lost" (`UNDER` in `connection_lost.rs`). While that stands over the page, the
  page is dimmed once and not twice: the list itself stays at 1 until the connection is back.
- The opacity goes there and back in 120 ms (`follows_state`), so a list that comes at once hardly flickers. The words
  come and go with `Enter::Fade` and `Exit::Fade`. Nothing moves for them, and the place in the list stays.
- The words are `reports-loading`, a status for a screen reader (`Role::Status`). There is no ring and no button.
- An old page that said "No reports" is not dimmed: there is nothing to tap. After 600 ms it gives way to "Loading".
- If it does not load, the page says "Failed", as when it never had a list.
- **Not dimmed:** a list that loads again while the page is in front, because the number of open reports changed or "Try
  again" was tapped. The client still holds it, and it can be used.

That the list still scrolls under `inert` is tested in the simulated window (`phone_reports_loading.rs`), not on a device.

#### An old list that did not load again

`bctau3`, and `8ru0lp` for the desktop. The list stays and can be used.

```text
Phone, one scroll around both panels, gap 12; at the end of the page the last one ends 8 over the bars
  Panel, padding 16, gap 12: Text "The reports did not load." — Body, text_secondary; Button plain 52, Icon::Retry 20, "Try again"
  Panel of the list, padding 8 16, as high as its rows
Desktop, the page scrolls as it does today
  Card, padding 24, gap 12, aligned left: the same text — Body, text_secondary; Button plain, Icon::Retry 14, "Try again"
  Cards "Open" and "Settled"
```

- The first panel scrolls away with the list. Standing still, it would leave the list less than one row at 320 x 568 with
  large texts.
- It is an alert for a screen reader (`Role::Alert`). "Try again" is off, 0.4, while the list loads. Once it has loaded,
  the panel goes.
- **Phone, come back to while it loads anew:** the list is dimmed as above, but no words float over it. After 600 ms the
  sentence of the panel itself reads "Loading reports…", in the same role and colour, as a status (`Role::Status`). The
  panel is not dimmed and keeps its height, so the button and the list stay where they are; "Try again" is off.

### One report

| State | What changes |
|---|---|
| About a person | no channel, no message, nothing about a message |
| No note | the note is absent |
| The channel is not visible to the reader | Channel says "One you cannot see"; no "Go to message", no "Delete message" |
| The message was deleted | "The message was deleted." in place of both buttons; the kept text stays |
| The person left | "Not in this party any more"; no Kick and no Ban. The server refuses both for who is no member |
| Not allowed to moderate | what one may not do is absent, as on the card of a member; without both, "Moderation" is absent |
| Settling is on its way | all buttons are off |
| Settled | a strip with what became of it, by whom and when. Delete, Kick, Ban and the settling are absent; "Go to message" stays |
| Settled by somebody else meanwhile | the same strip, and a notice "IceTroll has already settled this report." |
| About the reader (only the owner of the party sees one) | no Kick and no Ban; the line over the settling says only "When you are done, settle the report." |

## Behaviour

### Reporting

- The dialog opens with the focus on the first reason. Up and Down move and take; Tab goes to the note, to "Cancel" and
  to "Send report". Enter in the note makes a new line. Escape and "Cancel" close it without a question.
- Phone: the sheet of the message or of the member gives way to the sheet of the report (one sheet at a time). A second
  tap within 400 ms of its coming does nothing, as today. The keyboard moves the sheet up as on the other sheets, and
  the field stays in view, with "Send report" where there is room for both. Taking a reason leaves the keyboard up, so
  that nothing moves under the finger.
- A message that was deleted while the dialog is open: the server says so on sending, the line says "This message is
  not there any more.", and "Send report" goes off.
- Connection lost while it is open: "Send report" is off until the connection is back. What was written stays.

### The reports

- The page loads both parts when it opens. When the number of open reports changes while it is open, it loads again; the
  opened report stays open and the place in the list stays. Nothing polls.
- A click on a row opens it; a click on the opened row, Close and Escape close it. Up and Down move in the list, Enter
  opens. Closing gives the focus back to the row.
- In a narrow window the page scrolls to the top when a report opens, because the card is above the list.
- "Go to message" leaves the page, shows the channel and the message in it, marked as after a search. Phone: it goes to
  the tab Chat. If the message has gone meanwhile, the notice `failed-go-to-message` comes and the page stays.
- "Delete message", "Kick" and "Ban" ask first, with the questions and the texts of today. They do not settle the
  report. After the deed the report stays open on the screen, with what changed.
- Settling asks nothing. It cannot be taken back. The report stays on the screen with the strip, and its row moves to
  "Settled".
- **Settled by somebody else:** the server answers a conflict and does not say who it was. The client reads the report
  again (`ListReports`, settled, `before_id` = its id + 1, `limit` 1) and names them. If that fails, the notice says
  "This report was settled already." Both notices are `ToastKind::Done`, with the check and not the warning: nothing
  failed, the report is settled.
- A report that the reader may no longer see, or that is gone after its 30 days, closes with the notice `error-gone`.
- Motion: none new. Dialog, sheet, page and notice come and go as today; hover and press take 120 ms. With reduced
  motion as today.

### Sizes

- Window: 1020 x 640 and up. The dialog is about 540 high and fits at 640, where there is room for 556. With the refusal
  it is about 570, and more with long names: it scrolls there.
- Phone: from 320 wide. At 320 x 568 the sheet scrolls and its buttons lie below the edge (`vpxp1d` shows the top).
- Phone: everything that is tapped is at least 44 high.
- The note, at every size of text: the line with the caret is always in view.

### Large texts on the phone

The sheet and both pages follow the text size of the system; the desktop does not. Drawn at 200 %: `kk7b9u`, `78ue5c`,
`66d5wi`. "Scale" is how many times as large the texts are. Pictures and signs keep their size.

From a scale of 1.4 (`has_large_texts`) two texts no longer stand beside each other:

| Part | From 1.4 | At 200 % |
|---|---|---|
| Row of the list | name, time, reason and excerpt under each other, gap 2, one line each; the time still Caption, text_muted. Height 74 x scale + 24 | 172 |
| Time in a row | of yesterday only "Yesterday" (`day-yesterday`), at every width; "18:52" and "24 Dec 2026" stay. Fills its line; too long, it ends in "…" | |
| Title "Settled, removed after 30 days" | room for two lines: height 40 x scale + 12, and 8 over it | 92 and 8 |
| Facts of a report | the name over the value, no gap between them, 8 between two facts | |
| Head of the note | the count under "Note, if you like", aligned left | |
| Field for the note | three whole lines: 18 + 66 x scale | 150 |

At every scale:

| Part | Rule | At 200 % |
|---|---|---|
| Row of the list, below 1.4 | as at 1, height 80 x scale | |
| Field for the note, below 1.4 | height 72 x scale | |
| "Open" and its number | height 32 x scale | 64 |
| Wide buttons, "Load older" too | at least 52; 24 and their words, which may take a second line | 68 |
| Reasons; "Delete message", "Kick", "Ban" | at least 48 and 52; 16 and their words, a reason may take a second line | 60 |
| Excerpt and name on the sheet | still two lines at most | |

The heads of the pages, the voice strip and the tabs cut their second line at this size on every page of the phone. That
is known and not part of this work; the frames leave them out.

## Commands

The names are proposals, except where a command exists. The requests are those of the protocol.

| Action | Command |
|---|---|
| "Report" on a message | `AskReport(ReportSubject::Message(id))`, new; opens the dialog, view only |
| "Report" on a person | `AskReport(ReportSubject::Member(id))`, new; view only |
| Take a reason, write the note | view only, in the state of the dialog |
| "Send report" | `SendReport { subject, reason, note }`, new; request `SubmitReport` |
| "Cancel", Escape | the one that closes a dialog today |
| "Reports" in the party settings and in the menu | `ShowPartySettings(PartySettingsPage::Reports)`; on the phone the page of the tab; loads `ListReports` |
| Open and close a report | `Admin(ShowReport(Option<ReportId>))`, new; view only |
| "Load older" | `Admin(LoadOlderReports { settled })`, new |
| "Try again" | `Admin(LoadReports)`, new |
| "Go to message" | `GoToReported(ReportId)`, new: channel and message are those of the report |
| "Delete message" | `Admin(AskDeleteReported(ReportId))`, new; after the question the request to delete a message |
| "Kick", "Ban" | `Admin(KickMember(id))`, `Admin(BanMember(id))`; they ask first today |
| "Dealt with", "Nothing to do" | `Admin(SettleReport { report, outcome })`, new; request `SettleReport` with `DEALT_WITH` or `DISMISSED` |

**Why two new commands for the message:** `JumpToMessage` and `AskDeleteMessage` know only the messages that are loaded
in the channel on the screen. A report is mostly about another one.

### What the phone lacks today

| Needed for a report | Today | To do |
|---|---|---|
| Delete the message of somebody else | works from the sheet of a message, in the open chat only | from a report, through the new command |
| Kick | works from the sheet of a member | the same question from the report |
| **Ban** | **nowhere on the phone.** The command and the permission are in the model, the row is not drawn | row "Ban" on the sheet of a member and in the report. Without it a reviewer on an iPhone cannot do what the text for the store promises |
| Lift a ban | nowhere on the phone, nor the list of bans | not drawn: it stays with the desktop, see the open questions |
| The audit log, giving somebody `ManageReports` | desktop only | not needed for this |

## Texts

English, for `l10n/en/ui`. The keys in the last paragraph exist and are used as they are.

### `chat.ftl`, `party.ftl`, `admin.ftl`

| Key | Text |
|---|---|
| `message-menu-report` | Report |
| `member-report` | Report |
| `member-menu-report` (`admin.ftl`) | Report |
| `party-menu-reports` | Reports |
| `party-more-reports` | { $count -> [one] One open report *[other] { $count } open reports } |

### `reports.ftl`, a new file

| Key | Text |
|---|---|
| `report-message-title` | Report this message |
| `report-person-title` | Report { $name } |
| `report-why-message` | What is wrong with it? |
| `report-why-person` | What is wrong? |
| `report-reason-spam` | Spam |
| `report-reason-insults` | Insults or threats |
| `report-reason-explicit` | Sexual or violent content |
| `report-reason-other` | Something else |
| `report-files` | { $count -> [one] One file *[other] { $count } files } |
| `report-note` | Note, if you like |
| `report-note-hint` | Anything that helps to understand it |
| `report-note-count` | { $count } of { $most } |
| `report-who-sees` | The administrators of { $party } see this report with your name. { $name } is not told. |
| `report-who-sees-owner` | The administrators of { $party } see this report with your name. { $name } owns this party and can see it too. |
| `report-send` | Send report |
| `report-sent` | Report sent. |
| `report-refused-many` | There are too many reports right now. Try again later. |
| `report-refused-gone` | This message is not there any more. |
| `report-refused-person-gone` | { $name } is not in this party any more. |
| `reports-title` | Reports |
| `reports-summary` | What members reported, and what was done about it. |
| `reports-open` | Open |
| `reports-settled` | Settled |
| `reports-kept` | Settled reports are removed after 30 days. |
| `reports-settled-phone` | Settled, removed after 30 days |
| `reports-loading` | Loading reports… |
| `reports-none` | No reports |
| `reports-none-hint` | When a member reports a message or a person, it appears here. |
| `reports-none-open` | Nothing is open. |
| `reports-failed` | The reports did not load. |
| `reports-about-message` (for a screen reader) | A message |
| `reports-about-person` (for a screen reader) | A person |
| `reports-reported-by` | Reported by { $name } |
| `reports-dealt-with-by` | Dealt with by { $name } |
| `reports-dismissed-by` | Nothing to do, says { $name } |
| `report-one` | Report |
| `report-member-since` | Member since { $date } |
| `report-not-member` | Not in this party any more |
| `report-fact-reason` | Reason |
| `report-fact-by` | Reported by |
| `report-fact-when` | When |
| `report-fact-channel` | Channel |
| `report-fact-note` | Note |
| `report-channel-hidden` | One you cannot see |
| `report-message-then` | The message when it was reported |
| `report-go` | Go to message |
| `report-message-deleted` | The message was deleted. |
| `report-settle-hint` | When you are done, settle the report. { $name } is not told. |
| `report-settle-hint-own` | When you are done, settle the report. |
| `report-dealt-with` | Dealt with |
| `report-dismissed` | Nothing to do |
| `report-settled-by` | { $name }, { $when } |
| `report-already-settled` | { $name } has already settled this report. |
| `report-already-settled-unnamed` | This report was settled already. |

The phone has no line over the reasons. There `report-why-message` and `report-why-person` name the group for a screen
reader.

### `permissions.ftl`, `admin.ftl`, `errors.ftl`

| Key | Text |
|---|---|
| `permission-manage-reports` | Manage reports |
| `permission-manage-reports-hint` | Read what members report, and settle it |
| `audit-report-dealt-with` | settled a report as dealt with |
| `audit-report-dismissed` | settled a report: nothing to do |
| `failed-send-report` | Could not send the report. |
| `failed-load-reports` | Could not load the reports. |
| `failed-settle-report` | Could not settle the report. |

Used as they are: `message-menu-delete`, `member-kick`, `member-ban`, `member-moderation`, `member-mute-for-me`,
`member-former`, `kick-*`, `ban-*`, `delete-message-*`, `common-cancel`, `common-close`, `common-try-again`,
`common-load-older`, `party-settings-hidden`, `error-*`, `failed-kick`, `failed-ban`, `failed-delete-message`,
`failed-go-to-message`.

`report-refused-many` stands for all three bounds of the server (too many sent at once, too many of one's own open, the
store full). The server answers them with the same status, so the client cannot tell them apart, and the text is true
of each. Other refusals show the text of the `error-*` that fits.

Where the server sends no name for a former member, `member-former` stands in its place.

## Assets

- New: `Icon::Report` = Phosphor `flag`, regular, as the other icons.
- There already: Warning, Check, CheckCircle, Trash, Kick, Ban, Chat, Profile, File, Next, Close, Retry.

## Needs new lurq component

None. The radio mark, the multi-line field, the dialog, the sheet, the list rows and the card beside a list are built
from what `parties-ui` has.

## Checks

Mazok's checks on `design/reports.mazok` at 1440, 1020, 390 and 320 and on its kit: **0 failed**, 6 warnings, 371
waived with a reason in the file.

- Warnings: two radii of the light washes are off the scale; four times a part that scrolls is reported as covering
  the head or the tabs.
- Waived: texts cut by the edge of what scrolls; the contrast of what is switched off, and of the old list while it
  loads anew; and the contrast of many texts on the light behind the pages of the phone. **Those last ones were not
  measured:** Mazok could not read the colour under them. They stand on the same light as the texts of the pages
  that exist. Look at them on a device.
- Mazok checked touch targets against 28 (pointer and keyboard). The 44 of the phone was kept by hand.
- No code was run for this spec. That the parts fit the built window rests on its measures in the source.

## Open questions

The design works without an answer to them.

1. The list of reasons, 500 characters, 30 days, the permission of its own and that a report about somebody is hidden
   from them are assumptions of the brief, not decisions of the owner.
2. Bans can only be lifted on the desktop. If that is not enough once the phone can ban, it needs a page of the bans.
3. After a ban, should the application offer to settle the report at once? Drawn: no, settling is a step of its own.

Settled: on the desktop "None at all", "Loading" and "Failed" stay aligned left as built, like the pages of the phone.
`8ru0lp` still draws them in the middle of the card.
