# Spike 024: what a page of a plugin costs a client

**Date:** 2026-12-31  
**Question:** what do compiling a client part, drawing a page and comparing it with the one before cost in `parties-plugin-host`, with 200 nodes and with the 2,000 a page may have
([21-plugins](../architecture/21-plugins.md), section 5)?  
**Verdict:** confirmed on one PC — a page of 2,000 nodes takes about 2 ms from the message to the difference, of which more than half is the plugin and the check; the bounds of section 5.2 leave room.

## Setup

| Component | Version / build |
|---|---|
| Commit of Parties | `5e182486`, with the change that brings this report |
| Rust toolchain | 1.97.1, target `wasm32-unknown-unknown` for the plugin; all of it in the profile `release` |
| Key crates | wasmtime 48.0.12, wit-bindgen 0.64.1, wit-component 0.254 |
| Operating system | Windows 11, build 26300 |
| Processor | AMD Ryzen 9 7950X 16-Core Processor |
| GPU, driver | not used |
| Devices (kind, not name) | none |

The PC was not idle: a compiler was at work on something else when the run ended.

## What was done

A program beside the crate, not kept, which uses nothing but its public interface (`PageHost`, `OpenPage`, `Page`, `Difference`). It builds `plugins/sketch`, the plugin of the tests, makes a
component of it as the tests do, compiles it, and opens pages. Then it asks one page for so many lines of text in a column, and 200 times for the same again with one other text, 40 ms apart. The
median and the worst are of these.

```text
cargo run --release -p parties-plugin-host --no-default-features --features client --example page_costs
```

```text
component 82488 bytes
first compile 90.7223ms, 5.5 MiB stay
compile median 83.2346ms, worst 87.8339ms, 20 times
open to first page median 140µs, worst 473.6µs, 50 times
16 pages 1.4 MiB, one has 1180480
200 nodes: update, page and check median 207µs, worst 318µs, 200 times
200 nodes: told to difference given median 305.1µs, worst 717.5µs, 200 times
200 nodes: one changed, difference median 81.5µs, worst 136.5µs, 200 times
200 nodes: all turned round, difference median 30.3µs, worst 143.8µs, 200 times
200 nodes: check median 14.9µs, worst 38.2µs, 200 times
2000 nodes: update, page and check median 1.142ms, worst 1.688ms, 200 times
2000 nodes: told to difference given median 1.8574ms, worst 2.4425ms, 200 times
2000 nodes: one changed, difference median 714µs, worst 1.4493ms, 200 times
2000 nodes: all turned round, difference median 324.4µs, worst 682.2µs, 200 times
2000 nodes: check median 168.4µs, worst 291.6µs, 200 times
```

The most memory was read from Windows (`PeakWorkingSet64` and `PeakPagedMemorySize64` of the process), once with the host alone and once with one compilation, twice each:

```text
nothing: peak working set 10.4 MiB, peak private 1.7 MiB
compile: peak working set 18.1 MiB, peak private 10.2 MiB
```

A first run of the program stopped half-way: it dropped sixteen pages and opened another at once. The place of a page that is dropped is free a moment later, as `OpenPage` says; the program then closed them and waited.

## Findings

1. **Observed:** the plugin, taking the page out of it and the check together take 0.2 ms for 200 nodes and 1.1 ms for 2,000. That is about 1 % of the 100 ms a call has.
2. **Observed:** at 30 pages a second that is 3.4 % of one core for 2,000 nodes, beside the 25 % a page may take. The comparison comes on top and runs with whoever takes the page.
3. **Observed:** the comparison takes 0.7 ms for 2,000 nodes. It took less when all nodes stood the other way round than when one text had changed. The two were not timed alike: the first came right after a pause and after a copy of the page, the second in a loop.
4. **Assumed:** that this is what makes the difference, and not the work itself. A trial with both in one loop would show it.
5. **Observed:** the component of 82 KB takes 85 ms to compile, and some 9 MiB at the most while it does.
6. **Observed:** sixteen pages that draw little take some 1.4 MiB of the machine together, though each has 1.1 MiB of memory: the system gives a page of memory when it is first written.

## Measurements

| What | Value | How often measured, how to repeat |
|---|---|---|
| Compiling the test plugin | 83 ms, worst 88 ms | 20 times in one process, and 91 ms the first time |
| The most memory of the process while it compiles | 7.7 MiB in the machine, 8.5 MiB private, more than without | Twice |
| What stays of it | 5.5 MiB, 3.9 MiB in the run before | Once each |
| From opening a page to its first difference, 3 nodes | 0.14 ms, worst 0.47 ms | 50 times |
| `update`, `page` and check, 200 and 2,000 nodes | 0.21 ms and 1.14 ms, worst 0.32 ms and 1.69 ms | 200 times each, by `OpenPage::usage` |
| The check alone | 0.015 ms and 0.17 ms | 200 times each |
| Difference with one text changed | 0.08 ms and 0.71 ms, worst 0.14 ms and 1.45 ms | 200 times each |
| Difference with the order turned round | 0.03 ms and 0.32 ms, worst 0.14 ms and 0.68 ms | 200 times each |
| From the message to the difference | 0.31 ms and 1.86 ms, worst 0.72 ms and 2.44 ms | 200 times each |

All of it was measured in one run, before the check of a page also took out of its texts what nobody can read (section 5.2).

**Again with that**, on the same day and PC, twice in a row by the same program without the parts for compiling and memory. The code was `5e182486` with the whole change that brings this report, the
cleaning and the wakes of the client included. 200 times each; the median of both runs, and the worst of all:

| What | 200 nodes | 2,000 nodes |
|---|---|---|
| `update`, `page` and check | 0.19 and 0.22 ms, worst 0.35 ms | 1.26 and 1.29 ms, worst 1.62 ms |
| The check alone | 0.018 ms, worst 0.04 ms | 0.36 and 0.37 ms, worst 0.49 ms |
| Difference with one text changed | 0.07 and 0.08 ms, worst 0.44 ms | 0.87 and 0.92 ms, worst 1.75 ms |
| Difference with the order turned round | 0.03 ms, worst 0.06 ms | 0.59 ms, worst 0.96 ms |
| From the message to the difference | 0.28 and 0.31 ms, worst 0.48 ms | 2.07 and 2.18 ms, worst 2.89 ms |
| Difference when all is new, 220 KB of text | not measured | 0.46 and 0.47 ms, worst 0.88 ms |
| The check of the same, 220 KB of text | not measured | 0.42 and 0.43 ms, worst 0.63 ms |

The check of 2,000 nodes took twice as long as before. How much of that is the cleaning is not known: the difference with the order turned round, whose code is the same, took nearly twice as long as well.
At 30 pages a second the calls are 3.9 % of one core for 2,000 nodes, and the comparison, on the thread of the client, another 2.8 %. The findings above hold with these numbers too.

## Trial on a real machine

| Check | Result | Notes |
|---|---|---|
| Windows, x86-64 | pass | The PC above |
| macOS, Linux, Android | not checked | |
| A slow computer | not checked | |

## Issues observed

None that needed a change.

## What this settles

- Section of the documents or open decision affected: [21](../architecture/21-plugins.md) section 5.2, the time of a call and the share of a page.
- Does the result contradict a document? no
- Next step: poker, whose table has pictures, motion and more text than these lines, measured in the same way; and a phone.
