# 21 — Plugins

> Status: design, 2026-12-29. Asked for by the owner that day (D-56). **Step P1 is begun:** the crate `parties-plugin-api` reads the manifest, the package and its
> parts and checks them (section 3), and `parties-pack` makes a package of a folder. No plugin runs yet, and neither the server nor the client uses the crate.
> What was tried, on one PC, is in section 14.
> The interface itself is in the crate, in [wit/](../../crates/parties-plugin-api/wit/): [types.wit](../../crates/parties-plugin-api/wit/types.wit), [server.wit](../../crates/parties-plugin-api/wit/server.wit),
> [client.wit](../../crates/parties-plugin-api/wit/client.wit). It is the source of truth for names and types.

## 1. What a plugin is

A plugin adds something to do together to the channels of a party: a table of poker, music for a room with a page to manage it.

| The owner's word (2026-12-29) | What follows |
|---|---|
| Plugins run on `wasmtime`, on the server and on the client | Two parts, each a WebAssembly component. The client part is optional: a bot has none |
| The parts exchange information through our own connection | A stream of its own inside the QUIC connection (section 6) |
| The client fetches the client part from the server unless it has it already | Files named by their hashes, kept in the cache of the party (section 7) |
| Both are in a sandbox | Sections 4 and 5 |
| The client part talks to its server part and to nothing else: no HTTP, TCP or UDP; it stores nothing and sees no file | It is given no WASI at all. A component that imports anything but our interface is refused before it is installed |
| The server part may use the internet with all that WASI 0.3 has, and files in its own folder only | HTTP, TCP, UDP and names, outward; one folder, which is `/` for it |
| The first two are written in Rust: poker, and music from SoundCloud | Sections 11 and 12 |

Words used below: a **package** is the file a plugin comes as. An **activity** is one run of a plugin in one channel. A **view** is one open page of an
activity in one client. The **plugin host** is the process the server parts run in.

```mermaid
graph LR
    subgraph Client
        CORE[Client engine] <--> CP[Client part, Pulley]
        CP -->|page| UI[Window: lays out, draws, moves]
        UI -->|what the person does| CP
    end
    subgraph Server machine
        SRV[parties-server: world, streams, sound] <-->|pipe| HOST[Plugin host process]
        HOST --> SP[Server part]
        SP --> DIR[(its folder)]
    end
    CORE <-->|QUIC: plugin stream per view| SRV
    SP -->|WASI 0.3| NET((Internet))
```

## 2. The decisions behind it

| # | Decision | Why, and what was left aside |
|---|---|---|
| 1 | **The client part describes a page; the client draws it.** A page is a tree of rows, texts, pictures, buttons, and a *scene* with free positions. Movement is declared: "this card is now there, in 250 ms" | Code of the plugin runs when something happens and never per frame. So an interpreter is fast enough, the window is never held up, texts and buttons look like the rest of the client, and the same page works in a window, on a phone and for the keyboard. A canvas painted by the plugin at 60 frames a second would lose all of that |
| 2 | **Server parts run in a process of their own**, started by the server: `parties-server plugin-host` | Advisories of wasmtime of this autumn include guests that end the process of their host, and [02](02-target-architecture.md) section 7 means a release to end with any panic (not set in the build today). A plugin may cost the party its plugins, never its voices. The runtime is also not in the process that holds the key of the server and the database |
| 3 | **wasmtime 48**, the long-term line: two years from 2026-08-20 | It builds with our Rust 1.97; version 52 asks for 1.98. The final WASI 0.3.0 is in wasmtime since 46 |
| 4 | **WASI 0.3, knowing its state.** In every release up to 52.0.1 `wasmtime-wasi` calls its 0.3 half "experimental, unstable and incomplete" and says that security faults found only in it get no patch releases | The standard is final, this host of it is not. It is what the owner asked for, and decision 2 bounds the damage. The async half of the component model, on which our own interface stands, is of the first tier |
| 5 | **A client that runs plugin code runs it in Pulley, wasmtime's interpreter, on every system** | One way for all means one behaviour, and no machine code made of a stranger's file in the client. Code compiled elsewhere is never loaded: wasmtime trusts such a file blindly. **What wasmtime says of it:** Pulley is of the second tier ("more time fuzzing"), Android and iOS on ARM are of the third ("not production ready"), and security releases are promised for the first tier only |
| 6 | **The server uses Pulley too, unless its host asks for native code** (`[plugins] native = true`) | Our service for Linux forbids executable memory (`MemoryDenyWriteExecute`), so native code would not run there. One room of AAC music costs 8 % of a core in Pulley, and 0.14 % natively (section 14). The remark on tiers holds here too: the first tier is native code on x86-64 Linux, macOS and Windows |
| 7 | **Money stays play money.** Parties has no payments, and poker counts chips that cannot be bought or cashed in | Anything else is gambling with licences in every country |

## 3. The package

A `.pplug` file is a ZIP with exactly these places; anything else in it is an error.

| Place | What | At most, unpacked |
|---|---|---|
| `plugin.toml` | The manifest | 64 KiB, with tables and lists eight deep in each other |
| `server.wasm` | The server part | 16 MiB |
| `client.wasm` | The client part: there if, and only if, the activity opens a page | 4 MiB |
| `icon.png` | 256 by 256 | 512 KiB |
| `assets/` | May be missing. Pictures (`.png`, `.webp`) and sounds (`.wav`) for the client part, also in folders. A page names one by its path below `assets/`, such as `cards/ace.png`. A sound lasts three seconds at most and is what the client plays its own from: 16-bit PCM, mono, 48 kHz | Section 7 |
| `l10n/<language>.ftl` | Its texts, Fluent like ours ([16](16-translation.md)). The language is a tag in its usual spelling (`en`, `pt-BR`). English must be there; the others fall back to it | 256 KiB each; a message 16 KiB with 64 opening brackets |
| `LICENSES.txt` | What it is made of, in UTF-8 | 1 MiB |

