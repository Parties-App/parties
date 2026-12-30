# Spike 023: speech to text with tinyasr inside wasmtime

**Date:** 2026-12-30  
**Question:** can the server part of a plugin turn the voices of a channel into text by itself, in WebAssembly, for several who speak
(section 19 of [21-plugins](../architecture/21-plugins.md), D-57)?  
**Verdict:** confirmed on one PC for sentences that are finished and with compiled code: 8 to 11 % of one core for each who speaks. Refuted for the
interpreter Pulley, and for words that appear while several people speak.

## Setup

| Component | Version / build |
|---|---|
| Commit of Parties | `00eb1030`; the cost check of `parties-plugin-api` from the unfinished branch `plugin-host` |
| Rust toolchain | 1.97.1, target `wasm32-wasip2` |
| Key crates | wasmtime and wasmtime-wasi 48.0.12; [tinyasr](https://github.com/dkaraush/tinyasr) at `c2e03f26442ab2e4b9e14c3919a85eede2f86d84` |
| Models | `en-ru-uk.tzf.gz`, 33,400,935 bytes, SHA-256 `5215d4e6…6f2f53`; `silero_vad.onnx.gz`, 1,936,861 bytes, SHA-256 `4f4fd094…7fbc13`; both from that commit |
| Operating system | Windows 11, build 26300 |
| Processor | AMD Ryzen 9 7950X 16-Core Processor. The machine was in use: 45 % load at the one time it was read |
| GPU, driver | not used |
| Devices (kind, not name) | none |

## What was done

Two small crates outside the repository, not kept: `asr-guest`, a component that loads the models from its folder and recognizes, on one thread; and `asr-host`, which runs it
with machine code or with Pulley (`Config::target("pulley64")`), epoch interruption on, a tick every 10 ms. The sound was given as fast as it was taken. Every run in wasmtime was held to 1.5 GiB and
60 s by a job object.

The sound is English: eight files of 44 to 57 s, two short texts each, read without a break by the voices of Windows, 16 kHz. There was no Russian voice on the machine.

```text
RUSTFLAGS="-C target-feature=+simd128,+relaxed-simd" cargo build --release --target wasm32-wasip2
asr-host relaxed.wasm native data <speakers> 0 4 <seconds>       live: Session, beam 4
asr-host relaxed.wasm native data <speakers> 1 1 <seconds>       live: Session, low_cpu, beam 1
asr-host relaxed.wasm native data <speakers> file 4 <seconds>    finished pieces: Transcription, beam 4
```

```text
native, live, 1 speaker, 20 s: busy 13.14 s = 65.7 % of a core, memory 89 MiB
native, live, low_cpu, 1 speaker, 20 s: busy 6.92 s = 34.6 % of a core
native, live, 4 speakers, 10 s: busy 20.98 s = 209.8 % of a core, 11.57 s behind
native, live, low_cpu, 4 speakers, 15 s: busy 18.77 s = 125.1 % of a core, 5.35 s behind
native, finished, 57 s: busy 6.25 s = 10.96 % of a core, longest piece 3.42 s, 171 words
native, finished, beam 1, 57 s: busy 5.63 s = 9.88 % of a core
native, finished, 8 files, 401.9 s: busy 32.52 s = 8.09 % of a core, longest 3.43 s, memory 134 MiB
native, finished, a piece cut off at 20 s: busy 4.38 s = 21.90 % of a core
pulley, live, 5 s: not done after 60 s
pulley, finished, 5 s: not done after 60 s
pulley, finished, 2 s: busy 29.00 s = 1450 % of a core
```

## Findings

1. **Observed:** the library builds for `wasm32-wasip2` as it is and runs in wasmtime. The component has 0.8 MB and is compiled in 0.6 s.
2. **Observed:** recognizing a sentence when it is over costs about a tenth of a core for each who speaks. Recognizing while they speak costs three to seven times that, because the open sentence is decoded
   again and again; with four who speak at once one thread falls behind.
3. **Observed:** in Pulley it takes 14 times as long as the sound lasts. The plugin needs `native = true`.
4. **Observed:** SIMD decides it. The same 57 s took 11 % of a core with relaxed SIMD, 17 % with plain SIMD and 88 % without either.
5. **Observed:** `check_cost`, as it stands in the branch `plugin-host`, refuses the component: "unexpected SIMD opcode: 0xfd". It has to weigh these instructions.
6. **Observed:** 89 MiB of WebAssembly memory with the model loaded, 134 MiB with the sound of eight files beside it, which a plugin need not keep. The host process had 153 MiB at its peak.
7. **Observed:** the one text that was read over had every word right but the last two, where the sound was cut off. This is clear speech of a machine and says nothing about people.
8. **Reported** (README of tinyasr): 5.1 and 7.6 of 100 words wrong in Russian on two sets of read sentences.
9. **Assumed:** Russian costs the same, since it is the same model. A trial with Russian speech would confirm it.

## Measurements

| What | Value | How often measured, how to repeat |
|---|---|---|
| One who speaks, finished sentences, machine code | 8 to 11 % of a core | Once with 57 s, once with 402 s |
| The same as a normal program with AVX-512 | 3.6 % of a core | Once, 57 s |
| Longest computation for one piece | 3.4 s | The longest of 82 |

## Trial on a real machine

None: no microphone, no sound played.

## Issues observed

- The first measurement used a piece cut off at 20 s and came out twice as slow as a whole minute.
- The load of the machine was not controlled, so the numbers are good to a few tenths of their value and no better.

## What this settles

- Section 19 of document 21: the plugin recognizes finished sentences. A line appears after the pause and the computation, some seconds later, and not word by word.
- Does the result contradict a document? No. It confirms the doubt of section 19 about Pulley, and that a quarter of a core is enough for two who speak without a break.
- Next step: `check_cost` has to let SIMD through; before P9 a trial with real Russian speech, with the consent of who speaks, on the machine the server runs on.
