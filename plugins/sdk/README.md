# Writing a plugin for Parties

Parties is a program for talking, writing and sharing screens with friends, on a
server one of them runs. A plugin adds something to it that people do together
in a channel: a game, a player for music, a board.

A plugin has two parts, which are two programs:

- **the server part** runs once, on the server, beside Parties. It knows
  everything and decides everything;
- **the client part** runs in the Parties of everybody who has the page of the
  plugin open. It shows what the server part tells it, and tells it what its user
  does.

Both are compiled to WebAssembly and run in a sandbox. This crate,
`parties-plugin`, is what they are written with in Rust. You describe a state and
a page; the crate does the rest: messages between the parts, their life, what a
client needs to know of a page, and tests that need neither Parties nor
WebAssembly.

> **Where it stands.** A server takes plugins in and runs them, and the client
> lists them. No version of the Parties window opens the page of a plugin yet.
> Until one does, you see your page in your tests, and that your server part runs
> on a server. Sound (`audio`) and listening (`voice`) are not in this
> crate yet.

## What you need

- Rust 1.97 or newer, from <https://rustup.rs>;
- what compiles for the two targets:

  ```sh
  rustup target add wasm32-wasip2 wasm32-unknown-unknown
  ```

- the source of Parties. Neither this crate nor the program that packs plugins
  is published by itself:

  ```sh
  git clone https://github.com/Parties-App/parties
  ```

  Build three programs of it once, one that packs plugins and a server to try
  them on. They come to lie in `parties/target/release`. What a computer needs
  to build them stands in the README of Parties under "Build it":

  ```sh
  cargo build --release --manifest-path parties/Cargo.toml -p parties-pack -p parties-serverd -p partiesctl
  ```

Below, your plugin is in the folder `counter` beside the folder `parties`, and
every command is given in `counter`.

## The first plugin

It counts how often somebody in the room pressed a button. These are all its
files:

```text
counter/
  Cargo.toml
  src/lib.rs          both parts
  package/            what is not compiled
    plugin.toml       what it is called and what it may do
    icon.png          256 by 256
    l10n/en.ftl       every text somebody reads
```

`Cargo.toml`. The lines under `[profile.release]` keep the code small:

```toml
[package]
name = "counter"
version = "0.1.0"
edition = "2024"

[lib]
crate-type = ["cdylib"]

[dependencies]
parties-plugin = { path = "../parties/plugins/sdk" }
serde = { version = "1", features = ["derive"] }

[profile.release]
opt-level = "s"
panic = "abort"
strip = true
```

`src/lib.rs`:

```rust
use parties_plugin::text::message;
use parties_plugin::{client, server};
use serde::{Deserialize, Serialize};

/// What the parts say to each other.
struct Talk;

impl parties_plugin::Talk for Talk {
    type FromPage = Press;
    type FromServer = Count;
}

/// What somebody does on the page.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
enum Press {
    More,
}

#[derive(Serialize, Deserialize)]
struct Count(u64);

/// The server part.
struct Server {
    count: u64,
}

impl server::ServerPart for Server {
    type Talk = Talk;
    type Alarm = ();

    fn start(party: &mut server::Party<Self>) -> parties_plugin::Result<Self> {
        let count = party.load("count")?.unwrap_or_default();
        Ok(Self { count })
    }

    async fn hear(
        &mut self,
        event: server::EventOf<Self>,
        party: &mut server::Party<Self>,
    ) -> parties_plugin::Result {
        match event {
            // A new page knows nothing. Tell it what there is to show.
            server::Event::ViewOpened(view) => party.send(view.id, &Count(self.count))?,
            server::Event::Message(view, Press::More) => {
                self.count += 1;
                party.save("count", &self.count)?;
                party.send_all(view.activity, &Count(self.count))?;
            }
            _ => {}
        }
        Ok(())
    }
}

/// The client part.
struct Page {
    count: u64,
}

impl client::ClientPart for Page {
    type Talk = Talk;
    type Act = Press;

    fn open(_client: &mut client::Client<Self>) -> Self {
        Self { count: 0 }
    }

    fn update(&mut self, event: client::EventOf<Self>, client: &mut client::Client<Self>) {
        match event {
            client::Event::Said(Count(count)) => self.count = count,
            client::Event::Act(press) => {
                // It waits when it cannot go now. Should too many wait, one
                // press less is no harm.
                let _ = client.send(&press);
            }
            _ => {}
        }
    }

    fn page(&self, _context: &client::Context) -> client::Node<Press> {
        use client::build::{button, column, text};

        column()
            .gap(16.0)
            .padding(24.0)
            .with(text(message("pressed").number("count", self.count)))
            .with(button(message("press"), Press::More).primary())
            .into()
    }
}

parties_plugin::plugin! { server: Server, client: Page }

#[cfg(test)]
mod tests {
    use super::*;
    use parties_plugin::testing::{TestParty, TestRoom};

    #[test]
    fn everybody_sees_what_somebody_pressed() {
        let mut room = TestRoom::<Server, Page>::new(TestParty::new());
        let (first, second) = (room.open(1), room.open(2));
        room.at(first, |page| page.press("press"));
        assert!(room.page(second).shows("pressed(count: 1)"));
    }
}
```