**The ZIP is read strictly**, so that there is one answer to what is in it. Names are ASCII letters, digits, `-`, `_` and `.` with `/` between folders, 128 characters at most, and no part of
one starts or ends with a dot or is the name of a device on Windows, whatever follows its first dot (`con.png`). Neither two files nor two folders may differ only in upper and lower case, and no path is a
file and a folder. The files lie one behind the other from the first byte to the directory, which ends the file; the
header of each says what the directory says of it. Files are stored or deflated, with their sizes in front. No entries for folders, no links, no encryption, no ZIP64, no comment, neither of
the archive nor of a file. Of the extra fields only times and owners are let through (`0x000A`, `0x5455`, `0x5855`, `0x7855`, `0x7875`): another could give a file a second name, and then two programs see two packages. Every
stated size is compared with its limit, and with what so many packed bytes can hold, before anything is unpacked; so are the sums, of the assets and of the icon with all texts (section 7). `parties-pack <folder> <file.pplug>`, a small
program in `parties-plugin-api`, makes such a file of a folder and says what is wrong with it.

```toml
[plugin]
id = "app.parties.music"        # reverse domain name; names the folder and the settings
version = "1.0.0"
api = "1.0"                     # the version of parties:plugin it was built against
name = "plugin-name"            # keys of l10n
summary = "plugin-summary"
publisher = "Parties"

[activity]
channels = ["voice"]            # and "text"
per-channel = 1                 # how many at a time in one channel
opens = "page"                  # what a press on it does; "nothing" for a plugin without a client part

[capabilities]                  # what the owner is asked for when it is installed
network = ["api.soundcloud.com", "*.soundcloud.com", "*.sndcdn.com"]   # or ["*"]; for sockets with the port: "tcp://irc.example.org:6697"
voice-play = true               # and chat-post, chat-read, voice-listen

[limits]                        # asks for more than the default, within what the host of the server allows
memory-mb = 128
disk-mb = 64
processor-percent = 100         # of one core
connections = 64                # open at a time, lookups too

[[setting]]
key = "client-secret"
kind = "secret"
label = "setting-client-secret"
required = true

[[setting]]
key = "start"
kind = "choice"
label = "setting-start"
choices = [{ value = "queue", label = "start-queue" }, { value = "stopped", label = "start-stopped" }]
default = "queue"

[[command]]
name = "play"
summary = "command-play"
arguments = "command-play-arguments"
```

| Field | Rule |
|---|---|
| Depth | At most eight tables and lists in each other, counted before anything is built of the file; the example needs four. Each dot of a key counts, and each part of a `[header]` for two. The same holds for `face.toml` |
| `id` | Two to eight parts of `a-z0-9-`, 64 characters at most. The first is no name of a device on Windows (`con`, `nul`, `com1`), for the id names a folder. There is one way to write an id, so two plugins of one id are the same plugin |
| `version`, `api` | A semantic version of 64 characters at most; `<major>.<minor>` of an interface the server knows (section 9) |
| `publisher` | Shown as it is: 1 to 64 characters, by the rule for the names of parties |
| Texts | Every `name`, `summary`, `label` and `arguments` (but the `name` of a command) is a key of `l10n`, 64 characters at most. The text behind it is in English at least, is plain, without `{ }`, for nothing gives it arguments, and in every language it is one line of 1 to 200 characters without control characters, direction overrides and what is not drawn, by the rule parties and rooms have for theirs, held to the text as the file has it: white space at either end or letters that are not in Unicode's form NFC are refused and not mended. It stands beside words of the client, also where that says whose page this is. The text behind `plugin.name` follows the rule for the names of parties and has 64 characters at most |
| `activity` | May be missing: a plugin of commands and messages only. `per-channel` is 1 to 64, and 1 when it is left out |
| `network` | At most 32 entries. A name alone is HTTPS and HTTP to it, on any port; `*.example.org` is every name below it and not `example.org` itself; `*` is every name. `tcp://name:port` and `udp://name:port` are for sockets, and `*` stands for every port or every name and address there too: `tcp://*:*` with `udp://*:*` and `*` is all of the internet, and the owner is asked for it in these words |
| Hosts in `network` | HTTP goes to names only: `*` alone does not allow `http://192.0.2.1/`. For sockets an address may stand in place of a name, an IPv6 one in brackets. Names are compared without regard to case and to a dot at the end. An international name is written in its ASCII form (`xn--...`) and has to be asked for in it: nothing converts it |
| `voice-play`, `voice-listen`, `chat-post`, `chat-read` | `true` or missing |
| `limits` | Whole numbers from 1 to the most of section 4.3; what is left out has the default there |
| Settings | At most 32, with keys of their own (`a-z0-9-`, 32 characters at most, as the values of choices) and the kinds `text` (`most`, 1 to 1,024 characters; 1,024 when it is left out), `secret` (the same), `number` (`least`, `most`, and `step` if not every number between is good; the default is `least` and a number of whole steps), `toggle`, `choice` (2 to 32 `choices`), `roles`. All but `secret` and `roles` may have a `default`, which for a `text` is empty or one line by the same rule as the texts above, as the file has it; `required` keeps the plugin off until there is a value |
| Commands | At most 16, `a-z0-9-` of 32 characters at most; having one is the capability `commands`. Two plugins with the same command: the client shows both with the names of their plugins |

The settings page of a plugin is made by the client from `[[setting]]`; no code of the plugin runs for it. A secret is written and never read back: the page
says only that there is one.

At installation the server checks the whole package (sizes, names, pictures, that both components compile and import only what they may) and makes three **parts** for the clients
from it, each named by its hash: the **face** (icon, texts, what a client needs of the manifest), the **assets**, and the **code** (`client.wasm`). The server part and the settings never leave the
server; the texts of their labels do, being in the same files as the others.

