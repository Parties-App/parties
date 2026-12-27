# Spike 020: the camera and the sound at the ear on an iPhone

**Date:** 2026-12-27  
**Question:** does an iPhone send its camera into a voice room, and does the sound go between the ear and the loudspeaker as D-52 says?  
**Verdict:** confirmed for what was tried. Preview, sending, turning to the other camera and the way of the sound work; the owner says that everything
does. The phone was not turned while the camera ran, nothing interrupted the camera, and it ran for 25 seconds.

## Setup

| Component | Version / build |
|---|---|
| Commit of Parties | `7023784d` (built from its tree before the commit), release, with the identifier `app.parties.client` of the earlier trials |
| Rust toolchain | 1.97.1, `aarch64-apple-ios` |
| Key crates | lurq 0.88.0, winit 0.30.13, objc2 0.6.5 |
| Operating system | The iOS of the phone was not read this time; the Mac: macOS 26.7.3, Xcode 27.2 |
| GPU, driver | The phone's own |
| Devices (kind, not name) | The iPhone of [spike 019](019-ios-first-iphone.md), its own cameras, microphone, earpiece and speaker |

## What was done

`build.sh` and `bundle.sh` on the Mac over SSH, the identifier put in with `plutil`. Then the owner ran one script in a terminal on the Mac:

```sh
sh sign.sh Parties.app
xcrun devicectl device install app --device PHONE Parties.app
xcrun devicectl device process launch --console --terminate-existing --device PHONE app.parties.client 2>&1 | tee -i parties.log
```

The log has 46 lines and covers 56 seconds, from the start to the last choice under "Sound".

## Findings

1. **Observed.** The client looked for a camera in 62 ms and found one. The start waits for it.
2. **Observed.** In the room the first try to open microphone and speaker found the sound not activated yet (`Awaited`); 0.5 s later both were
   open, the playback on the earpiece. "Speaker" and "Earpiece" were listed, and the earpiece was the default.
3. **Observed.** The front camera delivered its first picture 1.5 s after the preview was asked for. What of it was the question of iOS, and
   whether iOS asked at all, the log does not say. The pictures are 720 x 1280, turned by 90 degrees, at 30 a second.
4. **Observed.** In the preview the back camera delivered 0.16 s after the front one was released.
5. **Observed.** The camera went from its preview into the share without being opened again. VideoToolbox encoded H.265 in hardware at 1500 kbit/s.
6. **Observed.** While it was sent, the camera was turned twice; the new one ran 0.19 s and 0.16 s later, on the same track.
7. **Observed.** The loudspeaker was open 0.29 s after the share began, and the earpiece 0.14 s after its end. Turning to the other camera
   opened no device. For how long nothing is heard the log does not say; the owner was asked to listen for it and named no gap.
8. **Observed.** Chosen by hand, the loudspeaker and then the earpiece were opened.
9. **Observed.** The client had its identity and its parties from the build before. This is the first build that opens the database with the SQLite of iOS.
10. **Observed.** No error and no panic, and no warning but the two of finding 2.
11. **Reported** by the owner, asked about the sound at the ear, the choice under "Sound", a stream, the camera, turning to the other camera and
    going to another application: "everything works". The log shows no stream that was watched and nothing of another application, so for these two
    there is the owner's word alone.

## Measurements

From the lines "share", each over ten seconds, seen once.

| What | Value | How often measured, how to repeat |
|---|---|---|
| Pictures sent | 29.9 and 30.0 of 30 a second | Twice; the second with one turn of the camera in it, and 0.3 s without a new picture |
| Time from the camera to the network, median and 95 % | 37 and 39 ms; 38 and 48 ms | The same two lines |
| Encoding | 6.2 and 5.6 ms | The same |
| Bit rate | 1459 and 1519 of 1500 kbit/s | The same |

## Trial on a real machine

The rows of the table in document [18](../architecture/18-ios-client.md).

| Check | Result | Notes |
|---|---|---|
| 4 At the ear, the loudspeaker, a stream | pass, reported | The devices of both by the log. Headset, the view iOS has of the call and echo: not checked |
| 12 The camera, first alone and then in the room | pass | Preview, sending, end and the way of the sound by the log; the rest reported |
| 13 The phone turned while the camera runs | not checked | Each angle in the log is that of a phone held upright |
| 14 Ten turns to the other camera | pass for three | One in the preview, two while it was sent |
| 15 What interrupts the camera | not checked | Another application in front: reported to work, not in the log |
| 16 A refused camera, half an hour of it | not checked | |

No pictures.

## Issues observed

None.

## What this settles

- Section of the documents or open decision affected: [18-ios-client.md](../architecture/18-ios-client.md), step 9, the camera in section 2 and its row
  in section 7; D-52 on an iPhone.
- Does the result contradict a document? No.
- Next step: rows 13, 15 and 16, and a headset (row 4).