`package/plugin.toml`. The name and the summary are messages of `en.ftl`:

```toml
[plugin]
id = "org.example.counter"
version = "0.1.0"
api = "1.0"
name = "plugin-name"
summary = "plugin-summary"
publisher = "You"

[activity]
channels = ["voice", "text"]
opens = "page"
```

`package/l10n/en.ftl`, in [Fluent](https://projectfluent.org). For another
language there is another file beside it, such as `uk.ftl`:

```text
plugin-name = Counter
plugin-summary = Counts together.

pressed = { $count ->
    [1] Pressed once
   *[other] Pressed { $count } times
}
press = Press me
```

`package/icon.png` is a picture of 256 by 256 pixels. Take one of ours to begin
with:

```sh
cp ../parties/plugins/bell/package/icon.png package/icon.png
```

### Try it

```sh
cargo test
```

The test at the end of `lib.rs` opens the page for two members, presses the
button of the one and looks at the page of the other. Nothing of that is
WebAssembly.

`cargo fmt` is for your plugin. With `--all` it takes the source of Parties too,
and on Windows it fails on that.

### Pack it

```sh
../parties/target/release/parties-pack build . counter.pplug
```

That compiles both parts, makes a component of the client part, collects the
licences of everything that is compiled in, and checks all of it as a server
does. It says what it made, or what is wrong:

```text
org.example.counter 0.1.0, … bytes
It asks for: nothing
Yours, and so not in LICENSES.txt: counter 0.1.0
A client fetches: face …, assets 0, code … bytes
```

Keep the `Cargo.lock` that cargo wrote beside `Cargo.toml`. What is in it is what
gets compiled. When the two do not fit each other any more, as after a new
dependency, nothing is packed: run `cargo update --workspace` and try again.

### Run it

On a server of your own, which keeps everything in the folder `server`. With
this file there, `server/server.toml`, nobody reaches it from another computer:

```toml
[listen]
addresses = ["127.0.0.1"]
```

Start it, and leave it running:

```sh
../parties/target/release/parties-server --data-dir server
```

In another terminal, in `counter` again, put the plugin on it. `approve` asks
whether the plugin may do what it asks for:

```sh
../parties/target/release/partiesctl identity new admin.key
../parties/target/release/partiesctl --local --server-data server --identity admin.key plugins install counter.pplug
../parties/target/release/partiesctl --local --server-data server --identity admin.key plugins approve org.example.counter
../parties/target/release/partiesctl --local --server-data server --identity admin.key plugins on org.example.counter
../parties/target/release/partiesctl --local --server-data server --identity admin.key plugins list
../parties/target/release/partiesctl --local --server-data server --identity admin.key plugins log org.example.counter
```

`list` says that it runs, and `log` shows what it printed with `println!` and
`eprintln!`, and the errors of its handlers. `docs/self-hosting.md` tells how a
server is set up that others can reach.

For a new version, raise `version` in `plugin.toml`, pack it and install it
again.

## How to go on

`plugins/bell` is the next step: an alarm, a clock that runs out, and a symbol
that swings in a scene. The documentation of the crate tells the rest:

```sh
cargo doc --no-deps --open -p parties-plugin
```

### Messages

`Talk` names one type for each direction, and whatever serde can write may be in
them, except for `flatten`, `untagged`, `tag` and `skip_serializing_if`. What
arrives is such a value, or the event `Garbled`; no bytes make your plugin
panic. **Whoever sent it, read it as the word of a stranger:** the server part is
told who sent a message and can rely on that, but not on what is in it, for
somebody may have changed their client. A button that is off on your page can be
pressed.

A page may say 16 KiB at once, the server part 64 KiB to a page. What is longer
is refused where it is sent, with an error.

### The server part

- `hear` gets one event after the other. An error it returns is written into the
  log, and the next event comes. A panic ends the plugin; the server starts it
  again, and it knows what it kept in its files.
- `party.wake_at(alarm, moment)` brings `Event::Alarm(alarm)` then. `Alarm` is a
  type of yours, so that several can be told apart: `(activity, WhoseTurn)`. The
  first event, `Configured`, comes before any alarm. Those that are due at the
  same time come one after the other without a pause. One that is always due takes
  your share of the processor, and no event.
- `party.save(name, &value)` writes a value whole or not at all, and
  `party.load(name)` reads it back or says that the file is damaged. A name is
  one of a file, in letters from a to z, digits, `-`, `_` and `.`. When the
  type of the value changes, old files no longer fit: give it a new name, or an
  `enum` of its versions. `std::fs` works too, in `party.folder()`.
- `party.fill_random(&mut bytes)` is good enough to shuffle cards with.
- Reckon with `party.now()` and not with `std::time`: it is the clock of the
  alarms, and all pages have the same one.
- The last event is `Stopping`. There are five seconds to write something down,
  and after a fault or a loss of power it does not come: save what matters when
  it changes.

What the plugin may do beyond that, such as writing into the chat or reaching a
web site, it asks for in `plugin.toml` (`docs/architecture/21-plugins.md`, in
the source of Parties).

### The page

`page` makes all of it anew from the state. The client compares it with the one
before and changes what differs, so there is nothing to update by hand.

- **Who is who.** A thing on the new page is the same as one on the old page when
  it has the same key. Most get one from their place. Give one yourself where
  something moves or a list changes: `.key(song.id)`. The same key twice is no
  error, and the second is another thing.
- **Movement** is not programmed. Put something into a `scene`, give it a
  `place` and a `motion`, and it travels to its new place whenever that changes.
- **Buttons** carry a value of your type `Act`, and `Event::Act` brings it back.
  Nobody reacts to what is new within a fifth of a second. So a press means what
  the button with this key meant that long ago, and one on a button that was not
  there then means nothing. The same is true of fields, sliders and switches.

  That does not cover everything. A press can wait in the client for longer, when
  your page or the computer is busy. And it goes by the key, not by the place:
  when two buttons change places, whoever meant the one may hit the other. So let
  what costs something say what it was pressed for, `Call { hand, turn, amount }`,
  and have the server part compare that with what is so now.
- **Texts** are messages of your language files: `message("pressed")`. Use
  `.member("who", id)` for a name. A plain `String` is for what has no language.
- **What a stranger wrote** does not take the page away: a number or a text that
  is too large is brought within its limits, a link that is none becomes its
  label, a given picture without a name an empty place, a time that ends before it
  begins is over, and a message keeps its first eight arguments.
- **What takes the page away** is a whole that is too large, and a name written
  wrong. A page has up to 2,000 nodes, 32 deep in each other and no scene in a
  scene, 256 KiB of texts, 2,000 members and 64 given pictures. The name of a
  message or of an argument has up to 64 characters, all of which can be seen; that
  of a symbol up to 64 small letters, digits and `-`; and a packed picture is the
  path of a `.png` or `.webp` below `assets/`. Your tests fail with such a page and
  say which rule it breaks.

### Tests

`parties_plugin::testing` has the server part alone (`TestServer`), one page
alone (`TestPage`) and both with any number of members (`TestRoom`). The clock is
yours: `room.pass(3000)`. Every page is checked by the rules of a client, and a
test that makes a wrong one fails. What a server refuses, the party of a test
refuses by the same rules: a picture that is none, an answer after ten seconds,
an activity for somebody who is not in the voice channel.

`page.press("press")` is somebody who has looked at the page. With
`page.press_at_once("press")` you try what a press means that comes just as the
page changes, and with `page.press_what_was_there("press")` the second press of a
finger that comes down twice, on a button the first one took away.

Such a test does not see how a page looks, and not the sandbox with its limits
of memory and time and of how much may be said in a second, sounds excepted. It
does not read `plugin.toml`: not what the plugin asks for, and not its settings and
channels. The documentation of `testing` has the whole list. Nobody checks for you that a message your code names is in
`en.ftl`: what is missing is shown as `{pressed}`. The same is true of a picture
below `assets/` and of a symbol.

### The package

- `package/assets/` may have pictures (PNG, WebP) and short sounds (WAV) for the
  page: `packed("cards/ace.png")`, `client.cue("bell.wav")`.
- A sound is PCM of 16 bits, mono, at 48 kHz, and no longer than three seconds;
  `parties-pack` refuses any other. It is played at the volume the user set for
  the sounds of Parties, and not at all where they turned those off or do not want
  to be disturbed. One that is louder than those of Parties (a sample above a
  tenth of full scale, -20 dB) is turned down. Four a second are heard, and at most
  four at the same time. Of a page nobody sees (`context.seen` is false: the window
  is in the tray, or shows something else) one in ten seconds is: keep that for
  what the user should come back for. This holds from the moment nobody sees it,
  also if your page has not heard of it yet. `cue` says whether the client took it. If it
  did not and the sound still matters a moment later, ask again (`wake_after`);
  that costs nothing.
- `LICENSES.txt` is made for you from what is compiled in. Left out is what is
  yours: the crates of the parts, and those in the folder or the workspace of the
  plugin with the same `license` and no other `authors`. A copy of somebody else's
  crate there is listed like any other, and so is one in doubt, which names no
  authors and has the text of a licence. What was taken for yours is said when the
  plugin is packed: read that line. If you put one of your
  own into `package/`, that one is taken, and it is for you to keep it right.
- The same source gives the same file, in any folder, with the same version of
  Rust and the same `Cargo.lock`. Between Windows and other systems the paths in
  the code differ, and with them the file. `RUSTFLAGS` is not used.
- The code has the paths of its sources in it, for its panics. `parties-pack` puts
  names in their place, as `plugin/src/lib.rs`, and packs nothing that still has
  your home folder in it: everybody who gets the plugin could read there who made
  it. A home that is a single folder, such as `/root`, is found only where nothing
  stands right before the path, and one that is a whole disk is not looked for. It
  also looks for a folder that is called like your home, but only in the usual
  places: on a disk with a letter, and below `/home`, `/Users`, `/mnt`, `/media`,
  `/Volumes`, `/opt`, `/srv` and `/tmp`. It does not see `/data/ann`.
- The two parts may be two crates, `server/` and `client/` in the folder of the
  plugin, each with `plugin! { server: … }` or `plugin! { client: … }`. That is
  for a plugin whose parts share little.
- Who builds the parts some other way packs them with
  `parties-pack <folder> <file.pplug> --server <file.wasm> --client <file.wasm>`.