A part is a ZIP by the rules above, so one reader does for both. Its files stand in the order of their names, without times, and are packed as they are in the package: nothing is compressed a second time, so its bytes and its
hash depend neither on the system nor on the version of a compressor in the server. The manifest of the face is `face.toml` (`[plugin]`, `[activity]` and `[[command]]`, as in `plugin.toml`). A client checks every rule again
when it reads a part, but passes over keys of `face.toml` that it does not know. The face
does not say which texts are labels of settings: the client holds those to the rule when it makes the settings page.

What `parties-plugin-api` sees of a component without compiling it is its kind, the names of what it imports and exports, how much code it has, and how its modules and components lie in each other: 64 deep at most, also in the server part. That it is valid, and that its types are those of the interface, shows when
the plugin host compiles and links it: that half of the check is not built.

## 4. The server part

### 4.1 Life

`run(events)` is called once and lives as long as the plugin is on. It reads a stream of events (members open and close pages, send something, enter and leave the
room) and does what it likes between them; tasks of its own run side by side in it, as WASI 0.3 allows. One instance serves all channels the plugin is on for, so
what it knows is in one place.

| What happens | What the host does |
|---|---|
| A run begins, whatever the reason | `configured`, then `activity-started` with `resumed` for every activity that was there. Pages of the run before are closed with the reason "restarted"; the clients open them again by themselves, and each comes as a new `view-opened`. Who is in the room is asked with `in-voice` |
| It traps, or `run` returns an error | Starts it anew after 5 s, 30 s, and from then on every 5 minutes. The owner sees why. An hour without a trap starts the count anew |
| It is turned off, or the settings it needs are gone | `stopping`, five seconds, and its activities end |
| It is updated, or the server stops | `stopping`, five seconds; the activities stay, in the database, for the next run |
| Nobody has a page of an activity open or is in its voice channel for 30 minutes | Ends the activity |
| The plugin host itself ends | Every plugin is off for a moment; the server starts the host again by the same delays. Voice, chat and streams notice nothing |

**A member cannot fill the queue of the others.** What a page sends waits in a queue of its own (64 messages, 256 KiB). The server tells the page's client
how much of it the plugin has taken, and the client sends no more than fits: `send` is false until there is room, and the input `room` says when; the SDK tries again by itself. A client that ignores that loses the page. (QUIC alone would not do: its window is
4 MiB for a stream and 16 MiB for the connection, which the member's own voice state and video share.) The plugin gets the messages of the pages by turns. All other events have a queue
of 1,024. When it is full, a command and a new page are refused with "busy", chat messages are left out and counted in the log, and coming and going is kept as one last state for each member and view,
so that nobody stays in a room for the plugin who has left it. What starts and ends activities, sounds and the plugin itself is never left out: it has a place of its own, for there are 64 activities with one sound each at most. Only a plugin that takes nothing at all for 30 seconds while something waits counts as hanging, which is treated as a trap.

### 4.2 What it may reach

| WASI 0.3 | |
|---|---|
| `wasi:http` client | Yes, within `network` |
| `wasi:sockets` TCP and UDP, names | Yes, outward, within `network`. Listening is refused unless the host of the server names the port in `server.toml` |
| `wasi:filesystem` | One folder, `/`, on disk `<data_dir>/plugins/<id>/files`. Nothing above it exists, and a link that leads out of it is not followed |
| `wasi:clocks`, `wasi:random` | Yes. The random numbers are the system's: poker shuffles with them |
| `wasi:cli` | Standard output and error go to the log of the server under the name of the plugin, cut at 1 KiB a line and 100 lines a minute. No environment, no arguments |

Rust's standard library for the target `wasm32-wasip2` asks for WASI 0.2 underneath; the host links that too, with the same limits.

**The network of the server's owner is not the internet.** Before a connection is made, the address it goes to is looked at, not the name, for a name may point anywhere. An IPv4 address inside
an IPv6 one is taken out first. Refused, whatever `network` says, are all addresses that IANA's registries of special addresses do not call globally reachable (private, loopback,
link-local, unspecified, shared, multicast and so on), the addresses of the machine itself, and everything in the networks it is directly connected to; those are read
at the start and every minute. The host of the server can allow single addresses in `server.toml`. What stands elsewhere in the network of the same owner under
a public address is not known to us and is not protected by this.

A socket goes only to an address that a permitted name was resolved to in the last five minutes, or that `network` names itself. HTTP goes through a connector of ours
that makes the same checks, because wasmtime's own makes none.

### 4.3 Limits

| Limit | Default | The most a manifest can ask for |
|---|---|---|
| Memory | 64 MiB | 256 MiB |
| Files | 64 MiB and 10,000 of them | 1 GiB |
| Processor | A quarter of one core, with up to one second saved up; then it waits for tenths of a second | One core, within what all plugins have together |
| Network | 32 Mbit/s in, 8 Mbit/s out | The same |
| Connections and lookups open at a time | 32 | 128 |
| Bytes and tasks the host holds for it (HTTP bodies, streams) | 16 MiB, 256 tasks | The same |

- **Files are counted when they are written**, in the calls that write, lengthen or make a file, and refused there with "no space". wasmtime has no such limit, so our own layer stands before its
  file interface, in WASI 0.2 and 0.3; the same for the bytes of sockets. When less than 1 GiB is free on the disk, no plugin can write.
- All plugins together have what `server.toml` gives them (section 8). A plugin whose memory does not fit beside those that run is not started, and the owner is told.
- **The processor share of the whole plugin host** counts plugins, finished pages for the iPhone, compiling and Opus. Unless `server.toml` says otherwise it is half of the machine's cores: half of one on a
  machine with one. When it is used up, plugins get turns, the one that had least first.
