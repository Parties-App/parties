# Plugins in the window: activities, poker, music

Source: `design/plugins.mazok`, frames:

| Frame | Node id |
|---|---|
| Poker / Your turn (1440 by 900) | `bjn41b` |
| Poker / Moments, first: nobody has sat down, the cards are shown, only watching, all in | `byovfi` |
| Poker / Moments, second: somebody lost the connection, nine at the table, out of chips | `eojssw` |
| Poker / Small: beside a stream, the least size, Raise there, below the least size | `grqboe` |
| Poker / Masters of the pictures: all cards, the back, the tables, the chips, the icon | `h082dr` |
| Poker / Sheet of all cards: the finished files at 78 and at 47 wide, on the cloth | `t5vt8h` |
| Poker / Finished pictures on the table: a dealt hand, wide and upright | `qnedou` |
| Music / Playing (1440 by 900), for somebody who manages the queue | `zj644k` |
| Music / Moments, first: nothing plays; what the search found, a playlist and the queue, for members who vote | `14f4yi` |
| Music / Beside a stream, and moments, second: searching, nothing found, SoundCloud does not answer, a bad link, paused, the starts of the day used up, no key | `uklx6h` |
| Activities menu / In the room (1440 by 900) | `mufdm2` |
| Frame, line and menu / States | `kk9s0d` |
| Frame / What it says, own window, whole screen | `58g7lr` |
| Party settings / Plugins | `b700kt` |
| Phones / Overview (six screens of 390 by 844) | `j9bbcf` |
| Chat / Messages of plugins: with the same name as a member, answered, without a picture, removed since, a long name, the lists | `atcov5` |
| Frame / A link of a page: the card, in the least page, a long address, other letters, the states | `nrkuks` |
| Frame / Parties ended unexpectedly | `qrh01m` |
| Settings / Storage: both kinds, one kind, nothing kept, nothing can be kept, the states | `nzrwfk` |
| Phones / Link, question, chat and storage | `iait2c` |

Components are in the same file, in its kit. "Window / ...", "Settings menu", "Phone", "Stream picture" and "Face" are the surroundings and no design of them. The
people, plugins, tracks and covers in the drawing are invented.

**Built of part one so far** (2027-01-01): the signs of a plugin in the chat, the page "Plugins" of the settings of the party, the card of the storage, the line under a voice channel, the button and the menu "Activities", and a page on the canvas, alone and beside the pictures of streams, and on the whole screen: its frame, what the frame says, the question before the first opening and the one after an unexpected end.
No line has a speaker, for nothing plays yet. Not built, and not shown as if it were: a second page, one in a window of its own, its links, the volume, and the phones. Where what is built differs from the drawing stands in "As built".

Brief: what document 21 asks for in its section 10, and the two first plugins: "poker around the table" and "music, now and next".

This spec has two parts, because two programs draw it. **Part one is the client's**: the line, the menu, the frame, the settings page. **Part two is the plugins'**:
their pages, made of what `client.wit` offers. What it got for these drawings is in the table "What a page has for this", and what it does not say as drawn in the list "What the types do not say".

## Words

- **Activity**: one running plugin in one channel. **Page**: what it shows to one person. **Frame**: the bar of the client around the page.
- To somebody who plays the application says "Activities", "Poker", "Music" and not "plugin": in the line, in the menu, in the frame, in every question and in what the frame says. The word stands in
  three places only: "Plugin" beside the name of one that writes in the chat, for there it says who no member is; the page "Plugins" in the settings of the party; and "Pictures and plugins" on the page
  Storage of the client's own settings.

---

# Part one: the client

## Structure

### The line under a voice channel

First in the block of its channel, before the people. One for each activity.

```text
Row 28 high, fill, padding 0 10 0 32, gap 8, radius/chip
  icon 16, accent                 the plugin's face; Icon::PokerChip and Icon::Music in the drawing
  Text Control, accent_text       the status the plugin gives, one line, cut with an ellipsis
  (with sound, under the pointer or with the focus) icon button Speaker 16, at the right
```

- In a channel the user is not in, icon and text take `text_muted` and `text_secondary`.
- A press opens the page. From elsewhere it first joins the channel, as a press on the channel does.
- The speaker opens "`<name>`, for me": a panel 256 wide, padding 12 14, `menu`, radius/menu, with the slider and its percentage. It is the way to the volume when the page is closed.
- For whoever may end it, the context menu of the line has "End for everybody". For music that is one press, as document 21 asks (section 6).

### The button and the menu "Activities"

The button stands in the head of a voice channel, before Chat and Members: icon `Activities` (new) and the word, 34 high, the look of the other buttons there. Under it the menu:

```text
Column 380, padding 8, menu, radius/menu, shadow/menu
  Column, padding 8 10 10 10     "Activities" Title; "Everybody in <channel> can join in." Caption, text_muted
  Activity row, one for each     what runs here first, then what can be started, each by name
```

```text
Activity row: Row 60 high, padding 0 10, gap 12
  sign 40, control, radius/control, icon 20
  Column fill                     name BodyStrong at 500; one line Caption, text_muted
  Button 68 by 32                 "Start" or "Open"
```

The button is not there when nothing is installed that works in this channel, unless something runs. More than six rows: the menu scrolls and is never higher than the canvas less 24.

### The frame

The page stands on the canvas like a stream: radius/menu, one line `block_line` around it, and on top the bar, 44 high, `ground`, a line `hairline` below it.

| Width of the frame | In the bar, from the left |
|---|---|
| From 640 | Icon 18 accent, name LabelStrong, "Started by `<name>`" Caption muted; volume (speaker 18, slider 112, percentage) if it plays; "Own window", "Whole screen" (icon buttons 32); "End for everybody" (danger, for whoever may); "Close" with a cross |
| Less than 640 | Icon, name; the speaker if it plays (opens the volume); "Whole screen"; the three dots (who started it, own window, End for everybody); the cross |

- **Close** closes the page for the user alone and leaves the activity running, with its sound. **End for everybody** ends it. They are never next to each other without a gap, and the second is in the danger colour.
- **In a window of its own** the bar is the title bar of the window and always the narrow one below 640. "Bring back" (`Icon::PopIn`) takes the place of "Own window". The bar is always there. This differs from the windows of streams, which show no bar; document 21, section 5.4, asks for it.
- **On the whole screen** the bar stays too, with `Icon::FullscreenExit`. The page gets the rest.
- The dialogs, menus and notices of the client lie over a page, never under it.

### The page on the canvas, beside other things

**A page is not a picture: it has no proportions, and it is not cut.** So the rule of `multi-streams.md` does not place it. One rule comes before that one:

1. Only a page on the canvas: it gets the whole canvas.
2. A page and one or more pictures: the page gets a column at the right, **400 wide and as high as the canvas**, a gap of 8, and the pictures share what is left by today's rule. In the window of 1440 that is a picture of 700 by 394 beside a frame of 400 by 752.
3. When less than 480 would be left for the pictures, the column goes down to **340**. When that is still too much, only the page or only the pictures are on the canvas, whichever was opened last, and the others are in the strip.
4. Two pages: the second takes the place of the first on the canvas; the first is closed for this user and its line stays. (Four may be open at a time by document 21; the others are in windows of their own.)

In the smallest window (1020 by 640) a page alone has 688 by 448 with the frame, or 412 by 448 with the members open.

### Party settings, "Plugins"

A new entry in the left panel, after "Members", icon `Icon::Plug`. The page has the pattern of "Channels": title HeadingLarge, a line Body `text_secondary`, and at the right "Add from a file" (`Icon::File`, 36 high; for the owner only).

```text
Row, gap 12
  list card     300 wide, radius/panel, padding 12 8, scrolls
    "Installed"            CaptionStrong at 500, text_muted
    Plugin row ...         56 high, padding 0 10, gap 12: sign 34, name Label, how it stands Caption
    "Comes with the server" only when something stands under it: nothing does yet (document 21, P5 and P6)
    Plugin row ...         "Available"
  detail card   fill, radius/panel, padding 24 28, scrolls
    head        sign 48, name HeadingPage, "<summary>" and "Version <v>, made by <publisher>." on two lines, Detail; "On" and the switch, or the button that is due
    notice      only when there is something to say
    "What it may do"       Title, then one Ability row for each, 48 high
    Channels               row with "Choose channels"
    "Settings"             Title, then one Setting row for each, 64 high
    "What it uses"         Title, one line, and "Remove" (danger) at the right
```

Names, summaries, hints, choices and the notice of a plugin come in the language of the client, or in English where the plugin has no other. The client shows them as they are. All words of the client itself are in "Texts of the page" below.

**How a plugin stands**, the second line of its row (Caption), and what the head of the detail has at the right:

| State (`PluginState`, `PluginCause`) | Key | Text | Colour | Head |
|---|---|---|---|---|
| `RUNNING` | `plugins-is-on` | On | `text_muted` | Switch |
| `OFF`, `TURNED_OFF` | `plugins-is-off` | Off | `text_muted` | Switch |
| Comes with the server, not added | `plugins-is-available` | Available | `text_muted` | Add |
| `CHECKING`: the server has just started | `plugins-is-checking` | Being checked | `text_muted` | Switch, disabled |
| `PREPARING` | `plugins-is-preparing` | Getting ready | `text_muted` | Switch |
| `NEEDS_APPROVAL`, not `is_update` | `plugins-is-new`; for others than the owner `plugins-is-new-other` | Off until you approve it; Off until the owner approves it | `warning_text` | Approve and turn on; for others nothing |
| `NEEDS_APPROVAL`, `is_update` | `plugins-is-update`; `plugins-is-update-other` | Off until you approve the update; Off until the owner approves the update | `warning_text` | Approve; for others nothing |
| `NEEDS_SETTINGS` | `plugins-is-incomplete` | Off until it is set up | `warning_text` | Switch |
| `FAILED`, `NO_ROOM` | `plugins-is-without-room` | Off, no room beside the others | `warning_text` | Switch |
| `INSTALL_AGAIN` | `plugins-is-missing` | Its file is missing | `warning_text` | Switch, disabled |
| `UNREADABLE` | `plugins-is-unreadable` | Could not be read | `danger_label` | Switch, disabled |
| `FAILED`, any other cause, a minute or more until the next try | `plugins-is-stopped-until` | Stopped, starts again at `{ $time }` | `danger_label` | Switch |
| The same, less than a minute | `plugins-is-stopped-briefly` | Stopped, starts again in a moment | `danger_label` | Switch |
| The same, `retry_in_ms` is 0 | `plugins-is-stopped` | Stopped | `danger_label` | Switch |
| `OFF`, `ENDED_PREPARING` or `ENDED_OFTEN` | `plugins-is-off-since` | Off since the server ended | `danger_label` | Switch |
| A state the client does not know | `plugins-is-unknown` | Not running | `text_muted` | Switch |

- The switch says what is wanted (`enabled`), the row what is. So a plugin that waits for a setting has its switch on, and its notice says what it waits for.
- `{ $time }` is `time-clock`: now and `retry_in_ms`, to the minute.
- While the server has not read a package (`CHECKING`, `UNREADABLE`, `INSTALL_AGAIN`) it sends no name. Then the id stands in its place (`app.parties.music`), the sign is `Icon::Puzzle`, the line under the name is "Version `<v>`" alone, and "What it may do" and "Settings" are not there. Channels and "Remove" are. "Choose channels" is disabled in all three, for the server refuses every channel then; "Remove" is disabled while it is `CHECKING`.
- "Approve" and "Approve and turn on" approve what stands on the page (`version`, `abilities` and `sha512` of the list). The second turns the plugin on as well. An update stays as it was, on or off: one that was on runs again after "Approve". The frame has "Approve and turn on" at the update; this table counts.

**The notice in the detail**, one at a time, by the state. Its look is the drawn one: LabelStrong and Caption in a block with its line, in the colours of danger or warning; neutral is the block of "No role has the permission for activities".

| When | Look | Title | Text |
|---|---|---|---|
| `CHECKING` | neutral | `plugins-checking`: The server is reading this plugin | `plugins-checking-text`: It has just started. This takes a moment. |
| `UNREADABLE` | danger | `plugins-unreadable`: The server could not read this plugin | Owner `plugins-unreadable-text`: Nothing was changed. The next start of the server tries again, or you add its file once more. Others `plugins-unreadable-text-other`: Nothing was changed. The next start of the server tries again. |
| `INSTALL_AGAIN` | warning | `plugins-missing`: The file of this plugin is missing or damaged | Owner `plugins-missing-text`: Add it once more and turn the plugin on. Its settings are still here. Others `plugins-missing-text-other`: The owner of the party has to add it once more. Its settings are still here. |
| New, not approved | warning | Owner `plugins-new`: It waits for your approval. Others `plugins-new-other`: It waits for the owner of the party | `plugins-new-text`: It is installed and does nothing until what it may do is approved. |
| Update, not approved | none; the line as drawn, Body `text_secondary` | | Owner `plugins-update-text`: The new version is installed and stays off until you approve what it asks for now. Others `plugins-update-text-other`: The new version is installed and stays off until the owner of the party approves what it asks for now. |
| `NEEDS_SETTINGS` | warning | `plugins-incomplete`: Something is still missing | `plugins-incomplete-text`: Fill in what is marked below and save. It then starts by itself. |
| `NO_ROOM` | warning | `plugins-without-room`: There is no room for it beside the others | `plugins-without-room-text`: The plugins that are on use all this server has for them. Turn another one off, and this one starts by itself. |
| Any other cause, tried again | danger | `plugins-stopped-until`: It stopped and starts again at `{ $time }`; under a minute `plugins-stopped-briefly`: It stopped and starts again in a moment | The reason, see below, and what to do if this goes on |
| Any other cause, not tried again | danger | `plugins-stopped`: It stopped and does not start again by itself | The reason, and `plugins-stopped-retry`: Turn it off and on to try once more. |
| `ENDED_PREPARING` | danger | `plugins-ended-preparing`: The server ended while it got this plugin ready | `plugins-ended-preparing-text`: That is why the plugin is off. Turn it on to try once more. |
| What the plugin itself has to say (`notice`) | warning | `plugins-says`: Before you use it | The text of the plugin |

Of these, one about the state comes first and the word of the plugin under it, 8 apart. `ENDED_OFTEN` has none here: it is said over both cards. "It stopped three times", as drawn, is not said: the server does not tell how often.

**The reason**, the first sentence of a stopped plugin, in words and never the `reason` of the server:

| Cause | Key | Text |
|---|---|---|
| `FAULT`, and one the client does not know | `plugins-because-fault` | The plugin has a fault. |
| `MEMORY` | `plugins-because-memory` | It used more memory than it may. |
| `NO_ANSWER` | `plugins-because-no-answer` | It took too long to answer. |
| `SERVER` | `plugins-because-server` | The server could not do its part, and the plugin is not to blame. |
| Followed by, when it is tried again | `plugins-goes-on` | If this goes on, turn it off and ask `{ $publisher }` for a newer version. |
| The same for `SERVER` | `plugins-goes-on-server` | If this goes on, tell whoever runs the server. |

**What it may do**, one row for each capability, icon 20, what (Label, `text`), and what that means (Caption, `text_muted`). The entries of `network` share one row. The size is a whole number: 200 MB. In an update, what is not `approved` has "New" (`plugins-may-new`, Caption, `warning_text`) at the right. In the table, `-hint` and its like are endings of the key before them.

