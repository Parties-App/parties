# 21 — Plugins

> Status: design, 2026-12-29. Asked for by the owner that day (D-56). **Step P1 is begun:** the crate `parties-plugin-api` reads the manifest, the package and its
> parts and checks them (section 3), and `parties-pack` makes a package of a plugin (section 9). The crate `parties-plugin-host` runs a server part in its sandbox: its life, its folder and its limits
> (sections 4.1 to 4.3) are built, with the network and all interfaces but `voice`, which refuses.
> **Step P2 is begun:** a server takes plugins in, keeps them, and their owner approves, sets up, turns on and removes them (section 6 "State and requests", section 8), with requests and with `partiesctl plugins`.
> **They run on it** (section 4.4 "As built"): a plugin learns of the party, its settings and the rights of members, and who comes and goes in the voice channels it is on for. It writes into their chats and deletes what it wrote. Members start its activities and end them, everybody who sees the channel has them with their line, and members give it commands and get its answers (sections 4.1, 6 and 8). A client opens pages of an activity, and the two sides exchange messages and pictures over a stream of each (section 6); that is built in the protocol, the server and the engine of the client (`parties-core`), and nothing in the window opens one yet. Sound is answered as if the activity were not there.
> **Step P3 is begun:** the server gives the parts of a plugin to its members, and the engine of the client fetches, checks and keeps them (section 7). `crates/parties-plugin-host` runs a client part and checks its pages (section 5.5), and the engine joins the two: it opens the page of an activity as a whole (section 5.6). Nothing in the window asks it to yet.
> **Step P4 is begun:** the window shows what a plugin wrote with the word "Plugin" beside its name and its icon in a square (section 6), and the Storage page says what plugins take (section 7). The page "Plugins" of the party settings lists them, adds them from a file, approves, turns on and off, chooses channels, changes their settings and removes (section 10.1). Under each voice channel stands a line for what runs there, and the button "Activities" in the head of the channel starts an activity; one is ended for everybody from the menu of its line (section 10.2). **No page of an activity can be opened in the window yet,** so what is started there shows its line and nothing else. The engine under it (`parties-core`) keeps the plugins with their faces and their activities, sends the requests and carries the pages; `partiesctl plugins` lists activities and ends them.
> **Step P5 is begun:** the rules of a hand of poker are there and the server part that plays it with a table of people (section 11), and so is the SDK with the program that builds and packs a plugin (section 9 "The SDK").
> The owner decided on 2026-12-30 that plugins run as machine code only, and inside the server and the client, not in processes of their own.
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
activity in one client. The **plugin host** is the part of the server that runs the server parts, on threads of their own.

```mermaid
graph LR
    subgraph Client
        CORE[Client engine] <--> CP[Client part, machine code]
        CP -->|page| UI[Window: lays out, draws, moves]
        UI -->|what the person does| CP
    end
    subgraph parties-server
        SRV[World, streams, sound] <--> HOST[Plugin host]
        HOST --> SP[Server part, machine code]
    end
    SP --> DIR[(its folder)]
    CORE <-->|QUIC: plugin stream per view| SRV
    SP -->|WASI 0.3| NET((Internet))
```

## 2. The decisions behind it

| # | Decision | Why, and what was left aside |
|---|---|---|
| 1 | **The client part describes a page; the client draws it.** A page is a tree of rows, texts, pictures, buttons, and a *scene* with free positions. Movement is declared: "this card is now there, in 250 ms" | Code of the plugin runs when something happens and never per frame. So the window is never held up, texts and buttons look like the rest of the client, and the same page works in a window, on a phone and for the keyboard. A canvas painted by the plugin at 60 frames a second would lose all of that |
| 2 | **Plugins run inside `parties-server` and inside the client**, on threads of their own, and in no process of their own. Decided by the owner on 2026-12-30 | One program to start, to watch and to install. **What it costs:** whoever breaks out of wasmtime has what the server has, its key and the database included, or what the client has. A component that makes the compiler take more memory than the machine has ends the server or the client, and every voice in it. So can a plugin that runs, through a fault in wasmtime that is no panic: there were advisories this autumn about guests that end the program around them. What stands against all that is in section 4.4 |
| 3 | **wasmtime 48**, the long-term line: two years from 2026-08-20 | It builds with our Rust 1.97; version 52 asks for 1.98. The final WASI 0.3.0 is in wasmtime since 46 |
| 4 | **WASI 0.3, knowing its state.** In every release up to 52.0.1 `wasmtime-wasi` calls its 0.3 half "experimental, unstable and incomplete" and says that security faults found only in it get no patch releases | The standard is final, this host of it is not. It is what the owner asked for. The page of the tiers in version 48 names the interfaces of WASI for files, clocks, random numbers, sockets and HTTP and the component model as of the first tier, and says nothing of 0.3 or of the async half of the component model, on which our own interface stands |
| 5 | **Plugins run as machine code everywhere**, on the server and in the clients. It is made from the component on the machine that runs it. Code compiled elsewhere is never loaded: wasmtime trusts such a file blindly. Decided by the owner on 2026-12-30 | wasmtime's interpreter is too slow for what plugins are to do. **What wasmtime says of it** (the tiers in the source of version 48): x86-64 Linux with glibc, Windows and macOS are of the first tier, the one with promised security releases. ARM of 64 bits is of the second on Linux and macOS, which lack continuous fuzzing, and of the third on Windows, Android and iOS. Where there is no compiler for the processor, or the system forbids executable memory, the plugin host does not start and says why; wasmtime would take its interpreter by itself |
| 6 | **Money stays play money.** Parties has no payments, and poker counts chips that cannot be bought or cashed in | Anything else is gambling with licences in every country |

## 3. The package

A `.pplug` file is a ZIP with exactly these places; anything else in it is an error.

| Place | What | At most, unpacked |
|---|---|---|
| `plugin.toml` | The manifest | 64 KiB, with tables and lists eight deep in each other |
| `server.wasm` | The server part | 16 MiB |
| `client.wasm` | The client part: there if, and only if, the activity opens a page | 4 MiB |
| `icon.png` | 256 by 256 | 512 KiB |
| `assets/` | May be missing. Pictures (`.png`, `.webp`) and sounds (`.wav`) for the client part, also in folders. A page names one by its path below `assets/`, such as `cards/ace.png`. A sound lasts three seconds at most and is what the client plays its own from: 16-bit PCM, mono, 48 kHz | Section 7 |
| `l10n/<language>.ftl` | Its texts, in the part of Fluent ([16](16-translation.md)) that is described below. The language is a tag in its usual spelling (`en`, `pt-BR`). English must be there; the others fall back to it | 256 KiB each; a message 16 KiB with 64 opening brackets |
| `LICENSES.txt` | What it is made of, in UTF-8 | 1 MiB |

**The ZIP is read strictly**, so that there is one answer to what is in it. Names are ASCII letters, digits, `-`, `_` and `.` with `/` between folders, 128 characters at most, and no part of
one starts or ends with a dot or is the name of a device on Windows, whatever follows its first dot (`con.png`). Neither two files nor two folders may differ only in upper and lower case, and no path is a
file and a folder. The files lie one behind the other from the first byte to the directory, which ends the file; the
header of each says what the directory says of it. Files are stored or deflated, with their sizes in front. No entries for folders, no links, no encryption, no ZIP64, no comment, neither of
the archive nor of a file. Of the extra fields only times and owners are let through (`0x000A`, `0x5455`, `0x5855`, `0x7855`, `0x7875`): another could give a file a second name, and then two programs see two packages. Every
stated size is compared with its limit, and with what so many packed bytes can hold, before anything is unpacked; so are the sums, of the assets and of the icon with all texts (section 7). `parties-pack`, a
program of its own (section 9), makes such a file and says what is wrong with what it is given.

**What a language file may use:** plain text, texts and numbers in braces (`{ "a" }`, `{ 5 }`), an argument (`{ $points }`), another message or an attribute of one (`{ hand }`, `{ hand.short }`), a term (`{ -poker }`), and a choice by an argument, a number or a text. The
variants of a choice are numbers, words, or the plural categories of the language (`one`, `few`, `many`). A text a plugin gives as an argument may name a variant on purpose: with "game" in `$kind` that of `[game]` is taken. **The name of a member is shown and never chosen** (`TextValue::Written`): whatever somebody calls themselves, the default one is taken. There are no functions (`NUMBER`, `DATETIME`), and a term gets no arguments. **A moment is an argument of its own kind** (`moment`: in the time of the party, and whether the time of day, the day or both are shown): the client writes it as it writes the times of messages, in its language and in the time zone of its user, which a plugin is not told. In a choice it is like none of the variants, as the name of a member. A package that uses anything else is refused when it is packed and when it is installed, in words that name the
message, and a face that reaches a client all the same breaks the rules (section 7). A number is shown in its plain form: `1000`, `0.5`. An argument, a message or a term that is missing, or that leads back to itself, stands there as Fluent shows it: `{$points}`, `{hand}`.

These texts are a stranger's, and one of them must not cost a client its time. `Texts` in `parties-plugin-api` puts them together, for every reader there is, and the formatter of our own texts never sees them. One text has 1,000 steps (`MAX_TEXT_STEPS`: a piece of text or something in braces),
goes 32 deep into messages, terms and choices (`MAX_TEXT_DEPTH`), reads 64 KiB of the file (`MAX_TEXT_SOURCE_LEN`) and writes 4,096 characters (`MAX_TEXT_CHARS`). Where one of them is used up, the text ends. The messages of a file are found once, when it is read.

```toml
[plugin]
id = "app.parties.music"        # reverse domain name; names the folder and the settings
version = "1.0.0"
api = "1.0"                     # the version of parties:plugin it was built against
name = "plugin-name"            # keys of l10n
summary = "plugin-summary"
publisher = "Parties"
notice = "plugin-notice"        # may be missing: what whoever sets it up has to know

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
hint = "setting-client-secret-hint"   # may be missing, here and at every setting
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
| Texts | Every `name`, `summary`, `notice`, `label`, `hint` and `arguments` (but the `name` of a command) is a key of `l10n`, 64 characters at most. The text behind it is in English at least, is plain, without `{ }`, for nothing gives it arguments, and in every language it is one line of 1 to 200 characters without control characters, direction overrides and what is not drawn, by the rule parties and rooms have for theirs, held to the text as the file has it: white space at either end or letters that are not in Unicode's form NFC are refused and not mended. It stands beside words of the client, also where that says whose page this is. The text behind `plugin.name` follows the rule for the names of parties and has 64 characters at most |
| `notice`, `hint` | May be missing. A notice is what whoever sets the plugin up has to know, such as the terms of a service it uses; a hint is a line that says more about one setting. Both reach whoever may ask for `ListPlugins` as the name and the labels do: in the language the request names (section 6). The key of the notice is in the face as well, so a client that has the face reads it in its own language (`PluginFace::notice`). A client that knows neither passes over them |
| `activity` | May be missing: a plugin of commands and messages only. `per-channel` is 1 to 64, and 1 when it is left out |
| `network` | At most 32 entries, each of them once, compared as the server keeps it (names in small letters, an address in its short form). A name alone is HTTPS and HTTP to it, on any port; `*.example.org` is every name below it and not `example.org` itself; `*` is every name. `tcp://name:port` and `udp://name:port` are for sockets, and `*` stands for every port or every name and address there too: `tcp://*:*` with `udp://*:*` and `*` is all of the internet, and the owner is asked for it in these words |
| Hosts in `network` | HTTP goes to names only: `*` alone does not allow `http://192.0.2.1/`. For sockets an address may stand in place of a name, an IPv6 one in brackets. Names are compared without regard to case and to a dot at the end. An international name is written in its ASCII form (`xn--...`) and has to be asked for in it: nothing converts it |
| `voice-play`, `voice-listen`, `chat-post`, `chat-read` | `true` or missing |
| `limits` | Whole numbers from 1 to the most of section 4.3; what is left out has the default there |
| Settings | At most 32, with keys of their own (`a-z0-9-`, 32 characters at most, as the values of choices) and the kinds `text` (`most`, 1 to 1,024 characters; 1,024 when it is left out), `secret` (the same), `number` (`least`, `most`, and `step` if not every number between is good; the default is `least` and a number of whole steps), `toggle`, `choice` (2 to 32 `choices`), `roles`. All but `secret` and `roles` may have a `default`, which for a `text` is empty or one line by the same rule as the texts above, as the file has it; `required` keeps the plugin off until there is a value |
| Commands | At most 16, `a-z0-9-` of 32 characters at most; having one is the capability `commands`. Two plugins with the same command: the client shows both with the names of their plugins |

The settings page of a plugin is made by the client from `[[setting]]`; no code of the plugin runs for it. A secret is written and never read back: the page
says only that there is one.

At installation the server checks the whole package (sizes, names, pictures, that both components compile and import only what they may) and makes three **parts** for the clients
from it, each named by its hash: the **face** (icon, texts, what a client needs of the manifest), the **assets**, and the **code** (`client.wasm`). The server part and the settings never leave the
server; the texts of their labels and hints do, being in the same files as the others. A server of today checks what can be seen without compiling, and gives the parts to every member who asks for them by their hash (section 7).

A part is a ZIP by the rules above, so one reader does for both. Its files stand in the order of their names, without times, and are packed as they are in the package: nothing is compressed a second time, so its bytes and its
hash depend neither on the system nor on the version of a compressor in the server. The manifest of the face is `face.toml` (`[plugin]`, `[activity]` and `[[command]]`, as in `plugin.toml`). A client checks every rule again
when it reads a part, but passes over keys of `face.toml` that it does not know. The face
does not say which texts are labels and hints of settings: the client holds those to the rule when it makes the settings page.

What `parties-plugin-api` sees of a component without compiling it is its kind, the names of what it imports and exports, how much code it has, and how its modules and components lie in each other: 64 deep at most in a client part. In a server part it counts what makes it dear to compile and to keep, too (section 4.3). That it is valid, and that its types are those of the interface, shows when
the plugin host compiles and links it (`PluginHost::compile`). The server does that when the plugin is to run, not at installation: one that does not compile is listed as failed.

## 4. The server part

### 4.1 Life

`run(events)` is called once and lives as long as the plugin is on. It reads a stream of events (members open and close pages, send something, enter and leave the
room) and does what it likes between them; tasks of its own run side by side in it, as WASI 0.3 allows. One instance serves all channels the plugin is on for, so
what it knows is in one place.

`stopping` is the last event: it comes before everything else that waits, and the stream ends behind it.

**Every activity is told with its start and its end,** in this order, also one that was over before the plugin took the event of its start. A plugin that started it has its number from the answer, and a command that waits can name it: if both events were left out, as was planned here, it would believe in such an activity for ever.
Only a page that opened and closed while the queue was full is not told of at all. What waits stays bounded all the same: 64 activities there are at most, and as soon as 64 ends wait for the plugin (`MAX_ENDS_UNHEARD`) none of it begins. Those that run by then can still end, so up to 127 ends can wait, never more. The member who asks for one then gets `LIMIT_EXCEEDED`, the plugin `too-many`.

| What happens | What the host does |
|---|---|
| A run begins, whatever the reason | `configured`, then `activity-started` with `resumed` for every activity that was there. Pages of the run before are closed with the reason "restarted" (section 6); the clients open them again by themselves, and each comes as a new `view-opened`. Who is in the room is asked with `in-voice` |
| Somebody enters or leaves a voice channel it is on for | `voice-joined`, `voice-left`, with the channel and the member. See below |
| Its settings are changed, or the channels it is on for, also because one was deleted | `configured`: it asks again for what it needs of them, `channels` and `in-voice` included |
| It traps, or `run` returns an error | Starts it anew after 5 s, 30 s, and from then on every 5 minutes. The owner sees why. An hour without a trap starts the count anew. Its activities stay, with their lines, and none can be started until it runs again |
| It is turned off, or the settings it needs are gone | `stopping`, five seconds, and its activities end |
| It is updated, or the server stops | `stopping`, five seconds; the activities stay, in the database, for the next run |
| Nobody has a page of an activity open or is in its voice channel for 30 minutes | Ends the activity. When an activity ends, below |
| The server ends, whatever the reason | Every plugin ends with it, and starts with it again |
| A fault of the server itself shows while a plugin runs (a panic) | It is caught on the thread of the plugin and ends that plugin, with a line in its log; the others, the server and the compiler go on. This holds as long as no build of the server sets `panic = "abort"` ([02](02-target-architecture.md) section 7). **What cannot be caught ends the server:** an abort or a fault of the machine inside wasmtime, a stack of ours that overflows, memory the system refuses |

**When an activity ends** (built). An activity stays as long as its plugin will go on with it without anybody doing something, and ends with whatever needs somebody. The server asks this one question after every change of a plugin, a channel or a run:

| It stays | It ends |
|---|---|
| Over a fault, for as long as the plugin is started again | When the plugin failed for good: it does not compile, or the machine cannot run it |
| Over an update to a version that runs | When the new version waits for an approval or for a setting, or has no activity for a channel of this kind |
| Over a stop of the server, however it ended, and while its host has plugins turned off (`enabled = false`): nobody sees it then, and it is there when they are on again | When the package is missing or cannot be read |
| When whoever started it leaves the room or the party, loses the right to start one, or is muted | When the plugin is turned off, taken off the channel or removed, or the channel is deleted |
| | When somebody who may ends it, or the plugin does (section 8) |
| | After 30 minutes with nobody there: no page of it open, and nobody in its voice channel. The time begins when the last page closes or the last one leaves, whichever comes later; with its start if nobody was there; and with the start of the server for one that was there before. An open page counts whoever has it and whether or not they do anything on it. In a text channel there is no room to be in, so there the pages alone count |

The line of an activity is in the memory of the server only. It stays over a fault and an update until the plugin gives another, and after a start of the server there is none until then. When the database cannot be written, an activity that is over goes on for everybody, and the end is tried again after a minute at most.

**Who is in a room** a plugin knows from `in-voice` and the two events after it. Its questions wait until the server knows of the run, and from that moment on every coming and going is told; both come from one place in the server, in the order they happen. So there is no moment in which somebody is
neither in the answer nor in an event. What happened shortly before the answer may still wait in the queue: an event can say what the plugin knows already, and a plugin that keeps a set of people is right either way. Somebody with several devices comes once, with the first, and leaves with the last. Being moved is
leaving one channel and entering another, each told if the plugin is on there; a kick, a ban, a lost connection that is given up and a deleted channel are leaving, and after the last comes `configured`. The server waits for no plugin to take an event.

**A member cannot fill the queue of the others.** What a page sends waits in a queue of its own (64 messages, 256 KiB). The server tells the page's client
how much of it the plugin has taken, and the client sends no more than fits: `send` is false until there is room, and the input `room` says when; the SDK tries again by itself. A client that ignores that loses the page. (QUIC alone would not do: its window is
4 MiB for a stream and 16 MiB for the connection, which the member's own voice state and video share.) The plugin gets the messages of the pages by turns. All other events have a queue
of 1,024. When it is full, a command and a new page are refused with "busy", chat messages are left out and counted in the log, and coming and going is kept as one last state for each member and channel,
so that nobody stays in a room for the plugin who has left it. That holds for 1,024 of them (`MAX_LATE_PEOPLE`), as many as there are events before; beyond it all of these last states are dropped and the plugin gets `configured` in their place, so that it asks who is where.
**`configured` stands behind every coming and going that waits.** When a channel is taken away and given back, or when last states are dropped, some leave without an event; a `joined` of theirs that came behind the last question would never be taken back. So one that waits already is enough only as long as nobody came or went behind it. Else a second is added at the end, and moved there again when more follow: two wait at most. The first keeps its place, so that a command behind it does not meet a plugin with the settings of before. What waits in front of the last is told all the same and not dropped: a channel that did not change has its comings and goings, and nobody can say of a `configured` that only the settings are others. What starts and ends activities, sounds and the plugin itself is never left out: it has a place of its own, for there are 64 activities with one sound each at most, and up to 127 ends that wait. At most 512 pages of a plugin are open at a time; one more is refused with "busy", which bounds what waits to 128 MiB for one plugin at the very worst. This
number is assumed, not measured. Only a plugin that takes nothing at all for 30 seconds while something waits counts as hanging, which is treated as a trap.

### 4.2 What it may reach

**All of it is built,** in both versions of WASI but for HTTP: that is there in WASI 0.3 only. Nothing in the standard library of Rust asks for the older one, and a component that imports `wasi:http` 0.2 is not started.

| WASI 0.3 | |
|---|---|
| `wasi:http` client | Yes, within `network`. HTTP/1.1, a connection of its own for each request, straight to the address: no proxy, whatever the environment of the server says. The host in a request has to be a name |
| `wasi:sockets` TCP and UDP, names | Yes, outward, within `network`. Listening, and a socket with an address of its own choice, are refused unless the host of the server names the port in `server.toml`. Keep-alive can be turned on and off; how often it asks, how many machines a packet passes and what the system keeps of a socket are not for the plugin to say ("not supported") |
| `wasi:filesystem` | One folder, `/`, on disk `<data_dir>/plugins/<id>/files`. Nothing above it exists, and a link that leads out of it is not followed |
| `wasi:clocks`, `wasi:random` | Yes. The random numbers are the system's: poker shuffles with them. 1 MiB of them in one call |
| `wasi:cli` | Standard output and error go to the log of the server under the name of the plugin, cut at 1 KiB a line and 100 lines a minute. No environment, no arguments, an empty input |

Rust's standard library for the target `wasm32-wasip2` asks for WASI 0.2 underneath; the host links that too, with the same limits.

**The network of the server's owner is not the internet.** Before a connection is made, the address it goes to is looked at, not the name, for a name may point anywhere. An IPv4 address inside
an IPv6 one is taken out first. Refused, whatever `network` says, are all addresses that IANA's registries of special addresses do not call globally reachable (private, loopback,
link-local, unspecified, shared, multicast and so on), the addresses of the machine itself, and everything in the networks it is directly connected to; those are read
when they are needed and the last answer is a minute old. The host of the server can allow single addresses in `server.toml`. Such an address is open for TCP and UDP alike, as far as the manifest asks for it. What stands elsewhere in the network of the same owner under
a public address is not known to us and is not protected by this. **Nor is the public address of a router in front of the server:** the server does not know it, and a router that lets its own network in by that address lets a plugin in too.
Likewise a translation between IPv6 and IPv4 (NAT64) under a prefix that the operator of the network chose is not seen; the one IANA names is. On Windows an address the system is about to give up is not in the list we read; its network is, for as long as another address of it is.
Where the system gives no usable netmask for an address, only the address itself is closed if it belongs to a tunnel (a point-to-point connection) or to 127.0.0.0/8. A tunnel mostly has no neighbours, only another end, but some have a whole network behind them (WireGuard with several others, OpenVPN with a subnet): **who is there under a public address may be reached by a plugin.** With any other interface plugins have no network then, and the log names the interface, for its public neighbours would be open: macOS leaves out what kind of mask it is when a program set the address or the mask by itself, though the network has one. Private addresses are closed in any case.