- The process is started by the server and talks to it over its standard input and output, so it needs no socket and no port. It gets no environment and none of the server's open files.
- **It must not take the server with it.** When the system runs out of memory it is to end the plugin host first (it raises its own `oom_score_adj`), and the unit needs `OOMPolicy=continue`, since systemd otherwise stops the whole
  service. A stop reaches both processes at once, from systemd or Ctrl+C; the plugin host ignores the signal and ends after `stopping`, or when its pipe closes.
- **The list of the machine's own networks** (section 4.2) is read through netlink, which our unit forbids (`RestrictAddressFamilies`). P1 adds `AF_NETLINK` with its reason. Wherever the list cannot be read, plugins have no network and the owner is told.
- It lowers its own priority where it may. **Under our service for Linux it may not:** the unit filters the calls for that (`@resources`). There the processor share is what holds.

Other bounds of the server side:

| | |
|---|---|
| Plugins on a server; activities at a time | 32; 64, of which one member can have started 4 |
| `server.wasm` | 16 MiB. Compiled once at installation and at each start, one at a time, on a thread of its own in the plugin host |
| Status line | One change a second for each activity reaches the members, the last one. 128 characters when formatted, 8 arguments |
| Arguments of a command; its answer | 1,000 characters each |
| Pictures given with `set-picture` | 512 KiB and 1024 by 1024 each; 64 for an activity, 32 MiB for a plugin, which count to its memory; 4 a second, 64 at once |
| Messages written; deleted | 10 in 10 seconds together |
| Log | 1 KiB a line, 100 lines a minute; the newest 1 MiB of each plugin is kept |
| Sounds | One for each activity |

## 5. The client part

### 5.1 Life

One instance per view. The engine gives it what happened (`update`), and when it answers that something changed asks for the page (`page`). The engine
compares the page with the one before and hands the window what is different.

It has no files, no network, no random numbers and no clock but the time of the party. What it knew is gone when the page is closed; the server part sends it
again. That is the whole of what it can do: `send` to its server part, `wake-after`, and `cue` for a short sound of the package.

It is built for `wasm32-unknown-unknown` and made into a component by a tool of the SDK (`wit-component`). A build for `wasm32-wasip2` brings the imports of Rust's standard library
with it and is refused.

### 5.2 What a page can be made of

Rows, columns, layers, scrolling lists; texts in the roles of our typography; pictures of the package, and pictures the server part gave (the cover of a
track); our symbols; the picture of a member; buttons, text fields, sliders, switches, progress; a clock that counts by itself; links; and the **scene**.

A scene has coordinates of its own, for example 1600 by 900, and is scaled as a whole to its place. What is in it is placed freely, turned, scaled and
layered. With `motion` a thing travels to its new place; with `entrance` it comes from somewhere. That is a card flying from the deck to a player, a chip
sliding into the pot, a table that lights up around whoever is next. The client's own animations do this work, at the refresh rate of the screen.

Rules a page is held to, before anything of it is drawn:

| | |
|---|---|
| Nodes, depth, text | 2,000; 32; 256 KiB |
| New pages | 30 a second; more are drawn as one |
| Time | 100 ms for one call, 2 s for the first; then the page is closed and says that the plugin does not answer |
| Share of the processor | A quarter of one core for each page, up to one second saved up; then calls wait, and messages wait at the server. `wake-after` has at least 33 ms |
| Compiling | One at a time in the whole client, on a thread of low priority, never the one of the window or of sound. Before it, a look at the file: 4 MiB in all, 20,000 functions (those of all modules in it, and the ones that lead into and out of the component), 128 KiB for one, 64 modules and components inside of it. After 20 s the page says that the plugin cannot be loaded; the thread cannot be stopped and is waited for before the next. The numbers are assumed and get measured in P3 |
| Memory | 32 MiB |
| Pictures | Packed: 4096 by 4096 at most. That is what the header says; the decoder has the same limit of its own, because the frame in a WebP can state another size. Each is decoded to the size it is shown at; 64 MiB of them for a page, and what goes beyond stays a grey field |
| Sounds | Four `cue` a second |
| A page that breaks a rule (a key twice, a child that stands before its parent, a number that is none) | The page before it stays. After ten the view is closed |

**Measures in a scene.** Every number inside it is of its own coordinates, and texts grow and shrink with it, a role having its usual size at the scale 1. A text that would come out below 11 pixels is
not shown smaller but at 11 and cut to its place; a button takes presses in at least 44 by 44 pixels for fingers, and where two of them overlap the nearer one wins. The page is told its place, so a plugin brings
coordinates that fit it: a wide table for a window, an upright one for a phone. One table scaled down to a phone cannot be read, and that is a fault of the plugin.

Outside a scene, fonts, sizes of text, focus rings, the least size of what is pressed and the names for the keyboard are the client's. "Less motion" of the user wins.

### 5.3 What it is told about people

The names of the members its page names, by numbers it can have only from its server part; the user's own member, language, light or dark, the size of the page. Not: the picture of a member (it says
*where* a picture goes and the client draws it), addresses, keys, other channels, other parties, what is typed anywhere else, who speaks.

### 5.4 A page cannot pass for Parties

A plugin draws what it likes, so it can draw a box that asks for a recovery phrase. Against that: a page is always inside a frame of the client with the name of the plugin and a way out,
also in a window of its own and on the whole screen, where the frame stays; it is never over the client's own dialogs; and it opens only when the user presses something.

As a help against mistakes a field that holds a valid recovery phrase does not hand it on, and says why. **That is not a protection:** a plugin hears what is typed letter by letter, and can ask for one word after the other. What protects is that Parties never asks for the phrase inside a party, and the frame says whose
page it is.

The first time a user opens a plugin in a party, the client says who made it, that it came from this party, and what it will see (your name, that you have the
page open, what you do in it). One press, once for each plugin and party.

## 6. Protocol

All of it belongs to the feature `plugins` ([03](03-protocol-v2.md) section 11).

