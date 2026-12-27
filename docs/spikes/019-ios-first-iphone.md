# Spike 019: the client on an iPhone for the first time

**Date:** 2026-12-26  
**Question:** does the signed application start on a real iPhone, join a party and take part in a voice room?  
**Verdict:** confirmed. It was signed, installed and started, joined the owner's own party and opened microphone and speaker. The owner tried it and
says that it works. Load, battery, a telephone call and a long stream were not measured.

## Setup

| Component | Version / build |
|---|---|
| Commit of Parties | `5ee7931b`, release |
| Rust toolchain | 1.97.1, `aarch64-apple-ios` |
| Key crates | lurq 0.88.0, winit 0.30.13, wgpu 31.0.1 |
| Operating system | iOS 27.2.1 (24B156); the Mac: macOS 26.7.3, Xcode 27.2 (27B52) |
| GPU, driver | The phone's own |
| Devices (kind, not name) | An iPhone 15 Pro, paired, over the local network; its own microphone and speaker |

## What was done

Built and put together as in [18-ios-client.md](../architecture/18-ios-client.md) section 4. Signing over SSH, tried twice, failed both times:

```text
Parties.app: errSecInternalComponent
sign.sh: codesign did not sign. It takes an unlocked login keychain: run this in a terminal on the Mac, not over SSH
```

Then the owner ran the same in a terminal on the Mac, by one script with these lines:

```sh
sh sign.sh Parties.app
xcrun devicectl device install app --device PHONE Parties.app
xcrun devicectl device process launch --console --terminate-existing --device PHONE app.parties.client 2>&1 | tee -i parties.log
```

## Findings

1. **Observed.** `sign.sh` found a development profile that was on the Mac already and fits the application. No project in Xcode was made for it.
2. **Observed**, in the log: the first line of the client came at 20:11:11.306 UTC, the list of its audio devices 30 ms later ("Microphone";
   "Speaker", "Earpiece"). VideoToolbox offers hardware encoders for H.265 and H.264 and none for AV1. The window has 1179 x 2556 pixels.
3. **Observed.** Before the user had answered iOS, the microphone was refused (`NotAnswered`); 2 s after that it was opened at 48 kHz by itself.
   The microphone test ran.
4. **Observed.** In a voice room microphone and speaker were open 0.4 s after the first try, noise suppression worked 0.5 s later, and
   the question for notifications was answered after that ("allowed"). iOS is told of the voice room (`tells=true`).
5. **Observed.** While something moved, winit wrote 100 to 270 lines a second. Corrected in `913b051e`; that build has not run on the phone.
   While nothing was touched, few lines came.
6. **Observed.** In the chat lurq warned while it was scrolled: four times "laid-out rows leave viewport hole", the largest of 231 of 563 points,
   three times "stale scroll offset in final layout". Its list repaired itself twice ("healed after missed scroll events"). The Android client had the
   first of them too (reported, from its session). That it is seen on the screen: nobody said so.
7. **Observed.** The log ended after 5 min 40 s with an error of the connection between Mac and phone (`com.apple.Mercury.error` 1001), not
   with the end of the application. No panic is in it.
8. **Reported** by the owner, asked about the voice, the locked screen and the chat: "everything works".

### The second run, the same day

The release build of `e940c2d2`, installed and started the same way.

9. **Observed.** The log has 21 lines after three minutes and none of winit.
10. **Observed.** iOS answered about the notifications ("allowed") two minutes after the start, not at the start: the question is put when the first
    switch is turned on. The user had allowed them in the first run, so iOS had nothing to ask.
11. **Observed.** The same warnings of lurq in the chat; the largest hole had 269 of 563 points.
12. **Reported** by the owner, asked about the switch and a mention with the application in the background: "everything works". The log, read three
    minutes after the start, has no voice room in it.

## Measurements

None beyond the times above, each seen once.

## Trial on a real machine

The rows of the table in document 18.

| Check | Result | Notes |
|---|---|---|
| 1 Start, identity, second start | pass for the start | The second start with the identity: not checked by a log |
| 2 Join a party, rooms and chat | pass | A party on a server of the owner |
| 3 Voice room, the two questions | pass | The devices by the log; that both sides hear each other: reported |
| 4 Loudspeaker, earpiece, headset, echo | not checked | |
| 5 Locked screen | pass, reported | Which of mute, "end" and the name of the room were tried is not known |
| 6 Two telephone calls | not checked | |
| 7 A stream for 30 minutes | not checked | |
| 8 Ten minutes in the background | not checked | |
| 9 A photo and a file | not checked | |
| 10 A mention with another application in front | pass, reported | In the second run; the log does not show it |
| 11 Half an hour locked, battery | not checked | |

No pictures.

## Issues observed

- A log over the console ends when the phone leaves the network. Long trials (rows 7, 8 and 11) want the cable.
- The lines of winit, see finding 5.

## What this settles

- Section of the documents or open decision affected: [18-ios-client.md](../architecture/18-ios-client.md), steps 3 and 8, "The first trial on an
  iPhone", and section 7.
- Does the result contradict a document? No. It confirms that signing over SSH fails. An empty project in Xcode is not needed when the Mac has a
  profile that fits.
- Next step: rows 4, 6 to 9 and 11.