| Capability | Keys | What | What that means |
|---|---|---|---|
| none | `plugins-may-nothing` | Only show its page and keep its own files. It hears nobody, reads no chat and has no internet. (Body, no rows) | |
| `network`, one place | `plugins-may-reach`, `-one` | Reach `{ $place }` on the internet | That one address, and nothing else. |
| `network`, more | `plugins-may-reach-more`, `-list` | Reach `{ $place }` and `{ $count }` more on the internet | `<the list>`. Nothing else. |
| `network` for everything | `plugins-may-reach-all`, `-hint` | Reach all of the internet | It can send what it knows to anybody. |
| `voice-play` | `plugins-may-play`, `-hint` | Play sound in voice channels | Everybody there hears it. Each sets its volume for themselves. |
| `commands` | `plugins-may-answer`, `-hint` | Answer /play, /skip and /queue | It sees what is typed behind these commands, and no other message. |
| `chat-post` | `plugins-may-write`, `-hint` | Write in chat | Its messages carry its own name, never that of a member. |
| `chat-read` | `plugins-may-read`, `-hint` | Read messages | Only in channels where you turn this on. |
| `voice-listen` | `plugins-may-hear`, `-hint` | Hear what is said | Only in channels where you turn this on. Everybody there sees it. |
| `disk-mb` over the default | `plugins-may-keep`, `-hint` | Keep `{ $size }` of files on this server | In its own folder. It sees no others. |
| One the client does not know | the text of `capability`; `plugins-may-unknown` | `<capability>` | This version of Parties does not know it. Update Parties to approve it. (Then the button to approve is disabled) |

A place is `host`, with `*.` before it for all names below, and `:port` behind it if there is one. The plugin does not say what its places are called, so the row has the address and not "SoundCloud", as drawn.

**Settings.** The kinds of the manifest and the controls that exist for them:

| Kind | Control |
|---|---|
| `text`, `number` | Field 220 by 44. The bounds of a number stand behind its hint, in the words of `plugins-setting-range` or `plugins-setting-step`. Outside of them the field shows its error as the fields of the client do, and "Save changes" is disabled |
| `toggle` | `switch` |
| `choice` | `list_field` 220 by 44 |
| `roles` | `role_badge` for each, and "Choose roles", which opens `Prompt::Pick`. More than two: the first two and "+3" (`plugins-setting-more-roles`). The dialog says whose setting it is (`plugins-choose-roles-text`) and ends with "Done" (`common-done`), for what is chosen waits for the save as all changes do |
| `secret` | The field of a text, masked as that of a PIN. There is one: "There is one" and "Replace", which puts an empty field with the keyboard in its place. An empty one is no change: "Reset" stays at rest, and the field closes again when the focus leaves it. With something in it, it stays until a save, "Reset" or another plugin. It does not close under a press: what is pressed is hit first. Another window in front does not take the focus from it |

Changes wait for "Save changes" in the `unsaved_bar`, as on the other pages. The switch in the head and the channels take effect at once. Another plugin chosen in the list drops them, as another role does on "Roles", and so does another party. They are still there when another page of the settings was open meanwhile. A new list leaves alone what was typed.

- **The bar** is there for a plugin that has settings. It says `plugins-settings-change` "`<plugin>`: `<setting>`" for one change and `plugins-settings-changes` "`<plugin>`: 2 settings" for more. "Reset" (`common-reset`) puts the fields back. What keeps a save back is said whole: in the smallest window it goes on a second line, on every page with this bar.
- **The order**: `switch` stays beside its words in the narrow card, all other controls go under them. A setting of a kind the client does not know is not shown.

- **An empty field** sends no value: the setting goes back to what the plugin has for it, and the field shows that after the save. Where nobody gave it a value that is no change, and the field shows the value of the plugin again once it is left. An empty field for a secret changes nothing.
- **A setting that is missing** (`is_missing`): the line of its control is `warning_line`, and under the control stands `plugins-setting-needed` "It cannot start without this.", Caption, `warning_text`. For a secret and for roles the empty field and "Choose roles" have it.
- **A role that is gone** has no badge. While the value still names it, the hint of the setting is followed by `plugins-setting-role-gone` "A role that was chosen here was deleted.", Caption, `text_muted`. The next change of this setting leaves it out of what is sent, and nothing else has to be done.

**What is wrong with a value** stands under its control, made as the line under the code in the join dialog: `Icon::Warning` 13 in `danger_icon`, gap 7, Caption in `danger_label`. It is as wide as the control and wraps, and the row grows. The line of the field is `danger_line`. It goes with the next change of the field.

| `PluginSettingFault` | Key | Text |
|---|---|---|
| `TOO_LONG` | `plugins-setting-too-long` | `{ $most }` characters at most. |
| `NOT_A_LINE` | `plugins-setting-one-line` | One line of plain text, please. |
| `NOT_A_NUMBER` | `plugins-setting-number` | This is not a number. |
| `OUT_OF_RANGE` | `plugins-setting-range` | From `{ $least }` to `{ $most }`. |
| `NOT_A_STEP` | `plugins-setting-step` | Only `{ $least }`, `{ $next }` and so on, up to `{ $most }`. |
| `NOT_A_VALUE` | `plugins-setting-choose` | Choose one of the values. |
| `TOO_MANY_ROLES` | `plugins-setting-roles` | `{ $most }` roles at most. |
| `NO_SUCH_ROLE` | `plugins-setting-no-role` | One of these roles was just deleted. Look again, then save. |
| One the client does not know | `error-value`, which exists | The party did not accept that value. |
| `UNKNOWN`, `KIND` | no field: `failed-save-plugin-settings` as a toast, with `error-conflict` behind it | Could not save the settings of `{ $plugin }`. It was changed in the meantime. Look again and retry. |

- What the client can tell by itself (length, one line, number, bounds, step) it says when the focus leaves the field and at "Save changes", with the check of the shared crates and in the same words.
- While a field is wrong, the `unsaved_bar` has `Unsaved::Problem` with `plugins-setting-wrong` "One of the settings is not right." and "Save changes" is at rest. After a refusal by the server the focus goes to the field.
- **Too much text at once** (all changes together are longer than one request may be): the bar says `plugins-settings-too-much` "This is too much text to save at once. Shorten some of it." No field is marked.
- After `UNKNOWN` and `KIND` the list is asked for again. What was typed for settings that are still there stays.

**Channels.** "Choose channels" opens a dialog 516 wide with one row of 44 for each channel this plugin works in, and a switch. A row stays while the dialog is open, also when the plugin was just turned off there. A plugin that was just added is on in every voice channel the owner sees; reading and hearing are off.

- The hint of the row names the channels, up to three: "Lounge, Late night and Quiet focus". More: `plugins-channels-more` "`{ $channels }` and `{ $count }` more", with the first two. None: `plugins-channels-none` "In no channel".
- **It works in channels the user does not see** (`works_elsewhere`): behind the names stands `plugins-channels-elsewhere` "`{ $channels }`, and others you do not see". With no channel the user sees: `plugins-channels-only-elsewhere` "Only in channels you do not see". The dialog says it once, under the last row: `plugins-channels-elsewhere-text` "It works in other channels too, which you do not see. They stay as they are.", Caption, `text_muted`.
- **Not built yet:** the second row of a channel, "Read what is written in `<channel>`", with its switch for the owner only. It comes with `chat-read` and `voice-listen` (document 21, P8 and P9), which bring what it needs. Until then the frame shows more than there is; the rows of "What it may do" stay.

**Dialogs** have the look of today's (`prompts/dialog`), 516 wide, padding 24:

| Dialog | Text | Buttons |
|---|---|---|
| Add, from a file or from "Available" | "Add `<name>`?"; "Version `<v>`. `<publisher>` stands in the file as its maker; nobody has checked that." (not for the two that come with the server); "It will be able to" and the rows; "It runs on this server. Add only what you trust." | Cancel, Approve and add |
| The file is one of a plugin the party has | "Update `<name>`?"; "Version `<new>` takes the place of `<old>`. `<publisher>` stands in the file as its maker; nobody has checked that."; the same rows, with "New" at what was not approved before; the same last line | Cancel, Approve and update |
| The file is refused, or something went wrong | See "When it does not work" below | |
| Remove | "Remove `<name>`?"; "It ends in every channel at once, and its settings are deleted."; the switch "Keep its files", on: "`<size>`. If you add it again, it goes on from them." Without a size (`folder_size` is not set): "If you add it again, it goes on from them." | Cancel, Remove (danger) |

**Adding, step by step:**

1. "Add from a file" opens the picker of the system for `.pplug`. The file is read on this computer. When that takes longer than 300 ms, the notice below says so.
2. The dialog "Add `<name>`?" opens. Cancel sends nothing.
3. "Approve and add" closes the dialog, and the file goes up. If the party has something else of this plugin by then than what the dialog said (another version or file, another approval, the plugin at all or not any more), nothing is sent: the file is read again and the right dialog opens, and whether the plugin is turned on follows the one that was answered last. But when what the party has by then is this very file, with everything approved or with nothing open but what the dialog showed as new, it is neither sent nor asked about once more: it is approved, and goes on as in step 4. The notice below stays until all is done, also when another page of the settings was open meanwhile.
4. A new plugin is approved and turned on, and chosen in the list, unless another was chosen meanwhile or something is typed into the settings of the one on show: that would be dropped, so the new one only stands in the list. When a setting is missing it stands as "Off until it is set up", and starts by itself once that is saved. An update stays as it was, on or off. A plugin of which nothing was ever approved counts as new (`is_update` is false in the list), also when its file is added a second time.

**While it is on its way** a neutral notice stands over both cards, the one of "No role has the permission for activities", with a line of progress in it:

```text
Block, padding 12 16, gap 12, across the whole width
  Column fill, gap 4
    name LabelStrong, text; of the file while it is read
    step Caption, text_muted
    progress_line, 8 above it    the one of the picture viewer; only while it is sent and checked
  Button "Stop"                  plain_button, 34
```

| Step | Key | Text | The line | "Stop" |
|---|---|---|---|---|
| Being read | `plugins-reading` | Reading the file | none | yes |
| `Sending` | `plugins-sending` | Sending, `{ $percent }`, with `common-percent`: "Sending, 40%" | the share that was sent | yes |
| `Checking`, `Approving`, and turning on | `plugins-checking-file` | Checking | full | no: from here on the server may have all of it |

- **"Stop"** (`plugins-stop`) asks nothing. The notice goes, and the party is as it was. If the server had all of the file at that very moment, the plugin stands in the list as "Off until you approve it", and one that asks for nothing as "Off".
- "Add from a file" keeps its words and is disabled meanwhile, and while the server still reads its plugins (`CHECKING`).
- The step is announced politely when it changes, and the percentage is not.
- When the settings are closed it goes on. What went wrong is then a toast, `failed-add-plugin`, with the text of the table below behind it. A question that has to be answered once more (step 3) waits for the page, and the same toast says so once, with `plugins-add-look-again` behind it.

**When it does not work** a dialog says so, with the look of "This file cannot be added": title HeadingPage, text Detail `text_secondary`, buttons at the right. "Close" is `common-close`, "Try again" is `common-try-again`, "Choose another file" is `plugins-choose-another`. In every dialog about a plugin the buttons stay when the window has no room for all of it, and what is over them scrolls as one. That part is a stop of Tab while it has more than it shows, called by the title of the dialog and with a ring: the arrows, Page Up, Page Down, Home and End scroll it. The dialog opens on the same control as ever.

| What happened | Title | Key and text | Buttons |
|---|---|---|---|
| Not a plugin (`NO_PACKAGE`) | A | `plugins-file-none`: `{ $file }` is not a plugin. The file of a plugin ends in .pplug. | Close, Choose another file |
| Damaged (`DAMAGED`, or a fault the client does not know) | A | `plugins-file-damaged`: `{ $file }` is damaged. Get it once more from whoever made it. | Close, Choose another file |
| Too large (`TOO_LARGE`) | A | `plugins-file-too-large`: `{ $file }` is too large. A plugin has `{ $most }` at most. | Close, Choose another file |
| For a newer server (`NEWER`) | A | `plugins-file-newer`: `{ $file }` was made for a newer server. Update the server first, then add it. | Close, Choose another file |
| For an older one (`OLDER`) | A | `plugins-file-older`: `{ $file }` was made for an older server. Ask whoever made it for a newer version. | Close, Choose another file |
| Cannot be read here (`Io`) | A | `plugins-file-unreadable`: `{ $file }` could not be read on this computer. | Close, Choose another file |
| The list did not come (`List`) | A | The sentence of the client for that error, such as `error-timed-out` | Close, Try again |
| Changed while it was sent (`FileChanged`) | B | `plugins-file-changed`: The file is not the one you saw any more. Choose it once more. | Close, Choose another file |
| Another package on its way (`AnotherOnItsWay`) | B | `plugins-add-another`: Somebody else is adding a plugin right now. Try again in a moment. | Close, Try again |
| Files of the removed one still there (`StillRemoving`) | B | `plugins-add-removing`: The files of the `{ $plugin }` that was removed are still being deleted. Try again in a moment. If that does not help, restart the server. | Close, Try again |
| No room for another (`Full`) | B | `plugins-add-full`: The party has `{ $most }` plugins, and that is the most. Remove one first. | Close |
| Connection lost (`Disconnected`) | D | `plugins-add-disconnected`: The connection was lost on the way. Look at the list when you are back. | Close, Try again (at rest until the party is back) |
| Somebody was quicker (`NotWhatWasShown`) | C | `plugins-add-other-file`: The party has another file of `{ $plugin }` now than the one you saw. Look at it in the list. | Close |
| Not approved for another reason (`NotApproved`) | C | `plugins-add-not-approved`: The file arrived, the approval did not. Look at it in the list. Behind it the sentence of the client for that error. | Close |
| Anything else (`Failed`) | B | The sentence of the client for that error (`transfer-…`, `error-…`) | Close, Try again |

- Titles: A `plugins-file-refused` "This file cannot be added"; B `plugins-not-added` "`{ $plugin }` was not added", for an update `plugins-not-updated` "`{ $plugin }` was not updated"; C `plugins-not-approved` "`{ $plugin }` was not approved"; D `plugins-may-be-missing` "`{ $plugin }` may not have arrived".
- A package the server refuses (`Refused`) has the text of its fault, as one that was refused here.
- "Try again" sends the same file and does not ask once more, unless the party has something else of this plugin by then than what the dialog said (step 3); after `List` it reads it again. After any of these the list is asked for again.
- The same "somebody was quicker" at "Approve" in the head, where no file was sent: a toast, `failed-approve-plugin` with `error-conflict` behind it, and the page shows what is there now.
- A plugin that was approved and could not be turned on stands as "Off", and a toast says `failed-turn-on-plugin`.

**Which plugin is on show:** the first of the list is chosen by itself. When the chosen one is gone, the next one is chosen, or else the one before it. With an empty list the detail card is empty.

**Over both cards**, across the whole width, a notice when it concerns all of them:

- Danger: "The server turned all plugins off". "It ended three times within ten minutes while plugins were on. It cannot tell which one was the cause, or whether one was. Turn them on again one at a time." At the right the button "Leave the rest off": it turns off each that still has this cause, and so the notice goes.
- Neutral, with the button "Allow everybody": "No role has the permission for activities". "Unless a channel allows it, only administrators can use them." It looks at the roles alone. (The drawing still has the older words.)

**Somebody who manages the party but does not own it** sees the same page without "Add from a file", "Approve", "Add" and "Remove", and in the head of the detail: "You can turn it on and off, choose its channels and change its settings. Adding, approving and removing plugins is for the owner of the party."