**State and requests**, area *Plugins*, numbers 256 to 287 of the envelope:

| | |
|---|---|
| In `Ready` | The plugins that are on (id, version, what a press does, hash and size of the three parts, commands), and the activities in the channels the member sees |
| Events | `PluginChanged`, `PluginRemoved`, `ActivityStarted`, `ActivityUpdated` (the status line), `ActivityEnded` |
| Requests of members | `StartActivity` (plugin, channel), `EndActivity`, `RunCommand` (plugin, channel, name, arguments), answered with what the plugin answers |
| Requests of the owner | `InstallPlugin` (announces the file, as `BeginUpload` does), `ApprovePlugin` (the capabilities), `ConfigurePlugin`, `SetPluginChannels`, `EnablePlugin`, `RemovePlugin`, `ListPlugins` (with what is not on, the reason, and use of memory, disk, network and processor) |

| Rate class | |
|---|---|
| `StartActivity`, `EndActivity` | 1 in 2 seconds, burst 4 |
| `RunCommand` | 1 a second, burst 5; at most 2 of a member under way |
| Opening a plugin stream | 2 a second, burst 8 |
| Requests of the owner | As administrative changes |

**The plugin stream**, type `0x05`, both ways, opened by the client: one for each view. This is the channel between the two parts.

1. The client opens it and names the activity, language and whether it wants finished pages (section 13). The server checks the rights, and the plugin gets `view-opened`.
2. From then on both write frames `[length varint][PluginFrame]`: a message of the plugin, how much was taken, a part of a picture the page asked for, a finished page (section 13) with the sounds to play and what the person did on it, the time, or the reason of an end.
3. Closing the page, leaving the party or losing the right ends the stream, and the plugin gets `view-closed`.

| | |
|---|---|
| Order and loss | As sent, nothing lost: it is a QUIC stream. A lost packet of a plugin holds up neither voice nor chat nor another page |
| Priority | Below video, above bulk requests and files |
| Streams | Four views open per connection. The server grants 13 bidirectional streams in place of 9 to clients with the feature |
| Client to server | 16 KiB a message; 40 a second, burst 80, for all pages of a member together. The client refuses what is over (`send` is false), and what would leave more than 64 messages or 256 KiB untaken. The server hands on at that rate and closes nothing for a burst that arrives late |
| Server to client | 64 KiB a message. At most 1 MiB of messages waits for one view; then the view is closed, and the client opens it again and gets a fresh start |
| Pictures | Go beside the messages, one part of 16 KiB after the other and only as fast as the client reads. They do not count as waiting messages, and a message goes before the next part |
| Who is speaking | The server writes the member and the view on every message it hands to the plugin. The client part cannot claim to be somebody else |

What the parts say to each other is theirs: bytes, which our SDK fills with a Rust type on both sides.

**The time of the party** is a clock of the server in milliseconds, set to the time of day when the server starts and steady from then on, so that a corrected system clock moves nothing. The protocol had none a client could use, so it is new: `Ready`, `ActivityStarted` and `ActivityUpdated` carry the
server's time, and a plugin stream begins with it and repeats it every 30 seconds. The client adds half the round trip QUIC measured, keeps the difference to its own steady clock, and lets the shown time never run
backwards. A clock of the computer that is wrong does no harm. How exact it is depends on the path; some tens of milliseconds are assumed, and enough for a card game and a track.

**Sound.** A plugin that plays has a track of the kind auxiliary in the voice channel, without a session and with its activity named. The rules for
auxiliary sound hold: deafened members get none. The plugin writes samples; the plugin host paces them and encodes Opus (stereo, 128 kbit/s,
within the limit of the channel); the server sends the packets on as it does those of members. Each listener has a volume for it, our slider, in the frame of the page and
on the line under the channel. The plugin neither sees nor sets it.

**The sound belongs to the room, not to who started it:** it goes on when they leave, are muted, kicked or banned. So whoever has `MuteMembers` in the channel can end an activity that plays, and ending it is one press on its line.

**Messages.** `chat.post` writes a message whose author is the plugin: no member, but the id and the name of the plugin, kept with the message so that the history reads the same after the plugin is gone.
A mention in it notifies nobody, whatever it says, and slow mode does not hold it.

**A client without the feature** is sent no plugins, activities or tracks of theirs, and no datagram of such a track. Messages of a plugin are in the history it reads: with the author 0, which means "written by the server" today and
comes with a field `system` that says what. Whether today's client shows or drops one without that field was not looked at; P2 finds out.

## 7. The parts in the client

1. `Ready` or `PluginChanged` names the SHA-512 and the size of the face, the assets and the code.
2. The **face** is fetched as soon as the client sees the plugin, for the line under a channel, the commands and the messages need its icon and texts. Assets and code are fetched
   when the user opens a page.
3. For each, the engine looks into the cache of this party. What is there is checked against its hash and used. Otherwise it comes over a file stream (`0x03`, whose header names a part in place of an
   attachment), is checked against the hash, unpacked within the limits, and kept.

The cache is the one for pictures ([08](08-client-design.md) section 2): files sealed with the cache key of the party, removed when the party refuses the member, inside the one size the user has
set for it, and gone with "Clear". The same plugin of two parties is kept twice; in return no party can find out from another one's files what a user has. The compiled form is kept in memory only.

A new version of a plugin changes the hashes, of those parts that are different. Pages that are open are told, and open anew.

| Limit | |
|---|---|
| Package | 64 MiB |
| Face | 1 MiB, packed and unpacked; 64 languages |
| Assets | 16 MiB packed, 64 MiB unpacked, 512 files |
| Code | 4 MiB, packed and unpacked |

A package whose parts would be larger is refused when it is installed.

## 8. Who may do what