A socket goes only to an address that a permitted name was resolved to in the last five minutes, or that `network` names itself. That is looked at when the connection is made, and for UDP at every datagram that goes: a plugin that sends to one address for longer looks the name up again.
A datagram that comes is given to the plugin only if it could have been sent there, or if the socket has one of the ports of `server.toml`. The system is never told whom a UDP socket is connected to, so nothing goes past this. HTTP goes through a connector of ours
that makes the same checks, because wasmtime's own makes none: every request looks its name up anew and connects to an address that was looked at, not to the name. A redirect comes to the plugin as an answer. If it follows it, that is another request.

A name is looked up only if an entry of `network` means it. What is not a name in the plain sense is refused before anybody is asked, for resolvers read `2130706433`, `0x7f.1` and `127.1` as 127.0.0.1. Of the answer the plugin gets the addresses it may reach.

**HTTPS** is checked by rustls against the authorities the system believes, read when the first plugin needs them, and against those that the options of the plugin host add. The system does not check it itself: Windows may then go to addresses that stand in a stranger's certificate, which would be a way
into the owner's network. The price: Windows loads some of its authorities only when a program of its own needs them, so a server on a fresh Windows may refuse a good certificate. That is not tried. Whether a certificate was revoked is not asked.

### 4.3 Limits

| Limit | Default | The most a manifest can ask for |
|---|---|---|
| Memory | 64 MiB | 256 MiB |
| Files | 64 MiB and 10,000 of them | 1 GiB |
| Processor | A quarter of one core, with up to one second saved up; then it waits for tenths of a second | One core, within what all plugins have together |
| Network | 32 Mbit/s in, 8 Mbit/s out | The same |
| Connections and lookups open at a time | 32 | 128 |
| Lists of folders and sound the host holds for it | 16 MiB | The same |
| Tasks | 1,024 entries in wasmtime's table of them, which is about 256 tasks and what they wait with | The same |

- **Files are counted when they are written**, in the calls that write, lengthen or make a file, and refused there with "no space". wasmtime has no such limit, so our own layer stands before its
  file interface, in WASI 0.2 and 0.3. When less than 1 GiB is free on the disk, no plugin can write, not even over what is there; the disk is asked for that once a second, and what was promised to plugins since then is taken off. The room is taken before a change is made and settled after it, in one step for the plugin and for all of them, so two that write at once cannot both have the last of it. Folders and links count to the 10,000 as files do. A file with two
  names counts once, and a removed one for as long as the plugin has it open. Bytes are lengths of files, not blocks of the disk. What is in the folder is counted when a run begins, so nobody else may write there meanwhile. For that each file is asked itself how long it is: on NTFS
  a folder goes on giving the old length for every other name of a file.
- **Folders lie at most 32 deep in each other**, that of the plugin not counted. The host knows which of them lies in which, so that this holds for a path through a link or an open folder too. Where a folder is made or moved deeper, the plugin is told "name too long".
  When a folder is moved further in than it lay, what is in it is looked at, 1,000 entries at most; with more it is refused with "cross-device", at which programs copy instead. A move that leads no further in needs no such look. If the host finds folders deeper than that at the start, which only
  the host itself can have put there, the plugin does not start, and its owner reads why.
- **A path has 1,000 bytes at most**, for macOS takes 1,023. On Windows names are refused that its calls understand in different ways (`a.`, `aux`, `a:b`), because a plugin could cheat the books with them.
- **A plugin has at most 64 files and folders open**, each for as long as a descriptor or a stream holds it. All plugins together have as many as `open_files` in `server.toml` says (section 8), of which 8 are kept for each plugin that runs: one can take what is left, not those. A plugin is
  told "insufficient memory" when there is none for it (a socket of WASI 0.2: "new socket limit"), since WASI has no word for too many open files; one for which no 8 are left is not started. A list of a folder is read as a whole in both versions of WASI and keeps nothing open. Beside these, the call a plugin is in may open up to some 35 more
  for a moment: the folders on the way to a file, or those it goes through. The server has to be allowed all of them with its own: Linux gives a process 1,024 unless it asks for more, so `parties-server` asks for what it needs with all 32 plugins, which is 2,752 with the 512 above (`apps/parties-serverd/src/open_files.rs`); our unit for Linux allows 65,536. When the system refuses, it asks for 10,240, the most macOS takes by its manual, and when it gets fewer than it needs it says so in the log and goes on.
- **Every connection is counted before there is a socket,** and, as long as the plugin runs, until nothing holds it any more, neither the socket nor one of its streams: those that are open, sockets that are not connected yet, requests of HTTP, those that came in, and names that are looked up. The connections of requests that were let go close one after another when the plugin waits next, not in the call itself. A connection counts to `open_files` too, together with the files,
  and the 8 that are kept for each plugin are for both. A plugin that asked for 128 connections can so take a quarter of the 512. Beside them each run has about three descriptors of its own for its thread. At most 4 names of a plugin are looked up at a time and 64 of all; more wait. A lookup cannot be taken back: it is a thread that waits for the system, and its place among the 64 is taken until the system has answered, also when the plugin has ended.
- **Bytes are counted before they are read or written,** of a plugin and of all of them, a quarter of a second saved up at most. TCP is counted by what is in it, the headers and the encryption of HTTPS included, and UDP with 64 bytes more for each datagram; what IP and TCP put around it is not. An attempt to connect counts as 4 KiB, which makes some 250 a second at most.
  Whoever is over it waits, and the other side is held back by the window of the connection. Datagrams that nobody takes are lost in the 72 KiB the system keeps of a socket. Those a plugin sends wait for their turn, two of the largest for each socket; one more is refused with "out of memory". Among the plugins there are no turns for the line of all: whoever asks first gets what is there.
- **The network of a plugin takes 64 MiB at the very worst,** which count to no plugin: 18 MiB with the system and 46 MiB in the server. The largest thing there is a request over HTTPS, 401 KiB: 72 KiB each way with the system, 96 KiB for what comes in, 40 KiB for what goes out, 64 KiB for the encryption, 53 KiB for its headers and path or for the headers behind its body, and 4 KiB for how far it is.
  A connection of TCP has the same with the system and one piece of 64 KiB that waits; a socket of UDP has it too, and 128 KiB of datagrams. That is 50.1 MiB for 128 of them. Requests, answers and sets of headers that are there beside that are 256 at most, 53 KiB each, 13.3 MiB; whoever goes beyond is ended. A set of 8 KiB takes that much when it was filled with names, emptied and filled with values, as was measured.
  Names that were looked up take the last 0.25 MiB. The sum is in the code, which does not build above 64 MiB. A test brings a plugin as far as it gets, with nobody listening to it: it measures the server against the 46 MiB, and found 25 MiB with 80 requests, the other side of them included. There are no more than some 80 that send a body at a time, for each takes about 12 of the 1,024 entries for tasks; 120 whose answers nobody reads were there at once. While a plugin takes an answer it has some 3 entries more for a moment. So answers that come together are handed over one after another: before that, 80 at the same moment ended a plugin. Errors do not wait. A request that is refused at once still takes some 3 entries until the plugin waits for something: 200 at the same moment with 32 connections are 32 answers and 168 refusals, but about 300 end the plugin, and with 128 connections about 170 do.
  72 KiB let through 6 Mbit/s over one connection to somebody 100 ms away, and as much from there, which is more than music takes. Linux gives a socket twice what it is asked for; the server asks it what it gave, and then for half.
  **macOS keeps more of a TCP connection than it is asked for:** it rounds each way up to whole segments, and lets what comes grow by 16 segments, twice at most, while nobody reads it. So the server asks it for 26 KiB of what comes and 71 KiB of what goes. With segments of 1,460 bytes, the largest on the way to the internet, that makes 72 KiB at most; some 50 KiB of what comes is usual, which lets through 4 Mbit/s from somebody 100 ms away.
  Inside of the machine, where a plugin gets only when the options of the plugin host allow the address, a segment has 16 KiB, and there GitHub's machines kept 319 KiB of what comes and 80 KiB of what goes. The rest is read in the source of its kernel (macOS 14, 15 and 26); a connection to the internet is not tried.
  **A system that is short of memory for the network has not lost a connection.** It answers a write with "no buffer space available", and says all the while that the socket can be written to. The server then writes the same again after 50 ms, for TCP, HTTP, HTTPS and UDP, and for what it still sends behind a plugin. For a request that is time in which the other side takes nothing, so it ends as "connection write timeout" when it lasts too long, or as "connection read timeout" when the time before the answer is as long and runs out at the same moment. Then nobody says which of the two comes first. On macOS the server hands over 2 KiB at a time, because that much is taken whole or not at all; of more, a part could be taken and nobody would hear of it.
  **On a Mac one plugin can take most of the memory the server's own voice and chat need.** All programs of a Mac share 96 MiB for the network with 4 GiB of memory, 128 MiB with 8, 256 MiB with 16 and 512 MiB with 32 or more (`ncl_table` in its kernel). The 72 KiB each way count only the bytes. In pieces of 513 bytes, too large for the kernel to join them, each takes a buffer of 2 KiB and its header, 4.5 times as much: the 18 MiB of 128 connections become 81 MiB. That is reckoned from its source and was not tried. What QUIC sends then is lost like a packet on the way (`quinn-udp` goes on), until the plugin has ended or its peers read.
  To keep all plugins within a quarter of the smallest of these, they would have to have 37 connections together. There is no such bound, because the server is made for Windows and Linux; **it has to come before a server on macOS does.** Linux counts the headers in what it keeps of a socket, so there the 18 MiB hold. What Windows adds is not known.
  The tests of the plugin host did run into the shortage on GitHub's Macs, with 80 requests whose both sides lay in the one machine and took some 1 MiB each. That was more the doing of the test than of the plugin. Its servers say less there now, and wait as well.
- **Headers and first lines.** A set of headers that a plugin makes has 8 KiB, as wasmtime counts them: 32 bytes beside each name and 40 beside each value. The headers of an answer have 16 KiB together. A path has 8 KiB, a host 259 bytes and a method nobody knows 32; wasmtime bounds none of the three, so our own functions stand before its.
  **An error that a plugin gives to the server loses its words there.** WASI lets it carry a text of any length behind the body of a request or an answer, and wasmtime would keep that until somebody asks. Whoever asks what became of such a request reads "internal error" without a text. The parts of a body stay in the memory of the plugin until they can be sent, one piece of 8 KiB at a time.
  **The length of a request.** One without contents says `content-length: 0`, unless its method is GET, HEAD, OPTIONS, TRACE, CONNECT or DELETE, or the plugin has said a length itself. One whose end the plugin gives only after it has begun goes in pieces, with nothing in them. Contents go in pieces, too, when the plugin says no length. **Those of GET and HEAD do not go out then, and nobody tells the plugin:** a request may come with a stream that stays empty, and what is in it is not known when the request begins. With a length they are sent.
