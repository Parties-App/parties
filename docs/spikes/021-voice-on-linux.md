# Spike 021: voice through the sound server of a Linux desktop

**Date:** 2026-12-27  
**Question:** which way to the microphone and the speakers of a Linux desktop gives a user device names they know, a default that
works, devices that may go and come back, and sound without gaps?  
**Verdict:** confirmed on virtual devices for one way, the protocol of PulseAudio spoken by the crate `pulseaudio` — two clients
heard each other for a minute without a hole on PipeWire and on PulseAudio. On PipeWire that held on a quiet machine only, and
one kind of hole there has a likely cause that was only simulated ("Issues"). No real device, and no desktop, was tried.

## Setup

| Component | Version / build |
|---|---|
| Commit of Parties | `ed9130f6` with the change on top that this report came with |
| Rust toolchain | rustc 1.97.1 |
| Key crates | `cpal` 0.18.2 with its hosts for ALSA, PulseAudio and PipeWire; `pulseaudio` 0.3.2 |
| Operating system | Ubuntu 24.04 in WSL 2, kernel 5.15.167.4. Another kernel and another scheduler than on a desktop |
| Sound servers | PipeWire 1.0.5 with WirePlumber 0.4.17 and `pipewire-pulse`; PulseAudio 16.1, unpacked beside it and started by hand |
| GPU, driver | none: the window was drawn by the processor on a virtual display |
| Devices (kind, not name) | virtual ones alone: null sinks, and microphones made of their monitors |

No real device was opened. Every program that can open one ran in a mount namespace of its own, without the sockets of the sound
server of the machine, with a private runtime directory and a sound server that had only the virtual devices. A script checked
that before each run and stopped otherwise.

## What was done

1. Each way was given a tone on a virtual microphone and played it to virtual speakers, whose monitor was recorded. Clicks in the
   tone gave the delay, and every place where the wave broke was counted as a gap. A run took a minute unless it says otherwise.
2. The same with two programs that keep both processors of the run busy.
3. The way that was chosen was written as `parties_audio::device::pulse_backend`, and two clients talked through it on a server of
   their own ("Trial" below).

The programs and scripts of the measurements are not in the repository. What stays in it are the tests of the backend
against a server that is played, and `crates/parties-audio/tests/real_devices.rs`.

## Findings

1. **Observed, ALSA:** the list has a dozen names of plugins (`default`, `pipewire`, `pulse`, ...) and none of a device. It is the
   same when no server runs. A new default is not seen. On PulseAudio the stream was dead after its first gap: each read answered
   "I/O error" until it was opened again.
2. **Observed, `cpal` on PulseAudio's protocol:** real names, and the real default. The monitors of the speakers stand among the
   microphones. With the default size the buffer was two seconds long. With a size of our own `cpal` asks for a buffer of two periods
   and lets it grow no further, which PulseAudio 16.1 could not keep full.
3. **Observed, `cpal` on PipeWire's own library:** steady sound with the size it chooses itself. The list has the streams of other
   programs as devices, and a default of its own making in place of the one of the desktop. The program links `libpipewire-0.3`.
   Building it needs `libpipewire-0.3-dev`, `libspa-0.2-dev` and `libclang`.
4. **Observed, `pulseaudio` used directly:** real names, the real default, a buffer of the length we ask for on both servers, and no
   library to build with, to link or to load.
5. **Observed:** a server that finds itself short asks for more than a period at once. Answering what the ring did not have with
   silence made holes in sound that was only late. Now up to a period may wait for the next request. **Read** in the
   crate: a source that says "not yet" is asked again only when the server speaks, so more than that may not wait, or
   a server that has nothing left to play would never ask again.