| | Who |
|---|---|
| Install, approve the capabilities, update, remove; turn on `voice-listen` or `chat-read` for a channel | The owner of the party, in the client or with `partiesctl`. It brings foreign code onto the machine, so no permission hands it out |
| Settings, on and off, in which channels | `ManageServer`; a channel only with `ViewChannel` in it, so that nobody opens a hidden channel for a plugin they can ask |
| Start an activity, open its page, take part, use a command | The new permission `UseActivities` (bit 46, by channel, on for everybody on a new server), with `ViewChannel`, and in a voice channel `Connect`. It joins the default of "restricted until verified" |
| Start one that plays sound, in a voice channel | Besides, `UseAuxAudio`, being in the room, and not being muted by a moderator. The plugin can ask the same of whoever adds to a queue (`play-sound`) |
| End an activity | Whoever started it, `ManageChannels`, and for one that plays sound `MuteMembers`, each in the channel |
| Finer rights inside a plugin (who may skip a track) | The plugin asks for `roles` as a setting, the owner names roles, and the plugin asks `has-role-of` |
| All of it, or none | The host of the server: `[plugins]` in `server.toml` |

```toml
[plugins]
enabled = true            # false: nothing of this chapter exists on this server
native = false            # true: compiled to machine code; not under a service that forbids executable memory
memory_mb = 1024          # of all plugins together, like the next three
disk_mb = 4096
in_mbit = 128
out_mbit = 32
processor_percent = 0     # of one core; 0: as section 4.3 says
hosted_pages = 16         # section 13
allow_addresses = []      # private addresses a plugin may reach, such as "192.0.2.10:8080"
listen_ports = []         # ports a plugin may listen on
```

On a server that exists already nobody but administrators has `UseActivities`; the page "Plugins" says so and offers to give it to everybody.

A new version that asks for more than the owner approved stays off until they approve it. Installing, approving, settings (never a secret), turning on and off and
removing are in the audit log.

**A plugin works only in the channels it is on for.** Every function that takes a channel is held to them, `in-voice` included, and a command names the room of its member only if the plugin is on there. `members` answers for whoever is a member of the party: the numbers come
from the plugin itself, which keeps them for a balance, say. But what it learns in one of them it can tell in another: that is what
its owner trusts it with, and why hearing and reading are turned on for each channel by the owner and nobody else.

**Where it is kept.**

| | |
|---|---|
| `<data_dir>/plugins/<id>/package.pplug` and `files/` | The package and the folder of the plugin, owner-only like the rest of the directory |
| The database | What was approved, channels, settings and secrets, activities. A secret is there as readable as the key of the server is, and never in the log, the audit log or an answer |
| A backup | The database alone, as today. After a restore a plugin whose package is missing is listed as "Install it again" and is off. **The balances of poker are in its folder and so are not in a backup;** the full export has `plugins/` too |
| `RemovePlugin` | Everything goes: package, settings, secrets, activities and the folder. The question before it says so and offers to keep the folder |

**Updates.** A plugin is updated by installing a newer file of the same id. The two first plugins come with the server: they are listed as "Available", are not installed
until the owner presses "Add", and a newer server offers its newer ones. No catalogue on the internet and no signatures of publishers in this version: what
the owner installs is what they trust.

## 9. The interface in short

| Interface | For | Capability |
|---|---|---|
| `events` | What the server part is told | |
| `party` | Members, channels, rights | |
| `settings` | What the owner set | |
| `activities` | The start for somebody who asked, the status line, the end | |
| `views` | Messages and pictures to the pages | |
| `time` | The same clock in both parts | |
| `audio` | Sound into the room | `voice-play` |
| `commands` | The answer to a command | `commands` |
| `chat` | Writing in the name of the plugin | `chat-post`; reading arrives as events, `chat-read` |
| `voice` | Hearing the room | `voice-listen` |
| `ui`, `client` | The client part | |

`voice-listen` is for the chronicler of D-35, and is the only place where the server decodes voices. While it is on, the channel says so to everybody who sees it, again to
everybody who enters, and it cannot be on in a channel with end-to-end encryption. It is designed here and built last.

**Versions.** The package `parties:plugin` follows semantic versions. A server runs every plugin of its major version whose minor it knows. Within a major version functions
and interfaces are added and nothing is changed or removed; an event, an input or an element is a case of a variant, which cannot be added to, so new ones come
as a new interface beside the old one. A component may import `parties:plugin` in the version that `api` names or an older minor one, and never a preview (`-rc`), neither of it nor of WASI.

**The SDK** is the crate `parties-plugin`: it hides the flat list of nodes behind builders, carries typed messages between the parts, and has a program that runs both
parts on one machine without a server, for the tests of a plugin. Plugins can be written in any language that makes components; Rust is what we write, try and document.

## 10. In the window

To be drawn in Mazok before it is built. What the drawing has to hold:

| Place | What is there |
|---|---|
| Under a voice channel in the list | One line per activity: its icon and its status ("Track name, artist", "Poker, 4 at the table") |
| The voice room | A button "Activities" with what can be started here. An activity is one of the things on the canvas, beside the streams: it can be large, one of several, in its own window, on the whole screen |
| The frame of a page | Icon and name of the plugin, who started it, the volume if it plays, "Close"; "End for everybody" for those who may |
| Settings of the party, "Plugins" | Installed and available, on and off, channels, settings, what it may do, what it uses, why it stopped |
| Phones | The page takes the whole tab, in the frame |

What a person does on a page is a `Command` of the core like everything else (`PluginInput`: view, key, what), so tests and the MCP interface can play a hand of poker.

## 11. Poker

Texas hold'em without limit, two to nine players, for chips that are worth nothing.

