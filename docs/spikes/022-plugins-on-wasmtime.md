# Spike 022: plugins on wasmtime, compiled and interpreted

**Date:** 2026-12-29  
**Question:** can the interface of [21-plugins](../architecture/21-plugins.md) be built with wasmtime 48, and is its interpreter Pulley fast enough for a page in the
client and for decoding music on the server?  
**Verdict:** confirmed on one PC — a page of 300 parts takes under 2 ms in an idle run, and decoding AAC takes 8 % of one core.

## Setup

| Component | Version / build |
|---|---|
| Commit of Parties | `05f7b898`, with the WIT of this change |
| Rust toolchain | 1.97.1, targets `wasm32-unknown-unknown` (page) and `wasm32-wasip2` (music) |
| Key crates | wasmtime and wasmtime-wasi 48.0.12, wit-bindgen 0.64.1, wit-component 0.253, symphonia 0.6.1 |
| Operating system | Windows 11, build 26300 |
| Processor | AMD Ryzen 9 7950X 16-Core Processor |
| GPU, driver | not used |
| Devices (kind, not name) | none |

## What was done

Three small crates outside the repository, not kept: `page`, a client part that returns 300 nodes (99 pictures, 200 texts, one scene) with place, motion and a gradient each;
`music`, a server part that reads a file from its folder, decodes it with `symphonia` and writes the samples into the stream of `audio.play`; and `host`, which runs both with
native code and with Pulley (`Config::target("pulley64")`), epoch interruption on. The host takes the samples as fast as they come.

The files are 60 s of stereo noise at 48 kHz, made by ffmpeg: AAC at 160 kbit/s in MP4, MP3 at 128 kbit/s.

```text
cargo +1.97.1 build --release -p page --target wasm32-unknown-unknown
cargo +1.97.1 build --release -p music --target wasm32-wasip2
cargo +1.97.1 build --profile host -p host
host page.wasm music.wasm data-aac
host page.wasm music.wasm data-mp3
```

```text
endless loop pulley=true: ended after 100.2099ms: "wasm trap: interrupt"
page pulley=false component=44KB compile=26.3093ms instantiate=134.9µs nodes=300 median=125.2µs worst=240.9µs
page pulley=true component=44KB compile=25.4129ms instantiate=86µs nodes=300 median=1.6561ms worst=2.0293ms
page pulley=true component=44KB compile=129.1484ms instantiate=109.9µs nodes=300 median=3.8798ms worst=19.7953ms
music pulley=false compile=80.3474ms result=Ok(()) sound=60.0s took=83.1123ms share-of-a-core=0.14%
music pulley=true compile=89.7829ms result=Ok(()) sound=60.0s took=4.5687034s share-of-a-core=7.61%
music pulley=false compile=86.7258ms result=Ok(()) sound=60.0s took=112.3037ms share-of-a-core=0.19%
music pulley=true compile=95.598ms result=Ok(()) sound=60.0s took=7.8440241s share-of-a-core=13.07%
```

## Findings

1. **Observed:** the WIT is accepted by `wit-bindgen` and by wasmtime's `bindgen!`, for both worlds, with the async export `run`, a `stream` of events in and a `stream<u8>` of samples out.
2. **Observed:** Pulley is about 13 times slower than native code for the page and 55 to 70 times for decoding. In absolute terms both are small.
3. **Observed:** an endless loop in a client part is ended by the epoch at the time set.
4. **Observed:** a page built against an earlier draft of the WIT was refused with a message that names the type that differs.
5. **Observed:** a component that imports anything beyond the client interface is refused before any of it runs.
6. **Observed:** Rust's standard library for `wasm32-wasip2` imports WASI 0.2 (`wasi:filesystem/preopens@0.2.9`), so the host has to link 0.2 beside 0.3.
7. **Observed:** the folder of a plugin is given with wasmtime's own `preopened_dir`. That nothing outside it can be reached was not tried here.

## Measurements

| What | Value | How often measured, how to repeat |
|---|---|---|
| Page of 300 nodes, one `update` and one `page`, with the result brought to the host, Pulley | Median 1.7 ms; 3.9 ms (worst 19.8 ms) in a second run while other programs were compiling | Two runs of 200 calls |
| The same, native | Median 0.13 and 0.16 ms | Two runs of 200 calls |
| Compiling the 44 KB page | 25 to 30 ms, once 129 ms | Four times |
| Compiling the 597 KB music plugin | 80 to 96 ms | Four times |
| 60 s of AAC, Pulley / native | 4.57 s / 0.08 s | Once each |
| 60 s of MP3, Pulley / native | 7.84 s / 0.11 s | Once each |

The WIT was changed after these runs, following a review. Both plugins and the host were built against the changed one and run once more, with AAC only: page 1.9 ms in Pulley,
music 7.7 % of a core. The numbers above are of the first runs.

## Trial on a real machine

Not done. Nothing was drawn, sent or played. Not measured: Linux, macOS, phones, ARM; real pages; music at 44.1 kHz, which has to be brought to 48 kHz; memory; several plugins at a time.

## Issues observed

- With `Linker::define_unknown_imports_as_traps` the call to WASI 0.2.9 trapped although 0.2 was linked: the host should link by name what it gives.
- The first build of the host took about four minutes with four jobs on a PC that was busy.

## What this settles

- Section affected: [21](../architecture/21-plugins.md) sections 2 and 14, decisions 3, 5 and 6 there.
- Does the result contradict a document? no
- Next step: step P1 of document 21, whose tests cover the folder, the network and the limits. The numbers are measured again there on Linux.