**Texts of the page** that no table above has. They go to `l10n/en/ui/admin.ftl`, those that begin with `failed-` to `errors.ftl`:

| Key | Text | Place | Role and colour |
|---|---|---|---|
| `party-page-plugins` | Plugins | Left panel, title | as the other pages |
| `party-page-plugins-summary` | Games and tools this server runs for the party. Members open them from a voice channel. | Under the title | Body, `text_secondary` |
| `plugins-add-from-file` | Add from a file | Head of the page | Button |
| `plugins-installed`, `plugins-with-server` | Installed; Comes with the server | List card | CaptionStrong, `text_muted` |
| `plugins-none` | Nothing yet. Add one from a file. | List card, for the owner | Body, `text_secondary` |
| `plugins-none-choose` | Nothing yet. Choose one below, or add one from a file. | The same, when something comes with the server | Body, `text_secondary` |
| `plugins-none-other` | Nothing yet. Adding plugins is for the owner of the party. | The same, for others | Body, `text_secondary` |
| `plugins-about` | Version `{ $version }`, made by `{ $publisher }`. | On a line of its own under the summary | Detail, `text_secondary` |
| `plugins-about-version` | Version `{ $version }` | The same, before the package was read | Detail, `text_secondary` |
| `plugins-switch-on`, `plugins-switch-off` | On; Off | Beside the switch | Label, `text_secondary` |
| `plugins-approve-new`, `plugins-approve-update`, `plugins-add` | Approve and turn on; Approve; Add | Head of the detail | Filled button |
| `plugins-may` | What it may do | Detail | Title, `text` |
| `plugins-settings` | Settings | Detail | Title, `text` |
| `plugins-uses` | What it uses | Detail | Title, `text` |
| `plugins-channels`, `plugins-choose-channels` | Channels; Choose channels | Detail | Label, `text`; button |
| `plugins-uses-both` | `{ $memory }` of memory now, and `{ $files }` of files. | Under "What it uses", while it runs | Body, `text_secondary` |
| `plugins-uses-memory` | `{ $memory }` of memory now. | While it runs and its files are not counted yet | Body, `text_secondary` |
| `plugins-uses-files` | `{ $files }` of files. | While it does not run | Body, `text_secondary` |
| `plugins-uses-unknown` | Its files are not counted yet. | Does not run, no size | Body, `text_secondary` |
| `plugins-secret-set`, `plugins-secret-replace` | There is one; Replace | Row of a secret | Caption, `text_muted`; button |
| `plugins-choose-roles` | Choose roles | Row of roles | Button |
| `plugins-choose-roles-text` | `{ $plugin }`: `{ $setting }`. What is chosen is saved with the other settings. | Dialog of the roles | As the line of every `Prompt::Pick` |
| `plugins-setting-more-roles` | +`{ $count }` | Behind the first two roles | Control, `text_secondary` |
| `plugins-settings-change`, `plugins-settings-changes` | `{ $plugin }`: `{ $setting }`; `{ $plugin }`: 1 setting, `{ $plugin }`: `{ $count }` settings | The bar | as every bar |
| `plugins-manage-only` | You can turn it on and off, choose its channels and change its settings. Adding, approving and removing plugins is for the owner of the party. | Head of the detail, for others than the owner | Body, `text_secondary` |
| `plugins-add-title`, `plugins-update-title` | Add `{ $plugin }`?; Update `{ $plugin }`? | Dialog | HeadingPage, `text` |
| `plugins-add-text`, `plugins-update-text-file` | Version `{ $version }`. `{ $publisher }` stands in the file as its maker; nobody has checked that. And: Version `{ $version }` takes the place of `{ $old }`. `{ $publisher }` stands in the file as its maker; nobody has checked that. | Dialog | Detail, `text_secondary` |
| `plugins-will-be-able` | It will be able to | Dialog, over the rows | LabelStrong, `text` |
| `plugins-file-unnamed` | This file | In place of the name of a file that has nothing in it anybody can see | as the name |
| `plugins-sending-begins` | Sending | Announced when the sending begins, without the percentage | not drawn |
| `plugins-add-look-again` | The party has something else of it now. Look at it again in Plugins. | In the toast `failed-add-plugin`, when the question waits while the page is not open | as every toast |
| `plugins-trust` | It runs on this server. Add only what you trust. | Dialog, under the rows | Detail, `text_secondary` |
| `plugins-approve-and-add`, `plugins-approve-and-update` | Approve and add; Approve and update | Dialog | Filled button |
| `plugins-channels-title` | Where `{ $plugin }` works | Dialog of the channels, with `common-done` | HeadingPage, `text` |
| `plugins-remove-title` | Remove `{ $plugin }`? | Dialog, with `common-cancel` and `common-remove` | HeadingPage, `text` |
| `plugins-remove-text` | It ends in every channel at once, and its settings are deleted. | Dialog | Detail, `text_secondary` |
| `plugins-keep-files` | Keep its files | Dialog, at the switch | Label, `text` |
| `plugins-keep-files-hint`, `plugins-keep-files-hint-unknown` | `{ $size }`. If you add it again, it goes on from them. And: If you add it again, it goes on from them. | Under it | Caption, `text_muted` |
| `plugins-all-off`, `plugins-all-off-text` | The server turned all plugins off; the text above | Over both cards, danger, while one has the cause `ENDED_OFTEN` | LabelStrong, `danger_label`; Caption, `text_secondary` |
| `plugins-all-off-leave` | Leave the rest off | At the right of that notice, a button as "Allow everybody"; `EnablePlugin` with off for each with this cause | as there |
| `plugins-nobody-may`, `plugins-nobody-may-text`, `plugins-allow-everybody` | No role has the permission for activities; the text above; Allow everybody | Over both cards, neutral | LabelStrong, `text`; Caption, `text_secondary`; button |
| `failed-load-plugins` | Could not load the plugins. | In place of both cards, with `common-try-again` | Body, `text_secondary` |
| `failed-add-plugin`, `failed-approve-plugin` | Could not add `{ $plugin }`.; Could not approve `{ $plugin }`. | Toast, the reason behind it | as every toast |
| `failed-turn-on-plugin`, `failed-turn-off-plugin` | Could not turn `{ $plugin }` on.; Could not turn `{ $plugin }` off. | Toast | |
| `failed-save-plugin-settings` | Could not save the settings of `{ $plugin }`. | Toast | |
| `failed-save-plugin-channels` | Could not change the channels of `{ $plugin }`. | Toast | |
| `failed-remove-plugin` | Could not remove `{ $plugin }`. | Toast | |
| `failed-allow-activities` | Could not allow activities for everybody. | Toast | |

The colours have their names of "Tokens". Of the theme are `danger_label` and `danger_icon`; `warning_text` is a text in the colour of `idle`, `warning_line` is `idle_line`, and `danger_line` the line of `danger`.

In a notice of danger or warning the title is `danger_label` or `warning_text` and the text `text_secondary`; in a neutral one the title is `text`. Several notices over both cards stand 8 apart: what is on its way first, then danger, then neutral.

### The permission

It fits the pattern (`permission_line`: label, hint, switch), so it is not drawn. It stands in the group "General", second, after "View channels" and before "Manage channels": in the editor of roles, and in the overrides of voice and of text channels alike. It is not among the voice permissions, for a plugin can work in a text channel, where nobody connects.

| Key | Text | Where |
|---|---|---|
| `permission-use-activities` | Use activities | Editor of roles |
| `permission-use-activities-hint` | Start and join games, music and more in channels | Under it |
| `permission-use-activities-in-channel` | Use activities | Overrides of a channel |
| `permission-use-activities-in-channel-hint` | Start and join games, music and more in this channel | Under it |

### Phones

Measures and chrome are those of `phone-frame.md` and `phone-room.md`.

| Where | What |
|---|---|
| Party page | The line under the channel, 44 high: icon 20, text BodyStrong at 500 in `accent_text`, a caret 16. First in the lit block |
| Room, head | A button "Activities" of 44, before Members. It opens the sheet |
| Room, first row | While something runs: panel 64 high, icon 22, name BodyStrong, status Caption, "Open" (primary, 44) |
| Sheet "Activities" | The sheet of `phone-frame.md`: title, one line, and a block with rows of 72: sign 44, name Label, one line Caption, "Start" or "Open" 44 |
| The page | Takes the whole tab between the head and the tab bar: 390 by 639. The head is the frame: 60 high, icon 22, name Heading, who started it Caption, Mic, the three dots (volume, End for everybody), "Close" |
| iPhone, until finished pages are built (document 21, section 13) | The head, the status of the activity, "You hear the music here. Its page opens on a computer." and the volume. Without sound: "This opens on a computer." |

The way back of the phone (edge, button of Android) closes the page, as "Close" does. The tab bar stays: another tab leaves the page open, and Room comes back to it.

**The page "Plugins" is not on the phone**, because the settings of a party are not (`phone-party-menu.md`).

## Tokens

The values are in `design/plugins.mazok`; the names on the right are those of the theme.

| In the drawing | Value | Theme |
|---|---|---|
| `color/ground` | #14171C | the ground of the bar and of music: `panel_reading` over `base`, closed |
| `color/block`, `block_line` | #FFFFFF0A, #FFFFFF1A | block and its line |
| `color/control`, `control_line` | #FFFFFF14, #FFFFFF1E | `control` |
| `color/control_hover`, `control_hover_line` | #FFFFFF20, #FFFFFF29 | `control_hover` |
| `color/control_lit`, `control_lit_line` | #8FDCFF26, #8FDCFF66 | an open control |
| `color/row_hover`, `row_selected`, `block_lit_line` | #FFFFFF0D, #8FDCFF1F, #8FDCFF33 | rows of lists |
| `color/menu`, `menu_line` | #1A1F27F5, #FFFFFF2B | menus and dialogs |
| `color/accent`, `accent_text`, `on_accent` | #8FDCFF, #A9E4FF, #0A0A0C | `accent` |
| `color/text`, `text_secondary`, `text_muted` | #F4F4F6, #CDCDD0, #A8A8AD | texts |
| `color/danger_fill`, `danger_line`, `danger_label` | #FF5A5224, #FF5A524D, #FF938D | `danger` |
| `color/warning_fill`, `warning_line`, `warning_text` | #FFC53314, #FFC5334D, #FFD776 | `idle` as a notice |
| `color/hairline`, `switch_track`, `field`, `scrim` | #FFFFFF13, #FFFFFF2A, #FFFFFF0F, #05070A99 | as today |
| `radius/chip, control, block, menu, panel, sheet` | 8, 12, 14, 16, 20, 28 | radii |
| `duration/fast, base, slow` | 140, 220, 320 ms | `duration::FAST, BASE, SLOW` |
| `font/code` | Geist Mono | the family of the roles Code and CodeLarge |
| `honey/base, wash, accent` | #0C0B09, #71501A, #FFD27A | the light Honey, only to show the chat in a second one |