| | |
|---|---|
| At the table | The table is a scene: green cloth, seats around it with our pictures of the members, their chips, the cards, the pot, a ring that runs out (`left`) around whoever is next. For phones there is an upright one. Cards fly from the deck, chips slide into the pot, the winning hand is lifted out |
| Session | Everybody sits down with the same stack. The balance of the session (won and lost since it began, buy-ins counted) is on a panel beside the table; it is kept in the folder of the plugin and survives a restart |
| Rules in the settings | Stack, blinds and how they grow, time to act, whether one may buy in again |
| Coming and going | Whoever loses the connection has the time to act and then checks or folds; the seat is kept for five minutes. Others may watch. A server that stops in the middle of a hand gives every bet of it back |
| Secrets | **The server part deals and knows; a client is sent only what its user may see.** The cards of others are not in the messages at all until the showdown, so a changed client shows nothing more. The deck is shuffled with the system's random numbers |
| Tests | The rules are a crate without any plugin around it: order of hands against published tables, side pots, all-in with unequal stacks, properties such as "no chip appears or disappears" |

## 12. Music from SoundCloud

| | |
|---|---|
| The page | What plays, with cover, artist, a link to it on SoundCloud and how far it is; the queue, in which one can move and remove; search; a field for a link to a track or a playlist |
| The line under the channel | The track |
| Commands | `/play <link or words>`, `/skip`, `/queue`. `/play` starts the music in the room the member is in; the answer is seen by them alone |
| Rights | A setting names the roles that manage the queue; without one, everybody who may bring sound into the room. Skipping someone else's track by a vote of half the room |
| Sound | HTTPS to the API of SoundCloud, then the stream (AAC); it is decoded in the sandbox, not in the server |
| An empty room | Pauses after a minute, ends after ten |

**SoundCloud's rules, read on 2026-12-29** ([terms](https://developers.soundcloud.com/docs/api/terms-of-use), [guide](https://developers.soundcloud.com/docs/api/guide)):

- Every use needs an application registered with SoundCloud and its id and secret. So **each server brings its own**, as two settings. The way SoundCloud recommends for
  registering asks for the paid plan Artist Pro; whether the other way (its page "Your Apps") is open without it was not tried.