6. **Observed:** PipeWire says it asks for 480 frames at a time and takes 1024 when its quantum is held there, which this was tried with
   by `clock.force-quantum`. The two periods of 480 the worker keeps ready were too few: 300 to 450 gaps in ten seconds. The backend
   tells the worker a period of 640, and the gaps were gone. It costs everybody 7 ms. **Reported** (PipeWire's configuration): in a
   virtual machine 1024 is the least it uses. A quantum of 2048 was not tried.
7. **Observed:** PulseAudio lets a stream in by its cookie, which lies where `XDG_CONFIG_HOME` says; `pulseaudio` 0.3.2 does not
   look there and was refused. PipeWire wants no cookie, but refuses a greeting with an empty one, which is what the crate sends
   when there is no file. The backend finds the cookie itself and sends a blank one of the right length when there is none.
8. **Observed:** the callbacks and the worker run as ordinary threads (`SCHED_OTHER`, nice 0). Asking for the highest priority fails
   with `EACCES`. Client threads that were given nice -20 lost a little less under load (156 gaps in place of 184 in 45 s with
   PipeWire, 3 in place of 7 with PulseAudio), so the measurements do not call for it.
9. **Reported** (`rtkit`'s documentation): `RealtimeKit` gives a thread real time over the system bus. Not tried: the kernel
   of this machine refuses real time to everybody.
10. **Observed, both servers, corrected after a review:** a stream that may be moved does not stay on the device it was opened on. A device
    chosen by name that was the default was left as soon as the default changed. An open microphone became the monitor of the
    speakers when that became the default, and when the last microphone went: it gave the 1000 Hz another program played, at full level.
    The stream said nothing, and the list of the devices still had the device. The first form of the backend had this fault, and the first
    trial missed it, for the headset in it was never the default. The streams are now opened with `no_move`: the server leaves them where
    they are, refuses to move them by hand ("Invalid argument"), and ends them with their device.
11. **Observed, both servers:** they remember to which device a program of a name was moved and put its next stream there, but only when it names no
    device. Ours names one always, the default too, and was on it each time.
    **Read** (WirePlumber 0.5.8, `get-filter-from-target.lua`): a "smart filter" is put in front of a stream that names its device too, and
    the server's answer then names the filter. **Observed** with PipeWire and a copy of the policy of WirePlumber 0.4.17 that was given this
    rule: the backend first refused such a stream, and there was no sound at all. It now reads the list again and takes any device of that
    list. A monitor, or what is in no list, is still refused; that was seen only with the server that is played in the tests.
    WirePlumber 0.5 itself was not run.
12. **Observed:** a connection to a server that takes no more waits without an end once the server's queue is full, which has five places in
    PulseAudio. **Read** in the crate: its greeting has no limit either. The backend connects without waiting and gives everything it wants of the
    server three seconds.
13. **Read** in the crate: its thread holds a mutex around the callbacks, writes the socket, and clears 1 MiB before each read. It has no
    bound for the length of a message. The server is the user's own and is trusted that far.
14. **Assumed:** Debian 12 and Fedora behave as the two servers here do. Their desktops come with PipeWire, or in Debian's
    case with PulseAudio in some of them. A trial on each would confirm it.

## Measurements

Gaps in a minute; one of them is the start of the tone. "Busy" is two programs that calculate on the same two processors. The servers had
nice -11, as `rtkit` or the session gives it to them on a desktop, the clients nice 0. Run once each.

| Way | Size in frames | PipeWire: delay | gaps | gaps, busy | PulseAudio: delay | gaps | gaps, busy |
|---|---|---|---|---|---|---|---|
| `cpal`, ALSA | its default | 42.7 ms | 1 | 520 | 32.1 ms | 1 | 303, and 200 errors |
| `cpal`, ALSA | 480 | 26.7 ms | 5 | 1346 | 20.1 ms (another run) | 85, then dead | not run this way |
| `cpal`, PulseAudio | 480 | 32.0 ms | 1 | 297 | 11.0 ms | 250 | 1357 |
| `cpal`, PulseAudio | 960 | 74.7 ms (another run) | 1 | not run this way | 31.0 ms | 12 | 400 |
| `cpal`, PipeWire | its default, 1024 | 42.8 ms | 1 | 2 | - | - | - |
| `cpal`, PipeWire | 480 | 10.7 ms | 5 | 1226 | - | - | - |
| `pulseaudio` | 480, buffer 1440 | 26.7 ms | 38 | 254 | 25.0 ms | 1 | 26 |
| **`pulseaudio`, chosen** | 480, buffer 1920 | 42.4 ms | 8 | 298 | 40.0 ms | 1 | 20 |

"Another run" is one in which the servers had no better priority than the clients. The delay is that of the way alone, from the virtual
microphone to the virtual speakers, without the client's own.

The machine was in use by its owner during the measurements, and a second run of a row differed by up to a factor of five in its gaps. They show
which way breaks, not how often a desktop would.

The rows of the chosen way were measured with the crate alone. What the client keeps ready before it, 27 ms since finding 6, comes on top.

## Trial

Two clients and a server, optimised, on a virtual display, with the sound server and the virtual devices described above. Noise
suppression, echo cancellation and automatic gain were off, or they would have worked on the tone. A tone of 440 Hz went into the
microphone of one and was recorded at the speakers of the other. A hole is a block of 10 ms with less than half of the level. The
first and the last block of a tone are cut and are not counted.

Commands, inside the namespace described above: `parties --audio system --video none --keystore file --data-dir <folder>`, and
for the test of the crate:

```text
cargo test -p parties-audio --test real_devices -- --ignored --nocapture
```

| Check | PipeWire | PulseAudio | Notes |
|---|---|---|---|
| A minute, one speaks | partly: 1, 4 and 23 holes in three runs, 440.00 Hz; 0 in one before `no_move` | pass: 0 holes, 439.99 Hz, before `no_move` and after | See "Issues": the machine was busy |
| A minute, both speak, another program plays on both speakers | partly: 13 and 2, 1 and 66, 0 and 0 holes in three runs; 0 and 0 in one before `no_move` | pass: 0 holes both ways, before `no_move` and after | See "Issues" |
| The speakers alone, without the client, four times 30 s each with `no_move` and without it, in turn | pass: 0 holes in all eight | - | So the flag costs nothing. Machine 70 % busy |
| The same with PipeWire held at 1024 frames | pass: 0 holes both ways; 3 with one speaking | - | Before finding 6: more than 300 gaps in ten seconds |
| The default changes, the chosen headset is not the default | pass | pass | Who follows it went over within the next list, who chose the headset stayed |
| The default changes, the chosen headset is the default | pass | pass | Both directions. **Failed before `no_move`**: finding 10. The chosen speakers and microphone stay in use, who follows the default goes |
| The default becomes the monitor of the speakers while the microphone is open | pass | pass | **Failed before `no_move`**. Nothing of the 1000 Hz the computer played came to the other client. Who follows the default gets the first microphone, not the one before |
| The last microphone goes while the computer plays | pass | pass | **Failed before `no_move`**. As above, and the stream ends |
| A stream is moved by hand | refused | refused | `pactl move-sink-input` and `move-source-output` |
| The server hangs for 40 s and goes on | pass | pass, with its queue full | The clients go on, no threads pile up, and the sound comes back |
| The windows are closed while the server hangs | pass: ended after 1.9 s | pass: 0.3 s, and 0.1 s with a full queue | An interface sound was waiting for the speakers each time |
| The chosen headset goes in the call and comes back | pass | pass | The default takes its place, and the headset comes back by itself. Both clients then had the same microphone and speakers, and the level of the tone was another each time |
| Every device goes and comes back | pass | pass | |
| A filter is in front of the speakers and of the microphone | pass | - | The policy of WirePlumber 0.4.17 with the rule of 0.5 (finding 11), the backend alone. Opened by name and as the default: the streams were on the filters, 660 Hz came out of the speakers and 440 Hz in from the microphone at full level. When the filters went the streams were lost |
| Microphone and speakers go and come back without a pause, 300 openings of each | pass | pass | The backend alone. Opened, lost and said so, or "not available" because the device was away when the list was read (54 of 600 on PipeWire, 40 on PulseAudio); never an error of the server. In the review, before the second try, 21 of 300 openings on PipeWire ended with "An IO error occurred" |
| The sound server ends and starts again | pass | pass | The clients go on, and so does the call |
| No sound server at all | pass | the same run | The client joins, says that microphone and speakers cannot be used, and took 0.04 s of the processor in 5 s |
| Interface sounds | pass | pass | Somebody who joins is heard at the default speakers |
| The test `real_devices` | pass | pass with `norewinds=1` | See "Issues" |
| No cookie anywhere | pass | not checked | |
| Test of the microphone, level meter | not checked | not checked | Read: they use the stream of the call |
| A real microphone, speakers, a headset, Bluetooth | not checked | not checked | |

Pictures: none.

## Issues observed

- **Holes on PipeWire while the machine is busy.** The runs after `no_move` came while other programs used 53 to 99 % of its
  processors. Four more minutes with both speaking, with a build beside them, had 12 and 14, 3 and 2, 0 and 1, 2 and 1 holes. The tone
  was broken in places at the virtual microphones already. PulseAudio had none, in one run.
- **A kind of hole on PipeWire that comes again and again.** In three of the nine recordings of the runs after `no_move` the tone fell below half its
  level for 50 to 130 ms, every 160 ms, for a second or more. It did not come back in the four minutes that were
  recorded to look for it, the clients logged no lost sound, and the speakers alone never had it. **Likely cause, simulated in the review
  and not traced in a live client:** the buffer against jitter of the voice at its edge. 160 ms are 8 packets of 20 ms and 15 periods of 512
  frames. Sound that is lost at the microphone under load uses up the 80 ms the buffer begins with. After that the same few packets of
  every eight come too late, and are dropped one by one until the sender pauses, which a tone never does (`JitterDepth::VOICE` has
  `recenter_after_late: None`). With periods of 512 frames 24 of 80 combinations of phase and loss gave holes that go on, several of
  them 30 to 80 ms every 160 ms; with 480 frames none of 80 did. The same pattern came in two of the trials with changing devices, both
  times right after a stream was opened again: 38 holes in 6 s, those that were listed 160 ms apart, and in the last trial 36 in 5 s, listed 100 to 200 ms apart. So it may
  not need a busy machine. The buffer was not changed here: it is in the plan of
  [19](../architecture/19-linux-client.md) section 7.
- **The first minutes were one run each.** An earlier run on PipeWire, with the same code for the sound, had 6 holes with one speaking and
  15 and 17 with both, among them half a second that both directions lost at the same moment. One before finding 6 had 13, 16 and
  25. In both the tone was already broken at the virtual microphone. The machine was in use, and the servers ran without real time.
- A client that is not optimised takes two processors here, for the picture of its window, and its sound had from ninety to several
  hundred holes a minute. Optimised it took a tenth of one processor.
- On PulseAudio the null sink works up to two seconds ahead, so a stream begins that much late, whichever way is used. With
  `norewinds=1` it does not, and `real_devices` passes. Without that it fails, for no block comes in its second.
- The clients could not be driven through MCP: a client that serves it never opens a device of the machine. They were
  clicked on the virtual display.
- `pulseaudio` 0.3.2 does not tell when a stream was ended by the server, or that it ran dry. The backend finds the first by
  the list of the devices, and `xruns` stays 0 on Linux.
- While the server hangs, a client that uses the default devices says nothing of it: its streams are open and give no sound. One with chosen devices
  says that they cannot be used.

## What this settles

- Section of the documents or open decision affected: [19](../architecture/19-linux-client.md) section 5.1, which proposed to start with ALSA.
- Does the result contradict a document? Yes: that section expected `cpal` on ALSA to do. It is corrected. The libraries the server
  packages were said to need for sound are gone from [06](../architecture/06-server-design.md) and
  [11](../architecture/11-quality-and-release.md).
- Next step: a real desktop of each kind with real devices, a USB headset and Bluetooth first, and there `RealtimeKit` if the sound has gaps
  under load.