The ring of the keyboard is `focus_ring` of the theme (#A9E4FF in Night) and on a filled button `on_accent`; the older frames draw it in `color/accent`.

Tokens that end in `_solid` (`panel_solid`, `menu_solid`, `plate_solid`) are the same colours without glass, for the kit of the drawing.

Text roles, desktop: HeadingLarge 24/600/30, HeadingPage 17/600/20, Title 15/600/20, Body 14/400/20, BodyStrong 14/600/18, Label 13/500/17, LabelStrong 13/600/17, Detail 13/400/17, Control 12/500/16, Caption 12/400/16,
CaptionStrong 12/600/16, Micro 11/400/14 (drawn at 12, the least the check of the drawing takes), CodeLarge 17/500/22 with 1 between the letters, Code 12/400/16. On a phone each has its size of `phone-frame.md`.

## States

| Element | Hover | Pressed | Focus | Disabled |
|---|---|---|---|---|
| Line under the channel | `row_hover` | the same, content at 0.72 | ring 2 inside, accent | does not exist |
| The line whose page is open | `row_hover` over `control_lit` | as above | as above | |
| Plugin row | `row_hover` | content at 0.72 | ring | does not exist |
| Plugin row, chosen | `row_hover` over `row_selected`, line `block_lit_line`, icon accent | | ring | |
| Buttons, icon buttons, slider, switch, fields | the client's own | | | opacity 0.4 |

**Row of the menu**

| State | Second line | Button |
|---|---|---|
| Can be started | the summary of the plugin | Start |
| Starting | Starting | none |
| Runs | Started by `<name>`, `<status>`, in `accent_text`; icon accent | Open |
| May join, not start | You may join here, but not start | none |
| Plays sound, and the user is muted by a moderator | You are muted here, so you cannot start it | none |
| Failed | It did not start. Try again., danger | Start |

**The frame says**, in the middle of the page: Title, Body `text_secondary`, at most 440 wide, and one button, or two under the question after an unexpected end. The bar stays as it is.

| When | Title | Text | Button |
|---|---|---|---|
| Fetching or compiling, after 300 ms | Getting `<name>` ready | This takes a few seconds, and only this once. | none; a bar 200 by 3 |
| Another page is being compiled | Getting `<name>` ready | It waits until another page is ready. | none |
| Did not arrive | `<name>` could not be opened | `<party>` did not send the page. Check your connection, then try again. | Try again |
| Cannot be loaded (20 s, or refused by the sieve) | `<name>` could not be opened | It does not work on this computer. Tell the owner of the party. | none |
| Over its time | `<name>` stopped answering | Its page was closed for you. For the others it goes on. | Open again |
| Ten broken rules | `<name>` was closed | Its page has a fault. If this comes again, tell the owner of the party. | Open again |
| A newer version | `<name>` was updated | `<party>` has a newer version of it. | Open it |
| The plugin restarted or the view fell behind | nothing is said: it opens again by itself, once; the second time within a minute as "stopped answering" | | |
| Somebody ended it | `<who>` ended `<name>` | It stopped for everybody in `<channel>`. | Close |
| It ended by itself | `<name>` is over | | Close |
| The right was taken away | You cannot open this here any more | | Close |
| Parties ended while its code was open or being made ready | Open `<name>` again? | See "After an unexpected end" | Close; Open anyway |
| Connection lost | the page stays, at 0.52, and takes no presses; the client says it as it does today | | |
| iPhone, no place free | `<name>` is full | Too many people have it open on a phone. Try again in a while. | Try again |

The bar of "Getting ready" shows the share that came of what is fetched up to 70 %, then goes on to the end by an estimate. It is never empty and never goes back.

**The question before the first opening** of a plugin in a party. It is a dialog, not a page:

> **Open Word Duel in Night Shift?**
> Word Duel was made by Harbour Works and comes from this party, not from Parties. It will see your name, that you have its page open, and what you do on it.
> You are asked once for each activity in a party.
> Cancel, **Open**

For the two of our own the first sentence is "Poker was made by Parties, and Night Shift offers it." Whether a plugin is ours is known by the hash of a package that came with the server's release, never by the word "Parties" in its manifest: for any other file that names Parties as its maker the sentence is the one of foreign plugins.

**End for everybody** asks when more than the user is there: "End `<name>` for everybody?", "It stops for all 7 people in Lounge. If only you want to leave, close the page.", Cancel, End for everybody (danger). Alone in the channel it ends at once.

**The settings page:** loading shows the outline of three rows for `Wait` and later; failed says "Could not load the plugins." with "Try again"; nothing installed says "Nothing yet. Add one from a file." When a later list does not come, the page keeps the one it has and says nothing. Many plugins scroll in the list card. A host that turned plugins off (`enabled = false`): no entry "Plugins", no button "Activities". How each plugin stands, why one stopped and what the page says then is in the tables of "Party settings, "Plugins"".

| Control of the page | At rest or disabled |
|---|---|
| "Add from a file" | While a file is read or on its way from here, and while the server reads its plugins (`CHECKING`) |
| Switch, channels, settings, "Remove" | While the plugin is `CHECKING`. The switch and the channels also while it is `UNREADABLE` or `INSTALL_AGAIN` |
| Switch, "Approve", "Allow everybody", "Remove" in its dialog | From the press until the server answered. The switch stands where it was put, and goes back when it is refused |
| "Save changes" | Nothing was changed, a field is wrong, it is too much text, or a save is on its way (`Unsaved::Change` with its saving line) |

### As built: the line and the menu "Activities"

- **Why it did not start** is said by its kind, each in one line: "You may not start it here.", "It is not here any more.", "You are not in this channel.", "There is no room for it now.", "Too fast. Wait a moment.",
  "The connection was lost.", "The party did not answer.", and "It did not start. Try again." for the rest. The row says it no longer than it is so: "There is no room for it now." until an activity of the party ends, the others as document 21 has it (section 10.2). Where another member was first the row says nothing of it: that activity has its row, or it is over and "Start" is there again.
- **The question before the end** always has the number of now. When the others leave while it is open, it stays and says "It stops for the one person in Lounge.", or "Nobody is in Lounge now."
- **Who may not start** reads one of two things. "You may join here, but not start" is for who may use activities and not play sound, for that alone keeps somebody from starting and not from joining. Without the right to use activities it is
  "You may not use activities here". Somebody with four of their own running reads "You have 4 running. End one first."
- **The symbol** without a picture of the plugin is the piece of a puzzle, as on the page "Plugins".
- **The keyboard in the menu.** Where every row shows, it goes between the buttons. In a menu that scrolls the rows without a button are stops too, or they could not be brought into view, and it begins with the first row. Where nothing can be
  pressed and all of it shows, it stays on the button "Activities", and Escape closes.
- **A line comes and goes** as the row of a member under the channel does, with its motion (`Enter::Row`, `Exit::Row`).
- **The menu of a line** is 244 wide.

### As built: the page in its frame

- **The question before the first opening** has the sentence of foreign plugins for every plugin. The one for our own waits until a package comes with the server's release and there is a hash to know it by.
- **What the frame says beyond the table:** where there is no room for the page (too many are open, the plugin takes none now, no memory for its code) it is "There is no room for it now. Try again in a moment." with "Try again". A link to the plugin that
  was given up is "stopped answering". Nothing is offered to press while the page could not be opened anyway.
- **Whoever ends it for everybody** has their own page closed, whatever its frame said by then, and the frame says nothing to them. When somebody else does while the page is over for another reason, the frame says that from then on, as in the
  table: "`<who>` ended `<name>`" with its text and "Close".
- **A page that did not arrive** offers "Try again" only where that can help. What would be as wrong the next time (its files are broken, are of another plugin or break a rule) is "It does not work on this computer." without a button. One press
  is one new try, and the frame says at once that the page is made ready.
- **While nobody hears a press** the page stays at 0.52 and is no stop of Tab either, and no letter reaches a field in it: from the loss of the connection until the page is live again. When the party starts the plugin again, the frame says
  "Getting `<name>` ready" with "Starting again." in the place of the sentence, and has no bar: nobody knows how long it takes, and what was made ready is not made ready once more.
- **"End for everybody"** stays in the bar while the activity is there, also when the page is over for this user.
- **The line of a page that is over** is not lit, and is a button where the page can be opened anew.
- **The keyboard** goes to the frame when the button or the field that had it is gone, and from there with Tab into the bar. It shows no ring there, for nothing in it can be pressed.
  Where the page only broke off, it goes back to the same button or field, with the caret where it was, once the page is live again, unless the user went elsewhere or it is gone.
- **A page that closes** goes at once, as the last stream on the canvas does, and so does one beside pictures: they take its column at once, as they take the place of a stream that left.
- **The last press decides**, in whatever order the presses come and however late the party answers them, and nothing opens under a dialog, whichever it is. Who left the channel, or is on the way to another, is where they are going: the line of a page in
  the channel they left joins it again.
- **The sizes.** 688 by 448 in the smallest window is the page under its bar; with the bar and its line the frame is 688 by 492, and 1108 by 752 at 1440 by 900, both without the list of members.
- **The card that asks for a key** lies in the side panel, so it is never over a page.

### As built: a page beside the pictures

- **The widths.** With a gap of 8 the column is 400 on a canvas from 888 on, 340 from 828 on, and below that there is room for one of the two. At 1440 by 900 the canvas is 1108 (400 for the page, 700 for the pictures), and 832 with the members
  open (340 and 484); in the smallest window it is 688 or 412, so one of the two is there; at 2560 by 1440 it is 2228 or 1952 (400). The same width is always the same canvas, whichever way the window came to it.
- **Each press does what it says and leaves the other alone:**

  | Press | The page | The pictures |
  |---|---|---|
  | The line of the page, "Open", "Try again", a start of one's own that opens | comes | stay; a stream that had the whole screen is back in the window |
  | "Watch" | stays | only this stream |
  | "Add" | stays | this one too |
  | "Stop watching", and the arrow in the bar of a stream, which is called that beside a page too | stays | without this one |
  | "Close", "End for everybody" | goes | stay, with the whole canvas |
  | Escape, and a press on the channel that is on show | goes into its line and runs on | none: the tiles are back |
  | Back and Forward | stays: a page is no place of theirs. From the whole screen either one brings it back into the window and does nothing else | the streams of the place, behind the page where that was opened last and there is no room for both |

- **"Opened last"** is said by presses only: for the page its line, "Open", "Try again" and a start of one's own; for the pictures "Watch", "Add", "Bring it back" and the whole screen of a stream; the whole screen of a page is a press for the page. A change of the size of the window changes nothing of it, and neither
  do "Stop watching", "Close", Back and Forward.
- **What has no room stays open.** The sound of a stream goes on and nothing of its picture is fetched; a page runs on and nothing of it is drawn. Both are back by themselves when there is room. The way to a page without room is its line, which is lit.
  A page has no tile in the strip.
- **A page that is over needs its room.** One that ends where a stream has all of it is closed, as one in its line is, and the notice says who ended it. One that was over on show is closed too when it gives its room to a stream, by a press or as the window
  gets narrower: what its frame says would come back long after it happened. Its line opens it anew where there is one. The menu behind the three dots closes whenever the page is not drawn.
- **A double click does not reach the plugin with its second half.** A press that takes away what lay over the page, or makes the page larger, may leave the pointer on a button of it: "Stop watching", the way out of the whole screen, a dialog that closes. For
  half a second the page takes no press at that place, to 4 px for a mouse that stays there and 40 px for a finger. Everywhere else on the page, for a pointer that went elsewhere, and for two quick presses on the page itself nothing is kept from it.
- **A stream without room** says "Watching" in its tile, as one that is there, and has two buttons: "Watch", which brings it alone, and "Stop", the short word of "Stop watching", which the tile of 206 has no room for beside the first. The tiles of the other streams have "Watch" and "Add".
- **The strip** has a tile for every stream while a page is on the canvas, also for a single one that is watched: it is the only way to a stream without room, and a tile that was pressed stays where it is.
- **Behind a stream on the whole screen** the page keeps its place and its size, and does not hear of the size of the monitor.
- **The keyboard.** Tab goes over the pictures, the page and the strip. Who is in the page stays there when a picture comes beside it or goes. When what has the keyboard is not drawn any more for want of room, the keyboard goes to what has the canvas.
- **Motion.** A picture that comes beside a page comes as beside another picture, and one that goes fades. The page has its new width at once. With less motion all is at once.

### As built: a page on the whole screen

- **The button** is in the bar at every width: before "End for everybody" in the wide one, before the three dots in the narrow one. On the whole screen `Icon::FullscreenExit` is in its place. A page that is over has none: it has nothing to show there.
- **It is the whole screen of a stream**, with the same command, and the window fills the monitor it is on by the same rules. Nothing of the client is around the page: the bar lies along the upper edge, 44 and its line, without a corner or a line around the
  two, and the page has all of the rest. At 2560 by 1440 that is 2560 by 1395.
- **One thing at a time has it, and who asks last.** The button of a page takes it from a stream, and that of a stream from a page. "Watch", "Add", "Bring it back", the line of a page, a start of one's own that opens: what a press asks for would lie under
  the page, so the window is back. "Stop watching" is no such press.
- **What leaves it and keeps the page:** the button, Escape, Back and Forward. They do that and nothing else; the next Escape puts the page into its line. Escape in a field of the page is the client's too, as on the canvas.
- **What leaves it with the page:** its end, "Close", "End for everybody", another channel or none, another view or party. What the frame of a page that is over has to say stands in the window. It does not fill the screen again by itself.
- **A lost connection** dims the page where it is, and so does a plugin that starts again: the whole screen stays, and the way out with it.
- **Over it** lie questions, dialogs and notices, and Escape is about them first. Under it nothing is seen, so no picture of a stream on the canvas is fetched; the sound goes on, and a stream in a window of its own is left alone.
- **The keyboard** is where it was, there and back: in the same field at the same letter, or on the same button of the page. From the bar it is on the button that leads back.
- **The presses.** The pointer rests while the window becomes another one under it. For half a second the place of the press that did it takes nothing, neither on the page nor of the window: the bar lies where a window that fills the monitor has its own buttons,
  and twice on "Close" would end Parties. Every other press is heard, also while the window is on its way.
- **Motion.** None: the page is there at once and back at once, as a stream is.

## Behaviour

**Narrow windows.** Settings page: the detail card keeps at least 480; below that the list card goes to 220. The smallest window still has room for both. The field of a setting goes under its words when the detail card is below 560.

**Keyboard.**

| Where | Keys |
|---|---|
| Line under the channel | A stop between the channel and its people; Enter opens; the menu key or Shift+F10 opens its menu |
| Menu | Opens with the focus on the first button; Up and Down go between the buttons; Escape closes and gives the focus back |
| The page | Tab goes from the bar into the page and out of it again; the order is that of the nodes. **Escape in the page belongs to the client:** the whole screen goes back to the canvas, the canvas to the tiles. The page stays open there, and the line shows it as open. While the card of a link is up, Escape closes the card and nothing else |
| Plugin list | Up and Down choose, Tab goes to the detail |

The global shortcuts (mute, push to talk) work while a page has the focus, also in a text field, as they do elsewhere.

**Names for assistive technology.** The frame is a region named "`<name>`, activity started by `<who>`". The line: "`<status>`, activity in `<channel>`, open". The switch is called "`<plugin>`", without ", on". The control already says whether it is on. Buttons without words: Own window, Bring back, Whole screen, Leave the whole screen, Close `<name>`, Volume of `<name>`. A change of the status line is not announced. An end by somebody else is, politely.

**Motion.**

| What | How | Less motion |
|---|---|---|
| A page opens on the canvas | As a stream: `Enter::Tile`, `duration::BASE`; the pictures move to their new places in the same time | At once |
| A page closes or ends | `Exit` of a stream; what remains takes its room | At once |
| Menu, dialog, sheet | as today (`Enter::MenuBelow`, dialog, `Enter::Sheet`) | fade |
| A line comes and goes | fade, FAST; the rows below move, BASE | At once |
| What the frame says | Fades over the page, FAST | the same |

The column of a page changes its width once, when the first picture comes or the last one goes, and not while anything is dragged.

## Commands

| Action | Command |
|---|---|
| Start | `StartActivity` (plugin, channel). Before the first opening, and only after "Open" |
| Open, Close | New: `OpenActivity`, `CloseActivity`. They open and end the plugin stream, so they are commands and not only view state |
| "Open" in the question | New: `TrustActivity` (party, plugin), kept as a setting of the user |
| End for everybody | `EndActivity` |
| Volume | New: `SetActivityVolume` (party, plugin), local, beside the volumes of members |
| Own window, Bring back, Whole screen | The ones of the streams, with an activity as what is meant |
| Anything on the page | `PluginInput` (view, key, what). Not a link: the plugin does not hear of it |
| A link of the page, and what the card offers | New, see "A link on a page" |
| Open anyway | `OpenActivity` that says the person wants it all the same, see "After an unexpected end" |
| Choose a file | New: read it here (`read_plugin`). Nothing is sent |
| Approve and add, Approve and update | New: send and approve it (`add_plugin`: `InstallPlugin`, the file, `ApprovePlugin`); for a new plugin `EnablePlugin` after that |
| Stop | New: gives up the reading or the sending. Cancel in the dialog changes only the view |
| Approve and turn on; Approve | `ApprovePlugin` with what the list shows; then `EnablePlugin` for a new one, and nothing for an update |
| Save changes | `ConfigurePlugin` with all that changed |
| Channels, the switch, Remove | `SetPluginChannels`, `EnablePlugin`, `RemovePlugin` (with "keep its files") |
| The page opens | `ListPlugins` in the language of the client; again every 10 seconds while it is seen, after every change from here, and at once when `PluginChanged` or `PluginRemoved` comes, so that "Getting ready" does not stay behind |
| Allow everybody | The command that sets a role, with `UseActivities` for the role everybody has |

Only view: the open menu, the chosen plugin in the list, changes that are not saved, the open volume.

## Assets

Icons that exist: `Music`, `PopOut`, `PopIn`, `Fullscreen`, `FullscreenExit`, `Speaker`, `Plug`, `File`, `Trash`, `Globe`, `Chat`, `Plus`, `Close`, `More`, `CaretRight`. New ones, all Phosphor regular: `Activities` (`SHAPES`), `PokerChip` (`POKER_CHIP`), `SkipForward` (`SKIP_FORWARD`), `ArrowOut` (`ARROW_SQUARE_OUT`), `SignOut` (`SIGN_OUT`), `Puzzle` (`PUZZLE_PIECE`) for a plugin whose own picture is not there yet. "Read messages" has `Watching`. The chat and Storage take `Reply`, `Storage`, `Trash` and
`CaretDown`, which exist; a link of a page takes `ArrowOut`.

A plugin's `icon.png` stands in the signs of 34, 40, 44 and 48, filling them, radius/chip or radius/control. In the line and in the bar (16 and 18) it is drawn in its own colours, not in the accent. The drawing shows symbols there because our two have them.

## A message of a plugin in the chat

A plugin may have the name of a member, and even that member's picture. Two things tell them apart, and both are the client's: **a member is always round and a plugin always square**, and beside
the name of a plugin stands the word "Plugin".

```text
Row, gap 12                            the message as it is today
  picture 36 by 36, radius/chip, one line menu_line inside, over the picture
  Column flex 1, gap 3
    Row, gap 8, align center
      Text BodyStrong, text            the name; shrinks, one line, cut with an ellipsis
      mark                             never shrinks
      Text Micro, text_muted           the time, then "edited" and the pin as today; none of them shrinks
    message                            Body, as today
```

```text
mark: Row 18 high, hug, padding 0 6, radius/chip, one line menu_line inside, no fill
  Text Control, text_secondary         "Plugin", 12/500/16
```

**On a phone the word has the role Micro**, which is 12/500/16 there. Control is 14/500/20 on a phone: that is larger than the name in an answered line and in the head of the menu (13), and higher than the mark.
The mark is the same everywhere: 18 high, its word 12, never larger than the name beside it.

| Where a name of an author stands | Picture | Mark |
|---|---|---|
| A message (desktop) | 36, radius/chip | after the name, gap 8 |
| A message (phone, `chat/message.rs`) | 36, radius/chip, in its place of 44 | after the name, gap 8; the name is BodyStrong of the phone |
| The line of the message that is answered (desktop) | 16, radius 4 | after the name, gap 6, before the excerpt |
| The same on a phone | none, as today | after the name, gap 8. Name and mark together have at most half of the line, as the name alone has today |
| The lists of pinned and of found messages | 28, radius/chip | after the name, gap 8 |
| "Replying to `<name>`" over the field for a new message | none | after the words, gap 8 (not drawn) |
| The head of the menu of a message on a phone | none | after the name, gap 8 (not drawn) |
| The viewer of pictures, second line of its bar (desktop) | 28, radius/chip | after the name, gap 6, then "Today, 21:20" after another 6, all Caption `text_secondary`. For a plugin the line is these three parts and has no "·"; for a member it stays one text (not drawn) |
| The viewer of pictures on a phone, the chip with who sent it | 28, radius/chip | after the name, gap 8, in the first line; the second stays (not drawn). What is read out says "`<name>`, plugin" in place of the name |

- **What is cut is the name, never the mark.** The order in which a narrow line gives way: the excerpt of an answered message, then the name down to its first letters. Mark and time stay whole.
- **The client puts the mark there, never the plugin.** It hangs on `ChatMessage::plugin_id`, not on the name. A plugin or a member with the name "Plugin" changes nothing of that. `ReplyReference` has
  the same id (`plugin_id`), and the lists of pinned and of found messages have the messages themselves.
- When the message that is answered is not loaded, the line has no name and no mark, as today.

| State | Picture |
|---|---|
| The icon of the plugin is there | `icon.png`, filling the square, under the line |
| Not there yet, or the plugin brings none, or it cannot be read | `Puzzle` 20 `text_secondary` on `control` (11 in the picture of 16, 16 in that of 28). It takes the place of the letter that stands there today |
| The plugin does not run in the party now: it was removed, it is turned off, it is starting, or it is being updated | `Puzzle` at 0.55 with its square and line, as the picture of somebody who is offline. Name and mark stay as they are. A member's client is not told which of them it is, so all look the same and nothing says "removed". One whose activity is still there keeps its icon meanwhile. When it runs again, it has its icon again, without a motion |
| The icon comes while the message is on show | it takes the place of the symbol at once, without a motion |

**The mark is no button**: no hover, no focus, no pressed, no tooltip. The picture and the name of a plugin lead nowhere either, and have the usual pointer. The menu of the message is the one of today,
without "Report". The mark has no colour of the light, so it looks the same in all eight; the drawing shows Night and Honey.

**For assistive technology** the name of the message is "`<name>`, plugin, `<time>`". The answered line has no name of its own, for that would be read in place of the excerpt: it is read by what stands in it, which is
the name, "Plugin" and the excerpt. The picture has no name of its own either.

**Commands:** none that are new.

| Key | Text |
|---|---|
| `chat-plugin` | Plugin |
| `chat-plugin-author` | { $name }, plugin |

## A link on a page

The words of a link are the plugin's and can say anything. So a press opens a card that says where it leads, and only "Open" there goes to the browser. This holds for every link of every page without an
exception, those of our own two plugins too ("SoundCloud", "Register at SoundCloud").

### The link

```text
Row 28 high, hug, no padding, gap 6, radius/chip; its words are in line with the page
  Text Body, accent_text               the words of the plugin, one line
  icon ArrowOut 14, accent_text
```

| State | Look |
|---|---|
| At rest | as above |
| Hover | a line under the words, the hand |
| Focus | the line, and the ring of 2 in `focus_ring` around the words, as with every bare line of text |
| Pressed | the line, content at 0.72 |
| The page takes no presses (connection lost) | none of these |

A page may give the words another role and colour, as music does with "SoundCloud" (`caption`, `quiet-ink`). Icon and line then have that colour too, and it stays under the pointer: a page chose it for the
ground it lies on, where the accent might not be readable. The line says that it can be pressed. (The set "SoundCloud link" in the design file is `text_muted` and turns to the accent instead; what is written here counts.)
The icon, the ring and the pressed look are the client's. On phones the place of the link is 44 high, the words are Body of the phone unless the page gives a role, and the icon is 16.

**A link is cut last.** Where a row has too little room, the texts beside a link give way first, down to nothing, and only then its own words are cut with an ellipsis. The icon is never cut.

### The card

It lies in the middle of the page, over a `scrim` that covers the page and **not the bar above it**: whole screen, the three dots and the cross stay in reach. The rest of the window is not covered and goes on.

```text
Column 480 wide, or the page less 32; padding 24, gap 12; menu as a dialog, radius/panel, one line menu_line, shadow/menu
  Text HeadingPage, text               "Open this page in your browser?"
  Text CodeLarge, text                 the host, alone; margin 4 above; wraps at any letter
  box                                  fill, field, one line, radius/control, padding 12; as high as the address, at most 152, then it scrolls
    Text Code, text_secondary          the whole address, wraps at any letter
  notice                               only for other letters, see below; padding 12, gap 2, radius/control
  Row, gap 8, margin 8 above
    plain button 34                    "Copy address"
    space
    plain button 34                    "Cancel"
    filled button 34                   "Open"
```

- **Least page, 340 by 404:** below a width of 420 of the page the padding is 16 and the last margin 4; the card is then 308 wide and its three buttons still fit side by side. Card and page keep 16 between them at every
  side. When the content is higher than that leaves, everything above the buttons scrolls as one and the buttons stay.
- **What is shown is what is opened.** The address stands as the plugin gave it, whole, up to 2,048 bytes, and is never shortened with an ellipsis. `is_link` has refused every other scheme and letters that turn
  the direction of the text; it is asked again before the browser is.
- **The host** is what is between `//` and the next `/`, `\`, `?` or `#` (a browser reads `\` as `/`), without a name and password before an `@` and with the port if there is one. So `https://parties.app@harbour-works.example/` shows
  `harbour-works.example`.

**Other letters.** A host may have letters that are not ASCII, and the browser then goes to another spelling of it that begins with `xn--`. The code computes that form with the same rules the browser has
(`idna` is in the workspace already through `url`); it is never put together by hand and never taken from the plugin.

| The host | The notice |
|---|---|
| Only ASCII | none |
| Other letters that imitate none: every part of the host stays within one alphabet and is not made of look-alikes alone ("müllers-cafe.example") | `block` with its line: "Your browser goes to" Caption `text_secondary`, the form with `xn--` Code `text` |
| Letters that pass for others: a part mixes Latin letters with those of another alphabet, or is made only of letters of another alphabet that look like Latin ones | `warning_fill`, `warning_line`: "Look closely at this address" LabelStrong `warning_text`; "Some of its letters are from another alphabet and only look like the ones you know. Your browser goes to" Caption `text_secondary`; the form with `xn--` Code `text` |
| The form cannot be computed | the link opens nothing and the card does not come; the page has given a wrong address |

The rule has one home, beside `is_link` in `parties_proto::links`, and tests with both kinds. "Open" stays possible in every row: the card says what it knows and forbids nothing.

### States of its parts

| Element | Hover | Pressed | Focus | Disabled |
|---|---|---|---|---|
| Copy address, Cancel | `control_hover` | 0.72 | ring inside, `focus_ring` | does not exist |
| Open | the hand only, as every filled button | 0.72 | ring inside, `on_accent` | does not exist |
| Address that scrolls | scrollbar 4 as elsewhere | | ring inside, `focus_ring` | |
| Address that fits | is no stop | | | |

The text of the address can be selected with the pointer.

### Behaviour

- **A second press.** For the first 480 ms (`motion::WORD_RESTS`) after the card came, "Open" takes neither a press nor a key. So the other half of a double click on the link, or an Enter that is held, opens nothing.
  The button does not look different in that time.
- **Open** closes the card and gives the address to the browser of the system. If there is none, the notice of today says so (`link-not-opened`). The page stays as it is.
- **Copy address** puts it on the clipboard with the notice "Address copied"; the card stays.
- **Escape, "Cancel", or a press beside the card** (on the page, not on the bar) opens nothing and closes the card. After each, also after "Open", the focus is on the link again. If the plugin took the link away
  meanwhile, it is on the first stop of the page, and without one on the cross of the bar.
- **The card belongs to the page it came from.** It closes without opening anything when the page ends for whatever reason, is closed, restarts, or goes to another place (own window, whole screen). What the
  frame then says comes in its place. It stays when the plugin only draws something else under it, and then still shows and opens the address that was pressed.
- One card for each page at a time; while it is up, the page takes no presses and goes on drawing under the scrim.
- The plugin is told neither that the link was pressed nor what became of it.

**Keyboard.** Enter on the link opens the card with the focus on "Open". A card the pointer opened shows no ring until the first Tab. Tab goes through the address, if it scrolls, "Copy address", "Cancel", "Open", and
round; it does not leave the card. On the address the arrows, Page Up, Page Down, Home and End scroll. The global shortcuts work.

**Motion.** `Enter::Dialog` and `Exit::Dialog`, the scrim with `Enter::Layer`; with less motion a fade.

**For assistive technology.** The link: "`<words>`, opens in the browser", a link. The card: a dialog named by its title, described by the host, the notice and the address in this order. The box: "Address".

**On a phone** the card is the sheet every question is there (`phone-frame.md`), over the whole screen with its tab bar: title HeadingLarge, host CodeLarge, address Code in a box of at most 184, notice with
Title, Detail and Code, then wide buttons of 52 under each other, gap 8: "Open" filled, "Copy address", "Cancel". It goes down by a finger, by a tap beside it and by the way back, and each means "Cancel".

**Contrast**, worked out by hand from the colours laid over each other, because the check of the drawing could not measure all of it:

| Text | On | Ratio |
|---|---|---|
| Title and host, `text` | the card, #1A1F27 | 15.1 |
| Address, `text_secondary` | `field` over it, #272C34 | 8.8 |
| Title of the yellow notice, `warning_text` | `warning_fill` over it, #2C2C28 | 10.2 |
| Its words, `text_secondary`, and the `xn--` form, `text` | the same | 8.8 and 12.8 |
| Copy address, Cancel, `text` | `control` over it, #2C3138 | 11.9 |
| Open, `on_accent` | `accent` | 13.0 |
| Address on a phone | `field` over the sheet #161D26 | 9.1 |

The card of the client is glass and lets something through. Over a page that is all white, under the scrim, the address still has 7.1. The other seven lights change only `accent`, which was not worked out for them here;
the filled button is today's.

### Commands

| Action | Command |
|---|---|
| Press on a link | New: `AskPageLink` (page, address): shows the card. The engine hands the link to the client (`Acted::Open`) |
| Open | New: `OpenPageLink` (page): opens what the card shows, by the way of `OpenLink`, and closes it. The rest of 480 ms is a rule of this command, not of the button |
| Copy address | New: `CopyPageLink` (page), with the notice `copied-address` |
| Cancel, Escape, beside it | New: `LeavePageLink` (page) |

All are state of the window; nothing goes to the party. The card is a layer of `model::layer`, above the page and below the dialogs of the window.

| Key | Text |
|---|---|
| `page-link-title` | Open this page in your browser? |
| `page-link-open` | Open |
| `page-link-copy` | Copy address |
| `common-cancel` | Cancel (exists) |
| `copied-address` | Address copied (exists) |
| `link-not-opened` | exists |
| `page-link-goes-to` | Your browser goes to |
| `page-link-alike-title` | Look closely at this address |
| `page-link-alike` | Some of its letters are from another alphabet and only look like the ones you know. Your browser goes to |
| `page-link-address` | Address (only for assistive technology) |
| `page-link-out` | { $words }, opens in the browser (only for assistive technology) |

## After an unexpected end

When Parties ended by itself while the code of a page was open or being made ready, that page is not opened again without the word of the person. What ended Parties is not known: it may have been the plugin, another
part of Parties, or the computer. So the page asks, and blames nobody.

It is what the frame says, in the middle of the page, and no dialog. Nothing is fetched and nothing runs before the answer.

```text
Column at most 440 wide, padding 24, gap 4, align center
  Text Title, text                     "Open Poker again?"
  Text Body, text_secondary, centred   the sentence; wraps
  Row, gap 8, margin 12 above
    plain button 34                    "Close"
    plain button 34                    "Open anyway"
```

| When | Title | Text |
|---|---|---|
| Its page was open | Open `<name>` again? | Parties ended unexpectedly while `<name>` was open. It may have been a power cut, or something else. |
| Its code was being made ready, or waited for that | Open `<name>` again? | Parties ended unexpectedly while `<name>` was getting ready. It may have been a power cut, or something else. |

- **The engine says which of the two it was** (`PartiesEnded`, `during`), for its note holds that beside the version and the hash of the code. It names the code as well, and "Open anyway" gives that name back
  (`RunPage::all_the_same`).
- **It is asked when the page is opened**, and never by itself at the start of Parties: no page opens by itself. If several were open, each asks when it is opened.
- It is asked of the code, not of the activity: the same plugin in another channel asks as well. An updated plugin does not ask, nor does another version of Parties.
- **Neither button is filled**, for Parties recommends neither. No checkbox "Do not ask again".
- **Close** closes the page for the user, as the cross in the bar does. The activity goes on, and the next opening asks again.
- **Open anyway** opens it at once and goes on with "Getting `<name>` ready" where that is due. If Parties ends again, it asks again.
- The question whether to open a plugin of this party at all comes before this one, if it is due.
- In the least page of 340 by 404 the text is the width of the page less 48; both buttons still fit side by side.

| Element | Hover | Pressed | Focus | Disabled |
|---|---|---|---|---|
| Close, Open anyway | `control_hover` | 0.72 | ring inside, `focus_ring` | does not exist |

**Keyboard.** A page that a key opened has the focus on "Close": Enter pressed twice must not be what opens it. Tab goes to "Open anyway" and on into the bar. Escape does what it does on every page.

**For assistive technology.** Title and sentence are read out politely when they come, once; the group has the title as its name. The buttons: "Close `<name>`", "Open `<name>` anyway".

**On a phone** the same stands between the head and the tab bar: Title and Body of the phone, padding 24 32, gap 6, margin 14 above the buttons, these 44 high with padding 0 18. An iPhone shows it once finished pages are built
there, if its engine can say it at all: there the code runs on the server.

| Action | Command |
|---|---|
| Close | `CloseActivity` |
| Open anyway | `OpenActivity` with "all the same" (`RunPage::all_the_same`) |

| Key | Text |
|---|---|
| `activity-ended-title` | Open { $name } again? |
| `activity-ended-open` | Parties ended unexpectedly while { $name } was open. It may have been a power cut, or something else. |
| `activity-ended-ready` | Parties ended unexpectedly while { $name } was getting ready. It may have been a power cut, or something else. |
| `activity-ended-anyway` | Open anyway |
| `common-close` | Close (exists) |

## Storage

The card "Picture cache" of the client's settings becomes "Pictures and plugins", for both lie in the same files under the same limit. Its build stays (`settings_storage.rs`): only texts change, and the line under "In use"
says two numbers.

```text
card, padding 28
  Text HeadingPage, text               "Pictures and plugins"
  Text Detail, text_muted              what is kept, and why
  Row, at least 44 high, gap 16        "Keep up to" Label, hint Caption text_muted | list field 148 by 44, icon Storage 16
  line
  Row, at least 44 high, gap 16        "In use" Label, what is kept Caption text_muted | plain button 34 with Trash 13, "Clear"
  line
  Text Caption, text_muted             the encryption, as today
```

**What the line under "In use" says:**

| Kept | Text | List | Clear |
|---|---|---|---|
| Pictures and plugins | 96 MB in 412 pictures, 23 MB for plugins | on | on |
| Only pictures | 96 MB in 412 pictures | on | on |
| Only plugins | 23 MB for plugins | on | on |
| Nothing | Nothing kept right now | on | off |
| Parties has no place to keep files | Nothing is kept on this computer | off | off |

- Something of which there is nothing is not named: never "0 pictures" and never "0 MB for plugins".
- Parts of plugins are not counted as pictures: what the engine says today is one number for all files (`CacheUsage`). It needs both kinds apart, files and bytes. The folder knows them by the ending `.plugin`.
- "For plugins" is icons, texts, assets and code of the plugins of all parties, not what a plugin keeps on the server.
- Off is as today: at 0.45, no stop for the keyboard, deaf.

**Clear** removes both at once and without a question, as today: all of it is fetched again when it is needed. A page that is open stays open and keeps its pictures; it is fetched again at its next opening. The line then says
"Nothing kept right now", and the focus, which was on "Clear", goes to the list.

| Element | Hover | Pressed | Focus | Disabled |
|---|---|---|---|---|
| List of limits | the hand only, as today | 0.72 | ring inside, `focus_ring` | 0.45 |
| Clear | `control_hover` | 0.72 | ring inside, `focus_ring` | 0.45 |

**Keyboard:** the list, then "Clear". **For assistive technology:** the list is "Pictures and plugins, keep up to, 512 MB"; the button is "Clear pictures and plugins". A change of the numbers is not announced; "Nothing kept right now"
after "Clear" is, politely.

**On a phone** (`you/storage.rs`) the panel has "In use" Label and the same line in Detail `text_muted`, and the wide button "Clear", 52. There is no limit to choose, as today. Without a place to keep files the line
is alone, Body `text_secondary`: "Nothing is kept on this phone."

**The row "Storage" on the page "You"** says only how much it is together: "119.4 MB", the bytes of both added first and then written as a size. No count and no words, for the page behind it has them. While nothing is
kept it says "Nothing kept right now", and without a place to keep files it has no value.

**Commands:** those of today, `OpenList(PictureCacheLimit)` and `ClearPictureCache`, whose names then say too little: `StorageLimit` and `ClearStorage`.

| Key | Text |
|---|---|
| `storage-pictures` | Pictures and plugins |
| `storage-pictures-hint` | Pictures you have seen and the plugins of your parties, kept so they show at once next time. |
| `storage-keep-hint` | When full, what you have not used for the longest goes first. Plugins take half of it at most. |
| `storage-pictures-kept` | { $size } in 1 picture; { $size } in { $count } pictures (exists) |
| `storage-plugins-kept` | { $size } for plugins |
| `storage-both-kept` | { $pictures }, { $plugins }: the two before, in this order. A key of its own, so that a language can join them in another way |
| `storage-not-kept` | Nothing is kept on this computer |
| `phone-pictures-not-kept` | Nothing is kept on this phone. |
| `storage-clear-name` | Clear pictures and plugins (only for assistive technology) |
| `storage-keep`, `storage-in-use`, `storage-clear`, `storage-encrypted`, `storage-nothing-kept` | as they are |

---

# Part two: the plugins

Colours, sizes and places here belong to the plugin. Fonts, focus rings, hover and the names for the keyboard are the client's (document 21, section 5.2).

## What a page has for this

These things `client.wit` got for the drawings; each is small and general.

| What | Values | Who needs it, and what would happen without |
|---|---|---|
| Three more text roles | `label` = Label (13/500/17), `detail` = Detail (13/400/17), `strong` = BodyStrong (14/600/18). The five there are: `title` = HeadingLarge, `heading` = Title, `body` = Body, `caption` = Caption, `number` = BodyStrong with figures of one width. On phones the same roles of the phone | Every list. Without them names and their second lines are equally heavy |
| A list whose rows can be moved | On `scroll`: `movable: bool`. Input `moved-to(key, before)`: the row, and the row it is to stand before, none for the end; a neighbour means the same on a page the plugin drew meanwhile, and a number would not. The row may stand there already, when it is put back. The client draws the lifted row, the line where it lands and the keys Alt+Up and Alt+Down | The queue. Without it: buttons "Up" and "Down" in each row |
| An icon and a clear button in a text field | `text-field.icon: option<string>`, `clear: bool`; the label shows as the placeholder while the field is empty | The search. Without it: the label above, and a button beside the field |
| A name for whoever does not see it | `node.name: option<text>`, on every node: read in place of what stands there. Without one a picture and a symbol are decoration. On a row, a column, a stack, a scene and a scroll it makes a group | The cards: without it nobody who cannot see them can play. The seats, the pot, the rows of the queue, the cross in each |
| A button of a symbol alone | `button.bare: bool`: the label is its name and the hint under the pointer, and is drawn when the client does not have the symbol. The hint is one line of at most 60 characters, ends in an ellipsis if there is more, and stays 6 inside of the page; a page with no room for it has none. Its words are never dimmed, also when the button is. | The cross of a track, of the panel "Session" |
| A text that is announced | `label.said: bool`: read out when it changes, politely, at most once a second, also when nobody can see it (`opacity` 0) | "Your turn", "You win 2,160", "Night Bus Home was added" |
| A moment in a text | An argument `moment` of a message: `time`, `day` or `day-and-time`, written by the client in the zone of its user | "Since 20:14", "Plays at", "No track can start before 22:40". Without it: nobody can say a time of day, for a page is not told the zone |
| Where the lines of a text lie | `label.align`: `start`, `center`, `end`, for each line of a text that wraps and for the only one in a wider node | "Make the window larger, or stop watching a stream...", "Search for a track or paste a link..." |
| A role for a link | `link.role`: one of the text roles | "SoundCloud" beside the artist. Without it: every link is Body |
| Padding for each side | `padding: tuple<f32, f32, f32, f32>` | Everywhere. Without it: empty nodes that only take room |
| Two shadows | `shadow: option<shadow>`: `small`, 3 down with 8 of blur (`shadow/card`), or `large`, that of a menu | The cards on the cloth have the small one. The large one is for what floats: a row that is lifted, the panel "Session" over the table. A cover has none |
| A hint and a notice in the manifest | `[[setting]] hint`, `[plugin] notice`: keys of `l10n`, by the rule of the other texts | The settings page. SoundCloud's terms have to stand there (document 21, section 12), and no other field of the manifest can hold them. The page gets both in the language of the client, as the names of settings and choices, or in English where the plugin has no other |

**Buttons.** The label of `primary` is LabelStrong (13/600), that of `normal`, `quiet` and `danger` is Label (13/500), as on the buttons of the client; on phones all four are LabelStrong, as the wide buttons there. A
button that is off is at the client's 0.4 (the drawing has 0.45), always, however many of them a page has. Only the words and the symbol of a `primary`
one are at 0.7, in `text` or in the ink the page gives: at 0.4 they could not be read on the pale accent. Whoever gives a
button a fill gives it an ink too.

**Colours.** A page has two inks, `ink` = `text` and `quiet-ink` = `text_secondary`. What the drawings of a page have in `text_muted` is `quiet-ink`. `line` is the client's `divider`, also around a block.

`clock` gives `m:ss`. So a text beside it reads "Your turn" and then `0:06`; in the drawing the two stand as one line, which is a `row`.

**Already there, and enough:** the ring around a picture (`progress`, `ring`, `left`), what is dimmed (`opacity`), chips that slide (`motion`), cards that come from the deck (`entrance`), plates and plain shapes (`fill`, `border`, `radius`).

### What the types do not say

Each thing of the two plugins was held against the types on 2026-12-31. These are drawn or described below, and a page says them otherwise or leaves them to the client:

- **A time that runs in the middle of a sentence** ("Nora has 0:06 to call with the last 1,880", "kept for 4:12."). `clock` is a node of its own and does not flow with the words. The plugin gives the
  sentence anew every second, with the time as a text.
- **Figures in groups and with a sign** ("2,160", "+2,160"). A number in a message is shown plain, `2160`. The plugin writes the figure itself and gives it as a text; the number beside it still chooses the form of the word.
- **The handle of a row as a thing of its own.** Rows of a `movable` scroll can be moved; at which part one takes them is the client's, and it calls the row by its name. The symbol of the handle can be drawn; it has no
  name of its own.
- **An order for Tab that is not the one of the nodes,** which is the one they are drawn in: the slider before Least, Half and All in, which stand above it; and Fold before "Session", which on the upright page stands in the head.
- **Where the focus goes:** from the last row to the search when it is removed, into the panel "Session" when it opens; and that nothing under that panel is reached while it is open. A page can take the buttons under it away. What has the focus and is gone hands it on by a
  rule of the client (document 21, section 17, step P4): to the next in the same list, or else to the one before, and from an empty list to the page.
- **Up and Down from row to row** in a queue whose rows this person may not move: only a `movable` one is a list with keys.
- **How something leaves, and how the others follow.** There is an `entrance` and no exit, so the next cover can come up and the last one is gone at once. `motion` brings a thing to a new `place` in a scene only; the rows of a column do not glide up when one
  leaves.
- **"Sit down" as one button in the form of a disc and a plate.** A button is a label with a symbol, or a picture. The disc is drawn, and the button stands under it.
- **A text that is only for those who see it** (the bet in front of a seat, whose name says it already). It is so with an empty name, or in a group.
- **Room for what lies outside a node.** The ring of whoever speaks and the ring of a link are drawn around them, and a scroll and everything with a `radius` cut what they hold. So a page leaves at least 4 between them and such an edge.
- **Room for the scroll bar.** It is the client's thin one and lies over the content. Under a row that scrolls sideways a page leaves 8 in the scroll; in a queue no text and no symbol stands in the last 8 at the right.
- **Something dimmed as a whole.** `opacity` makes each thing in a node paler for itself, so where two of them lie on each other the lower one shows through a little. A page dims the picture and leaves plate and words as they are. What lies directly in a scene is dimmed as one, 64 things of a page at once.
- **A line wider than 1.** `border` has a colour and no width. The rim of the table is one line of 1 in its scene, or a second shape behind the cloth.
- **A card that turns over.** A thing turns in its plane only. One lays the face over the back with a higher `above`, or has the next page show the face, which is there at once.
- **How a colour goes over into another.** What a new page changes is there at once: colours, lines, opacity and fills do not blend. Only what the person does (hover, press, focus) blends, on that one control.

**What a page is not told:** where the pointer is. So the handle and the cross of a track are always seen by whoever may use them, and do not appear under the pointer.

## Poker

### Which page for which place

The page picks by `context.place`:

| Place | Page |
|---|---|
| From 640 by 520 and wider than high | **Wide.** The scene, the bar below it. The balance beside it from 1,040; below that behind the button "Session" |
| From 360 by 630 | **Upright.** Beside a stream (400 by 708) and on phones (390 by 639) |
| From 340 by 404 | **Small.** No table: the others in a row, the cards, the pot, the own cards, the bar |
| Less | "Poker needs more room", "Make the window larger, or stop watching a stream. The page can also fill the screen.", and "Your turn, 0:06" above it when it is |

**As built, in the window:** at 1440 by 900 it is the wide page, with the balance beside it, or behind "Session" when the members are open (832 wide). In the smallest window (688 by 448, or 412 by 448 with the members) it is the small one: the wide one needs 72 more in height.

What goes first when it gets narrower: who watches, the balance, the empty seats, the picture of the table, the stacks of the others. Never: whose turn it is and how long, the pot, one's own cards, the buttons.

### Structure, wide

The page is 1108 by 708 in the drawing, ground `poker/room_a`.

```text
Row, padding 12, gap 12
  Column fill, gap 12
    Scene 848 by 576            grows and shrinks as a whole
    Turn bar or Say bar         96 high, for fingers 112
  Session                       224 wide, as high as the page less 24
```

Places in the scene, as the left upper corner in the page; seats are 116 by 108, cards 78 by 109:

| What | Where |
|---|---|
| Table (704 by 440) | 82, 78 |
| Seats of six, from the upper left, clockwise | 180, 50; 376, 50; 572, 50; 718, 236; own seat 224, 444; 34, 236 |
| Cards on the table | y 226; x 219, 307, 395, 483, 571 |
| Pot | chips 352, 346 (90 by 48); word and amount 450, 352 |
| Own cards (176 by 142) | 346, 402 |
| Own hand and time | 530, 502, 46 high |
| Bets | about 116 from the seat, towards the middle |
| Dealer | disc of 22 at the corner of the plate |

- **The user always sits at the lower side**, whichever seat they took. The others keep the order in which they act.
- **Two to six players:** six seats. **Seven to nine:** three above, two at each side, and two below, the own one at the left. Seats that are free are not shown then, unless somebody can sit down.
- A **seat** is the picture (64), the plate under it (name Label, chips Detail) and, on whoever is next, the ring (78) in `poker/turn`. The picture is an `avatar`, so the ring of speaking comes from the client by itself. It is there at once and gone at once, without a fade.

| Seat | Look |
|---|---|
| Plays | Picture, plate, two cards face down beside it |
| Next | The ring runs out over the time to act |
| Folded | Picture at 0.28, "Folded" over it, no cards |
| All in | "All in" on the plate in `poker/turn` in place of the chips |
| Lost the connection | Picture at 0.28, "Away" and the time that is left of the five minutes |
| Won | Line in `poker/turn` around the plate, "+2,160" in `poker/won` |
| Free, and one may sit down | Dark disc with a plus, button "Sit down" |
| Free, and one may not (one sits already) | Disc with "Free" |

**The bar** takes one of two forms, with the same height, so the table never jumps:

- **Turn bar:** Fold 92, Call 116 (primary; "Check" when there is nothing to call), a line, "Raise to" with Least, Half the pot and All in (28 high) over the slider, "Raise to 960" 128. The slider goes in steps of the small blind. "Raise to" never raises less than allowed. With too few chips to raise only "All in" stands there. Raise is not primary: the main button is the one that is right most often.
- **Say bar:** one line BodyStrong, one line Body, at most two buttons.

| Moment | Says | Buttons |
|---|---|---|
| Nobody sits | The table is open. Two people are enough to start. Everybody gets 2,000 play chips; they are worth nothing. | Sit down |
| One sits | You are the first. The game starts when somebody sits down with you. | Leave the table |
| Watching | You are watching. Two seats are free. Whoever sits down plays from the next hand on. | Sit down |
| Watching, no seat | You are watching. All nine seats are taken. | none |
| Somebody else's turn | Nora is next. | none |
| Lost connection | Nora is next. Dario lost the connection. The seat and its chips are kept for 4:12. | none |
| All in | You are all in. Nora has 0:06 to call with the last 1,880, or to fold. Then the cards decide. | none |
| Showdown | You win 2,160. Full house, queens and nines. The next hand starts in 0:05. | none |
| Out of chips | You are out of chips. Buy in again for 2,000. The balance of the session counts it. Your seat is kept for 4:12. | Leave the table, Buy in for 2,000 |
| Out, no second buy-in | You are out of chips. At this table nobody buys in a second time. You can stay and watch. Your seat is kept for 4:12. | Leave the table |
| Out, and that time stands still | The same, and it ends with "Your seat is kept for 4:12 once the others play." | the same |
| Watching, and the free seats are for those with chips | You are watching. The seats that are free are for those who have chips. You can stay and watch. | none |
| Watching, 256 have played | You are watching. 256 people have played in this session, and it counts no more. You can stay and watch. | none |
| Away by turns missed | You are away. You get no cards until you are back. Your seat and your chips are kept for 4:12. | Leave the table, I am here |
| Somebody else's turn, one leaves | You are leaving the table. Your seat is free when this hand is over. Your chips are kept for the session. | none |
| Between two hands | The next hand starts in 0:05. Blinds 10 and 20 | none |
| Two sit, and too few can play | Waiting for players. The next hand starts when two people are here and have chips. | none |
| All in, the cards still come | The cards decide. | none |
| All in, nobody has to put in all | You are all in. Nora has 0:06 to call 400, or to fold. (With nothing to call: to check or to bet.) Then the cards decide. | none |
| All others folded | You win 30. Everybody else folded. The next hand starts in 0:05. | none |
| A pot for two, for more | Nora wins 20, Dario wins 20. / 3 players win a part of the pot. Then the hand, as at the showdown | none |
| A hand that is given up | The hand was given up. Everybody has the chips they came with. | none |
| One has everything, no second buy-in | The game is over. Nora has all the chips. Play again, and everybody at the table gets 2,000. The balance of the session goes on. (To the one who has them: You have all the chips.) | Leave the table, Play again |
| Pressed, and not answered yet | You fold. / You check. / You call 116. / You raise to 960. | none |

**As built, more of the words:** a seat says "Out" and the time it is kept, or "No chips" where there is no room for the time; "Away" and its time. "No chips 5:00" was cut at 640 by 520. Read out it is "Ben, 0 chips" with either. The blinds: "Blinds 10 and 20", "Then 20 and 40" with a clock at the end of the line, or "Then 20 and 40, after 9:12 more of play." while nobody plays. Who watches: "2 people watch". The button of a free seat is read as "Sit down on seat 3", the one button of a raise with too few chips as "All in with 200". Read out in one's turn: "It is your turn. 116 to call." or "It is your turn. You can check."

**Session:** "This session" Title, "Since 20:14, 42 hands" Caption; one row for each player (24, name Label, won or lost in `poker/won` or `poker/lost` with its sign), "Bought in twice" as a second line; "Won and lost so far, without this hand. Whoever buys in next gets 2,000."; the blinds and when they grow; who watches; "Leave the table". The numbers add up to nothing. Whoever left stays in the list, `text_muted`. More than nine rows scroll.

### Structure, upright and small

**Upright:** head 48 (the blinds, "Session"), the scene of 390 by 464 in the middle of what is left, the bar 12 from the edges. Two to five opponents stand above and at the sides; from six on they stand in a row of small seats above the table. Seats are 88 by 84 with a picture of 48, cards 47 by 66, own cards 140 by 113, own plate 180 by 44 with the hand and the chips.

**The bar, upright:** the time as a bar 3 high under "Your turn" and `0:06`, then Fold, Call and Raise, 48 high, equally wide. "Raise" changes the bar into slider, Least, Half and All in (44 high), and a cross and "Raise to 960" (48). At the small size the three amounts go.

**Session** opens over the table as a panel of the page, with a cross.

On the ring: around one's own picture there is none on these pages, because the bar shows the time.

### Tokens of poker

| Token | Value | For |
|---|---|---|
| `poker/room_a` | #141A18 | The ground of the page |
| `poker/ivory`, `ivory_quiet` | #F6F1E6, #D9D2C3 | Texts on plates and cloth |
| `poker/plate`, `plate_line` | #0E1411D9, #FFFFFF21 | Plates |
| `poker/slot`, `slot_line` | #0000002E, #FFFFFF33 | Places of cards that are not dealt |
| `poker/turn` | #FFC534 | Whose turn it is, the time, what won |
| `poker/won`, `lost` | #8FE3B6, #FFA9A0 | The balance, always with a sign |
| `poker/ink` | #1E2328 | Figures on ivory |

Only in the pictures, so a page needs none of them: `poker/card_face` #F8F4EA, `poker/card_edge` #00000022, `poker/suit_red` #C2342C, `poker/suit_black` #1E2328, `poker/card_back` #9C3B34, `poker/cloth_light` #2A7A58, `poker/cloth_dark` #174B38, `radius/card_master` 11.

Buttons and bars take the colours of the client's theme (`theme-color`).

### Behaviour

**Keyboard.** The page puts the nodes in this order, so that Tab reaches them so: Fold, Call, Least, Half, All in, slider, Raise, then Session and Leave. That is how they lie, line by line, for what is above something comes before it; upright the slider lies above the amounts and comes first. "Sit down" at a seat comes before the bar, and nobody who has a turn has one. The focus goes to nothing by itself when the turn comes. No single letters: a page is not told about keys, and one pressed by mistake would cost a hand.

**A press counts once.** After it the bar becomes the Say bar at once, before the server answers.

**Names for assistive technology.** Cards: "Queen of clubs". Slots: decoration. A seat: "Frost, 3,160 chips, bet 360, next". The pot: "Pot, 1,080". Announced: whose turn it is when it is the user's, with the amount to call; the cards that come on the table; who wins and with what.

**Not by colour alone:** hearts and diamonds differ from clubs and spades by their shape; what won is lifted and has a line; the balance has signs.

| What moves | How | Less motion |
|---|---|---|
| Dealing | From the middle of the upper side to each seat, 220 ms, one card every 70 ms, `settle` | They are there |
| A card on the table | From the same place, 260 ms; it comes face up | It is there |
| A bet | Chips from the plate to their place, 200 ms | They are there |
| Into the pot | All bets at once, 260 ms, then the number changes | The number changes |
| Showdown | The five cards that count rise by 8 and get a line in `poker/turn`, the others fall by 6 and get a dark veil; 260 ms, 60 ms between them | The line and the dimming, without a move |
| To the winner | The pot to the plate, 320 ms, after 600 ms | The number changes |
| The time | Ring or bar, `left` | It stays: it says something |

**As built**, where it is more than the table says or differs from it:

- **One step after the other.** What the state brings together is cut into steps that follow each other: the bets go in, then the number changes, then the cards come. When nobody can bet any more the streets come a second apart, and until the last card is there nothing says who won (below). When somebody is next no more than 1.9 s of it are shown, the newest, and after a hand all of it ends 1.5 s before its end does.
- **A raise** puts its chips on top of those that lie there, and those go when it has come. What nobody called goes back to its plate in 200 ms.
- **One's own cards stay** after one folded, under the veil. Those of the others go.
- **A pot that is shared:** the cards of all who share the main pot rise. All pots go to their winners at once, and there is one number for all of them.
- **Chips before a seat** are never larger than the middle pile of the drawing, 60 by 40 (45 by 30 with nine at the wide table and on the upright page, 30 by 20 in a row): the largest pile would lie over the cards and over the chips beside it. In the pot it has its size.
- **Nine at the wide table, and the places of the small page,** have no numbers above: they are in "As built: the places" below. On the small page the own cards are left of the middle, for the longest names of a hand ("Full house, queens and sevens") take two lines of a plate 158 wide beside them, and one's own bet lies at the right of the cards on the table.
- **Upright begins at 360 by 630** and not at 340 by 560 as drawn: the client makes no text smaller than it can be read, and below that the two lines of a seat do not fit on its plate any more.
- **One's own plate upright is 200 wide,** and one's own bet lies beside it at the right. Over the plate it lay at the seat above and looked like a bet of theirs. For who watches the lower seat is one like the others: its bet lies above it, where the own cards of a player would be.
- **Below every picture of a seat is a dark disc,** and below the word "Folded" a dark ground. A picture that is only a letter is half clear, and so is one at 0.28: the rim of the table and the letter were seen through the word. A free seat has the colour of a plate, not that of a slot.
- **Cards that do not count have a veil,** #141A18 at 58 %, in the shape of the card and over its picture; the card itself stays opaque. It is the same for the cards of the others and for small ones in a row. See-through at 0.35, as drawn, the cloth and the other card shone through, and where two lay over each other was a bright strip. The veil is there at once, while the card still moves, and no layer has to be faded for it. It is as dark as it takes to see at a glance which five count, and the rank can still be read.
- **A card that does not count lies below one that does.** Above it, it covered half of the card that won.
- **Until the film rests, the page is that of before the end,** in everything the end of a hand changed: the balance and the number of hands, the blinds and when they grow, who is out of chips, the free seats of a full table, "Sit down", "Buy in" and "Play again". Each of these told who won an all-in while the cards still came. What has nothing to do with the cards is told at once: who came, who left, who lost the connection, and what one did meanwhile. **Of these three buttons each is there when it was before the end and still is:** whoever sits down while the cards come has no "Sit down" any more, and whoever buys in, out since a hand before, has no "Buy in" and the new chips on the plate. A button the end brings comes with the end. A page that is opened meanwhile sees the cards come with the others. It has no "before", so the session says "Who won and lost what is told when this hand is over." in place of the list, and nothing of the growing blinds.
- **The line under the channel waits too.** It is seen beside the page, and by everybody. For as long as the server part shows the end of a hand it says "2 at the table", whoever won, and only then "Waiting for players" or whose turn it is. The page has told the result by then.
- **No seat goes while the end of a hand is shown.** When the five minutes of somebody without chips are over in just that time, the seat is free at its end: whether they ran on depends on who won.
- **What one pressed is not offered again before there is an answer,** or for three seconds without one. What else happens at the table is no answer. A seat that somebody else took meanwhile is one: the others can be pressed at once.
- **From a press on it is nobody's turn:** one's own plate has no "Your turn", no time and no line in `poker/turn`, and one's picture no ring, as the bar has none.
- **A press on an amount that is another one by now sends nothing.** A press means what its button said 200 ms ago. When "Raise to" has another amount by then, or "Sit down", "Buy in" and "Play again" another stack, the button stays and the next press counts. A wrong bet is worse than one press more.
- **Two turns one after the other in the same words** are read out both: with two at the table, whoever has the big blind checks and is first on the flop.
- **The largest amounts are not cut.** A stack is 1,000,000 at most. "Raise to" and "Call" in the lying bar are 128 and 116 wide and grow with their amount, "Raise to" by the largest one the slider reaches, so that it does not change while one moves it. The amounts beside them give that room: "Half the pot" becomes "Half", and goes where there is not even room for that (fingers, and a page near 640). Upright "Call" takes what it needs, and the others share the rest; beside a long "Buy in for" the other button says "Leave". On a plate an amount is in thousands or millions where it does not fit, as in a row.
- **In a row** the seat says one thing below the name: what was won, "Folded", "All in", "Away" without the time, or the chips. Where that is too wide, an amount is in thousands or millions, never more than there is ("15.9k", "1.2m"), and in place of a word stand the chips. The name of the seat still says all of it. "No chips" upright is without its time. The cards that rise and fall at the showdown go as much less as they are lower than 62, and with seven or more the backs are 10 by 14, for the letter in the picture.
- **The turn bar below 760** has no "Raise to", "Fold" is 72 wide and the first line between the buttons is gone: otherwise "Least" is cut at 640.
- **What one has in the hand** is said when its cards lie there, not while they are dealt.
- **No seat stands free in a row.** Upright from six opponents on, and on the small page, one sits down by the bar.
- **The upright bar grows** while one raises, from 148 to 220 (small from 112 to 156), and the head with the blinds and "Session" goes for that time, so that the table gets only a little smaller. With buttons below what it says it is 168 high, for three lines. With one height for both, the bar of every other moment would be a third empty. The bar of the wide page keeps its 96, and for fingers it is 112 high, whatever is in it: the client makes the amounts and the slider 44 high each, and with 8 between them they stood over the edge of the bar.
- **The small page** leaves out the second line of the bar when there is a button under it.
- A slider for more than 1,000,000 chips has about a thousand places, each so many small blinds: the client tells no more apart. Both ends are exact.

**As built: the places.** Each is the middle of the thing, and of chips their lower edge. Those of the wide page are in the page, as above (the scene begins at 12, 12); the others in their scene. The tests have these numbers a second time and hold the page against them.

| Wide | Seat | Bet |
|---|---|---|
| Six, from the own one clockwise | 282, 498; 92, 290; 238, 104; 434, 104; 630, 104; 776, 290 | 282, 411; 200, 380; 258, 200; 434, 200; 610, 200; 668, 380 |
| Seven to nine | 282, 498; 92, 346; 92, 196; 238, 104; 434, 104; 630, 104; 776, 196; 776, 346; 796, 486 | 282, 411; 184, 400; 184, 250; 280, 202; 434, 202; 588, 202; 684, 250; 684, 400; 664, 452 |

| Upright, scene of 390 by 464 | Seat | Bet |
|---|---|---|
| Six, from the lower one clockwise | 195, 412 (only when one watches); 48, 326; 48, 90; 195, 46; 342, 90; 342, 326 | 195, 340, one's own 343, 432; 72, 263; 116, 148; 195, 122; 274, 148; 318, 263 |

| | Wide | Upright | Small, scene 340 wide |
|---|---|---|---|
| The table | 434, 298; 704 by 440 | 195, 250; 334 by 414. With seven or more 195, 265; 310 by 384 | none |
| Cards on the table | y 280.5; x 258, 346, 434, 522, 610 | y 200; x 91, 143, 195, 247, 299 | y 144; x 72, 121, 170, 219, 268; 60 high |
| Pot, its number | 397, 394; 530, 370 | 157, 278; 235, 262 | 40, 212; 40, 230 |
| Own cards | 400, 478; 466, 478 | 168, 348; 221, 348 | 105, 216; 145, 216; 70 high |
| Own plate | 630, 525; with nine 626, 525 | 195, 432 | 260, 226 |
| Own bet | that of the seat | 343, 432 | 315, 172 |
| Disc of the dealer | 60 beside the seat, away from its cards, and 7 below | 46 beside, 3 below; at the own plate 93, 406 | 16 left, 12 above; at the own plate 179, 193 |
| Cards of others, face down and face up | 52 and 58 beside the seat, 22 above | 39 and 43 beside, 18 above | 20 beside, 15 above; 52 below |
| How large cards are: on the table, one's own, of others face down and face up | 78 by 109, 87 by 121, 28 by 39, 44 by 62 | 47 by 66, 69 by 97, 21 by 29, 32 by 45; in a row as on the small page | 43 by 60, 50 by 70, 14 by 20 (10 by 14 where a seat has less than 52), 21 by 29 |

The place for a card that is still to come lies where the card will and is as large.

The disc is moved into the scene where it would be over its edge. **A row** stands in the middle, each seat 64 wide or as much less as there is, at y 36 with the bets at y 92.

Sounds (`cue`), each under a second: a card, chips, "your turn". No music, no fanfare.

| File below `assets/` | What it is | When |
|---|---|---|
| `sounds/card.wav` | 95 ms of soft noise | Once for each round that is dealt, and once when cards come on the table |
| `sounds/chips.wav` | 205 ms, three short clicks | Somebody bets, calls or raises; the pots are paid. Once for what happens at once. Not for the blinds |
| `sounds/turn.wav` | 430 ms, two soft notes that rise, G and D | Once when the turn of the user begins, also when the page is not seen, where it can wait up to ten seconds after the one before. Of such a page nothing else is heard |

Each begins with the motion it belongs to, and with less motion with the result. They are quieter than the sounds of the client, and the D is in none of those.

### Texts

Hands: High card, A pair of queens, Two pairs, queens and nines, Three queens, Straight to the king, Flush, Full house, queens and nines, Four queens, Straight flush. Play chips have no sign of a currency anywhere.

### Assets of the package

The three sounds above, and 60 pictures, all PNG: 59 in `plugins/poker/package/assets/`, and `plugins/poker/package/icon.png`. A page names one by its path below `assets/`, such as `cards/qc.png`. All are clear outside of what they show, but for the icon, which fills its square.

| File | Pixels | Shown at, in the scene | For |
|---|---|---|---|
| `cards/<rank><suit>.png`, 52 of them | 240 by 336 | Table 78 by 109, own cards 87 by 121, others at the showdown 44 by 62; upright 47 by 66 and 69 by 97; small page as drawn there | A card face up. Ranks `2` to `9`, `t`, `j`, `q`, `k`, `a`; suits `c`, `d`, `h`, `s` |
| `back.png` | 120 by 168 | 28 by 39; upright 21 by 29 | **One** card face down |
| `table-wide.png` | 1408 by 880 | 704 by 440 | The wide page |
| `table-upright.png` | 1002 by 1242 | 334 by 414 | The upright page. The small page has no table |
| `chips-single.png` | 90 by 90 | 30 by 30 | An amount up to the big blind |
| `chips-small.png` | 90 by 120 | 30 by 40 | Up to 5 big blinds |
| `chips-middle.png` | 180 by 120 | 60 by 40 | Up to 25 big blinds; the bets in the drawing |
| `chips-large.png` | 270 by 144 | 90 by 48 | More than that; the pot in the drawing |
| `icon.png`, beside `assets/` | 256 by 256 | 16 to 48 | The face of the plugin |

**Why these sizes.** The largest a card is drawn is 87 wide, for one's own, which is 174 pixels at a scale of 2: the 156 that stood here before would have been blurred there. 240 is sharp up to a scene that is drawn 2.7 times as large as its coordinates, so also in a large window at a scale of 1 or 1.5, and on a phone with a scale of 3 (69 wide). One file for every size is enough, for the client reads each in the size it is shown at (document 21, section 5.7). The back is half of that, for it is never drawn larger than 28. The upright table and the chips are made for a scale of 3, because that page is the one of phones; the wide one for 2. On a screen of 4K, filled by the page, the wide table and one's own cards are a little soft.

**How a page puts them down**

- **Cards are 5 by 7.** A card of 78 by 109 is off by less than half a pixel and needs nothing. The corners are 11 in 120, so 7 on a card 78 wide: a style with `shadow` `small` gets this `radius`. The picture has its own corners, edge and no shadow.
- **Own cards are two cards, not one picture.** In the box of 176 by 142 their middles are at 54, 76 and 120, 76, the first turned by -6 degrees, the second by 6 and above it. Upright, in 140 by 113, at 43, 60 and 96, 60. Turned like this the index and the suit under it stay free on both.
- **Cards face down are two times `back.png`.** In the box of 52 by 48 beside a seat the middles are at 16, 25 and 35, 25, turned by -9 and 8 degrees; upright, in 39 by 36, at 12, 19 and 26, 19. Each has `shadow` `small`.
- **Chips stand on the lower edge of their picture,** 1.5 above it. So where the number beside them stays and the pile changes, the lower edge stays too. Upright they are at three quarters. Which pile it is goes by the amount in big blinds, not in chips, for the blinds grow. The colours of chips have no value, and the page says none: the number beside them does.
- **The tables** have their shadow in the picture, under the lower edge, half clear. All else outside of the rim is clear, so the ground of the page shows in the corners.
- **Drawn by the page and no picture:** the disc of the dealer (a circle in `poker/ivory` of 22, upright 18, with "D" in `poker/ink`), the places of cards that are not dealt, the ring, the line around a card that counts, the seats.

**Spoken names.** What has a name in the page gets it from the texts of the plugin, so that it is translated whole and not put together of two words:

| Picture | Name |
|---|---|
| A card face up | "Queen of clubs": Two, Three, Four, Five, Six, Seven, Eight, Nine, Ten, Jack, Queen, King, Ace "of" clubs, diamonds, hearts, spades |
| Cards face down | None of their own. The seat says it: "Frost, 3,160 chips, bet 360, next"; and who has folded, "folded" |
| Chips | None. The number beside them is a text and the seat or "Pot, 1,080" says it |
| Table, disc of the dealer | None, decoration. Who deals is said in the name of the seat: "Nora, 1,880 chips, dealer" |
| Icon | None. The name of the plugin stands beside it |

**Fonts: none.** The figures and letters of the cards are lines of one weight with round ends, drawn for this set, and the ten is "10". The suits, the cap and the two crowns of the court cards, the back, the chips and the tables are drawn for it as well. Nothing is traced from another set, no mark of a maker is in it, and nothing looks like money: chips have no number and no sign of a currency.

**Told apart without colour.** The four suits differ in shape, under the index and large in the corner, and were looked at on the cloth with the card 47 wide. The court cards have a cap (jack), a crown with balls (queen) or a crown with a cross (king) above the suit.

**Masters.** "Poker / Masters of the pictures" (`h082dr`) in the design file. Every card is an instance of "Card master / number" or "Card master / court", made of the sets "Card index", "Card suit" and "Card court"; the back is "Card master / back", every pile is made of "Chip", and the tables are those of "Table part". A change there changes every card, and then the pictures are exported again: cards and the wide table at 2, chips and the upright table at 3, back and icon at 1. Mazok puts its own id into the name of each file (`n-2c-gqx3xk@2x.png`); it is taken out after an export, with `.mazok-export.json`. The finished files are looked at in "Poker / Sheet of all cards" (`t5vt8h`) and "Poker / Finished pictures on the table" (`qnedou`), and the set "Card" on the pages is made of them. The two own cards on the pages of the drawing are still one picture of before, and its J has a bar at the top; the J of the files has none.

## Music

### Which page for which place

| Place | Page |
|---|---|
| From 860 by 480 | **Two columns:** what plays 344 wide at the left, search and queue at the right |
| From 320 by 360 | **One column:** what plays small, the search, the queue. Beside a stream and on phones |
| Lower than 360 | Only what plays, and the search |

What goes first: "Plays at", then who added it, then the link in rows goes under the title beside the artist, and below a width of 380 the length goes from the rows (the name of the row still says it). Never: title, artist, SoundCloud and its link. SoundCloud's terms ask for them.

### Structure, two columns

```text
Row, padding 28, gap 36
  Column 344                        what plays
    cover 344, radius/menu
    title                           title, one line
    Row, justify between            artist body quiet; link "SoundCloud" caption quiet, at the right
    bar 3 high, times caption       progress, fixed to the position; the client moves it
    avatar 22, "Added by Nora"      detail
    Skip card 86 high, at the foot
  Column fill
    search field 40
    head 20 high                    "Next" heading, "7 tracks, 30 minutes" caption; Added by, Length, Plays at
    queue, scrolls                  rows of 72, gap 6
```

**Track row:** handle 16, cover 52, title `strong`, artist `detail`, link 100, avatar 22 and name 84, length 40, plays at 48, cross 32. Length and "Plays at" are `detail` in `quiet-ink` with `align` `end`, so their figures end in one line; when a track of an hour or more waits (`1:02:33`), the length has 52 in all rows. The link "SoundCloud" is `caption` in
`quiet-ink` in every row and beside what plays: the accent on each row would outshine the titles. Only "Register at SoundCloud", which is what that page is for, keeps the accent.

**One column:** padding 12; a block with cover 88 and beside it title, artist, link and who added it, each in a line of its own, then the bar, the times, who voted and "Skip" or "Vote to skip" (376 by 200), the search 40, the head, rows of 60 without "Plays at" and without who added it. On phones rows of 64, cross 44, search 44.

**Track row in one column:** padding 0, at the left 6; gap 10; handle 16, cover 44, words fill, length 40, cross 32. The second line of the words is the artist (`detail`) and, 8 beside it, the link. Title and second line have a gap of 0, because the link is 28 high whatever its role. At 400 the words have 198, at 380 still 178; "SoundCloud"
with its icon takes about 91 of that. Below 380 the length goes, so at 340 there are 188 and at 320, the least, 168: about 69 for the artist, who is cut with an ellipsis when that is too little.

### States

| What | Look |
|---|---|
| Nothing plays yet | A square with the symbol in place of the cover; "Nothing plays yet", "What you add plays for everybody in Lounge."; at the right "Nothing waits", "Search for a track or paste a link from SoundCloud. The first one starts at once." |
| Plays, and nothing waits | The queue says "Nothing waits. What you add comes next." |
| Searching | "Looking at SoundCloud..." under the field, after 300 ms. What was found before stays until then |
| Found | "At SoundCloud"; rows with cover, title, artist, link, length and "Add". Added: a check and "Added" in its place. The cross in the field brings the queue back |
| Its maker closed it | Row without a button, cover at 0.4: "Its maker does not let it play outside SoundCloud." |
| Nothing found | "Nothing found for "slwo elevatr"", "Try fewer words, or paste the link of the track." |
| SoundCloud does not answer | "SoundCloud does not answer", "The queue stays as it is. Try the search again in a moment.", Try again |
| A link to a track | One row as in "Found" |
| A link to a playlist | A block 100 high: cover 72, name, "A playlist by North Pier, 6 tracks, 24 minutes", "1 of them does not play outside SoundCloud.", "Add 5 tracks" (primary), and its tracks below, each with "Add" |
| A link that leads nowhere | "This link leads to no track", "Copy it once more at SoundCloud. Private tracks do not play here." |
| The user may not add | No field; "You cannot play sound in this channel." in its place |
| Paused, the room is empty | Cover at 0.52, the bar grey, "Paused at 2:36"; "Nobody is in Lounge", "The music goes on when somebody joins. It ends, with its queue, if the room stays empty for ten minutes." |
| 1,500 starts used up | A notice over the queue: "No track can start before 22:40", "SoundCloud lets a party start 1,500 tracks in 24 hours. The queue stays, and goes on by itself." No "Plays at". What plays goes on to its end |
| No key, the owner | "Music needs a key from SoundCloud", the two steps, and the link "Register at SoundCloud" |
| No key, everybody else | "Music is not ready yet", "The owner of this party has to put in a key from SoundCloud first." |

**Skipping**

1. Whoever added the track that plays skips it at once, always.
2. If the setting "Who manages the queue" names roles, whoever has one of them skips every track at once.
3. Everybody else votes. If the setting names no role, that is everybody but the one who added the track, also those who may bring sound into the room.

The card, for whoever is first in this order:

| Who | Card |
|---|---|
| Whoever added the track | "You added this track", "No vote is needed.", Skip |
| Whoever has a role that manages the queue, no vote yet | "You manage the queue", "No vote is needed.", Skip |
| The same, a vote is under way | "You manage the queue", "2 of 4 votes to skip so far", Skip |
| Anybody else, no vote yet | "Skip this track?", "It takes 4 votes of 7.", Vote to skip |
| Anybody else, others have voted | "2 of 4 votes to skip", the pictures of those who voted and empty rings for the votes that are missing (from nine on only the pictures and the number) |
| Anybody else, after their own vote | "3 of 4 votes to skip", the pictures and rings as above, Take back my vote |

Half of the people in the room, rounded up. Votes end with the track. Whoever leaves takes the vote along. "Skip" asks nothing before it acts. If a role is given or taken while the page is open, the card changes at once.

**In one column** the button is the same and one line stands before it: the pictures of those who voted and "2 of 4 votes"; without a vote "No vote is needed." for whoever skips at once, and "It takes 4 votes of 7." for everybody else. The command `/skip` follows the same rule: it skips, or it votes.

In "Music / Playing", beside a stream and on the phone the same person is shown: the setting names a role, and this person has it. That is why every row has a handle and the button says "Skip".

**The queue.** If the setting "Who manages the queue" names roles, they manage it; without one, everybody who may bring sound into the room moves and removes tracks, but votes to skip. Whoever manages it has the handle and the cross on every row. **Everybody else has no handle, and the cross only on tracks they added.** The room of the cross stays empty, so the columns stay in line.

### Behaviour

**Keyboard.** Search, then the queue, then Skip. In the queue Up and Down go from row to row, Tab goes into a row (link, cross), Alt+Up and Alt+Down move it. After a row is removed the focus goes to the next one, and from the last one to the search.

**Search** begins 400 ms after the last letter, or at once with Enter. A link is recognized by itself. Nothing is searched for fewer than two characters.

**Names for assistive technology.** Row: "Night Bus Home, Paper Comets, 3:48, added by Frost, place 1 of 7". Cross: "Remove Night Bus Home". The row is what is moved, and it is called by its name; the handle has none. Link: "Low Tide at SoundCloud, opens in the browser". The button of the skip card: "Skip Low Tide", "Vote to skip Low Tide, 2 of 4 votes" or "Take back my vote to skip Low Tide, 3 of 4 votes"; the pictures and rings have no names of their own. Announced: "Night Bus Home was added", a change of the votes, not a new track.

| What moves | How | Less motion |
|---|---|---|
| The next track | Cover and words fade, 220 ms; its row leaves the queue and the others go up, 220 ms | Fades only |
| A row that is dragged | Lies over the others with the large `shadow`; the others make room, 140 ms | At once |
| Added | "Add" becomes "Added", 140 ms | the same |

### The status line

`<title>, <artist>`; paused: "Paused"; nothing plays: "Nothing plays"; no key: "Not set up yet".

---

# Needs new lurq component

- **A list whose rows are moved**, with the lifted row, the line where it lands and the keys. What exists is `on_drag_move` and `on_drag_end`, which our picture of the camera uses; it can be built from them in `parties-ui`, and lurq having it would be better.
- **To be looked at, not known to be missing:** a text that wraps at any letter, for an address without spaces, and a dialog that lies over one part of the window and not over all of it. Neither was tried with lurq.
- Nothing else. The ring exists in `parties-ui` as an SVG arc (`components/phone/ring.rs`), and would have to be drawn 30 times a second while it runs out; whether that is cheap enough was not measured.

# What differs from the documents

- `multi-streams.md`: the rule for the canvas gets a step before it (the column of a page), and Escape leaves an open page open.
- Document 21, section 3: **the client id and the secret of music must not be `required`.** `required` keeps a plugin off, and then nobody could open the page that says what is missing.
- Document 21, the rights of music: it says that someone else's track is skipped by a vote of half the room. Whoever has a role that the setting names skips it without a vote.
- Document 21, section 10, the window of its own: its bar has three buttons and never goes away, unlike that of a stream.

# Decisions

1. **A page beside streams** has a column of 400 px at the right of the canvas.
2. **Skipping:** whoever added the track, and whoever has a role that the setting names for the queue, skips at once; everybody else votes, and without named roles that includes those who may bring sound.
3. **One page at a time** is on the canvas; another activity stays as its line or in a window of its own, and music goes on playing.
4. **On older servers** the owner of the party presses "Allow everybody"; no party gets the permission by itself.

Decided by the owner of the project on 2026-12-31, each out of two or three drawings:

5. **A message of a plugin** has a square picture and the word "Plugin" in a frame beside the name, not a symbol and not a block around the message. The chat may say the word for that.
6. **A link of a page** is shown whole in a card in the middle of the page before it opens, not in one beside the pointer.
7. **After an unexpected end** the page asks first ("Open Poker again?") and then says what happened, not the other way round.
8. **Storage** says pictures and plugins as two numbers, not as one sum.