- Artist, SoundCloud and a link to the track must be shown. Nothing may be kept beyond the session. Tracks their makers closed to others (`access: blocked`) do not play.
- 1,500 starts of a track in 24 hours for each application ([rate limits](https://developers.soundcloud.com/docs/api/rate-limits)). The page says so when they are used up.
- Whether the addresses of the sound itself stay below the names in the manifest is not in the guide. P6 finds out with a real key.
- **The terms forbid "any webcasting radio app" and "an on-demand listening service" that brings the tracks of many people together.** A room that listens together may be
  read as either. We cannot settle that by reading: SoundCloud may take the key of a server away, and its owner answers for the rights in what is played. The settings page of the
  plugin says so.

## 13. Phones and stores

| | |
|---|---|
| Android | Like the desktop. Google's rule against downloaded code excepts "code that runs in a virtual machine or an interpreter" with indirect access to the system, which is what Pulley is |
| iPhone | Apple's rule 2.5.2 forbids downloading code that changes what an app does. Rule 4.7 allows "plug-ins" that are not in the app, and asks for a list of all of them with links, filters, reports and limits by age, which a program with thousands of private servers cannot give |

So on the iPhone **no code of a plugin is downloaded**: the server runs the client part for it and sends the finished pages over the plugin stream. Decision 1 makes that possible: a page is data. The
person sees and does the same. It costs the server one more instance for each open page, with the limits a page has everywhere (section 5.2): 16 at a time and so 512 MiB at the worst, beside `memory_mb`. The next person is told that no place is free. A page is sent as what differs from the one before,
in as many frames of 64 KiB as it needs and 2 MiB at most. It does not count as waiting messages; while one is being sent, only the newest page waits. What the person does goes up
on the same stream, 60 actions a second at most, and of a slider or a field only the last value. Face and assets are fetched as on any client: they are pictures and texts. This is our reading of the rules, and Apple has the last word. **Nothing
of it goes into the app while the first version is in review.** Until this step is built, an activity on the iPhone is its line and its sound, and says that its page opens on a computer.
Simulated gambling, too, is a question of Apple's for the age of an app: poker has to be answered for there before that version is sent.

## 14. What was tried

On one Windows PC, on 2026-12-29 ([spike 022](../spikes/022-plugins-on-wasmtime.md)), with wasmtime 48.0.12 and the WIT of this design:

| | Pulley | Native |
|---|---|---|
| A page of 300 parts, made and handed over | 1.7 ms; 3.9 ms on a busy PC | 0.13 ms |
| One second of AAC sound decoded | 76 ms | 1.4 ms |
| One second of MP3 sound decoded | 131 ms | 1.9 ms |

An endless loop was ended on time, and a component that asks for more than the client's interface was refused. Two small Rust plugins were built against the WIT, one for each world.
**Not tried:** Linux, macOS, phones, ARM; the folder's walls; the network; drawing; sound anybody heard; changing 44.1 kHz to 48 kHz, which comes on top of decoding.

## 15. What can go wrong

| Threat | What stands against it |
|---|---|
| A plugin breaks out of the sandbox of the server | A process of its own without the key and the database in its memory. **It is not a wall:** the process runs under the account of the server, and code that broke out could read the files of that account. A wall needs another account or the system's own sandbox (Landlock on Linux), proposed for later. Versions of wasmtime are watched: security releases are ours to pass on |
| A plugin attacks the client | Compiled here, interpreted, no WASI, memory and time bounded. **A stranger's file still goes through wasmtime's compiler and interpreter in the process of the client**, which are of the second tier, and faults that let code out were found this year (CVE-2026-115889 and others). So: code is loaded only after a press, the client keeps up with wasmtime's releases, and a process of its own for it, as on the server, is looked at in P3 where the system allows one |
| A plugin looks around in the network beside the server | Section 4.2 |
| A plugin eats the server | Section 4.3 |
| A server hands out a harmful plugin | What it can do is draw a page and learn what is done in it (section 5.3, 5.4) |
| A member sends rubbish to a plugin | Bounded in size and rate, and in a queue of its own; the SDK decodes without panics. A plugin with a fault can be made to trap by a member, and is then away for up to five minutes at a time for everybody. The log names the event before the trap and its member |
| A plugin carries sound or messages out | It hears and reads nothing without a capability the owner approved, and `voice-listen` is shown to everybody |

Everything that parses what comes from outside (package, parts, pages, frames) gets a fuzz target.

## 16. Crates

| | |
|---|---|
| `crates/parties-plugin-api` | **Built.** The WIT, the manifest, the package and its parts: reading, checking, limits. No runtime. With it the program `parties-pack`, which needs nothing the crate does not have |
| `crates/parties-plugin-host` | wasmtime for both sides; features `server` (WASI, sound) and `client`. The only crate that names wasmtime |
| `crates/parties-opus` | Our Opus wrapper, taken out of `parties-audio`, because the plugin host needs it without devices |
| `parties-proto`, `parties-server`, `parties-core`, `parties-ui` | Their share: messages, state and rights; streams and cache; the renderer of pages |
| `plugins/` | A workspace of its own, for `wasm32`: `sdk/` (`parties-plugin`), `poker/`, `music/` |

## 17. Order of building

Each step is a pull request or a few, and leaves `main` able to be released.

| Step | Result | Shows |
|---|---|---|
| P1 | API crate (built), plugin host, process, limits, our layer before files and sockets, network; a test plugin that tries to get out | Every line of sections 4.2 and 4.3 has a test that fails without it |
| P2 | Protocol, state, permission, installation, settings, `partiesctl plugins`, the plugin stream | Two headless clients and a test plugin talk to each other |
| P3 | Client part in the engine: cache, Pulley, pages compared, limits | A page from a server, headless |
| P4 | The drawing in Mazok, then the renderer, the canvas, the frame, the page "Plugins" | The test plugin in the window |
| P5 | **Poker**, with the SDK as it turns out to be needed | A round between clients |
| P6 | Sound: `parties-opus`, `audio.play`, the volume; **music from SoundCloud** | A track heard in a room, with a key of the owner's |
| P7 | Android on a device; the iPhone's pages from the server | |
| P8 | `chat-read`, more commands, the guide for others who write plugins | |
| P9 | `voice-listen` and the transcripts of section 19 (D-57) | What two members said in a room, read by day on the page |

## 18. Open questions

| Question | Until it is answered |
|---|---|
| Who has an application at SoundCloud to try with? (That it is SoundCloud, whatever its terms put at risk, the owner decided on 2026-12-29) | P6 is built to the end but for the trial with a real key |
| `symphonia`, which decodes AAC in the music plugin, is under MPL-2.0 (weak copyleft: changes of its own files are published). An exception to D-18 | It is linked into the plugin only, not into the server or the client |
| Should an administrator be able to install plugins, too? | The owner only |
| Does poker belong into the app for the iPhone at all, given the age it brings? | Decided at P7 |

## 19. Transcripts of a voice channel

The chronicler of D-35, as the owner ordered it on 2026-12-30 (D-57): what is said in a channel as text, for each member, with the time, to be read by day, on and off for each channel.

**Who said it is known without guessing.** Every member sends a voice of their own, and `voice-listen` hands it over with the member and the time of the party. Nobody has to be told apart by their voice.

**Recognizing.** [tinyasr](https://github.com/dkaraush/tinyasr) (Apache-2.0, models included) is a Rust library without dependencies that is built for WebAssembly too. As its documentation and source say:

| | |
|---|---|
| While somebody speaks | A session for live sound gives words at once, corrects the open sentence at pauses, and then makes it final with a time for each word. It finds pauses and the end of a turn itself |
| Languages | One model holds Russian, Ukrainian and English: 32 MiB packed, about 120 MiB in memory. A session recognizes one language, given beforehand; a second small model can tell which one is spoken |
| Errors | 5 to 8 of 100 words in Russian, on read sentences. Friends who talk over a game will come out worse |
| Speed | Measured in wasmtime on one PC ([spike 023](../spikes/023-tinyasr-in-wasmtime.md)): 8 to 11 % of a core for each who speaks, when a sentence is recognized once it is over. Live words cost 35 to 66 % for one, and with four who speak a thread falls behind. In Pulley it takes 14 times as long as the sound lasts |

So the server part recognizes by itself: no voice leaves the server, no key and no paid service are needed. It takes each sentence when it is over, and the line appears some seconds after it was said.
One copy of the model serves all. **The plugin needs `native = true`** and says so where it is turned on; the quarter of a core that is the default is enough for two who speak without a break, and with more the lines come later.
The model does not fit into `server.wasm`: the plugin fetches it once into its folder, from one address its manifest names, and checks it against a hash it carries.

**The page.** The days of a channel, and for one day the lines in order: time, picture and name of the member, text. The present day grows while people speak. Lines keep the time in UTC, and the page puts them into the days of whoever reads.

**Who may do what.**
- The owner of the party turns it on for a channel (section 8). The channel says so to everybody who sees it, and again to everybody who enters (section 9).
- Reading: whoever may see and enter the channel. Proposed.
- Kept for 90 days, a setting. The owner can delete a day, and members what they said themselves. Proposed.

**What is missing for it so far.**
- `voice.listen` belongs to an activity, and an activity is started by somebody. Transcripts go on for as long as the plugin is on for the channel, also after a restart of the server: `listen` has to take a channel, and an event has to say that a channel was turned on or off. Its page has to open without a running activity.
- The server decodes Opus for every member who speaks. Its cost is not measured.
- The check of what a component costs to compile has to let SIMD through: without it the recognizing takes eight times as long.

**Still to be tried before it is built:** real talk in Russian with English words in it, with the consent of who speaks; the machine the server runs on; what decoding Opus costs.