- **Time.** An HTTP request has 30 seconds to be connected, its encryption included. After that the other side may be silent for 10 minutes before the answer and as long in the middle of it, and for as long it may take nothing of what is sent; less if the plugin says so. **The time before the answer counts from when the request was sent whole. While it is still being sent it begins anew whenever the other side takes something,** so a long upload is not cut as long as it goes on, and one that stands still is, also when it is the plugin that has nothing to send.
  Time in which a connection waits for its share of the line, to send or to receive, does not count as silence, unless the system had no memory for the last piece it was to send. Until it is connected it does count. What a connection does after the answer began goes on beside the plugin and not in its share of the processor; the line is what bounds it.
  **An exchange that went well ends in good order, whether the plugin asks what became of its request or not.** What it handed over whole is still sent, for up to 10 seconds after it let go of the answer and of that question, and has its place among the connections meanwhile. Then the connection is cut, whatever the other side does, so that the system does not go on with it either. It is cut too when the plugin broke off the body itself, or ended before it had handed over all: the other side has to see that something is missing.
  When the plugin ends, what is not with the system yet is lost and that connection is cut; what is there goes on for up to 10 seconds. A stream of TCP is cut when the plugin ends in the middle of a write. Between two writes the server cannot know that more was to come, and the other side sees a good end; in WASI 0.2 a plugin that waits for its share of the line, or for an other side that takes nothing, is mostly between two writes, for it hands nothing over before there is room. An answer that is there counts as a connection until the plugin has let go of it, also when the other side has closed. A stream of TCP that was dropped has the same 10 seconds for the piece that waits in the server, and on Windows 10 more for what the system took.
  **Windows** goes on with a connection for as long as the other side is there once it was told that nothing more comes, and nothing we call makes it stop: a peer that took nothing was seen to keep it for seven minutes, when the trial ended. So there the end is said only when the other side has everything, by a thread of its own that looks every 10 ms at first and every 250 ms in the end, and until then the connection has its place. That work is outside the plugin's share of the processor; the number of its connections is what bounds it.
  When the plugin ends on Windows, those of its connections over which something is still under way outlast it by up to some 10 seconds, each with such a thread: 128 at most, or as many as it may have. From then on they count to nobody, neither to a new run of the plugin nor to `open_files`, and what the system has of them, 72 KiB each, stands beside the sum above.
  **On other systems** the end is said at once. For HTTP the server then waits those 10 seconds for the other side to end as well. What the system still has of a plain TCP stream, or of HTTP when the plugin has ended, up to 72 KiB, stays with it until the other side has it or the system gives up, and counts to nobody. On Linux and macOS the tests of this section pass (GitHub's machines: Linux on x86-64, Macs with either processor), but nobody measured what stays with the system there. **Inside of one Mac the other side may not hear that a connection was cut.** Its system asks once more when some of the bytes before it were not confirmed, and that question may be lost while the socket is being closed. It goes on waiting then, and does not take the body for whole; a server that asks whether the other side is still there (keepalive) hears of it. That is reckoned from the source of the kernel, to explain a test that waited in vain.
  **A server that ends its answer by ending its side of the connection** gets no more of a request that is still being sent then: the connection is cut, and the plugin reads "protocol error" if it asks what became of the request. When the answer says how long it is, or comes in pieces, all of the request arrives.
  No `connection: close` is sent. The server would not be the first to end by it, for the plugin host ends each connection as soon as the answer is there, and it would let a server mark the end of an answer in another way.
- **Up to 8 connections wait to be let in** at each socket that listens. Until then they are with the system and count to nobody, neither to the connections nor to `open_files`; more are turned away.
- **A task has no number of its own in wasmtime 48.** There is no hook that counts tasks. What can be bounded is the table in which it keeps them, together with the streams, the futures and the sets they
  wait in. A plugin that goes beyond ends, as with a trap; it is not told "no". Each task that waits in the middle of a call may keep a stack of up to 512 KiB, so 256 of them may cost 128 MiB beside the memory of the plugin, which nothing counts.
- **What else a plugin has at a time** (descriptors, timers, streams of WASI 0.2) is 1,024 things at most, and the handles inside of its component, those of resources of its own included, are 16,384. One call hands over 2 MiB at most. Going beyond ends the plugin too.
- **The processor share is time on the clock**, from the moment the code gets the thread to the moment it gives it back: every 10 ms (on Windows every 15.6 ms or so), as long as it is the plugin's own code that runs, and behind a call of the host that ends later than that. wasmtime does not say how long the core really worked. On a machine
  that is busy with other things a plugin therefore gets less than its share, never more. Reading and writing files happens in that time as well. Compiling cannot be interrupted, so it is counted afterwards, and no more than a second of it is held against the plugins.
- **What nothing interrupts.** The clock and the bound on memory see what the code of a plugin does, not what the host or wasmtime does for it within one call. So the work of one call has bounds of its own: 2 MiB handed over, 1 MiB of random numbers,
  64 KiB of a file, 1,000 bytes of a path, 10,000 entries of a folder. In WASI 0.3 a plugin can join a file it reads to a file it writes or to its output; wasmtime then copies in a loop in which no code of the plugin runs.
  Our side of such a stream gives the thread back after every 64 KiB, and lets itself be ended there. wasmtime looks at the clock by itself only where a function or a round of a loop begins, or before it fills or copies memory. So a function that only calls the host, thousands of times in a row and past what the tools of an author put between, would run in one slice however long that takes. **Each call looks at the clock too, before anything is done for it:** in a server part all of them, ours, those of WASI and what wasmtime does for streams, tasks, handles and memories, at the one place where wasmtime leaves the code (its call hook, `src/run/life.rs`); in a page its four functions (section 5.2). It is the same in the start, in `run` and behind an event, and also for calls that may wait, for those that have their answer at once wait for nothing. So a plugin is held to its share, and ended, between any two calls. **What remains are single calls that take as long as they take:** filling or copying the plugin's whole memory (on one PC 200 MiB took 31 ms in parts of 1 MiB; in one call it was not measured),
  writing far behind the end of a file, which Windows fills with zeros (0.17 s for 900 MB there), moving a folder further in, for which our layer looks at up to 1,000 entries, and `sync`, which waits for the disk and was not measured. Before the first event the folder is counted, 1.7 s for 9,300 folders in chains of 32 on that PC, in a build without optimisation; `stopping` is heard only behind that. The plugin pays for all of that time, and the others for a second of it at most.
- All plugins together have what `server.toml` gives them (section 8). A plugin whose memory does not fit beside those that run is not started, and the owner is told.
- **The processor share of all plugins together** counts plugins, finished pages for the iPhone, compiling and Opus. Unless `server.toml` says otherwise it is half of the machine's cores: half of one on a
  machine with one. When it is used up, plugins get turns, the one that had least first. A plugin keeps its place among them for 250 ms; if it has not asked again by then, it no longer holds up the others.
- **What a component costs before its code runs.** A compiler has no bound of its own: before there was one here, a function of 14 KB took 1.5 GiB and 3 s, and a component with a million globals and 13 instances about a gigabyte
  beside the memory of the plugin. So `parties-plugin-api` counts what drives that, when a package is read and again before anything is compiled.
  **This is a sieve and not a wall:** it refuses what is known to be absurd. wasmtime's compiler makes more of some instructions than they look like, and counting that from outside will never be complete. What gets through and takes more memory than there is ends the server (section 4.4). What the sieve counts:

  | | The most | A component of 8.8 MB has |
  |---|---|---|
  | Functions; bytes of one; of all | 30,000; 128 KiB; 8 MiB | 6,209; 32 KB; 4.4 MB |
  | Weight of a function; of all: at every place where ways part or meet, as many as there are values then, and more for instructions that get long | 1 million; 40 million | 368,000; 16 million |
  | Loops in each other | 64 | 10 |
  | Types; values a function is given, or gives | 10,000; 64 | 167; not counted |
  | Globals, pieces of data, elements of tables that are put there at the start, and the steps to compute them | 10,000 | 132 |
  | Modules and components inside; memories; tables | 16; 4; 8 | 4; 1; 2 |
  | Instances; what the host keeps for them | 16; 8 MiB | 4; 1.5 MiB at most |
  | Compiled code | 48 MiB | 19 MiB |

  The component of 8.8 MB was put together for this from a renderer of SVG, decoders of pictures, regular expressions, JSON and a Fourier transform; there is no poker and no music yet to measure. A component inside may only name an interface: one that is put together from
  several components with code is refused. Some instructions hide places where ways part and weigh as many of them as wasmtime makes: a call through a table two, copying a table eleven, a loop five, of which three are the check whether the time of the plugin is up. **Instructions on several numbers at once (SIMD, plain and relaxed) are let through**, and each weighs 40 beside its values, as a call does: some are a dozen instructions of the machine for two bytes. So does what
  turns fractions into whole numbers, rounds, rotates or counts zeros, on one number. Those that can be several dozen weigh 120: counting bits, and in SIMD rounding, turning into whole numbers and adding pairs. Which ones get long depends on the processor; the weights are for the worst of x86-64 with and without its newer instructions, and ARM makes less of
  nearly all of them. A value of 128 bits counts like any other: a function full of them took the same memory and a third more time. The same component of 8.8 MB, put together anew with SIMD throughout, weighs 22 million, 378,000 in one function. Elements of a table do not count where
  wasmtime lays the table out while it compiles. The bounds on memories and tables hold for those of all instances together while it runs, too.
- **What compiling costs within these bounds** was measured on one Windows PC, in a build with optimisation and a fresh process each, as machine code and as the most memory the system ever had promised to the process:

  | | |
  |---|---|
  | The component of 8.8 MB | 3.6 s, 145 MiB |
  | The worst single function found | 1.4 s, 750 MiB |
  | The worst component found, 39 such functions; it is refused only afterwards, for what comes out has 183 MiB | 47 s, 1.3 GiB |
  | The worst function of SIMD instructions found; the same for a processor without the newer ones | 0.3 s; 0.9 s, 515 MiB |
  | 40 of the latter; refused afterwards too, with 140 MiB | 33 s, 942 MiB |
  | Additions of numbers that are known beforehand, 64 functions full; half of them were measured | 45 s, 215 MiB |

  This memory counts to no plugin and to none of `memory_mb`. Only one is compiled at a time, so it is there once; whoever comes behind such a component waits for a minute or more. These are the worst that were looked for and found, and there may be worse. What was compiled for another processor than that of the PC was compiled there and not run.
- **The compiler has one thread, of low priority.** Under our service for Linux it stays as it was: the unit filters the calls for that (`@resources`). There the processor share is what holds. A plugin that loops does not keep the others from being compiled, on one core neither: after the second it has saved up it is held to its share, and all plugins together to half of the machine, so that the compiler has at least the other half less what the server itself needs. In a container that may use only a part of a core that half is of the part: a share is time on the clock, and a plugin pays for the time the system holds the container back as well. This follows from how the shares are counted and was not measured on such a machine. Only a host who gives the plugins the whole of it (`processor_percent`) lets several that loop together hold the compiler up.
- **The list of the machine's own networks** (section 4.2) is read through netlink, so our unit allows `AF_NETLINK` (`RestrictAddressFamilies`) and says why. Wherever the list cannot be read, or has more than 1,024 addresses, plugins have no network, and the log of each says so.

Other bounds of the server side:

| | |
|---|---|
| Plugins on a server; activities at a time | 32; 64, of which one member can have started 4, over all plugins, and one channel as many of a plugin as its manifest says (`per-channel`). Of a member only those count whose channel they see: a refusal must not tell of a channel that is hidden from them, and what they cannot see they cannot end either. The 64 bound the rest |
| Activities a plugin starts by itself | 10 in any 10 seconds (`MAX_STARTS`), those the server then refuses included, counted over all runs like the messages below; one more is refused with `too-many`. Each start and each end is written down by the server and told to everybody who sees the channel. Ending one is never refused: nothing ends more often than it began. What members start is held by their own rate (section 6) and does not count here |
| `server.wasm` | 16 MiB, and what it may cost (above). Compiled when the plugin is to run: after it was turned on or updated, and after each start of the server; not again after a fault. One at a time, on a thread of its own |
| Status line | One change a second for each activity reaches the members, the last one; the plugin host holds the others back, and sends the last one when the second is over. 128 characters and 8 arguments, a number in it is one (no infinity), and a moment lies before the year 10000. How long a message of the plugin gets in a language is known only to the client that formats it, which cuts it there; the host holds a plain line and each argument to 128 characters, and leaves out a line that breaks this, or whose time ends before it begins or stands still outside of it, with a word in the log. The rule is in `parties-proto`, for the client asks the same |
| Status lines of a plugin together | 8 KiB a second for each client (`STATUS_LEN_A_SECOND`, 64 kbit/s), and 16 KiB saved up. A line counts with its length and 64 bytes for what is around it. The longest line has 6.5 KB, so 64 activities that change theirs every second would come to 3.4 Mbit/s for each client, more than a line of 1 Mbit/s carries beside voice. With this, 64 lines of some 64 bytes still change every second. When there is not enough, the lines go out in the order they began to wait, always the last one of an activity: none is left out for good, and if all 64 are as long as can be the last one waits for some 50 seconds. Several plugins add up, each with its own 64 kbit/s: 16 that did this at once would fill the 1 Mbit/s |
| Arguments of a command; its answer | 1,000 characters each. An answer that is a message has 8 arguments, each as long at most; one that breaks this is not given, with a word in the log, and another may follow |
| Commands without an answer | 2 of one member, over all their devices and all plugins (`MAX_PLUGIN_COMMANDS_UNDER_WAY`), also when they are gone meanwhile; 1,024 of a plugin. One more is refused. After ten seconds, or when the plugin ends, the server is told that nothing came. Each is told of once |
| Pictures given with `set-picture` | 512 KiB and 1024 by 1024 each; 64 for an activity, 32 MiB for a plugin, which count to its memory; 4 a second, 64 at once, for all its activities together. They go with their activity. A name has 1 to 128 characters, none of them hidden (section 5.2) |
| **What pages cost** | Each of these is for a hostile client or a plugin that runs wild. What a client that keeps to the rules reckons itself (`send` is false) is section 6; the server holds all of it once more |
| Opening a page | 2 a second and 8 at once of a connection (`RATE_OPEN_PAGE`), 4 open at a time (`MAX_OPEN_PAGES`). Each costs the world one question and the plugin two events. The pages of a member are bounded by how many of their devices are signed in: 5, unless the server says otherwise |
| What a member sends to pages | 40 messages a second, 80 at once (`PAGE_MESSAGES_A_SECOND`, `PAGE_MESSAGES_AT_ONCE`), over all their connections and pages, of 16 KiB at most (`MAX_PAGE_REQUEST_LEN`): 640 KiB a second. What is more waits in the server and is not refused; nothing of it passes the world. A member who signs in again has no new 80: the server forgets them only when they have no page, nothing of theirs lies at a plugin, and the 80 are saved up again, two seconds after the last. What does begin anew with each connection are the 8 pages at once above, and there the bounds on connections hold ([06](06-server-design.md)): 32 of an address at a time, and as many devices of a member as may be signed in. Of one page 64 messages or 256 KiB wait at most (`MAX_PAGE_MESSAGES`, `MAX_PAGE_LEN`), from its arrival until the plugin has it |
| Asking for pictures | 40 a second for a page (`PAGE_PICTURES_ASKED_A_SECOND`), and 256 at once (`PICTURES_ASKED_AT_ONCE`): a client asks for 64 at once at most, and a network may keep those of some seconds and hand them over together. One that asks more often ends as broken. The plugin does not hear of it |
| Frames that nothing else holds | What was taken, frames that hold nothing and frames the server does not know: 50 a second for a page, 200 at once (`PAGE_FRAMES_A_SECOND`, `PAGE_FRAMES_AT_ONCE`), all of these together. Beyond that the page ends as broken: they cost the server time and the client one byte. A client that says what it took as section 6 has it sends some 10 a second when its page gets as much as it can |
| What a plugin says to its pages | 4 MiB a second and as much at once, to all of them together (`PLUGIN_LEN_A_SECOND`, `PLUGIN_LEN_AT_ONCE`). Each message counts with its length and 64 bytes for what is around it (`PAGE_FRAME_OVERHEAD`), and once for each page that is open. Beyond that `send` does not come back until there is room again: the plugin holds up itself, and the time counts to the 30 seconds after which a plugin that takes no event is hanging (section 4.1). For one page it never waits, whatever that page does |
| What a page gets of it | 512 KiB at once, then 128 KiB a second (`PAGE_LEN_AT_ONCE`, `PAGE_LEN_A_SECOND`). What is above it waits at that page and holds up nobody else. **An author may count on this:** a plugin that keeps to it for a page never says too much for it. The 512 KiB with the longest message on top fit into the 1 MiB that may wait even while the server sends nothing at all, and the code does not build otherwise. Whoever says more says it into the 1 MiB. **The line has to be fast enough, though,** for nothing waits longer than 30 seconds: the page has to get what was said to it within that. For 512 KiB at once and the longest message on top that is 160 kbit/s, for 128 KiB kept up every second 1.1 Mbit/s, and as much again while pictures come, all of it beside the voice and the video that go before it. At 64 kbit/s a page gets 240 KB in the time. And a page that does everything right may still end when the pages of the server together hold too much, below |
| Pictures on their way to a page | 128 KiB a second and 512 KiB at once for each page (`PICTURE_LEN_A_SECOND`), 4 MiB a second and as much at once for all pages of the server together (`PICTURES_LEN_A_SECOND`). So a plugin that gives an activity another picture four times a second costs a page no more than that |
| A connection with four pages | Gets 1 MiB a second at most in the long run (8 Mbit/s), half of it messages and half pictures. It is there only while its user has the pages open, goes below video and voice, and a page that is shut ends it |
| What waits for a page | 1 MiB, and none of it for longer than 30 seconds (`MAX_PAGE_WAITING`, `MAX_PAGE_DELAY`), nor may a single frame take the client longer than that; then the page is over as "too slow", and the client opens it again. On its way, sent and not taken, are 256 KiB of a page at most (`PAGE_WINDOW`), pictures among them up to 64 KiB (`PAGE_PICTURE_WINDOW`). A page that is over has 5 seconds to take the reason (`END_LINGER`), and is reset with `CANCELLED` after them |
| What came from pages and no plugin took | 256 KiB of each page. Once a message lies at a plugin no page can give it up, so there it has bounds of its own: 1 MiB of each member, over all their pages and connections, closed ones included (`MAX_MEMBER_UNTAKEN`); 16 MiB at one plugin (`MAX_PLUGIN_UNTAKEN`); 32 MiB at all of them, half of what pages may hold (`MAX_ALL_UNTAKEN`). What is more waits at its page, which can give it up. So a plugin that hangs holds up what is said to it, and a member who has all of their 1 MiB there is held up at every other plugin as well. Two that hang with all they can have hold up what is said to every other one too, until they are ended after 30 seconds. No page of another plugin ends for that, as long as less is held of it than of the ones that hang. A message is copied out of what was read with it, so that it keeps no more than counts |
| **Memory of all pages of the server** | **64 MiB** (`MAX_PAGES_HELD`), whatever the number of plugins, pages and members: what waits for pages, what is under way to them, and what came from them and no plugin took. A message to all pages counts for each of them, though it is there once. When the next byte would go beyond, a page ends as "too slow", and the next one, until it fits: of the plugin of which most is held, what lies there included, the page that holds most. So the pages of one plugin, however many, cost no page of another one of which less is held. Nobody makes room for a message that its own page does not keep. What is under way to a page that ended so stays for the 5 seconds its client has for the reason; if even that is needed, the page is reset with `CANCELLED` at once. None of it counts to the memory of a plugin |
| Pictures beside it | Those that plugins gave are the plugins' and count to their own memory and to `memory_mb`: 32 MiB for each plugin, so 1 GiB for 32 of them, but never more than `memory_mb` has for everything. A page keeps no picture, only the part that is under way to it, and that counts above |
| All plugins together on the line of the server | Each may say 4 MiB a second to its pages, 34 Mbit/s: they add up, 32 plugins that run wild to 1.1 Gbit/s as far as they have 32 pages each that take it. The pictures of all plugins together add 34 Mbit/s and no more. `out_mbit` is for the internet of the plugins and counts none of this |
| Messages written; deleted | 10 in any 10 seconds together, those the server then refuses included (`MAX_POSTS`), counted over all runs of the plugin until the server ends or the plugin is removed: turning it off and on, an update or a fault gives it no ten more. It stands in the place of slow mode, which holds a plugin nowhere: enough for an answer to everybody in a lively channel, and too little to push a chat out of view. 8,000 characters, or less if the server says so |
| Names under which plugins wrote | 1,024 on a server (`MAX_PLUGIN_AUTHORS`), each a plugin with a name it had. They are kept for the messages, also of plugins that are gone, and none is given up. A plugin that would need one more is told `too-many`, and its log says why, once in a run. Only an owner who installs plugins without end gets there |
| Log | 1 KiB a line, 100 lines a minute; the newest 1 MiB of each plugin is kept. Control characters are replaced. The host writes there, too; what ended a run and why a plugin cannot write under its name stand there however many lines the minute had |
| Folders listed | Such a list is read as a whole; the open ones count to the 16 MiB the host holds |
| Sounds | One for each activity. Two seconds of each wait at most, 192 KB for one channel and 384 KB for two, which count to the 16 MiB the host holds: 43 with two channels. One more is refused with "busy", and so is one while 128 sounds play or have an end the plugin has not heard of |

### 4.4 In the server and in the client

What a process of its own would have held back is not held back (decision 2). What there is instead:

| | Built |
|---|---|
| The sieve of section 4.3, before anything is compiled | Yes |
| Only the owner of a party installs plugins (section 8) | Yes |
| **No plugin keeps a server from starting.** Before the server compiles a package for the first time it writes down that it does so, and takes the note away afterwards. When it starts and finds the note, that plugin is off, with the reason "The server ended while it prepared this plugin" | Yes |
| The note is gone once the package is compiled, so it does not hold off a plugin that ends the server while it runs. For that the server writes down that plugins run before the first of them does, and counts: when it ended three times within ten minutes without being told to, while plugins ran, it starts with all of them off and tells the owner. It does not know which one it was | Yes |
| **No plugin ends a client twice without being asked for.** The client writes a note as well, before it compiles a client part, and keeps it for as long as a page of that code is open. After an end in between, that code does not open again without the word of the person ("As built in the client" below) | Yes |
| The security releases of wasmtime are ours to follow, and to pass on | From P2 on |

**What machine code needs of the systems.** None of it was tried but on Windows, where the host starts, and where a process that was forbidden to make code said so in words:

| | |
|---|---|
| Our service for Linux | `MemoryDenyWriteExecute=yes` forbids it, so `packaging/server/linux/parties-server.service` no longer has the line. The changed unit was not started on a machine yet. The line keeps a fault in the server from being used to run code that was written into its memory; without it one hurdle less stands in the way of whoever finds such a fault, also on a server without plugins. Where none is to run, the host can put the line back (`systemctl edit`). The unit allows netlink as well, for the list of the machine's own networks (section 4.3) |
| macOS | A program under the hardened runtime needs an entitlement for executable memory (P3) |
| Android | An app may make code while it runs. To be tried on a device in P7 |
| iPhone | Forbids it to apps, and has no need of it: its pages come from the server (section 13), where they run as machine code too |
| Reports of crashes (D-48) | wasmtime puts handlers of its own for faults of the machine into the whole process, and so does `parties-crash`. Which of them hears of a fault first, and that each passes on what is not its own, is to be tried on every system. **On Windows it was** (2026-12-30, x86-64, a build without optimisation, a process of its own for each trial: `crates/parties-crash/tests/crashes.rs`): a plugin that ran into an instruction that is none and one that read beyond its memory ended as plugins, the program went on, and there was no report. A real fault of the program after that was reported as before, whichever of the two had put in its handlers first. Nothing had to be repaired. The same tests passed on GitHub's Linux (x86-64) and macOS (arm64) on the same day; the client is P3 |

**As built in the server** (`crates/parties-server/src/net/plugins/`):

| | |
|---|---|
| Who decides, who works | The world says which plugins are to run, each with a number for this one time it is wanted, and waits for nothing. A task beside it compiles, starts and ends them and reports back; what it says of a time that is over is left out. Turning off and on, and an update, begin a new time; a start after a fault does not |
| Off | Is listed at once. The plugin may still have its five seconds; until it has ended it is not started again, its package is not run in another version, and its files are not deleted |
| What failed | A trap, `run` with an error, hanging, and `run` that returns although nobody told it to: started again after the delays of section 4.1. What does not compile, or a machine the host cannot run on, stays as it is until the plugin is turned off and on, updated, or the server starts again |
| The reason | Is the server's own words, and of code that does not compile 200 characters at most with what the compiler says. What the plugin says when it ends could hold a secret, so it is in the plugin's log and nowhere else |
| The note | A file `plugins/notes`: which package is compiled for the first time by this version of the server, which ones were, whether plugins run, and the ends that count. It is on the disk before the compiler begins, and that plugins run is there before one does. After an end while a plugin was prepared that one is off and the others stay on. **The end counts all the same:** one that ran at that time may be the guilty one. After an update of the server, when every plugin is prepared anew, it would otherwise go on until each of the others was off. The note stays while the compiler works, also on a plugin that was turned off meanwhile; if the server ends then, the plugin stays off and says so. Plugins are compiled one after the other, for the note names one |
| What a start finds | Stands in that file until the plugins are off in the database. A server that is stopped before, or whose database refuses, leaves it to the next start. Whoever turns a plugin on after that has decided anew: with that change, or any other of a plugin, everything the start turned off goes to the database, and the file forgets it before the plugin runs |
| A file that another program holds | Reading the note, writing it and removing the files of a plugin are tried six times within a second. What happens if that does not help is in the table below. Once the server has been told to end and has written that, the compiler, which may still be at work, writes nothing more |
| The count | A stop by Ctrl+C, by the service manager or for an update is no end that counts, for the server clears the mark first. The mark is there until the last plugin has ended, not only until it was turned off. A server that is killed, or a computer that loses its power, counts. After the third within ten minutes every plugin that is on is turned off, with an entry in the audit log and the reason in the list. There is no other way back than to turn them on |
| `enabled = false` | No engine, no thread, no note. With plugins on, the engine is made when the first one is to run |
| The server stops | All are told at once, before the sessions are closed, so all of them together take five seconds at most. Where the notes cannot be written it is up to two more, for that is tried for a second before they are told and for another when something was settled meanwhile. No plugin that waits for its turn to write holds it up |
| Activities and commands | The world decides, keeps the activities and tells the run; what the plugin starts, says or ends goes to the world as what it asks does. The world waits for no plugin: a command is answered when its answer comes back, and a request to start one as soon as the start stands in the queue of the plugin. When a run ends, its commands are answered at once with "no answer", also when the plugin was turned off and still has its five seconds |
| Pages | The world says who has one, counts them, and ends them; it knows nothing of what goes over them. A page belongs to a connection, an activity and one run. What goes over it has a path beside the world (`net/plugins/pages.rs`): from the stream to the queue of the plugin and back, each page in a task of its own, so that none waits for another. The plugin hears of the end from the world, behind all it was handed before, and once |
| What a plugin asks | Goes to the world like a request of a member: one question a millisecond, 100 of them at once after a pause; `members` in parts of 1,000 |
| The log | In memory, the newest 1 MiB of each. It begins anew with the server |

**As built in the client** (`crates/parties-core/src/plugin_page/run/notes.rs`):

| | |
|---|---|
| The note | A file of its own for each code that is compiled or runs, in the folder `cache/pages` of the data directory: the version of Parties, the hash of the code, and behind them the word that a page of it is open, once one is. It is on the disk before the host is made, for that runs machine code as well, and so before the compiler begins. On Linux and macOS the folder is written to the disk as well, or a loss of power could leave the note without its name; Windows offers no such thing, and what becomes of a new name there was not tried. The note goes when the last page of the code has closed. All pages of a code have one, and the word is written once, however many of them open. The compiler keeps it until it is done, also when nobody waits for the page any more |
| Whose it is | The client holds a lock on the file, which the system takes away when the process ends, however it does. So one that is held says that a client runs, and one that nobody holds that its client ended. Several clients can have the folder at a time |
| What is found | A page whose code is named by such a note does not open: it is over at once, before anything is fetched. The reason (`PartiesEnded`) says what Parties did with the code when it ended, whether it made it ready or had a page of it open; when there are notes of both, that a page was open. The version and the hash at the beginning are enough for that: whatever the end of the client or a loss of power made of what is behind them, it counts as making ready, unless the word is the first thing there. It names the code as well, in a form that the caller can only give back. A note says nothing to another version of Parties, which takes it away, and nothing about another code, an update of the plugin for example |
| All the same | The caller asks for the page once more and gives the name of the code back: the person wants it. That opens this code and no other. If the plugin has another one by then that a note names, that asks for itself. The word holds until the engine ends, for 64 codes (`MAX_WANTED_PAGE_CODES`; the oldest is asked about again), also when the page was closed before it ran. The old notes about the code go as soon as the client has written its own. Where it can write none they stay, and the next start asks again |
| No count | One end is enough, and there is no more to it: nothing here opens by itself. What the client ended of is not known. It may have been the computer, or another part of Parties. So every code asks that was open, compiled, or waiting for the compiler at that moment |
| An end somebody wants | `Engine::close`, or dropping the engine, takes all notes away, that of the compiler too, and writes no other. **That is all it covers so far.** When the user logs off, the computer is shut down or the process gets SIGTERM, nobody tells the engine yet, so the notes stay and the next start asks. The window has to do that (P4) |
| The disk | Nobody waits for it longer than five seconds (`PAGE_NOTES_TIMEOUT`), whether a note is looked for, written or taken away. The work goes on behind that on a thread for such work, four of them at a time (`PAGE_DISK_WORK_AT_ONCE`), and never on that of the compiler or one the network needs. If all four hang, no note is looked for or written any more; one that is let go of is still taken away when the disk answers |
| What cannot be written or read | Keeps nobody out: the page opens, and the log says that the next start will not know. Whether the system keeps locks on a folder in a network was not tried |

**When the disk or the database refuses.** What protects the server does not depend on them:

| What does not work | What the server does | Until |
|---|---|---|
| The file is there and cannot be read at the start | No plugin runs, for nobody knows what the server has to be kept from. All that are on are listed as failed, with that as the reason. The file stays as it is. One that is damaged is written anew instead: it says nothing any more, and costs one more end at most | The next start that can read it |
| It cannot be written before a plugin is prepared or runs, or after it was prepared | The plugin does not run, and is listed as failed with "the server cannot write to the folder of the plugins". Those that run already go on: that plugins run stands there | It is tried again after the delays of section 4.1, and the plugin comes back by itself. That plugins run is tried by one at a time, for a second each; one that is turned off meanwhile gives up its turn |
| It cannot be written that no plugin runs any more, or that what the start found is settled | It is tried again every minute. If the server ends before, or is stopped and cannot write that either, the end counts, or the next start finds the same once more | It is written |
| The database refuses what the start turned off | The plugins are off in this run all the same | The next change of any plugin that the database takes, or the next start |
| The files of a removed plugin cannot be deleted, or the database refuses that they are gone | The id is not installed again | The next change of a plugin, or the next start |

## 5. The client part

### 5.1 Life

One instance per view. The engine gives it what happened (`update`), and when it answers that something changed asks for the page (`page`). The engine
checks the page (section 5.2), compares it with the one before and hands the window what is different.

It has no files, no network, no random numbers and no clock but the time of the party. What it knew is gone when the page is closed; the server part sends it
again. That is the whole of what it can do: `send` to its server part, `wake-after`, and `cue` for a short sound of the package.

It is built for `wasm32-unknown-unknown` and made into a component by `parties-pack` (with `wit-component`, section 9). A build for `wasm32-wasip2` brings the imports of Rust's standard library
with it and is refused.

### 5.2 What a page can be made of

Rows, columns, layers, scrolling lists; texts in the roles of our typography; pictures of the package, and pictures the server part gave (the cover of a
track); our symbols; the picture of a member; buttons, text fields, sliders, switches, progress; a clock that counts by itself; links; and the **scene**.

Some of it asks something of the client that draws it (section 5.7 says what is drawn so far):

- **A list can be `movable`:** the person gives its rows another order, and the plugin hears which row is to stand before which other one, or at the end (`moved-to`). It is a neighbour and not a number, for the plugin may have drawn another page by then, where a number would mean another place. The page does not change by that; the client shows the old order until the plugin has drawn a new page. **The row may stand there already:** a person who moves a row and puts it back at once does the second after the plugin has heard of the first and before a page shows it, so the plugin hears of both. What counts is the order it has itself: only when the row is there in that as well is nothing to do.
- **A text can be `said`:** it is read out when it changes, after what is being said just then, at most once a second. It changes when the same key had another text before, or was no text, or was not there. How it looks, where it lies and whether it can be seen does not matter, so one that nobody sees says what only those have to be told who do not see the page. What is on the first page of a run is not read out, whatever a run before it showed, and nothing is read out of one that became empty.
- **Every node can have a name,** which is read to those who do not see the page in place of what stands there. A picture and a symbol without one are decoration, an avatar without one is the name of its member, and a clock without one is the time it shows, when it is reached and never by itself. On what has a label it takes the place of that for reading only. What holds others becomes a group of that name, "Frost, 3,160 chips": what is in it is not read piece by piece, and what can be used in it stays reachable with a name of its own. A row that is moved is called by it, and without one by the texts in it, in their order. **An empty name** says that nothing is read; only on a button, a link, a field, a slider and a toggle it counts as none, for nobody could tell what they use.
- **A button can be `bare`:** only its symbol is drawn, and its label is what it is called and what a hint under the pointer says. When the client does not have the symbol, the label is drawn.
- **The symbols** are the client's own, asked for by the names under this list. One that was published keeps its name and its meaning; one can be added at any time, and a client that does not have it yet leaves its place empty.
- **The lines of a text** lie at the start, in the middle or at the end of its node (`align`), each of several and the only one of a text in a wider node.
- **A link has a role** as a text has, so it can stand beside what it belongs to; the look of its symbol, of the hand and of the focus is the client's.
- **The bar and the ring of a progress** have the colour `ink` of their style, and without one the accent.
- **A text field** shows its label while it is empty, and can have a symbol in front and a button that empties it. The plugin hears of that as of any other change, with an empty text.

**The symbols and their names:** `arrow-down`, `arrow-out`, `arrow-right`, `arrow-up`, `bell`, `camera`, `caret-down`, `caret-left`, `caret-right`, `caret-up`, `chat`, `check`, `clock`, `close`, `copy`, `download`, `edit`, `file`, `fire`, `flag`, `folder`, `globe`, `grip`, `hidden`, `image`, `info`, `link`, `lock`, `minus`, `more`, `music`, `palette`, `people`, `person`, `pin`, `play`, `plus`, `poker-chip`, `refresh`, `search`, `settings`, `skip`, `smiley`, `sort`, `sound`, `sound-off`, `thumbs-up`, `ticket`, `trash`, `visible`, `warning`.

A scene has coordinates of its own, for example 1600 by 900, and is scaled as a whole to its place. What is in it is placed freely, turned, scaled and
layered. With `motion` a thing travels to its new place; with `entrance` it comes from somewhere. That is a card flying from the deck to a player, a chip
sliding into the pot, a table that lights up around whoever is next. The client's own animations do this work, at the refresh rate of the screen.
**There is no more of it than that:** what the next page leaves out is gone at once, and to another place `motion` moves only what lies directly in a scene, so the rows of a list do not glide.

Rules a page is held to, before anything of it is drawn:

| | |
|---|---|
| Nodes, depth, text | 2,000; 32, the root included; 256 KiB of all names and texts, keys included. One text, also the name of a node, has 1,000 characters at most, and so has each argument of a message, of which it has 8, each a text, a member, a moment before the year 10000 or a number that is no infinity; the name of a message and of an argument has 64. **How long a message gets is not checked here,** for it comes out of a file of texts, where one may have 16 KiB. So whoever makes texts of the messages of a page cuts each to 1,000 characters (`MAX_PAGE_TEXT_CHARS`) and all of them to 256 KiB once more (`MAX_PAGE_TEXT_LEN`), and reads them as the next line says, which comes first |
| Characters of what is read | **Never a fault,** for a plugin shows texts it did not write, such as the title of a track. When a page is checked, its texts, its labels, the names of its nodes, the texts among the arguments and what is in a field become what can be read (`plugins::readable` in `parties-proto`), and the page has them so. A line break (U+000D U+000A, U+000D, U+000A, U+2028, U+2029) is one U+000A in a text that stands by itself, and one space in a label, a name or a field; a tab is a space. Left out are the other control characters (U+0000 to U+001F, U+007F to U+009F), what embeds, overrides or isolates a direction (U+202A to U+202E, U+2066 to U+2069), and U+FEFF in front. Everything else stays: marks of a direction, joiners, soft hyphens, the tags of flags. Lengths count before that, and a text of which nothing is left is an empty one. **Whoever makes a text of a message puts it through the same function,** for the file of texts is not checked for this, and so does a field with what a person writes. What a person did is no fault for its characters either |
| Characters of names | A key, the id of a message, the name of an argument, of a picture, of a symbol: none that is a control character or is not seen, as in the names of the party (`FORBIDDEN_IN_NAMES`; [04](04-connection-security.md), section 7). With one the page breaks a rule |
| Keys | 1 to 128 bytes, each once in the page |
| The tree | A child stands behind its parent, and each node but the first has one. Only a row, a column, a stack, a scene and a scroll hold others. **No scene lies in another, at any depth:** each is scaled, and so is what lies in it, and the product would have no bound. For the same reason a `place` counts only for what lies directly in a scene |
| Numbers | Each is one, and in its range: measures 0 to 16,384, each side of a padding for itself, a place that far to either side, a side of a scene from 1; 36,000 degrees either way; a scale of 0 to 100; shares 0 to 1,000; opacity and progress 0 to 1 |
| Sliders | The ends are at most 1,000,000,000 from 0 and at least 0.001 from each other, as near as an `f32` says it, and it stands between them. A place between two steps is shown as it is until the slider is moved. A step is 0, for anywhere, or at least 0.001 and at least a millionth of the end that is further from 0, so that an `f32` tells each place from the next and counts them. Both ends are places always. A step that is longer than the slider leaves only these two: what is left above the least raise can be less than a blind |
| Nothing long | A `timed` does not end before it begins. One that ends when it begins is over: full as `timed`, empty as `left`. Where all shares are 0, nobody gets anything of what is left over. No renderer divides by either |
| Members | 2,000 different ones at most |
| Names | Of a packed picture as in a package (section 3), of a given one as `set-picture` takes it, 64 different ones at most, as many as an activity has; of a symbol, also that of a button or a field, 64 small letters, digits and `-`. Whether there is such a file or symbol is for the client that draws: it leaves the place empty, but of a `bare` button it draws the label |
| Links | Those the client opens from a message, of 2,048 bytes at most. **The person is shown the whole address before it is opened,** for the label is the plugin's word and can name another |
| What is written into a field | 1,024 characters |
| What is moved | Only a child of a `movable` scroll of the page the client took last, and only before another child of the same scroll, or to the end. The rest is refused and the plugin does not hear of it, like a number that is none (`Page::takes`). **Where the page has it already is passed on,** for the plugin may have heard of an earlier move the page does not show yet |
| New pages | 30 a second; more are drawn as one |
| Time | 100 ms for one call, 2 s for the start and the first call together; then the page is closed and says that the plugin does not answer. It is counted in slices that the code was given, ten or two hundred of them, and not with a clock. **A slice is 10 ms and lasts until the clock of the host has woken: on Windows, which wakes a thread 64 times a second, that is about 15.6 ms. There "100 ms" came to 170 to 180 ms of the processor and "2 s" to 3.0 to 3.1 s** (one PC; not measured elsewhere). What the client does for the page is in it: reading what `send` and `cue` are given, the call itself, and taking the page out of the code and checking it. A slice that is over ends at the next function or loop of the code, or where a call of the client begins or ends, so many calls in a row are no way around it. `send` copies nothing of what it refuses, and of `cue` only the names are read that may be heard, four a second. When the system gives the processor to another program in the middle of one, the slice is over afterwards and counts once, however long that was. What a page waits for its share does not count. A call that needs a few milliseconds is so ended on a busy computer only when the processor is taken from it some ten times within them. It is no promise for one that needs most of the 100 ms: what is left of a slice is lost each time |
| Share of the processor | A quarter of one core for each page, up to one second saved up; then calls wait, and messages wait at the server. All pages of a client together have half of its cores, compiling included. Whoever starts the host says how much that is and how many pages it has (`PageHostOptions`; the values here are those of a client): a server that runs pages for iPhones (section 13) gives them a part of the one share of section 4.3, and not another half. `wake-after` has at least 33 ms. **Not counted is what the client does on its own thread with what a page said,** so that has a bound for each page instead: it is woken only when something is there for it, at most for the 30 pages a second, the 40 messages (of all pages of a party together), the 4 sounds, the 10 pages that break a rule, the end, and once for each 32 KiB the page took of its server part; whatever is refused wakes nobody. To compare two pages of 2,000 nodes took about 1 ms on one PC, which 30 times a second is some 3 % of one core ([024](../spikes/024-pages-of-plugins.md)) |
| Pages open at a time | 16 in a client, so 512 MiB of memory at the worst. One more is refused |
| Compiling | One at a time in the whole client, on a thread of low priority, never the one of the window or of sound. Before it, a look at the file: 4 MiB in all, and then the sieve of section 4.3 with the numbers it has for a server part. After 20 s the page says that the plugin cannot be loaded, and after 20 s of waiting for another one that this is the reason; the thread cannot be stopped and is waited for before the next. What comes out has 48 MiB at most, and that of all plugins together 256 MiB for as long as the client or a page holds it. The pages of one plugin share it |
| Memory | 32 MiB. The host keeps some more beside it: the newest page and the one that is shown, a few MiB each at the worst, and what waits, below |
| What waits | For the page: 256 KiB of messages, as the server counts them (section 6), 64 things the user did, of what is typed into a field, of a slider and of a row that is moved again only the last. From it: 64 messages and 256 KiB, four sounds, and one page, the newest. A client that takes nothing makes none of it grow |
| What it sends | 16 KiB a message; 40 a second and 80 at once, over all pages the user has open in the party, also when one is closed and opened again |
| Pictures | Packed: 4096 by 4096 at most. That is what the header says; the decoder has the same limit of its own, because the frame in a WebP can state another size. A lossy one it would decode in full, up to 400 MB, before it compares the two, so the client reads what each frame states first. Each is decoded to the size it is shown at; 64 MiB of them for a page, and what goes beyond stays a grey field |
| Sounds | Four `cue` a second and at once; what is more is not heard |
| A page that breaks a rule | The page before it stays. With the tenth the view is closed, however many good ones were between them. A page so large that it does not fit into the 2 MiB of one call (section 4.3) ends the view at once |

**Measures in a scene.** Every number inside it is of its own coordinates, and texts grow and shrink with it, a role having its usual size at the scale 1. A text that would come out below 11 pixels is
not shown smaller but at 11 and cut to its place; a button takes presses in at least 44 by 44 pixels for fingers, and where two of them overlap the nearer one wins. The page is told its place, so a plugin brings
coordinates that fit it: a wide table for a window, an upright one for a phone. One table scaled down to a phone cannot be read, and that is a fault of the plugin.

Outside a scene, fonts, sizes of text, focus rings, the least size of what is pressed and the names for the keyboard are the client's. "Less motion" of the user wins.

**What is not checked yet:** the pictures. Their number of pixels in a package is (section 3); the 64 MiB of a page belong to the client that decodes them.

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

### 5.5 As built

In `crates/parties-plugin-host`, feature `client` (`src/client/`), and `crates/parties-plugin-api` (`src/page.rs` and `src/page/`):

| | |
|---|---|
| What a page is | `Page`, a value of `parties-plugin-api`, which knows no wasmtime. There is no way to one but the check, so whoever has one has one that keeps the rules. Only plain values are in it: the server can send it to an iPhone (section 13) |
| What differs | `Difference`: the keys that are gone, the nodes that are new with their places, those that moved, and of those that changed the element or the look. Of children that changed their order as few count as moved as there can be. Applied to the page it was made for it gives the next one, and to any other a fault or a page that is checked anew. One that names a node twice, changes nothing of one, or has more in it than two pages have nodes is refused. Whoever changes a window by it takes out first what is gone and what moved, and then puts in what is new and what moved together, by rising places |
| What is read out | `Page::said_after` says which texts of a page are read out when it takes the place of another, in the order of the page. An empty one is not among them; a message may still become one, and whoever makes texts of messages leaves it out. A page that comes with the state **Open** (section 5.6) is the first one of its run: `PluginPage` gives `None` for the one before it then, although a page of the last run is still on the screen, and nothing is read out. Nothing reads them out yet, for lurq 0.90 has no way to a screen reader ([025](../spikes/025-drawing-pages-of-plugins.md)), and that this happens once a second at most is left to whoever does (step P4): what changed again until then is said as it is by then |
| Who names what | `Page::names` says which members and pictures it shows, for whoever brings them. A sound is named when it is to be heard |
| A page and its client | Each page has a thread of its own. Between the two is a desk (`src/client/desk.rs`), where each lays down what it has for the other; neither waits for the other, and everything on it has a bound (section 5.2). A client that comes late gets the difference between what it has and the newest page |
| The order | What happened reaches the page in the order in which it did, but that a new place, language or look, and new names, take the place of older ones that still wait. A page that is due is asked for before the next message, and so is a tick: a server part that says much holds up neither |
| The end | Everything the page said before is given out first, then why it ended. By then its thread is at its end, and its memory and its place among the 16 are free. A page that is closed in the middle of a call ends with the slice (10 ms, on Windows about 15.6 ms), or after it when what the host does just then is done: one call of the client, or taking over and checking a page of 2 MiB at most |
| Compiling | One client part at a time in the whole process. What it takes is held against the pages, as with plugins of the server. A server part has the thread of its host and does not wait for client parts; a server that runs both (section 13) gives its pages a part of the share of its plugins (section 5.2), but has to give both one turn at the compiler as well, or the memory of section 4.3 is needed twice |
| What it takes | Its memory and the time its code ran can be asked for |

### 5.6 In the engine of the client

`SessionHandle::run_page` of `parties-core` opens the page of an activity as a whole (`src/plugin_page/`), behind the feature `run-plugins`. The desktop client has it. Android gets it with P7, and the iPhone never does (section 13): there the same call answers that this
device runs no pages, and a test holds that neither has wasmtime in it (`crates/parties-plugin-host/tests/sides.rs`).

| | |
|---|---|
| What whoever draws has | A `PluginPage`: how it stands; the page, what differs from the one that was taken before, so that a slow drawer gets the newest, and that one itself, the same value and no copy, but none with the first page of a run; the files of its pictures, those of the package and those the plugin gave; the members it names, with name and picture, also those who left; the sounds to be heard now, each with its file. What a person does goes in, and the place, the language and the look |
| Links | Pressing one on a page that is live gives it back to the caller. It is not opened, and the plugin does not hear of it |
| How it stands | On its way, with how many bytes are there; being compiled; connecting; open; over, with the reason as a type and never as words of the plugin. **Open** is said with the first page of a run. In every other state what was drawn last stands still, and what is done to it goes nowhere, links included. The same holds for a page of the run before when the next one has drawn already and whoever draws has not taken that yet: every page that is given out belongs to a run, and an action on it is for that run alone |
| Begins anew | Whenever its link does (section 6): a lost connection, a restart of the server, a fault of the plugin. The page is new to the plugin then, so it gets a new run of the same code, and what was drawn stays until that has drawn. The members come with the first page of a run, and so those of the run before go. Until then the old page keeps its own, whoever comes, goes or changes in the party |
| An update | The activity outlasts it. When the plugin runs with other parts, the page fetches and compiles those while the old one stands still, and begins with them. What cannot be had or does not run ends it, with that reason. The parts of an update take the places of those they replace (section 7), so no update fails for what is still in use of the version before. When somebody has still more versions, the pages of the plugin let go of the pictures of the package, say so to whoever draws, and wait up to five seconds for a place (`PAGE_PLACE_WITHIN`). When the newer code finds no room beside the compiled code of the version before, the page lets go of that and has it compiled again; the pictures stay. Eight rounds without having been open for five minutes in between, and it gives up; but first it looks whether its activity or its page is still there, and if not, says that |
| Its ends | That it was closed here; that the session left, with the reason of the session, a kick for example; that the activity ended or the plugin was turned off; that the member may not; and each fault of its parts, its code, its run and its link by itself. The stream often says less than the state of the session a moment later, so an end waits up to half a second for that |
| When it is over | That is said last. By then its thread is at its end, and its code, its files, its note and its place are given back. Three things may last longer. A file somebody drew stays while they have it. A note stays on a disk that takes longer than five seconds. And the compiler cannot be stopped: a page waits 20 seconds for it, but it goes on with the code it began until it is done, which may take a minute or more for one that is made to be slow. Until then the code has its place among those in use, the note stays, and nothing else is compiled |
| Shared | One host for all sessions, made with the first page. A code is compiled once for all pages that have it at a time, by its hash, and goes with the last of them; the next one compiles it again. That holds for those that wait for it too: a page that is closed while its code is made ready takes nothing from the others. When all of them are closed nobody waits any more, and what the compiler still makes of it is thrown away. When it cannot be compiled, all pages that wait for it hear the same reason at the same time, and only one that comes later has it tried again. Each session still fetches its parts from its own server, also when the code is there already, so that no server learns what a member has from another one |
| Voice comes first | The thread of a page and that of the compiler have the lowest priority the system gives without asking. On Windows that of a page was seen to have it. How voice fares beside sixteen pages that take all they get was not measured |

**What there is at most** (`parties_core::limits::plugin_pages` and `parts`, `parties_plugin_host::limits`):

| | One page | One session | All sessions together |
|---|---|---|---|
| Pages, those that are still ending included | | 4 | 16 |
| Memory of the code that runs | 32 MiB | 128 MiB | 512 MiB |
| Compiled code | 48 MiB, twice that while an update is made ready. The pages of one code share it | No bound of its own | 256 MiB |
| Assets, unpacked | 64 MiB, twice that during an update. The pages of a plugin share them | 4 places with 2 versions each: 512 MiB | 8 places: 1 GiB |
| Code as it came | 4 MiB, twice that during an update | 4 places with 2 versions each: 32 MiB | 8 places: 64 MiB |
| Pictures the plugin gave | 64 of 512 KiB: 32 MiB | 32 MiB, half of all there is, so that no party takes the room of the others | 64 MiB |
| Sounds that wait to be heard | 4 | 16 | 64 |
| What a person did and the page has not heard | 64 | 256 | 1,024 |
| Messages from the page that wait | Twice the 64 with 256 KiB of section 6: at the page, and at its stream | 2 MiB | 8 MiB |
| Rounds after an update or a fault | 8, and all of them again after five minutes open | | |
| Waiting for the disk | 5 seconds at a time | | 4 threads |
| Codes the person wants all the same | | | 64 |

One more page, one more plugin whose parts are in use, and compiled code beyond the room are refused with a reason of their own. A picture of the plugin that finds no room is at first as one that is not there. A page asks for such pictures again when there is room, one every half second (`PAGE_PICTURE_AGAIN_AFTER`), so at most a MiB a second is sent again to a page for nothing. One it stopped showing and shows again waits for its turn as well, for as long as it is among the last 64 the page asked for. What the plugin says is taken from the stream only while the page has room for a longest message, so it waits at the server beyond that. A plugin that pours is held up by this alone, and no other page with it.

**Not built yet:** anything in the window that opens such a page, and the entitlement on macOS (section 4.4). The tests of the engine ran on Windows, and on GitHub's Linux and macOS in the state before the first review; nobody has played on such a page on a machine with a window.

### 5.7 What draws it

`crates/parties-ui/src/components/plugin_page/` draws a `Page` with the things of the client. **Nothing in the window opens a page yet:** the tests, the pictures (`glass_shell --open page-music`, `page-poker`) and the measurements
(`examples/plugin_page_load.rs`) do. It knows no session and no wasmtime. Whoever opens a page makes a `PageBoard` and gives it each page, at any time and from any thread but the window's, the files of the pictures, the people, who speaks, what makes texts of messages, and whether anybody sees it;
`PluginPageView` draws the board, and what a person does comes back as `Action`. How it is built is in [08](08-client-design.md), section 6.8.

| | |
|---|---|
| Drawn | Rows, columns, stacks, scrolls, texts, pictures, symbols, members, buttons, links, text fields, sliders, switches, dividers, clocks, and a progress as a bar |
| **Not drawn yet** | Scenes with all that is in them, and a progress as a ring. Their place stays empty. A `movable` scroll scrolls, and its rows cannot be moved. Nothing is read out. A `bare` button shows its hint: one line of 60 characters at most, as people see them, which ends in an ellipsis if there is more and stays inside of the page; a page with no room for it has none. `motion` and `entrance` do nothing |
| Of the look, not as written | **What is faded is not faded as a whole:** the opacity goes down to all that a node holds and into each colour and picture there, also that of a button, a slider or a switch that is off. So where two things in it lie over each other, the one below shines through. To fade them as one, each node would need a picture of its own first, as large as the page: two thousand of these took some 6 GiB of the graphics card. Nothing of a page has one, but for the button or link that is being pressed, for as long as it is. One with 0 is not drawn at all, and has no hint. **The words of a hint are never faded.** The label of a `primary` button that is off is in the ink of the text and not in that of the accent, for so it can be read: at least 3 to 1 against the fill of the client in each of the eight lights (`tests/plugin_page_colours.rs`), where the page gives it no fill, ink or opacity. **What a page changes is there at once:** colours, lines, opacity, fills and the knob of a switch do not blend, for a blend is a frame of work for each node in it, and a page may change two thousand. Only what the person does blends, hover, press and focus, on that one control. One thing of that blends also when it is the page that changes it: the ring of the control the keyboard is on, for another opacity or weight of it. `shadow` is `small` (3 down, 8 of blur, that of a card on a table) or `large` (16 down, 40 of blur, that of a menu). A radial fill is an ellipse where its node is no square. What is round cuts what it holds at its corners, and with that the shadows and the focus rings in it |
| How long | A length counts as written, along a line and across it, also in one that stretches what it holds, and where that leaves the row or the page; what is out of the page is cut. Texts and what holds them give way in a row where they have no width of their own, and nothing else does. A share across a line is all of it, whatever its number; in a stack it is all of the stack; and in what is as long as its content, a share is the length of the content. **Two cases go otherwise, and there the page gives what holds it a length.** In a stack that is as large as its content, what asks for all of one side beside something that does not counts for neither side: a picture as wide as such a stack and 120 high sticks out of one whose words are 20 high, over what comes after it. And a share within a share still makes what is as large as its content wider or higher: a card without a width that holds a row of a share, and in that two buttons of a share each or a bar beside a text, is as wide as all the room there is, and so with heights in a column. In the same way a stack that only its line stretches is as wide as the line, and what asks for all of it is no wider than its content if everything in the stack asks for that. **So a bar in a row that is as wide as its content is not seen without a width of its own,** for nothing is in it: a row that holds a bar has a width, or a share. How far a bar is changes no length. A bar without a height is 3 high, a symbol without a size 16, a member 32. **A field and a slider without a width are as wide as the room there is,** as a bar is, and in what is only as wide as its content 220: a field never gets longer with what is written in it |
| Colours | The words of a page for colours follow the light the user has. `surface` is the ground of a panel as a closed colour, for a page has no glass |
| Buttons and links | A button without a height of its own is 34 high and for a finger 44; none is smaller than 28, for a finger 44, whatever length the page gives it. Only one that asks for all of a row or column that is itself smaller is as small as that. Its look is the client's where the page gives it none. **A link is only told, as `Pressed`:** `PluginPage::act` answers with where it leads, and whoever shows the page asks before it opens it |
| **What a person puts in, and what the page says of it** | A page is made while the person goes on, and it does not say what the plugin had heard by then. So the board keeps what is in each field and where each slider stands, beside the page and by the key (`controls/`), and goes by this rule for every page it is given, drawn or not:<br>1. **Nothing new:** what the page says is what it said last. Nothing happens, whatever was done since. Only if the last thing the person did was an Enter that was heard, and the page never said anything else, does it count again: so a field that is always empty for the plugin is emptied.<br>2. **An echo:** the page says something the person put there or entered, and did not say it since. If the person did anything after that, what is there stays. Of a slider it is one for 1 s after the person had it there. Of a field it is one however late it comes: until the page says what is in the field now it is behind, by as much as the line or the plugin is slow, and for 5 s more, for of "cat", "cats" and "cat" again it says the first one first. Of two alike the older one counts as answered, and with it all before; but not with an empty text, which can be the answer to an Enter of before, while the letters since are on their way.<br>3. **The page's own word:** anything else. It is there as soon as the page is drawn, whatever was written until then. After Enter an empty text is always one.<br>4. **A slider or a switch settles:** where it stands comes to agree with the page in the end. Once the person did nothing to it for a while and does not hold it, what the page says now is there, whatever was made of it before, whether the page came again or not, and whether the client part ever heard of what was done. That while is counted from the last thing the person did: 1 s for a slider whose page said another word since it last agreed, and 5 s when it said nothing since.<br>5. **A field settles only for a page that is not behind:** nobody loses what they wrote because a plugin or a line is slow, or because nobody heard it. When the page said what is in the field since the person last wrote, and then something else that was taken for an echo, that is there 5 s after the page had caught up. What the page never caught up with stays, however long ago the last letter was. The one other reason is an Enter that was heard, in a field whose page still says a word of its own from before the person wrote, or an empty text, also where the person had emptied the field: that is a plugin that does not repeat what is typed, or one that emptied the field again and so gave out no other page, and the field is as the page has it 1 s after. An Enter that nobody heard, because the page is not live or 64 things wait for it, is none: the text stays and can be entered again (`PageActs` answers whether it was taken). What an input method composes is waited for.<br>Of each control the last 1,024 things are remembered, as a number for each text and not the text. An echo changes nothing of what was done since, and so the caret stays. What the page puts in leaves a caret that was at the end at the end, and another one where it was, or at the end of a shorter text. What an input method composes is not in the field yet: the page changes the text under it, and it is put in at the caret when it is done. A control that leaves the page and comes back begins anew; one that moves into another parent, or is on a page that is shown again, does not. The board settles by its own clock and not with a page: it knows when the next control is due, looks at all of them then, and has no timer for any. While none is left otherwise than the page says, nothing runs for them, and nothing for a page that is not seen: that settles when it is seen again. More than 64 that settle together are drawn as one.<br>**What this cannot do:** a page that says its old value again in order to refuse a letter is taken for one that says nothing new, and the letter stays until Enter; so does one the client part never heard, because 64 things waited for it or the page was not live. And a page that never said what is in the field cannot put a text there that the person had written or entered there before, however long ago that was, also where the page itself had put it in first: it is taken for an echo, and what is there stays. So one that refuses a letter by saying the text without it is not followed, nor is one that takes fewer letters than it did and says what it kept of them. Such a page has to repeat what it heard first, or say something the person neither wrote nor entered; after Enter an empty text always counts. To tell these apart the page would have to say what it had heard. What is taken from a person all the same: letters a page is more than 1,024 changes behind with; for a moment the last changes of a text that was the same before, as "cat" above, when the page needs more than 5 s from the first of its echoes to the last; what is written between an Enter and the page that empties the field for it, when that comes late: it is gone until its own echo brings it back, and for good if the person writes on before that; and where a slider was moved, if its plugin never repeats that. Echoes that come later than 1 s after Enter show the old text for a moment, too. Two things need a line that is slow and a chance besides: a field that goes from the page and comes back begins anew, so an echo of what was written before is a word of the page's own then; and when the plugin by itself puts in a text that the person wrote as well just then, that is taken for the echo, and the letters before it, when they come, for words of its own. `controls/slow_plugin_tests.rs` plays a slow, forgetful and refusing plugin against the board and holds that no letter is lost to a page that is behind, that page and controls agree in the end, and that no timer is left then; the cases named here are allowed for in it, and composing and the 1,024 are not in it. What becomes of the slider is for the plugin to do right, and `client.wit` says so |
| Text fields | The client's own, 40 high without a height and for a finger 44, none smaller than 96 by 28, for a finger by 44. What is put in is made readable as a field (`plugins::readable`) and then cut to what the page allows, by characters as the types count them and never within what people see as one. Every change is `Typed` with all that is in the field, Enter is `Entered`. The cross is there while something is written, Tab does not stop at it, and it is heard as an empty text. **A recovery phrase** (section 5.4) is known with its last word, by itself or among other words, by the list and the checksum of `parties-identity`. Its words are looked for as runs of the letters a to z, which is all the words of the list have: so a full stop, quotes, commas, hyphens, numbers, line ends, a mark over a letter or a letter of another script beside them hide none, and nor do signs nobody sees, such as a soft hyphen or a space of no width, be they within its words or between them. **Not known** is one with other letters between its own words, be it words or only letters, as in "a) b) c)", "1th abandon" and `<br>`; one whose words nothing divides, or whose letters are not those of the keyboard (full width); and one with such unseen signs both within its words and as the only thing between two of them. From then on nothing of the field is told, also not what is left when a word of it is deleted, until all of it is taken out or another text put in its place; the change that took it away can be taken back, and then it is not told either. One that has no room in the field is not put in at all, and what is written next is told as ever. Why is said under the field, over the page and inside of it, for each of the two in words of its own. What was typed before the last letter was told letter by letter. **It is told to nobody, and it is there:** the words stand in the field, and the steps of undo can bring them back, until the field goes from the page or the page is closed. Nothing of that is wiped from the memory of the client |
| Sliders | The client's own, 16 high and for a finger 44, none shorter than 48. It stands at the places of section 5.2, and a value between two of them is shown there until the slider is moved. Arrows go one place, Page Up and Page Down a tenth of its length in whole steps and at least one, Home and End to the ends; one without a step goes a hundredth and a tenth. Each new place is one `Moved`, and none comes twice. **While somebody holds it, no page moves it:** the newest word of the page's own, as the rule above has it, counts when it is let go, and the time after which it settles begins then. One that the page turns off is out of the hand at once. With other ends it stays at its value, if that is still between them |
| Switches | The client's own, with its label in front of it and at the end of a wider place; as high as a link. It stands at once where the person put it. **What the next page says counts, whatever that knew:** a page that was made before turns it back, until the one that answers is there. With two places an echo is not to be told from a refusal. When no page comes within 5 s, the last one counts: `PluginPage` gives out no page that is the same as the one before, so a plugin that refuses says just nothing, and nor does one that never heard of it. 5 s, so that a slow server does not make it go back and forth |
| Texts | What a message became is made readable first, then cut to 1,000 characters and all of a page to 256 KiB, in the order of the page and never within what people see as one character. For one page at most 4 MiB of the plugin's files of texts are read (64 times what one message may take). What had no room is empty until there is some. A message that stays is not made again. One the plugin has in no language is shown as `{its-name}` |
| Pictures | Read from their files on one thread for all pages, one at a time and one of each page in turn, in the size they are drawn in and never larger than they are, each in four sizes at most. 64 MiB of pixels for a page: the ones shown first have room, the rest stays grey. The file itself counts in section 5.6. A new file is drawn when it is ready, and until then the old one. What the page names no more goes at once. A file that is no picture leaves its place empty. **The pictures of members** are the client's own and not among these; the next row has them |
| Pictures of members | 64 MiB of pixels for **all pages of a window together** (`MAX_FACE_BYTES`, `faces/kept.rs`), apart from the 64 MiB each page has for its own. Each is decoded once for as long as something shows it in that size, and what shows the same one in the same size shares it. There are four sizes, squares of 48, 72, 128 and 192 pixels, for members of up to 24, 36 and 64 and for larger ones, and a picture counts as its whole square even where it is smaller. So two thousand different members of up to 36 have room, 1,024 of up to 64, and 455 larger ones. **The ones asked for first have room, and a member beyond them is the letters of the name.** Who that is changes with nothing but what is shown: no picture takes the place of another one that is shown, and what gets free goes to the one that has waited longest among those that fit. What a page shows is said for all of it at once as its turn begins, before the first of its nodes is drawn. So a member who is on the page before and after, on whatever node, keeps the picture in every frame between and it is not decoded again, and what nobody shows any more is let go of in the same step: nothing is held for a node that is still to be drawn. They are decoded on two threads of their own. What the rest of the window has decoded already they take from it, but they put nothing there: its store drops what was asked for longest ago, and a page of two thousand members would push out everything else. Until a picture is there its place is empty, and one that cannot be read leaves the letters |
| What moves by itself | Clocks and bars go by the time of the party. A clock is drawn once a second and a bar once a pixel, at most 30 times a second; what is paused, over or has not begun is not drawn. **At most 64 of a page are drawn at once,** those due longest first. The places of a member who begins or ends to speak and those of a picture that came go the same way, in turns of 64, and so do the members whose picture was decoded after they were drawn, each once: two thousand on one page are there after 2 s, and the same on each of four after 17 s. A member who has another picture than before, or none any more, is drawn with the page and does not wait: the old one counts in no room any more. While nobody sees the page nothing runs. While the time of the party is not known a clock is empty |
| The keyboard | Tab goes through what can be used in the order of the nodes. What had the focus and is gone, was turned off or lies elsewhere now hands it on as section 17 says, P4. A page never takes a focus it does not have. In a field letters are letters, as in every field of the client; on a slider and a switch the shortcuts of the window go on working |
| **How often it is drawn** | Pages may come as often as they like. What a change costs the window is not to be told from what differs: one text at the top moves two thousand others, and one that is longer can take their room. So it is measured, and **all pages of the client together have a third of the time of the window's thread, as long as no turn is longer than half a second:** after what took it 20 ms, nothing of any page is drawn for 40. That holds for new pages, for texts, people, who speaks and pictures, and for clocks and bars. Each page keeps only its newest state and stands in one line with the others (`turns.rs`), so one that changes all the time waits for each of the others in between, and one in a window that draws nothing is passed over after 100 ms. A turn counts for half a second at most, for what takes longer is no page, but the first picture of a window or a computer that slept: it holds the pages up for a second and not for as long as it took. **What keeps the turns below that: of more than 64 nodes that changed (`MAX_BY_THEMSELVES`) none is drawn by itself, but all as one,** with what they lie in up to the root. For each that is drawn by itself the toolkit looks through the whole window for its place, so 2,000 of four full pages took it seconds. And a member is no more than its node: the component of the toolkit for pictures would be a second one in each. Nobody sees either of the two, and what changes little is drawn as little as before. **There is no bound in time for a single turn,** but every kind of node was tried, 1,999 of it and each time another look, place, order or content, in one page and in four, as many as are open at most: all of them kept to 37 % of the time at most. Members with pictures take up to 52 ms with one page and 59 ms with four, where it was 0.58 s and 8 s. Fields take up to 107 ms, or 162 with 110 letters in each, sliders 89 and switches 118. Pictures of the plugin take up to 79 ms and buttons with one 96, where as many different ones as a page can have took 2.5 s: **the window never waits for the thread that decodes to go through what is shown.** That thread has a list of its own, and the window leaves it what changed (`pictures/wishes.rs`). A first page of 2,000 nodes takes 41 to 54 ms, once. **The longest turns are those of a page of which every node is new each time,** every 0.7 s: up to 0.23 s with 1,999 links of a word and a number, and 0.21 to 0.24 s with 1,999 of 95 letters, each with a fill, a border and a shadow, for which another run on the same PC, with other builds beside it, had 0.28 s. 1,999 fields with 95 letters, a symbol and a cross each had 0.26 s (one PC; a slower one takes longer and then does it less often). So many can have 131 letters each at most, for all texts of a page have 256 KiB; that was not tried with links. What a person does counts for the page that is drawn |
| Known limit | Nothing bounds how often a page paints over the same pixel: two thousand nodes can each be as large as the page and lie on top of each other, and the graphics card paints them all in every frame. It was not measured what that does to a weak one, or to a stream beside it |

The numbers behind this, and what was tried for what is not drawn yet, are in [025](../spikes/025-drawing-pages-of-plugins.md).

## 6. Protocol

All of it belongs to the feature `plugins` ([03](03-protocol-v2.md) section 11).

**State and requests**, area *Plugins*, numbers 256 to 287 of the envelope. Built is all of it:

| | |
|---|---|
| In `Ready` | The plugins that are on (id, version, what a press does, hash and size of the three parts, commands), and the activities in the channels the member sees |
| Events | `PluginChanged`, `PluginRemoved`, `ActivityStarted`, `ActivityUpdated` (the status line), `ActivityEnded` |
| Requests of members | `StartActivity` (plugin, channel), `EndActivity`, `RunCommand` (plugin, channel, name, arguments), answered with what the plugin answers |
| Requests of the owner | `InstallPlugin` (announces the file, as `BeginUpload` does), `ApprovePlugin` (the capabilities), `ConfigurePlugin`, `SetPluginChannels`, `EnablePlugin`, `RemovePlugin`, `ListPlugins` (all the page "Plugins" shows, in the language of the client), `FetchPluginLog` |

`Ready` names only plugins that run, with the hash and the size of their parts (section 7), and the activities whether or not their plugin runs at the moment. `PluginChanged` is sent when one begins to run, in this version or another, and `PluginRemoved` when it no longer does, also between a fault and the next try. Both go to every member whose client has the feature, whatever channels the plugin is on in. `Plugin` also says in which channels it is on (`channel_ids`), to each session only of those it sees, and whether it may play sound (`plays_sound`): the client needs both to say what can be started where, and by whom. So `PluginChanged` is sent as well when these channels change, and when a member comes to see one of them; to nobody else, for a channel that is hidden from somebody is not to be told by this either. A channel that goes away from a member is not followed by a `PluginChanged`: the client takes it out of `channel_ids` of every plugin itself, with everything else it has of the channel. So a plugin that is turned off there meanwhile is not offered when the member sees the channel again, though nobody told them of either. The events about an activity go only to those who see its channel.

The server looks at this at the end of every call that changed something about a plugin, a report of its run included, and everybody waits for that. So the work follows what changed: no session is looked at for a plugin that runs in the version and the channels it did before, and for one that was turned on or off somewhere each session is asked only whether it sees one of these channels; only for those who do, and for everybody when a run is new, is the list made (`world/plugins/told.rs`, whose tests count this). Measured once on the development machine in a test build without optimization, with 32 plugins that are each on in 440 voice channels, as the whole time of the call: to turn one plugin on or off in one channel took 10 ms with 51 sessions, 16 ms with 101 and 24 ms with 201, all of whom are told; a report that changes nothing took 3 ms with any of them. Comparing every plugin for every session took 275, 431 and 1,056 ms in the same test. An optimized server and more sessions were not measured.

How the requests go, as built:

| | |
|---|---|
| The package | `InstallPlugin` says its size and its SHA-512 and gets a token; the bytes come on an upload stream (`0x02`, [03](03-protocol-v2.md) section 7) that carries the token. A token is good for one attempt within 60 seconds, and nothing resumes: what broke off is announced again. One package is on its way at a time on a server; another announcement is `CONFLICT` while the bytes of one arrive, and takes the place of one whose bytes nobody sent |
| What it is checked for | It is written to `plugins/incoming/`, compared with the hash and read whole by `parties-plugin-api`; then the world is asked, and then it takes its place. All of that is on threads for files. What breaks a rule is answered `INVALID` with the rule in words, and leaves nothing. The answer says as a value too what a person has to know (`PluginPackageFault`): it is no package, damaged, too large, made for a newer server, or for an older one. The client reads a file with the same crate before it sends any of it (section 6.1) |
| `ApprovePlugin` | Names the version, the capabilities and the SHA-512 of the package it is about. If one of them is not that of the installed package, it is `CONFLICT` and nothing is approved: then the owner was shown something else |
| Capabilities | As the server keeps them and `ApprovePlugin` repeats them: text, one thing in each: `voice-play`, `voice-listen`, `chat-post`, `chat-read`, `commands`, `disk-mb ` and a number when it is over the default, or `network ` and an entry of the manifest. What each means is beside it in fields (`PluginAbility`: the kind, the names of the commands, the bytes, or the way, the host and the port), with whether it is approved. Nobody but the parser of the manifest reads the text |
| `ConfigurePlugin` | 1 to 32 settings, so all a plugin can have, and all of them or none. The answer to a value that is refused names the setting and why as a value (`PluginSettingFault`), beside the words. One frame of 64 KiB has to hold it: texts of the longest kind in all 32 settings do when they are Latin, and may not in other scripts; the client then says that it is too much at once. The audit log has an entry for every 15 of them. A value is text of one form for each kind; `parties-plugin-api` holds the rule. A secret has a field of its own that no log prints and that is wiped when the message goes (the frames it travels in, and what SQLite holds of it in memory, are not), is refused for any other setting, and any other for it. No value: what the manifest says holds again |
| `SetPluginChannels` | The channels the member sees and the plugin is to work in. One they do not see is `NOT_FOUND` when they name it; when the plugin is on in it, it stays, and no answer speaks of it. That there are such channels the list says (`works_elsewhere`), and not which or how many. A category is `INVALID`. A plugin that is installed for the first time is on in every voice channel there is then (the owner installs it, who sees all of them); one that asks to hear or to read, and one that cannot do anything in a voice channel, is on in none. For which kinds of channels it can be on the list says |
| `EnablePlugin` | On is what is wanted, and may be said before the approval or the settings are there. It is `FAILED_PRECONDITION` for a plugin whose package is missing or could not be read |
| `ListPlugins` | On a bulk stream: the plugins in the order of their ids, each followed by its settings. The request says a language (a tag such as `pt-BR`). Names, summaries, notices, labels, hints and the labels of choices come in it, or in the language without its region (`pt`), or else in English, each for itself: the rule clients follow for the parts of a plugin (`parties_plugin_api::NamedTexts`). A tag that is none is English. In every language a text has the bounds of section 3, so 32 plugins with all a manifest can have are at most 38,803,808 bytes, in 1,056 entries of at most 40 KiB each. A client checks each entry when it comes, and holds at most 40 MiB of the list in memory ([03](03-protocol-v2.md) section 7). The state of a plugin is the first of these that holds: being checked, cannot be read, install again, needs approval, off, needs settings, being prepared (it is compiled, or waits for its turn), running, failed. A plugin that failed has the reason, and in how many milliseconds it is tried again, if it is; one that the server turned off itself (section 4.4) has the reason beside "off", until somebody turns it on, or says with `EnablePlugin` that it stays off. The reasons are in English, for `partiesctl` and logs. For a page there is a value (`PluginCause`): turned off by somebody, or nobody turned it on yet; off because the server ended while it was prepared; off because the server ended again and again, which turned all of them off; failed for want of room beside the others, by its own fault, because it broke off after it asked for more memory than it may have, because it took too long to answer, or because the server cannot do its part. A plugin says too whether the owner ever approved all that a version of it asked for, this one included: what is not approved then is new. The size of its folder is there while it does not run as well, once it was counted: after the start of the server, after an installation (which is answered before that) and while it runs. A running one says its memory and its disk, each with the most it may have, and how long it had the processor since it began; not its traffic, which the plugin host does not tell yet. A plugin that a program of its reader cannot understand is listed by its id, with that as the reason, and the others are listed as they are. A secret says only that there is one |
| `StartActivity` | Is answered with the number of the activity, which stands in `ActivityStarted` as well. A channel the member does not see is `NOT_FOUND`, and so is a plugin that does not run, or not in this channel. `INVALID` when the plugin has no activity for a channel of this kind, `CONFLICT` when the channel has as many as it may, `LIMIT_EXCEEDED` for the bounds of section 4.3. What a plugin starts for a member (`activities.start`) goes the same way and asks the same of the member |
| `EndActivity` | An activity in a channel the member does not see is `NOT_FOUND`, as one that is over |
| The events of an activity | `ActivityStarted` when it begins, and when a member comes to see its channel. `ActivityEnded` when it is over, also when its channel is deleted, before `ChannelDeleted`; `ended_by` names the member who ended it with `EndActivity` and is 0 for every other end, so that the others can be told who did it. When a member no longer sees the channel its activities go with it, unnamed. `ActivityEnded` comes before the `PluginRemoved` of a plugin that is turned off or removed; after a fault there is a `PluginRemoved` alone, and the activity stays |
| `RunCommand` | Names a plugin, a channel it is on for, the command without its slash, and what was written behind it as it is. The plugin is told the voice channel of the member, that of the device that asks or else of another, if it is on there, and its latest activity in it, or else in the channel of the command. The answer goes to the connection that asked and to no other: what the plugin says, that it did not work and what the plugin says about it, or that nothing came. After ten seconds, or when its run is over, nothing came, and what the plugin says later is dropped. The text stands beside the words of the client and not in the chat: nobody else sees it, and it is kept nowhere |
| Texts | A status and an answer are a plain text or a message of the plugin with arguments, which the client formats (section 7). An argument is a text, a number, a member or a moment; whoever formats is told by the caller what a member is called and how a moment is written (`PluginFace::line`), and guesses neither. A client from before there were moments leaves one out and shows `{$name}` there. A client checks both against the bounds of section 4.3 and shows none that breaks them |
| `FetchPluginLog` | The owner alone, for a plugin may write down what it hears or a secret it was given. The newest 200 lines, 48 KiB at most, the oldest first, each with its time and whether the plugin wrote it to its output, to its error output, or the server did |

| Rate class | |
|---|---|
| `StartActivity`, `EndActivity` | 1 in 2 seconds, burst 4 |
| `RunCommand` | 1 a second, burst 5; at most 2 of a member under way (`LIMIT_EXCEEDED`) |
| Opening a page | 2 a second, burst 8. One more ends with `RATE_LIMITED`, and 50 such answers within 10 seconds, those to requests included, close the connection |
| Requests of the owner | As administrative changes; `ListPlugins` as the heavy reads of [03](03-protocol-v2.md), `FetchPluginLog` as its pages |

**The plugin stream** (built in the protocol, the server and the engine of the client; the window opens none yet), type `0x05`, both ways, opened by the client: one for each view. This is the channel between the two parts.

1. The client opens it and names the activity and the language (`OpenPage`), within 10 seconds. The server checks the rights, and the plugin gets `view-opened`. The first the client gets is the time; before it nothing is open.
2. From then on both write frames `[length varint][frame]`: `PageClientFrame` and `PageServerFrame` of `plugins.proto`, below.
3. Closing the page, leaving the party or losing the right ends the stream, and the plugin gets `view-closed`: once, behind the last message, and nothing of the page after it.

| Frame | |
|---|---|
| Both ways: a message | Bytes of the plugin, in order. Those of a page are 16 KiB at most, those of a plugin 64 KiB |
| To the client: how much was taken | The number of its messages the plugin took since the last such frame, and their bytes. They are taken when the plugin has them from its events |
| To the server: how much was taken | What the client took off the stream: each message and each part of a picture with 64 bytes more. It says so once that is 32 KiB (`PAGE_TAKEN_AT_LEAST`). A client that says nothing gets no more than 256 KiB |
| To the server: a picture | The name of one the page wants to know of. The answer is the picture, or that there is none, and the same again whenever it changes or goes. The server remembers the 64 names a page asked for last (`MAX_PAGE_PICTURES`) |
| To the client: a part of a picture | 16 KiB at most. The first one has the name and the length of the whole; without a length there is no such picture. One that is replaced on its way is given up, and the new one begins |
| To the client: the time | Below |
| To the client: the end | A reason, and for "too often" in how many milliseconds to try again. It is the last frame, behind what the plugin said before, as far as the client had room for that |
| Not built | A finished page (section 13), what a person did on it, and the sounds to play. Their numbers are reserved |

A frame neither side knows is passed over. Why a page ends, or does not open:

| Reason | When | What a client does |
|---|---|---|
| `NOT_FOUND` | There is no such activity: it never was, it is over, or the member does not see its channel. The three cannot be told apart | Shows no page |
| `NOT_ALLOWED` | The member sees the channel and may not take part (section 8), or no longer | Says so |
| `OVER` | The activity ended, the member no longer sees the channel, or the plugin was turned off | Closes the page |
| `NOT_RUNNING` | The plugin does not run at the moment | Opens it again as soon as it knows the plugin as running |
| `RESTARTED` | The run is over, after a fault or for an update | The same |
| `TOO_SLOW` | More than 1 MiB waited for the client, or something for 30 seconds, or the pages of the server together held too much and this one most of the plugin with most | Opens it again |
| `BUSY` | The plugin has 512 pages, or too much waits for it | Lets the user try again |
| `BROKEN` | The client broke a rule: a message that is too long, more than there is room for, a second `OpenPage`, more taken than was sent or nothing, a name that is none, or more frames or names a second than section 4.3 has | Nothing: it is a fault of ours |
| `RATE_LIMITED` | Pages were opened too fast | Tries again when it is told to |
| One the client does not know | The server is newer | As with `BUSY`: closes the page and lets the user try again, never by itself |

**What a client knows of the plugin comes on another stream, and there is no order between the two.** The news that the plugin runs again may be there before the end of the page, and then no other comes. So a client looks at what it knows when the page ends, and waits only if the plugin does not run by that. If it knows less than the server and asks too early, the answer is `NOT_RUNNING`, and the news is still on its way. It asks once for each time it learns that the plugin runs, and once by itself. The server says so for every run, also when nothing of the plugin is another.

A page whose stream is reset with `CANCELLED` ended as with `TOO_SLOW`: the client did not take the reason in time, or the server needed the memory.

No end but one closes the connection: a frame that is longer than any of its kind may be, or cannot be read, is a violation of the protocol as on every stream ([03](03-protocol-v2.md) section 3). A fifth page of a connection is reset with `LIMIT_EXCEEDED`, one of a client that does not name the feature with `NOT_ALLOWED`, and a stream on which nothing is asked for with `MALFORMED`. When a client closes a page, it ends its side; the server hands on what came before that, tells the plugin, and ends its own side: from then on there is room for another page.

**In the engine of the client (built).** `SessionHandle::open_page` gives a page to whoever shows it, and dropping it closes it. It has a number of its own (`PageId`) that stays when the stream behind it is another. How it stands is in the state (`Plugins::pages`): opening, open, or waiting for its plugin; one that is over leaves the state and says why once, to its reader and as `Change::PageOver`.

| | |
|---|---|
| A page that opens again | Says to its reader that it begins (`PageEvent::Began`), as it does the first time. What the plugin said before and nobody took is gone, and what was said to it may never have arrived. Until the reader has taken this, nothing it says is sent, so nothing meant for the run before reaches the new one |
| How often | By itself eight times (`MAX_PAGE_ATTEMPTS`): after 0.25 s, then twice as long each time, 30 s at most; then the page is over (`GaveUp`). What counts is in the table below. "Too often" is waited for as long as the server says, 10 s at most. A stream that ends without a word, and a fifth page, are opened again too. The client also keeps to the rate of section 4.3 itself |
| After the connection was lost | It is asked for as soon as the session is back, if the activity is still there. If the plugin does not run then, it waits, and is asked for with the news that it does. Without the activity it is over |
| When the activity goes from the state | A page with a stream leaves it to the server to say so, for there is no order between the two streams. One that waits for its plugin is over |
| When the user leaves, is removed, or the party does not come back | It is over. Of a member who is removed the server may end the page first, and the reason is then that the activity ended |
| Sending | Answers at once: sent, or why not. After "no room" or "too often" the page is told once when that message would go. "Sent" means that it is on its way, not that the plugin had it |
| What the plugin says | Waits until the reader takes it, 256 KiB of messages and 64 KiB of parts of pictures, with the names of these beside it, and only what was taken is said to be. A page nobody reads is ended by the server as too slow, and is over after its eight attempts |
| Pictures | A page asks for as many as it likes; the client asks the server for them at its rate, and the page needs no clock for that. It gets the last 64 it asked for since it began, as the server does, and nothing of any other: not of one it asked for before those, even if that was on its way, nor of one it never asked for. Those are passed over, and what they took on the way is said to be taken like the rest. A page that begins anew asks for its pictures again. They are put together while they are read, so whoever waits for one has to go on reading. One at a time is under way, 512 KiB at most |
| A server that breaks a rule | Loses that page for good (`ServerFault`): more than was taken, parts that make no picture, a time or an unknown frame more often than 50 times a second and 200 at once, something else than the time or the end first. Only a frame that cannot be read ends the connection |
| A server that says nothing | Has 10 s to open a page, then it is asked again; and 10 s to end its side of one that was closed, then the client no longer waits. Its place is free after that |

How a stream goes, and what that costs the page of its eight attempts:

| The stream went because | It is asked for again | Counts |
|---|---|---|
| The server ended or reset it for a reason that is not for good, or said nothing | After the wait that grows | Yes |
| The plugin was started again, and the connection stayed | After that wait, as soon as the client knows that it runs | Yes |
| The connection was lost, and the plugin runs when the session is back, whether it was started again meanwhile or not | At once | No |
| The connection was lost, and the plugin runs some time after the session is back | At once, with that news | No |
| The connection was lost before the server answered an attempt | As in the two rows above | No, and that attempt is given back |

A page that was open for five minutes has all eight again, however its stream went. Nothing else gives one back but the last row. So a page is asked for eight times by itself, and besides at most twice for each new connection: once at its start, and once for the attempt the one before took with it. A server that lets a page open and drops the connection is held back by the session, which waits before it comes back, and stays away after four connections in a row that held for less than five seconds (`ReconnectPolicy`).

**A page is of a connection, not of a member.** Somebody with two devices has two pages with a number each, and the plugin is told the same member for both. What a member may send in a second they share.

| | |
|---|---|
| Order and loss | As sent, nothing lost: it is a QUIC stream. A lost packet of a plugin holds up neither voice nor chat nor another page |
| Priority | Below video, above bulk requests and files |
| Streams | Four views open per connection. The server grants 13 bidirectional streams in place of 9 to clients with the feature |
| Client to server | 16 KiB a message; 40 a second, burst 80, for all pages of a member together. The client refuses what is over (`send` is false), and what would leave more than 64 messages or 256 KiB untaken. A client counts what it sends in all its pages of a party together, also over a new connection; what another device of the member sends it does not know. The server hands on at that rate and closes nothing for a burst that arrives late; what is beyond the 64 and 256 KiB ends the page |
| Server to client | 64 KiB a message; 512 KiB at once and then 128 KiB a second. At most 1 MiB of messages waits for one view; then the view is closed, and the client opens it again and gets a fresh start |
| Pictures | Go beside the messages, one part of 16 KiB after the other and only as fast as the client reads. They do not count as waiting messages, and a message goes before the next part |
| Who is speaking | The server writes the member and the view on every message it hands to the plugin. The client part cannot claim to be somebody else |

**Voice beside a page** was measured on one Windows PC (2026-12-31, a build without optimisation, client and server on one thread), seven runs each. While a page sent 80 messages of 16 KB and got them back as fast as it may, for 5.7 s, half of the packets of voice took 0.4 ms from one member to the other and the longest 20 ms. While another client poured out empty frames, 60,000 at a time, and opened a new page whenever one ended for that, for 5 s, half of them took 1.8 ms and the longest 3.2 ms.

What the parts say to each other is theirs: bytes, which our SDK fills with a Rust type on both sides.

**The time of the party** is a clock of the server in milliseconds, set to the time of day when the server starts and steady from then on, so that a corrected system clock moves nothing. The protocol had none a client could use, so it is new: `Ready`, `ActivityStarted` and `ActivityUpdated` carry the
server's time (**built**, and `time.now` of a plugin is the same clock), and a plugin stream begins with it and repeats it every 30 seconds (**built**). The client adds half the round trip QUIC measured, keeps the difference to its own steady clock, and lets the shown time never run
backwards (**built**, `PartyClock`). A clock of the computer that is wrong does no harm. Of the last eight times the server told, the one that was held up least counts, with half of the shortest round trip among them, so a time that was held up and a path that is slow for a while move nothing. A new connection begins anew with the time it is told first. The price of never going back: a server whose clock turns out to be behind what was shown (one that lied, or was started again with a clock that had been put back) leaves the time standing until it has caught up, however long that is. How exact it is depends on the path; some tens of milliseconds are assumed, and enough for a card game and a track.

**Sound.** A plugin that plays has a track of the kind auxiliary in the voice channel, without a session and with its activity named. The rules for
auxiliary sound hold: deafened members get none. The plugin writes samples; the plugin host paces them (**built**) and encodes Opus (stereo, 128 kbit/s,
within the limit of the channel); the server sends the packets on as it does those of members. Each listener has a volume for it, our slider, in the frame of the page and
on the line under the channel. The plugin neither sees nor sets it.

**The pace.** Every 20 ms a frame goes to the server, the first at once. A frame that is late by up to 100 ms is made up for; after a longer delay the sound goes on from where it is and is not hurried. A pause is not made up for, and neither pausing nor beginning anew makes a sound faster. The position is what was sent. A sound is finished 20 ms after its last frame, which is
filled with silence; it is stopped when the plugin lets go of it, and cut off when its activity or the plugin ends. The end of a sound comes before the end of its activity.

**The sound belongs to the room, not to who started it:** it goes on when they leave, are muted, kicked or banned. So whoever has `MuteMembers` in the channel can end an activity that plays, and ending it is one press on its line.

**Messages** (built). `chat.post` writes a message whose author is the plugin: no member, but the id and the name of the plugin, kept with the message so that the history reads the same after the plugin is gone.
A mention in it notifies nobody, whatever it says, and slow mode does not hold it.

| | |
|---|---|
| The author | A number of its own in `author_id`, which no member has or gets, and the id of the plugin in `plugin_id` ([03](03-protocol-v2.md) section 5.6). The server keeps a number for each id and name a plugin wrote under. A plugin that gets another name in an update gets another number, and what it wrote before keeps the old name |
| Whom it looks like | A plugin may have the name of a member, and even their picture. Two signs of the client tell them apart, wherever the chat names an author: the picture of a plugin is square where that of a member is round, and the word "Plugin" stands beside its name ([the spec](../design/specs/plugins.md)). Both hang on `plugin_id`, of the message and of the one that is answered, and on no name. In the square is the icon of the face (section 7), the symbol of plugins until it is there or when it cannot be read, and that symbol dimmed while the plugin does not run, **whatever the reason**: it was removed or turned off, it is being updated, it is compiled after a start of the server, or it waits to start again after it ended. A member is not told which. One whose activity is still there has its icon meanwhile (section 7), and one that runs again has it again. There is no card and no report, and the signs are no buttons |
| Its name | Travels beside the message in `former_members`, as that of somebody who is no member any more. It is the name in the manifest in English, made to what the name of a member may be: 32 characters, the rest cut with "…", and the id where nothing is left. In the language of the reader it is once the client has the face of the plugin (section 7) |
| The text | Goes through the rules every message has. It is kept as it is, `@name`, `@everyone` and `<@id>` included, and the lists of mentions of the message are empty: nothing counts it as a mention. A client does not either, whatever the lists say. `<@id>` is shown as the name, as everywhere |
| Deleting | The plugin deletes what it wrote, in a channel it is on for, also what it wrote under a name it had before. Whoever holds `ManageMessages` deletes any, which is in the audit log with the id of the plugin; what the plugin deletes itself is not, as what a member deletes of their own is not |
| Editing, reporting | Nobody edits it. It cannot be reported (`INVALID`): there is no member behind it, and the owner turns the plugin off |
| Everything else | As with every message: reactions, answers, pins, search by its words and by its author, history, the mark of what is unread |
| Refusals | `no-such-channel` when the plugin was not given `chat-post`, is not on for the channel, was turned off, or there is no such channel: the plugin cannot tell which. `invalid` for the text, `too-many` for the limits of section 4.3 and when the database refuses; then nothing is left of the message, nor of a name that would have come with it. For `delete-post` a message that is not its own is as one that is not there |
| When it is asked | With each call, by the world, so what the owner takes away holds from then on |

**A client without the feature** is sent no plugins, activities or tracks of theirs, and no datagram of such a track. Messages of a plugin it is sent as everybody is, live and in the history: it does not know `plugin_id` and shows them as those of somebody who is no member, with the name of the plugin and
without a picture. It offers to report one, which the server refuses. (With the author 0, as was planned here, the clients up to 2.0.0-beta.6 would have shown "Former member" in its place.)

### 6.1 Administering in the engine of the client

**Built.** What changes a plugin is a request; four things need more than one:

| | |
|---|---|
| `SessionHandle::list_plugins` | The list in a language. The server tells nobody when somebody changes something, so whoever shows it asks again every 10 seconds (`PLUGIN_LIST_INTERVAL`), after its own changes, and when a plugin starts or stops, which the state says; it keeps at most one more list waiting, for the call does not join those who wait. One list is asked for at a time, and one that was on its way while this session changed something is asked for again, so a list from before a change never comes after its answer. Each has a larger number than the one before. What somebody else changed is seen with the next list |
| `SessionHandle::read_plugin` | Reads a file with the check of the server, on a thread that may wait, one file at a time in the program and within 60 seconds. Then it says the name in the language, the version, the publisher, what it asks for with what is approved of it, which version the party has, and whether this is an update: a package of which nothing was ever approved counts as new. The file is not kept in memory |
| `SessionHandle::add_plugin` | Sends that file, says how much of it went, and approves exactly what was read. The file is hashed again while it goes: if it is another one by then, nothing is installed. Right after the announcement it asks for the list: when the party has something else of the plugin than when the file was read (the version, the hash or what is approved), nothing is sent and the caller hears it (`PartyChanged`), for what the person was asked does not hold any more. But when that is this very package, read by the server, and everything is approved or nothing open but what the person was shown as new, it is approved without being sent again: so it ends after an answer that was lost. Another package announced after that takes the place of this one, so none arrives in between: the server does not know its token any more, and the caller hears that another is on its way (`AnotherOnItsWay`). What another window approves, turns off or removes while the file is sent is not looked at again. If the party has another package when the approval comes, nothing is approved and the caller hears it. Another package on its way is waited for up to two seconds, for it may be one that was stopped just now. **Dropping the call stops it.** What the server had whole by then may be installed without its approval, and from the approval on (`AddStep::Approving`) it may be approved as well; the list says. The same is true when the connection breaks. When the server did not answer in time or reset the stream (`Failed`), the plugin may be there without its approval |
| What was refused | `RequestError::RefusedSetting` with the setting and `RequestError::RefusedPackage`, each with the value of the server |

This call turns no new plugin on. The window does that right after it, with `EnablePlugin` (decided; built, section 10.1): whoever adds a plugin was shown what it asks for, and said yes. An update stays as it was, on or off.

## 7. The parts in the client

**Built** in the protocol, the server and the engine of the client, up to the bytes of the code; what compiles and runs them is section 5.6. Of all of it the window draws the icon, beside the messages of a plugin.

1. `Ready` or `PluginChanged` names the SHA-512 and the size of the face, the assets and the code.
2. The **face** is fetched as soon as the client sees the plugin, for the line under a channel, the commands and the messages need its icon and texts. Assets and code are fetched
   when the user opens a page.
3. For each, the engine looks into the cache of this party. What is there is checked against its hash and used. Otherwise it comes over a file stream (`0x03`, whose header names a part in place of an
   attachment), is checked against the hash, unpacked within the limits, and kept.

**The server** keeps the parts of what is installed as files beside the package (section 8). Every member may have them, whatever channels the plugin is on in, and nobody those of a version that was replaced or of a plugin that is not there: `NOT_FOUND`. A server without plugins says `UNSUPPORTED`, and one that still reads its packages `FAILED_PRECONDITION`.
A part goes as an attachment does: the same streams, four of a connection for all files, the same time for somebody who does not read, and behind voice, the chat, video and pages. One whose file was opened is sent to its end, whatever becomes of the plugin meanwhile.

**How the engine goes about it, as built:**

| | |
|---|---|
| When | One part of a session at a time, on a file stream that no upload, download or picture of the chat needs. What somebody asked for goes before the faces. A part that nobody wants any more ends before the next begins: the fetch at once, and what is done on the disk or to unpack it before its next step. In all sessions of an engine together two are read, unpacked or written at a time (`PART_WORK_AT_ONCE`). A server that offers no plugins is asked for nothing |
| The face | Is in the state (`Plugins::faces`) with the icon and, in the language of the user, the name, the commands, the line of an activity and what a plugin answers. A text is in the language asked for (`pt-BR`), or its first part (`pt`), or English: the first in which the message says something, for one may have attributes alone. A line has 128 characters at most and an answer 1,000; what a text may cost is in section 3. A session looks for 128 faces on the disk at once and then for one a minute (`FACE_READS`), and fetches 64 at once and then one in ten minutes (`FACE_FETCHES`): a server that changes its plugins all the time wears out no disk and pushes no other party's pictures out. Until then a plugin has the face it had. A face the session had before costs none of this: the last of each plugin is kept when it goes or is replaced, 32 of them with 32 MiB together (`MAX_KEPT_FACES`, `KEPT_FACE_BYTES`; the one that went longest ago makes room), and is there with the word that the plugin runs. So a server that starts again and again has all its faces back at once. They go when the session ends or the member leaves |
| Assets, code | `plugin_assets` and `plugin_code` of the session. All who ask at the same time wait for one fetch and get the same memory, with the bytes that came so far. It ends when the last of them is gone. Of four plugins at most assets are in use in a session, and of four code (`MAX_PARTS_IN_USE`, as many as pages); of eight in all sessions of the engine (`MAX_PARTS_IN_USE_OF_ALL`). One is in use until the last who has a piece of it lets go, also when it was replaced meanwhile or its session is over. The part that replaces another has the place of that one: two versions share it (`PART_VERSIONS_IN_A_PLACE`), and one more needs a place of its own. What that comes to is in section 5.6 |
| The time | 60 seconds, and one more for each 16 KiB: 18 minutes for the largest. A server that sends nothing for 60 seconds is not waited for any longer |
| A lost connection | The part is fetched from the start on the next one. Whoever waits goes on waiting |
| One that did not come | Is tried again after 5 seconds, then after twice as long each time, 10 minutes at most. One with another length or hash than was named: after 10 minutes. One that breaks a rule of a package, is the face of another plugin, or is named longer than such a part may be: not again, and neither is one that the reader fails on. The session remembers the 256 that failed last (`MAX_FAILED_PARTS`), whether or not the server still names them, and through every reconnect. Whoever asks meanwhile gets the reason at once. A plugin whose face is wrong runs all the same, without one. The face it had before stays while the new one is still tried again, and goes when that is never to be |
| An update, or a plugin that goes | Whoever waits for a part that is not named any more is told that it was replaced, and the fetch ends. The old face stays until the new one is there, and for as long as a plugin that does not run at the moment has an activity |
| The session ends | The faces and what was held in memory go. A caller who still holds assets keeps them until they let go |

The cache is the one for pictures ([08](08-client-design.md) section 2): files sealed with the cache key of the party, removed when the party refuses the member, inside the one size the user has
set for it, and gone with "Clear". **The parts of plugins have half of that size at most** (`DISK_CACHE_PLUGIN_SHARE`): a part that does not fit removes older parts first, so plugins never push out the last pictures, and at the smallest size of 64 MiB the largest plugin fits. Nothing is reserved for them: pictures may have it all, and then the file that was used longest ago goes, of either kind.
The name of such a file ends in `.plugin`. Whoever can read the disk learns from it that a party has plugins, and how long their parts are; not which. Without a folder, with a full disk, or with a server that gives no cache key, an engine holds up to 32 MiB of parts in memory (`PART_MEMORY_BYTES`), each for its session alone. The same plugin of two parties is kept twice; in return no party can find out from another one's files what a user has. The compiled form is kept in memory only.

The icon in the chat asks for nothing: the face is there or on its way for every plugin that runs. The window makes one picture of it when the first message of the plugin is shown, which all its messages share, and lets go of it with the face. An icon has 256 by 256 pixels, which the engine checks before it is in the state, so what is decoded is bounded, too.

The Storage page of the settings counts the two kinds apart (`CacheUsage`): what pictures take and how many there are, and what the parts of plugins take. It goes by the names of the files, so it is right before any party gave its key.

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

Who may delete what a plugin wrote is in section 6. All rows are built, but for `voice-listen` and `chat-read`, which are not there yet. The rights are asked when somebody starts, ends or gives a command, and not later: who loses `UseActivities` starts nothing more, and what they started goes on. **An open page is asked all the time:** who loses one of the rights it needs loses the page at once. Who loses `ViewChannel` loses the activity with the channel, and can no longer end what they started. Starting and ending are not in the audit log. The rules of starting and ending are written once, in `parties_perm::activities`: the server enforces them, and the window asks the same functions before it offers anything.
A plugin may start an activity for a member who did not ask for it. It has that member's rights and counts as theirs, and they can end it. An update to a version that allows fewer in each channel (`per-channel`) ends nothing: only new starts are refused.
A plugin whose manifest asks for `voice-play` is one that plays sound in this table, whether or not it plays at the moment. In a text channel it cannot, and starting it there needs nothing more. A plugin that asks with `allowed` gets the answer of `parties-perm`: `manage-activity` is `ManageChannels`, or `MuteMembers` if the plugin may play sound, `write` is `SendMessages`, and `play-sound` is `UseAuxAudio` and not being muted by a moderator, each together with `ViewChannel`. A local session (`partiesctl --local`, [07](07-server-management.md) section 7.1) stands where the owner stands here too.
All keys of `[plugins]` but `hosted_pages` are built; a server that finds that one does not start until there is something it bounds. A value out of its range, or an entry that is there twice, is refused at the start in words, also with `enabled = false`:

```toml
[plugins]
enabled = true            # false: nothing of this chapter exists on this server
memory_mb = 1024          # of all plugins together, like the next five; 64 to 1048576
disk_mb = 4096            # 1 to 16777216
open_files = 512          # 8 to 32768
in_mbit = 128             # 1 to 100000
out_mbit = 32             # 1 to 100000
processor_percent = 0     # of one core, to 25600; 0: as section 4.3 says
hosted_pages = 16         # section 13; not built
allow_addresses = []      # private addresses a plugin may reach, such as "192.0.2.10:8080", over TCP and UDP alike; 64 at most
listen_ports = []         # ports a plugin may listen on; 64 at most
```

On a server that was set up before this version nobody but administrators has `UseActivities`; the page "Plugins" says so and offers to give it to everybody (section 10.1). Without the window the owner gives it with `sudo partiesctl --local --identity admin.key role update '@everyone' --grant UseActivities` (the quotation marks are for PowerShell, which drops the word without them). In the window it is "Use activities", the second of the general permissions in the editor of roles and in the overrides of rooms and channels. The notice on the page "Plugins" is about roles alone: it goes once a role has the permission, and an override that allows it in one channel leaves it there. So it says that no role has it, and that only administrators can use activities unless a channel allows it.

With `enabled = false` a server does not offer the feature, answers every request of the area with `UNSUPPORTED`, and reads nothing below `plugins/`. What is there and in the database stays for the day it is turned on again.

A new version that asks for more than the owner approved stays off until they approve it, and what it no longer asks for is no longer approved. One that hears or reads where the version before did not is on for no channel until the owner says for which. Installing, approving, settings (never a secret), turning on and off and
removing are in the audit log.

**A plugin works only in the channels it is on for.** Every function that takes a channel is held to them, `in-voice` included, and a command names the room of its member only if the plugin is on there. `members` answers for whoever is a member of the party: the numbers come
from the plugin itself, which keeps them for a balance, say. But what it learns in one of them it can tell in another: that is what
its owner trusts it with, and why hearing and reading are turned on for each channel by the owner and nobody else.

**Where it is kept.**

| | |
|---|---|
| `<data_dir>/plugins/<id>/parts/` | The parts for the clients, each under its hash. They are made of the package when it is installed and at every start, where one that is missing or different is written again; one that both versions have is the same file. What the installed version does not have goes. Where they cannot be written at a start, the plugin runs without them and a client gets `INTERNAL`: the server tries again six times within a second, after a minute, and then after twice as long each time, an hour at most, until they are there or the package is not installed any more, and the log of the plugin tells the owner both. A part that is longer than the room the disk says it has is not begun. One that is lost while the server runs is written again at the next start or update. An installation that cannot write them is refused, and nothing of it stays. Nobody misses them in a backup |
| `<data_dir>/plugins/<id>/package.pplug` and `files/` | The package and the folder of the plugin, owner-only like the rest of the directory. After an update the package before lies beside the new one as `package.old`, until the next start or the next update. The database says by its hash which of them is installed. So a server that was stopped in between, or a computer that lost its power before the database was on the disk, puts it right at the next start |
| The start | The server listens first and then reads and checks its packages, one at a time and away from the world. Until that is done every plugin is listed as being checked, and every other request about plugins is `FAILED_PRECONDITION`. A package that is not there, or is not the one the database means, turns the plugin off, with an entry in the audit log. One that cannot be read (the disk fails, another program holds it, this version of the server refuses it) is listed so, the log of the server says why, and nothing about the plugin is changed: the next start tries again. Nothing in this folder keeps a server from starting |
| The database | Id, version and hash of the package, whether it is on, what was approved and whether anything was ever approved in whole, channels, settings and secrets; the names plugins wrote under, which stay when a plugin goes; the activities that run, each with its channel and who started it. A secret is there as readable as the key of the server is, and never in the log, the audit log or an answer. One that is replaced or removed is as a rule gone from the file once the server has stopped, and from later backups (`secure_delete` of SQLite). **That is no promise:** SQLite may leave a copy where it does not overwrite it, and until its log is written back the file of a running server still has it ([06](06-server-design.md) section 7). A backup made before keeps it, and what a disk or its file system keeps of older bytes is not ours to say. When a copy of the database got out, the secret is changed at its provider |
| A backup | The database alone, as today. After a restore a plugin whose package is missing is listed as "Install it again" and is off; the server starts all the same, and the audit log says that it turned the plugin off. **The balances of poker are in its folder and so are not in a backup;** the full export has `plugins/` too |
| `RemovePlugin` | Everything goes: package, settings, secrets, activities and the folder. The question before it says so and offers to keep the folder; a later install of the id finds it. Files that cannot be deleted within a second, because another program has them open, are at the next change of a plugin or the next start, and until then the id is not installed again |

**Updates.** A plugin is updated by installing a newer file of the same id; an older one is taken too. The folder, the channels and the settings stay, except settings the new manifest does not have or whose value it does not allow. The two first plugins come with the server: they are listed as "Available", are not installed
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

### The SDK

`plugins/sdk`, the crate `parties-plugin`, is what plugins are written with in Rust; its [README](../../plugins/sdk/README.md) leads from nothing to a plugin that runs. Plugins can be written in any language that makes components; Rust is what we write, try and document. **Built**, without `audio` and `voice`.

| | |
|---|---|
| Messages | A plugin names one type for each direction (`Talk`). They are written with postcard, and carry no version: both parts come from one package. Bytes that are no such message are an error, whoever sent them: 64 deep at most, 65,536 things in all its lists together, and no memory is set aside for a length that is only claimed. What is longer than section 4.3 allows is refused where it is sent |
| The server part | A type with `start` and `hear`, which gets one event after the other, and a `Party` to ask and to act with. The SDK keeps the list of activities and views, and up to 4,096 alarms; between two events comes one alarm, and before an alarm that is due already the part stands still for a millisecond, in which the server hands over the next event. So neither holds up the other: an alarm that is always due takes the share of the processor and no event. The first event, `configured`, comes before any alarm. What the plugin shows or answers is cut to its length before the server sees it. An error of a handler goes into the log, and the next event comes. A panic ends the run, as any trap does |
| Files | `save` and `load` of a value, whose name is one of a file on every system and no path: with a checksum, written beside the old one, put on the disk and renamed. What could not be read back is not kept. 16 MiB at most |
| The client part | A type with `open`, `update` and `page`, which makes the whole page anew of builders. The SDK makes the flat list of it and gives each node its key: the one it was given, or one of its place and kind, so that what is of another kind does not push it along. A key that is there twice gets a number, a long one goes by its hash |
| What is done on a page | A button carries a value of the plugin's own type. What is pressed means what its key meant on the page of 200 ms ago, however many came since, and nothing when it was not there. Not covered: an action that waited in the client for longer, and two buttons that change places, because it goes by the key and not by the place. So what costs something says what it was pressed for, such as the hand, the turn and the amount, and the server part compares. A list whose things are moved says which thing came before which, and finds a neighbour that came or went within that time |
| Limits of a page | What may come from a stranger is mended: a number outside its range is brought to the nearer end, a text that is too long is cut, a message keeps its first eight arguments, a link that is none becomes its label, a given picture of a name there cannot be an empty place, and a time that ends before it begins is over. What the author alone writes is not, or nobody would see the fault: a page is not shown, and its test fails in words, with more than 2,000 nodes, 32 deep, a scene in a scene, 256 KiB of texts, 2,000 members or 64 given pictures, with a name of a message or an argument that has more than 64 characters or one that is not seen, and with a symbol or a packed picture of a name there cannot be |
| Sending from a page | What the client does not take waits, 64 messages at most, in order, and goes when `room` says so and every 100 ms. A plugin that says more learns it at once |
| Tests | `parties_plugin::testing` runs both parts as plain Rust, with any number of pages, and the clock in the hand of the test. Pages are checked by the rules of `parties-plugin-api`, and what the plugin asks of the party by those of `parties-proto`, which the server uses as well. Not seen that way: how a page looks, the sandbox with its memory, time and rates, the manifest with the capabilities, the defaults of the settings and the kinds of channel, and whether the messages, pictures and symbols the plugin names are there. Nobody checks the last three for a plugin |

**`apps/parties-pack`** makes the package. `parties-pack build <plugin> <file.pplug>` compiles both parts, makes a component of the client part, and packs them with the folder `package/` of the plugin; `parties-pack <folder> <file.pplug> --server <file> --client <file>` takes parts that are compiled. Without a `LICENSES.txt` of the plugin's own it makes one of what is linked into the parts, as `parties-release` does for our programs, with the licences of Rust's standard library and of wasi-libc. Left out is the author's own: the crates of the parts, and those in the folder or the workspace of the plugin that name no other authors and no other licence. What is in doubt is listed, as a crate is that names no authors and has the text of a licence, and the program says what it took for the author's own.

With a `Cargo.lock` it builds with `--locked`. The same source gives the same bytes in any folder, and with or without the component `rust-src`; between Windows and other systems the paths in the code differ. Every folder the code could name has a name in its place: the plugin, Parties, the folders of cargo and of the build, each crate that lies elsewhere, and the sources of the standard library. A part whose code still has the home folder in it, or a path with a folder that is called like it, is not packed, and the program says where: everybody who has the plugin could read who made it.

**One crate may be both parts.** What `wit-bindgen` generates into a library says of everything made with that library what it imports, and then a client part would import `events`. So `plugins/sdk/build.rs` generates the bindings itself and leaves that out; what a part imports is said where the plugin exports it.

**`plugins/bell`** is the smallest whole plugin: a count in a file, an alarm, a clock that runs out, a symbol that swings in a scene. A test of `parties-plugin-host` builds it with `parties-pack`, opens it for two members, lets both ring, starts it again and finds the count (`tests/plugins/bell.rs`). Its client part has about 125 KB, and that of a page with one text about 118 KB, of the 4 MiB there may be.

## 10. In the window

Drawn on 2026-12-30 and accepted by the owner: `design/plugins.mazok`, with [the spec](../design/specs/plugins.md). Built of it are the signs of a plugin in the chat (section 6),
the card "Pictures and plugins" of the settings (section 7), the page "Plugins" (section 10.1), the lines and the menu "Activities" (section 10.2), and the first half of what draws a page (section 5.7); nothing opens one yet. The manifest (section 3) has what it needs. Of the pages of poker and music each thing was held against the types of section 5.2 on 2026-12-31; what they do not say as drawn, and what a page says instead, is in the spec under
"What the types do not say". What the drawing holds:

| Place | What is there |
|---|---|
| Under a voice channel in the list | One line per activity: its icon and its status ("Track name, artist", "Poker, 4 at the table") |
| The voice room | A button "Activities" with what can be started here. An activity is one of the things on the canvas, beside the streams: it can be large, beside streams in a column of its own, in its own window, on the whole screen. One page at a time is on the canvas |
| The frame of a page | Icon and name of the plugin, who started it, the volume if it plays, "Close"; "End for everybody" for those who may |
| Settings of the party, "Plugins" | Installed and available, on and off, channels, settings, what it may do, what it uses, why it stopped |
| Phones | The page takes the whole tab, in the frame |

What a person does on a page is a `Command` of the core like everything else (`PluginInput`: view, key, what), so tests and the MCP interface can play a hand of poker.

### 10.1 The page "Plugins"

**Built** for the desktop, but for "Comes with the server": there is no heading for it. One text speaks of what is still to come and stands as in the spec, for all of the page goes out in one release: "Members open them from a voice channel" under the title of the page (`party-page-plugins-summary`), for the window opens no activity yet.

| | |
|---|---|
| For whom | Members with `ManageServer`, on a server that offers plugins. The page closes, with its dialog, when either goes |
| When the list is asked for | When the page comes into view, 10 seconds after the last one came or failed (`PLUGIN_LIST_INTERVAL`), after every answer to a change, and when a plugin starts, stops or goes. One at a time for each session, whoever leaves and opens the page meanwhile, and one more when any of that came while it was on its way. Not while another page is on show, the window is hidden or minimised, or the connection is away. One from before an answer is thrown away and asked for again. No two lists have the same number, and one says nothing in the page of another party |
| Which plugin is on show | The first, until somebody chooses another. It stays when others come before it. When it goes, the next one is on show, or else the one before it |
| What is under way | One thing for each plugin, from the press until the list after the answer; a second press asks for nothing. It is held by session and apart from the page: while the page is left or another party is in front it goes on, and coming back shows it. A refusal ends it and is said in a notice wherever the person is. With the session it ends without a word. For each session at most `MAX_PLUGINS` changes and as many wishes about channels are held |
| Settings | Every kind of the manifest has its control; one of a kind this version does not know is not shown. What is changed waits in a draft until "Save changes", which sends in one `ConfigurePlugin` what is another value than the party has and nothing else; an empty field sends no value, which is no change where nobody gave one, and for a secret that was there it changes nothing. One save for each plugin at a time. What can be told without asking is told with the check of the server (`SettingKind::read`, `plugins::fits_a_request`). The server takes all of a save or none; what it refuses is said at the field the answer names, and in a notice when that field holds something else by then or no change any more |
| What is typed and not saved | Belongs to one plugin of one session. Another plugin, another party, the end of the session and the loss of `ManageServer` drop it. Leaving the page does not, as with a changed role: the plugin it is of is then on show again when the page is opened. A connection that is lost and comes back leaves it, and after a save whose answer was lost the next list says what the party has of it: what did not arrive is still a change, and can be saved again. A draft keeps the kind and the bounds of its setting and what the party had for it, and is compared after every turn of the open page with what the party has now, without the roles that are gone (`SettingsDraft::meet`). So it does not matter whether a list came, a role was deleted, the page was left or the plugin was read anew meanwhile: what the party has as well goes, and so do settings that are gone and those that are of another kind now. What was not right is judged by the bounds there are now; what the party refused stays refused while they are the same. While a plugin is read the bar counts what would be sent |
| A secret | One that is there is replaced in a field that opens for it, and closes when it is left empty. It is in its field and in the draft while it is typed, in the request, and nowhere after the save, "Reset" or a drop: both are wiped then. `Debug` of the state and of the request, the log and the tools of MCP have only that there is one. Undo brings none back, and it cannot be copied. Not wiped are copies the toolkit and the network made on the way. The window cannot tell a secret it already has from a new one: each that is typed is sent |
| Approving | Names the version, the capabilities and the hash that stand on the page. If the party has another package by then, it refuses: the person is told and sees the new one |
| Adding from a file, and updating | For the owner, while the server does not read its plugins itself (`CHECKING`) and nothing else of this party is on its way. Choose, read, ask, send. What is sent is the file the dialog showed, known by its hash, and only if the party still has of this plugin what the dialog said, at the first answer and at "Try again" alike (section 6.1): else nothing is sent, the file is read again, and another question comes, which also decides whether the plugin is turned on. When the party has this very file by then and nothing is open but what was answered, it is neither sent nor asked about once more, and goes on as if it had been sent. The client then turns on a new one; an update stays on or off as it was. Either is chosen in the list when the list has it, unless the user chose another by then, or has typed something into the settings of the one on show: choosing another would drop that, so it only stands in the list then, and is not chosen later either |
| What of it is under way | One file for each session, held like the changes: it goes on when the page or the settings are closed or another party is in front, and ends with the session without a word. "Stop" ends the reading and the sending, and not what comes after: from there on the party may have all of it. Every attempt has a number of its own that never comes again. A press and an answer say which one they are for, so what comes late reaches nothing else. When the user is no longer the owner it ends without a word, but for what is sent already, which goes on until the server answers |
| The dialogs of it | Only while the page of that party is open and no other dialog is. One that was read meanwhile waits for the page. One that was on show and left with the page counts as cancelled. What did not work while the page is not open is a notice (`failed-add-plugin`), and so is, once, that a question has to be answered once more |
| Channels | Each switch is sent at once with all others as they stand. While one set is on its way the newest waits and goes after the answer. A channel the client does not have any more is not named, for one unknown to the server would refuse all. What waits goes with its plugin. Nothing can be chosen while the server has no package that it could read, for it refuses every channel then |
| "Leave the rest off" | Turns off one after the other each plugin the server turned off itself, and stops at the first that is refused |
| "Allow everybody" | A save of the role of everybody with `UseActivities` besides, for who may edit roles and has that permission. Others read the sentence without the button. A role that lies open in the editor of roles does not take it back: a save sends the role as it is by then with what the person changed on it, each permission by itself ([08](08-client-design.md)) |
| What a manager who is no owner does | Turns on and off and chooses channels. A channel more for a plugin that hears or reads is refused by the server, and the refusal is said |
| What a server may say | Every text goes through `plugins::readable` and is cut to its place. A capability the client does not know, or one that lacks its place or its commands, is said to be unknown, and then nothing can be approved. Neither can a plugin without a name that anybody can see: it counts as not read, and the page does not say what it may do. The name in the title of a dialog takes three lines at most, and the whole name is in the text all the same. How many lines a text makes hangs on the fonts of the system and is not reckoned: when a dialog has no room for all of it, everything over its buttons scrolls, and they stay |

The core has it in `live::view::PluginsView` and `live::route::plugins`, what the page says in `live::project::plugins`, the window in `components::party_plugins` and `components::prompts::plugin`; what is added from a file is in the module `adding` of each, and in `live::driver::adding`. The bounds are those of the list (`parties_proto::limits`), one file for each session, and `MAX_PLUGIN_FILE_DIALOGS` dialogs of the system at once. Only the desktop asks for a file: on phones the request is answered with none.

### 10.2 The lines and the menu "Activities"

**Built** for the desktop, but for everything that opens a page: a press on a line does nothing, a row of what runs has no "Open", and no line has a speaker, for nothing plays yet.

| What | How |
|---|---|
| The line | One for each activity, first under its voice channel, also where the user is not. It has the icon of the plugin or a symbol, and what the activity says of itself, or its name while it says nothing. Both are words of the plugin: cut to one line, without control characters. The keyboard stops there only for who may end it, for then the line has a menu |
| The button | In the head of the voice channel the user is in, while a plugin that runs is on there and has an activity for voice channels, or something runs there. Not with plugins turned off by the host |
| The menu | What runs, with who started it and its status, then what can be started, each by name. Six rows show, and the rest scrolls. A plugin whose face is not here yet is not in it: only the face says what it has |
| Starting | For the channel whose menu it was, whatever is in front when the answer comes. The row says "Starting" until the activity is there, the party refused or the connection is lost, and takes no second press meanwhile. Why it did not start is said from the code of the answer and never in its words; where the menu is not open any more, a notice says it. The row says it no longer than it is so: it goes with the menu, when the activity turns out to have begun, and when the user may not start it or it is not there any more. "There is no room for it now." goes as well when an activity of the party ends, and "Too fast" when the time the party named is over, after six seconds at the earliest. The party tells of the activity before it answers, and the turn of the answer reads what it told, so no turn offers a second start in between. The row says nothing of a start that another was before: the row of that one is there, and when it is over already, "Start" is. Where a plugin may run several times in a channel, a start of the same user on another device that comes first ends "Starting" here too, and a refusal that follows is said nowhere |
| Who may not | The row says why in place of the button: no right here, may join and not start (the right to play sound is missing), muted by a moderator, or four of their own run already |
| "End for everybody" | For who started it and who may by section 8. What may play sound ends at once, and so does one where nobody else is in the channel. Else it asks, with the number of people, which is always that of now: when the others leave while it is open, it stays and says that one person is there, or nobody. The question is about that one activity: it goes when that is over or the right is |
| Ended by somebody else | A notice names who did it, for who is in the channel and for who started it. An end without a member behind it is not told: the line goes |

While a plugin stands still between two runs the client does not know whether it may play sound, so somebody who has `MuteMembers` and not `ManageChannels` is offered no end until it runs again.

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

**The rules are built:** `plugins/poker/rules` (`poker-rules`), one hand as a value, without dependencies but for `serde`, which is optional. It is told who does what and answers with what happened, in order. What is sent comes from one function, `Hand::seen_by`, which leaves out what its viewer may not know; the values that hold secrets are of other types, and those cannot be written or read by `serde`, so none of them gets into a message or a file. The deck is shuffled with bytes it is given. A hand that is given up leaves everybody the chips they came with.

Where tables differ it holds: short all-ins that together make a full raise open the betting again for who faces that much (the rule "Re-Opening the Bet" of the Tournament Directors Association); who is still in at the end shows, and not before the last card is on the table, also when all are all in; a bet nobody called goes back and is not won; odd chips go one each to the first winners from the left of the dealer. Several hands, seats, time and blinds that grow are of the server part.

**The server part is built:** `plugins/poker` (package `poker`), tried with the test party of the SDK and, in its review, in the sandbox of `parties-plugin-host`, where two played a hand and it was stopped in the next one. Not yet on a server. Its page shows the line and who sits with how much, and has no buttons: a package whose activity opens a page needs one, and the real one comes next.

| | As built |
|---|---|
| Messages | The server part sends one thing, the whole state for the member of one page, with what happened in the hand since the last one; who opens a page in the middle gets the state alone. Steps of a hand are told at once, anything else (who sits down, comes, goes) once a second. Every time is a moment of the party, and the same one in every state until something changes it |
| Presses | Each names the hand and the turn it was pressed for, and how many chips the page said one gets. What was pressed for another turn, or brings chips or a seat and was pressed for another hand or number of chips, does nothing and is answered with the state. To leave counts always. 20 presses in 10 s are heard of one member, at all tables together; the rest is not answered |
| Hands | The first 5 s after two can play. The end is shown for 5 s, 1.5 s more for each pot after the first and 1 s for each time cards came on the table in the last step; then the next begins |
| Away | No page open, or two turns missed in a row: no new hand, no blinds, and after five minutes the seat is free. What they have is kept for the session. A page that is opened and any press bring them back. The turns they missed are forgotten only when they act in one, so whoever just says that they are here is away again after one more |
| Lost everything | One buys in again for the stack of the settings. Who has no chips keeps the seat for five minutes in which others can play, and then watches; the state says how long that is, and it stands still while nobody can play. **While all nine seats are taken it runs then too,** or nobody new could ever come; as soon as one is free it stands still again. Nobody with chips loses a seat by it. Without a second buy-in nobody sits down with nothing while others play, nor on the last free seat |
| The end of a game | Without a second buy-in the game is over when only one of those **who sit** has chips. Somebody who left with chips does not count, for they may never come back and the table would stand still. Somebody new may sit down and play on, or somebody who sits presses "Play again". That begins a new game for the whole session: what everybody has, at the table or kept, is put aside and counts in the balance; whoever sits buys in, and whoever comes back later does so then, for it is their first buy-in of this game. Whoever has played no hand with their chips keeps them, if they are just one stack of the present setting. The blinds begin anew |
| Blinds | The big one is twice the small one, and the stack is about 200, 100, 50 or 20 big ones: they are whole chips, so for a small stack it is less exact (of 300 chips 1/100 is 1/150). They grow after 10, 15, 20 or 30 minutes in which hands were played, one step a hand, in 16 steps from 1 to 256 times the first. Between two hands the state has those of the next |
| People | 256 of a session are counted. Who comes after them watches |
| File | `session-<activity>` after every hand and every change of seats. It has the chips from before the hand that runs and nothing of that hand, so a server that stops gives every bet back. One that cannot be read or does not add up is replaced by a new session, and the log says so. It goes with its activity; files of activities that are no more go a minute after the start |

A hand of nine with a turn for everybody on every street and 20 who watch takes 1,073 messages of 702 bytes at most, 328 KB together and 11 KB for each page. The longest state the tests could make has 8.4 KB of the 64 KB a message may have: 256 people with the largest numbers, and nine all in with different stacks.

## 12. Music from SoundCloud

| | |
|---|---|
| The page | What plays, with cover, artist, a link to it on SoundCloud and how far it is; the queue, in which one can move and remove; search; a field for a link to a track or a playlist |
| The line under the channel | The track |
| Commands | `/play <link or words>`, `/skip`, `/queue`. `/play` starts the music in the room the member is in; the answer is seen by them alone |
| Rights | A setting names the roles that manage the queue; without one, everybody who may bring sound into the room. Whoever has one of these roles skips a track at once, and so does whoever added it; everybody else by a vote of half the room, and without the setting that is everybody |
| Sound | HTTPS to the API of SoundCloud, then the stream (AAC); it is decoded in the sandbox, not in the server |
| An empty room | Pauses after a minute, ends after ten |

**SoundCloud's rules, read on 2026-12-29** ([terms](https://developers.soundcloud.com/docs/api/terms-of-use), [guide](https://developers.soundcloud.com/docs/api/guide)):

- Every use needs an application registered with SoundCloud and its id and secret. So **each server brings its own**, as two settings. They are not `required`: that would keep the plugin off, and nobody could open the page that says what is missing. The way SoundCloud recommends for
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
| Android | Like the desktop. Google's rule against downloaded code excepts "code that runs in a virtual machine or an interpreter" with indirect access to the system. A component runs in a virtual machine, wasmtime, and reaches nothing but our interface; that it is compiled on the device changes nothing about that. This is our reading, and nobody at Google was asked |
| iPhone | Apple's rule 2.5.2 forbids downloading code that changes what an app does. Rule 4.7 allows "plug-ins" that are not in the app, and asks for a list of all of them with links, filters, reports and limits by age, which a program with thousands of private servers cannot give |

So on the iPhone **no code of a plugin is downloaded**: the server runs the client part for it and sends the finished pages over the plugin stream. Decision 1 makes that possible: a page is data. The
person sees and does the same. It costs the server one more instance for each open page, with the limits a page has everywhere (section 5.2): 16 at a time and so 512 MiB at the worst, beside `memory_mb`. The next person is told that no place is free. A page is sent as what differs from the one before,
in as many frames of 64 KiB as it needs and 2 MiB at most. It does not count as waiting messages; while one is being sent, only the newest page waits. What the person does goes up
on the same stream, 60 actions a second at most, and of a slider or a field only the last value. Face and assets are fetched as on any client: they are pictures and texts. This is our reading of the rules, and Apple has the last word. **Nothing
of it goes into the app while the first version is in review.** Until this step is built, an activity on the iPhone is its line and its sound, and says that its page opens on a computer.
Simulated gambling, too, is a question of Apple's for the age of an app: poker has to be answered for there before that version is sent.

## 14. What was tried

On one Windows PC, on 2026-12-29 ([spike 022](../spikes/022-plugins-on-wasmtime.md)), with wasmtime 48.0.12 and the WIT of this design:

| | As machine code |
|---|---|
| A page of 300 parts, made and handed over | 0.13 ms |
| One second of AAC sound decoded | 1.4 ms |
| One second of MP3 sound decoded | 1.9 ms |

The same day, on the same PC, the tests of `crates/parties-plugin-host` ran `plugins/escape` against the sandbox of the server (`tests/plugins/`). The first version of the sandbox had ways past the quota and past the clock, which its review and these tests found: a file written through its other name was
counted with its old length after a restart, two plugins that wrote at once both got the last room, some names Windows understands in two ways, a file joined to another file held the thread for as long as the copying took, and small components made the host take
gigabytes. The files and the clock were closed, each with a test that failed before. **The components were not:** those that were found are refused, the second review found more of them (instructions that hide branches, elements of tables), and no list of such constructs is claimed to be complete.
The second review also found that folders in each other by the thousand held the thread for seconds, and that one plugin could take all the files a process may have open; both have a bound now. On 2026-12-30 all of these tests ran anew with the plugin as machine code. None of the paths, links and ways of writing the tests try leads out of its folder or past its quota now, also after a restart; that is what they try, not a proof. An endless loop ends in the time a plugin has, a run that is dropped was gone after 24 ms, and a plugin that takes all it can cost the server 46 MiB beside the compiled code, with 32 MiB of memory of its own. A panic put into the server where it answers a plugin ended that plugin alone. A link the plugin makes itself could not be tried there, for Windows refused to make one; a link that was put into its folder was.

An endless loop was ended on time, and a component that asks for more than the client's interface was refused. Two small Rust plugins were built against the WIT, one for each world.
The network, commands, chat and the pace of sound were built on 2026-12-30 and tried on the same PC, with servers on its loopback that a test allows, with names and networks a test makes up, and with a certificate it makes. For nearly every rule it was seen that a test fails when the rule is taken away. Addresses are refused in every form the tests know: private, loopback, link-local, shared, inside an IPv6 address in five ways, as a number in place of a name, as a name that leads there the first time or the second, as the second address of a UDP socket, as the target of a redirect.

**A page in the client** was measured on 2026-12-31 on the same PC ([spike 024](../spikes/024-pages-of-plugins.md)): the test plugin of 82 KB compiles in 85 ms; a page of 2,000 nodes takes 1.3 ms to be made and checked and 0.9 ms to be compared with the one before.

**Drawing a page** was measured the same day on the same PC without a window ([spike 025](../spikes/025-drawing-pages-of-plugins.md)): of 2,000 nodes, a page with 30 changes takes 5.8 ms of the window's thread and one that is all new 41 to 54 ms. Whatever pages came, 30 times a second and one or four at once, they took 21 to 33 % of its time.
Scenes, their presses, things that move, rings and rows that are moved were each tried once with lurq 0.90 and can be built; **texts cannot be read out with it.** The graphics card, phones and other systems were not measured.

**Calls of the host in a row** were measured on 2026-12-31 on the same PC, in a build with optimisation, with a server part put together by hand (`tests/common/straight.wat`) whose one function makes 8,000 of them with 2 MiB each. Before each call looked at the clock, `views.send` took 2.5 s, a message for the chat 2.4 s, the output 5.7 to 6.0 s and a question to a set of headers 2.1 to 2.8 s. Each time that was one slice, past the share of the processor, and an end without patience came 2.0 to 5.8 s after it was asked for; the same in the start, in `run` and behind an event. Now such an end came within 1 ms in all 12 trials, and the 2.5 s of `views.send` are spread over 6.2 to 6.6 s, as a quarter of a core with one second saved up has it.
**The look costs an honest plugin about 65 ns a call:** 100,000 questions for the time of the party, a hundred in a row, took 25 ms in place of 18, and those for the clock of WASI 21 in place of 15 (three rounds with either, each the middle of five). To compare two folders takes 6 µs by itself, and there the difference is lost in the spread.

**Not tried:** Linux and macOS but for the tests of the plugin host on GitHub's machines; phones, and ARM on anything but a Mac; **a connection of a plugin to the internet, and the authorities of the system,** for the tests stay on the machine; IPv6 but for what is refused; many plugins on one line; drawing; sound anybody heard; changing 44.1 kHz to 48 kHz, which comes on top of decoding.

## 15. What can go wrong

| Threat | What stands against it |
|---|---|
| A plugin breaks out of the sandbox of the server | **Then it has all the server has:** its key, the database, the files of its account, and what every member says. Nothing stands behind wasmtime. Before it stand the word of the owner, who alone installs plugins, and the security releases of wasmtime, which are ours to pass on; they are promised for x86-64 with Linux, Windows and macOS, not for ARM. The half of WASI 0.3 gets none (decision 4) |
| A component makes the compiler take more memory than there is, or crash | The server ends, and every voice with it. The sieve of section 4.3 refuses what is known to do that. If one gets through, the note of section 4.4 keeps the plugin off after the next start |
| A plugin that runs ends the server through a fault in wasmtime | Every voice ends with it, and members come back when the server has started again. The limits of section 4.3 do not help there. wasmtime's releases do, and the count of section 4.4 keeps the server from ending again and again |
| A plugin attacks the client | No WASI, memory and time bounded (section 5.2), the same sieve before the compiler as in the server, and loaded only after a press. **But a stranger's file goes through wasmtime's compiler in the process of the client, and what comes out runs there as machine code.** A fault in that compiler is a way to run any code in the client, with all the user may do on that computer; faults that let code out were found this year (CVE-2026-115889 and others). Whoever opens a page of a plugin trusts the owner of that party so far. What helps is that the client keeps up with wasmtime's releases, and the note of section 4.4 |
| A plugin looks around in the network beside the server | Section 4.2 |
| A plugin eats the server | Section 4.3, but for what is named there as counted nowhere |
| A server hands out a harmful plugin | What it can do is draw a page and learn what is done in it (section 5.3, 5.4) |
| A member sends rubbish to a plugin | Bounded in size and rate, and in a queue of its own; the SDK decodes without panics. A plugin with a fault can be made to trap by a member, and is then away for up to five minutes at a time for everybody. The log names the event before the trap and its member |
| A plugin carries sound or messages out | It hears and reads nothing without a capability the owner approved, and `voice-listen` is shown to everybody |

Everything that parses what comes from outside (package, parts, pages, frames) gets a fuzz target.

## 16. Crates

| | |
|---|---|
| `crates/parties-plugin-api` | **Built.** The WIT, the manifest, the package and its parts: reading, checking, limits. No runtime |
| `apps/parties-pack` | **Built.** Compiles and packs a plugin (section 9) |
| `crates/parties-plugin-host` | wasmtime for both sides; features `server` (WASI, sound) and `client`. The only crate that names wasmtime. **Built:** the feature `server` without `voice`, and `audio` without Opus: the server is given samples. What is behind our interfaces is the trait `World`, which `parties-server` implements. The feature `client`: a client part, its pages, their check and what differs between them (section 5.5), which `parties-core` runs in the client (section 5.6) |
| `crates/parties-opus` | Our Opus wrapper, taken out of `parties-audio`, because the plugin host needs it without devices |
| `parties-proto`, `parties-server`, `parties-core`, `parties-ui` | Their share: messages, state and rights; streams and cache; the renderer of pages |
| `plugins/` | A workspace of its own, for `wasm32-wasip2` and, for client parts, `wasm32-unknown-unknown`: `escape/` (**built**: it tries to get out of the sandbox, and the tests of the plugin host tell it how), `sketch/` (**built**: a client part that draws right and wrong pages, as those tests tell it), `poker/rules/` (**built**: the rules of a hand of poker, section 11, which know nothing of plugins), `sdk/` (**built**: `parties-plugin`, section 9), `bell/` (**built**: the smallest plugin that has everything), `poker/` (**built**: the server part, section 11; its page is a plain one), `music/` |

## 17. Order of building

Each step is a pull request or a few, and leaves `main` able to be released.

| Step | Result | Shows |
|---|---|---|
| P1 | API crate (built), plugin host with the limits and our layer before files (built), network and the rest of our interfaces but `voice` (built); a test plugin that tries to get out (built) | Every line of sections 4.2 and 4.3 has a test that fails without it, but for what says "not tried": the internet, the authorities of the system, and other systems than Windows |
| P2 | The plugin host in `parties-server`: more open files are asked for, the note before the first compilation and the count of ends (section 4.4), the unit for Linux without `MemoryDenyWriteExecute` (section 4.4) (built). Protocol, state, permission, installation, settings, `partiesctl plugins` (built). Messages of plugins, and who comes and goes in a room (built). Activities and commands (built). The plugin stream in the protocol and the server (built), and in `parties-core` (built) | Two headless clients and a test plugin talk to each other |
| P3 | Compiler, pages compared, limits (built, section 5.5). In the engine: the parts and their cache (built, section 7), the note (built, section 4.4), and joining the two (built, section 5.6). The entitlement on macOS (section 4.4) | A page from a server, headless |
| P4 | The drawing in Mazok (accepted, section 10), what it needs of the interface (built, without the drawing of it), then the renderer (its first half built, section 5.7), the canvas, the frame, the page "Plugins" (all it asks of the server and the engine is built, section 6.1; of the page everything but "Comes with the server", section 10.1), the mark and the picture of messages of plugins (built), the lines under the voice channels and the menu "Activities" (built but for opening, section 10.2). Section 5.2 leaves to it: to put what messages become through `plugins::readable`, and then to cut it, each and all of a page together; to show the whole address of a link before it is opened; to put what is written into a field through the same function; to divide by no `timed` and no shares of nothing; to read out what `Page::said_after` names once a second at most (section 5.5); and to keep the focus: **when what has it is gone, alone or with what it lay in, it goes to the next behind it that can have it in the parent that is still there, or else to the nearest before it there, or else to the page.** A row that is moved is counted from where the person put it last and not from where the page has it, so that Alt+Up after Alt+Down puts it back; and a drop that changes nothing of that is not sent. That wish ends with the first page that shows it or another order of the list, and after two seconds without one. **Built of it** (section 5.7): the renderer but for scenes, rings, rows that are moved and reading out, so the texts of messages, what is written into a field, the focus, the list of the symbols, and shares and times of nothing. `PluginPage` gives out the page before. **Not built:** the rest of this list, and opening a page from the window at all. And section 4.4: to tell the engine when the user logs off, the computer is shut down or the process gets SIGTERM, or the next start asks about every page that was open | The test plugin in the window |
| P5 | **Poker**, with the SDK as it turns out to be needed. In this order: the rules of a hand (built, section 11), the SDK (built, section 9), the server part (built, section 11), the pages, the package that comes with the server | A round between clients |
| P6 | Sound: `parties-opus`, `audio.play`, the volume; **music from SoundCloud** | A track heard in a room, with a key of the owner's |
| P7 | Android on a device; the iPhone's pages from the server | |
| P8 | `chat-read`, more commands, the guide for others who write plugins | |
| P9 | `voice-listen` and the transcripts of section 19 (D-57) | What two members said in a room, read by day on the page |

What the drawing needs of the interface is in it: three more roles of text, rows that can be moved, texts that are read out when they change, names of nodes, buttons of a symbol alone, the symbol and the button of a
field, where the lines of a text lie, the role of a link, a padding for each side, moments in texts, notices and hints. Not all of the drawing can be said with it (section 10). What of that is to be changed, and what else poker and music turn out to need has to be in before the first plugin is published, for after that every change of a type is a new version.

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
| Speed | Measured in wasmtime on one PC ([spike 023](../spikes/023-tinyasr-in-wasmtime.md)): 8 to 11 % of a core for each who speaks, when a sentence is recognized once it is over. Live words cost 35 to 66 % for one, and with four who speak a thread falls behind. wasmtime's interpreter was too slow |

So the server part recognizes by itself: no voice leaves the server, no key and no paid service are needed. It takes each sentence when it is over, and the line appears some seconds after it was said.
One copy of the model serves all. The quarter of a core that is the default is enough for two who speak without a break, and with more the lines come later.
The model does not fit into `server.wasm`: the plugin fetches it once into its folder, from one address its manifest names, and checks it against a hash it carries.

**The page.** The days of a channel, and for one day the lines in order: time, picture and name of the member, text. The present day grows while people speak. Lines keep the time in UTC, and the page puts them into the days of whoever reads.

**Who may do what.**
- The owner of the party turns it on for a channel (section 8). The channel says so to everybody who sees it, and again to everybody who enters (section 9).
- Reading: whoever may see and enter the channel. Proposed.
- Kept for 90 days, a setting. The owner can delete a day, and members what they said themselves. Proposed.

**What is missing for it so far.**
- `voice.listen` belongs to an activity, and an activity is started by somebody. Transcripts go on for as long as the plugin is on for the channel, also after a restart of the server: `listen` has to take a channel, and an event has to say that a channel was turned on or off. Its page has to open without a running activity.
- The server decodes Opus for every member who speaks. Its cost is not measured.
- A page is not told the time zone of its user, so it cannot say where one of their days ends. A moment in a text does not need that; a list by day does. It can come as a new function of the client part, without a change of any type.

**Still to be tried before it is built:** real talk in Russian with English words in it, with the consent of who speaks; the machine the server runs on; what decoding Opus costs.
