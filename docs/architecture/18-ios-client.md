# 18 — The iOS client

The plan for Phase 6 of [10](10-migration-plan.md): what is there, what is missing, and steps that can each be shown.
Written on 2026-12-23 from the code and from documentation. Later that day the engine was built for iOS and a first
window ran in the simulator ([spike 016](../spikes/016-ios-first-window.md)), and then the engine with a connection to
a server ([spike 008](../spikes/008-ios-connection.md)). The application itself, `apps/parties-ios`, is written since
2026-12-24. Since 2026-12-25 it runs in the simulator with silent sound
([spike 013](../spikes/013-ios-client-in-the-simulator.md)); on 2026-12-26 it ran on an iPhone
for the first time ([spike 019](../spikes/019-ios-first-iphone.md)). "Seen" is
from our code or from the source of a dependency at the version in `Cargo.lock`, "read" is from a document, "tried" is
from the spikes, "assumed" is none of them.

The rules of the client stay: lurq draws every screen, the engine knows nothing of the window, and everything the user
does is a `Command`.

## 1. Survey

### What the workspace has for `aarch64-apple-ios` and `aarch64-apple-ios-sim`

| Part | State |
|---|---|
| `parties-proto`, `-perm`, `-identity`, `-media`, `-transport`, `-l10n` | No code for one system that matters here (seen). They build as they are (tried) |
| `parties-encdec` | The VideoToolbox backend is under `target_vendor = "apple"`, and the choice of backends knows iOS (seen). OpenH264's build names iOS (seen). `rav1d` builds without its assembly. In the simulator OpenH264 decoded a stream, because VideoToolbox offers no decoder there ([spike 013](../spikes/013-ios-client-in-the-simulator.md)). On an iPhone VideoToolbox is asked first, and that has not run; nothing was encoded on iOS |
| `parties-core` | Builds the system's video for iOS too since 2026-12-27: its cameras and the machine's codecs (section 2, "The camera"); built, not run. Before it was a host with test patterns, which built for the simulator and for the device and was enough to watch (tried) |
| `parties-video` | The camera of macOS and iOS is one module since 2026-12-27, `source::apple`; ScreenCaptureKit and AppKit are beside it for macOS alone. For iOS it is written, not run (section 2, "The camera"). What the window does with the camera of a phone is shared with Android ([08](08-client-design.md) section 5.8 and 6) |
| `parties-audio` | A backend of our own on the voice-processing unit, with the audio session (`device::ios`, since 2026-12-24; section 2). `cpal` is not used: its iOS host is on the RemoteIO unit, without echo cancellation, and leaves the audio session to the application (seen). The question for the microphone and the real-time priority of the worker are those of macOS. Builds for the simulator and for the device; its rules are tested on computers with a unit and a session that are not real. **Nothing of it has run on iOS** |
| `parties-store` | SQLite is that of iOS since 2026-12-27 (section 2). The keystore is the Keychain, through the store `protected` of the crate we use on macOS: the only one for iOS, and it needs a signed application (read, its documentation). An entry is written with the access "after first unlock, this device only" (seen), because with the default a reconnect behind a locked screen may not sign in (assumed). The keystore of `parties-store` kept the identity in the simulator over a second start (tried) |
| `parties-ui` | Everything is laid out for a window of at least 1020 x 640; the stream view already takes `CVPixelBuffer`s on Apple (seen). The layout for a phone is in `components/phone` since then (section 2). The text family falls back to the generic `sans-serif` (seen). Builds for the simulator, and its text is drawn (tried) |
| `parties-desktop` | The composition (engine, database, feed of the window) is in the desktop application and cannot be used by a phone (seen). The rules for cues, notifications and links from outside are in `parties-shell` since 2026-12-24, for every client, and the composition of a phone is in `parties-phone` (section 2), which `parties-ios` uses. Both ran in the simulator; cues were not heard and notifications not shown there |
| C code | libopus through CMake, OpenH264, `ring`, and SQLite until 2026-12-27. All of it builds with Xcode's SDK (tried) |

### lurq

In use is 0.90.0, since 2026-12-28. The table was made with 0.85.0, and what was tried was tried with that; the run in the simulator
([spike 013](../spikes/013-ios-client-in-the-simulator.md)) was with 0.87.0. The text input of iOS (`app/winit_shell/ios_text.rs`) and
the clipboard outside Android are the same in all of them (compared). What 0.88.0 changed for iOS is when the next frame is asked for
after a video has left the window: a page that follows a video could stay half drawn before (seen in its source, not run on iOS). Nothing
of 0.90.0 is for iOS alone; a line with kana and Han gets all its letters from the Japanese font there too (seen in its source, not run).

| Need | State (seen in its source; what was tried says so) |
|---|---|
| Start | winit calls `UIApplicationMain` itself, with no delegate. A scene delegate of lurq's (`LurqSceneDelegate`) must be named in `Info.plist`; an application linked against the iOS 27 SDK without scenes ends at launch. A Rust program with a plain `main` starts this way, without Swift (tried) |
| Touch, safe area, keyboard, turning, haptics, frames above 60 Hz | There. The keyboard counts as part of the safe area. Size, safe area, taps and the height of the keyboard are right in the simulator (tried, with lurq's own tools instead of a finger) |
| Front and background, links, shortcuts | There, as `AppEvent`. Front and background arrive (tried) |
| Sheets, tabs, stacked pages, swiped rows, pull to refresh | Components of lurq |
| Files and photos | The system's document picker and photo picker |
| A phone on a desktop | `App::emulate` gives a window the size and safe area of a phone, and the mouse as fingers: the phone layout can be built and tested on Windows |
| Copying a text | `copy_to_clipboard` goes through `arboard`, which has no iOS and takes it for a Linux with X11. It is expected to compile and to fail when used. Copy and paste inside text inputs use the system's own pasteboard, and so does our clipboard (section 2) |
| Screen readers | Nothing for VoiceOver was found. The macOS part names `NSAccessibility`, the iOS part does not |
| Building | The renderer's texture is not `Send`, which stopped the build on macOS and iOS; lurq has that since 0.85.2, and 0.88.0 compiles for iOS as it is, for the simulator and for a phone (tried 2026-12-25). `wgpu-hal` 31.0.1 ends the program in the simulator unless one line of it is changed (tried); `packaging/macos/patch-wgpu-hal.sh` changes it, for the simulator alone |
| Systems | Its README supports "the latest release" of iOS only |

### The Mac

Xcode 27.2, the iOS 27.2 SDK, a simulator with iOS 27.0 and, since 2026-12-23, Rust's two iOS targets are installed.

### Version 1.x

It was an iPhone application for iOS 16.3 and later with the background mode `audio`, a choice of audio routes, no
CallKit and no camera. Its sources are in the branch `legacy`. Of its script for the archive the check of the debug
symbols is taken over, and since 2026-12-27 its identifier and its entry in App Store Connect (D-53 in [12](12-decisions.md)).

**What it leaves on a phone.** An update keeps the container and the keychain of the application (read). Read in the sources of 1.x, not seen on a phone:

| 1.x has | 2.0 has | Do they meet |
|---|---|---|
| Its database `Documents/parties.db`, with `-wal` and `-shm` beside it | `Library/Application Support/Parties/client.sqlite` | No: 2.0 looks for nothing in `Documents`, and starts as new |
| Nothing else in `Documents` | What the user saves, under a name that is free there | A file of that name that somebody sends becomes "parties (1).db"; nothing is written over |
| Nothing in the keychain | Entries of the service "Parties" | No |
| No setting of its own (`NSUserDefaults`) and nothing in `tmp`. Crash reports would keep a cache, but its script for the archive does not build them in | Two folders in `tmp`, found by their names | No |
| The answer to the question for the microphone | The same question | iOS keeps the answer (assumed), so whoever gave it to 1.x is not asked again |

**Known:** 1.x did not show `Documents` to anybody, and 2.0 does. After an update the application Files shows
`parties.db` under "On My iPhone / Parties", and so does a computer the phone trusts. It has the recovery phrase and the key of the identity of 1.x and the passwords of its
servers in the clear. For 2.0 these are worth nothing, because it makes another key of the same phrase. The client does nothing about it: there is to be no code for an earlier version.

**What testers are told:** whoever has 1.x on the phone deletes it before they install 2.0. That takes its folder with it, and the file. Who
that is besides the owner is question 9 of section 6.

## 2. How it is put together

```text
apps/parties-ios/
  src/            the program: its rules, which every system builds and tests
  src/ios/        what calls the system, and the start and the end; for iOS alone
  res/            Info.plist, the privacy manifest, the icon and the colour of the launch screen
  build.sh        builds the program as the App Store gets it: no folders of the Mac in it, its debug information beside it
  bundle.sh       puts a built program and these together into Parties.app
  sign.sh         signs a Parties.app for a phone, with the profile and the key of whoever runs it
  archive.sh      makes an Xcode archive of it, and has Xcode write the .ipa or send it
crates/parties-audio/src/device/ios/    a backend on the voice-processing unit, with the audio session
crates/parties-ui/src/components/phone/    the phone layout, for both phones
```

- **No Swift and no Xcode project.** lurq starts UIKit from a plain Rust `main`, as the first trial showed, and owns the
  life cycle: a program in another language would have nothing to do. The bundle is a folder with a few files, made by a
  script as on macOS. `parties-ios` is a member of the main workspace, because it uses the same lurq; on another system
  its program says that it is for iOS and ends.
- **The oldest iOS is 26, and the application is for iPhones alone.** It turns with the phone, but not upside down: on its
  side a watched stream fills it, which is the layout's doing (`components/phone/turning.rs`), as on Android.
  The window gives no size of its own on a phone: iOS would take a smaller one at its word and leave the rest black (tried).
- **The start**: the data directory, the keychain, the client of `parties-phone`, the window. Where one of them fails the
  window says one sentence (`run_message` of `parties-ui`), and the log says which.
- **The data** is in `Library/Application Support/Parties` and is kept out of the backups of the phone. The keys are in the
  keychain for this device only, so a backup restored on another phone would bring a database that names keys which are
  not there. Android does the same.
- **The pictures that are kept for the next start** are in `Library/Caches/Parties/pictures` and not beside the database, because they can be
  fetched again: iOS may delete what is in `Library/Caches` when it needs room, and it goes into no backup (read, Apple's reference of
  `NSCachesDirectory`). Apple's File System Programming Guide says that this is rare and never happens while the application runs (read, not tried);
  whether that covers a suspended one is not known. The files are sealed as on a desktop ([08](08-client-design.md), section 2). They have the protection
  every file of the application gets, as the database has: readable once the phone was unlocked after its start, also behind a locked screen (read, not tried). If iOS names no such directory, a
  line in the log says so and nothing is kept. If the whole folder goes while the client runs, what was shown stays in memory, and the next
  picture makes the folder again; until a picture that went is looked for on disk, or the next start, the count in the settings still has it.
  This was tested on Windows against a real server (`crates/parties-phone/tests/pictures.rs`) and not run on iOS.
- **Who looks**: the window is seen from "foreground" to "background" and attended only while "active". lurq tells these,
  and `StartOptions::on_app_state` hands them on, for every system that has them.
- **The end.** `UIApplicationMain` never returns, so nothing can come after the window. If iOS ends the application while it
  runs, it says so (`UIApplicationWillTerminateNotification`) and gives about five seconds (read, Apple's reference of
  `applicationWillTerminate`): the client leaves the room and closes its sessions and the database within three, on the
  main thread, for the process ends when that returns. An application that was suspended is ended without a word. Then the
  server gives up the session after thirty seconds of silence, and the database is whole, because SQLite's log is written
  so that it is at every moment. That the notification comes to an application with scenes, and that nothing of the stop
  needs the main thread, is assumed.
- **A secret in the window.** iOS takes a picture of an application that leaves the screen, for the list of the
  applications. While a recovery phrase or a join code is shown, a view in the dark colour of the window lies over it
  from "inactive" until "active". It hears of that from UIKit itself and not from lurq, which tells it a turn of the loop
  later. **iOS lets no application forbid a screenshot or a recording of the screen**, so on an iPhone, unlike on Android,
  the user can take a picture of their phrase, and so can a program that mirrors the screen.
- **The keyboard and a secret.** The fields of the recovery phrase and of the join code ask for the keyboards for addresses
  (`KeyboardKind::Email`, `Url`) and name no content. For these lurq turns off capitals, corrections and the check of
  spelling (seen, `ios_text.rs`). It has nothing to forbid a keyboard of another maker, which may learn what is typed, and
  iOS allows that only to an application with a delegate of its own; only a field that hides its text keeps them out.
- **The clipboard** is the general pasteboard of iOS, read when the user pastes in our own menus and pages. The menu iOS
  shows over a text field, and Cmd+C and Cmd+V, are lurq's text view, which uses the same pasteboard without asking us:
  the two agree in what they hold. They differ in the length of a paste, which only ours cuts at 32,768 characters.
- **The screen** stays lit while a stream is watched, and while the user's own camera is on, also in the sheet where only they see
  themselves: a phone that locks itself would end it (`Screen::stays_lit` in `parties-phone`). While one fills the phone, the status bar and the bar at the bottom
  go. Neither winit nor lurq hands that on, so the application replaces the two answers of winit's view controller, in the
  way lurq replaces its answer about the ways the phone may be turned.
- **The log** goes to the standard error of the program. iOS keeps that for nobody: it is read from a Mac that started the
  application (`xcrun simctl launch --console`, `xcrun devicectl device process launch --console`).
  It takes nothing of winit, as on Android (`log_rule.rs` of `parties-phone`): winit prints whole events, at 100 to 270 lines a
  second on an iPhone while something moved (seen 2026-12-26), and the event of a key has the text that was typed (read in its source).
- **Files that are sent.** The rules are `files.rs`, `question.rs`, `photos.rs` and `temporary.rs`, and are tested on every system; the
  calls are `ios/pickers.rs` and `ios/image_io.rs`. Photos and files were sent from the simulator ([spike 013](../spikes/013-ios-client-in-the-simulator.md))
  and not from an iPhone.
  - The client opens the pickers of iOS itself: a menu with the photo library and Files, and then one of the two. lurq has pickers too, and
    they are not used: by its source it never answers when one goes without a word, leaves out photos that could not be copied
    without saying so, and does not ask for the order of the choice. There is no camera in the menu: taking a photo comes later. The picker of photos runs outside of
    the application, which so needs no permission and no text for one (read, `PHPicker.h`).
  - Photos come in the order the user chose them, which the client asks for (`PHPickerConfigurationSelectionOrdered`), and no more than
    the message still takes. The picker of files knows no such limit: if more were chosen, the window says how many were taken. Folders cannot
    be chosen. Of a live photo the picture is sent.
  - **A photo from the library loses the place it was taken at.** ImageIO copies it without its position and without encoding it
    again (`CGImageDestinationCopyImageSource` with `kCGImageMetadataShouldExcludeGPS`), and the copy is read again to see that none is
    left. A type of file ImageIO cannot do that for goes as it is if it says no place, as a GIF, and as a JPEG if it does. By
    the header this does not find a place that a camera hides in notes of its own ("MakerNote") or an application in tags of its own.
  - **A photo in HEIC or HEIF becomes a JPEG**, because no other client shows it: upright, with a quality of 0.9, and at most 12.5
    million pixels (`MAX_JPEG_PIXELS`), so that its file stays below the 8 MB which clients show inside a message by themselves. It says nothing
    any more of the date and the camera. A photo of 48 megapixels gets smaller by this. The same is done with a HEIC that becomes the user's
    own picture, wherever it was chosen.
  - **Videos go as they are, with the place that may be in them, and so does everything that is chosen in Files**, a HEIC too: whoever
    wants to send the photo itself chooses it there. Whether something from the library is a photo or a video, the library says, and the
    name is not looked at: a video is never opened as a picture, and what the library calls a photo is never sent if it cannot be read.
  - A photo of more than 256 MB, and one that cannot be read, is left out with a word. So is one of more than 100 million pixels that would
    have to become a JPEG (`MAX_PHOTO_PIXELS`), because only for that it is decoded; a JPEG or PNG of more pixels is copied without its place
    and sent. One conversion is not interrupted by the end of the client, which does not wait for it.
  - What the library hands over is moved into a folder of the client in `tmp`, where the photos made of it are too; what is chosen in Files,
    iOS puts into `tmp` itself, and the client moves it into that folder too: no header says what happens to a copy when a second file of the
    same name is chosen while the first still waits to be sent. All of it stays until the next start, because the engine does not
    say when an upload was read for the last time; the start deletes these folders by their names, and nothing else. A copy that nobody will
    read, because it was one too many or a JPEG was made of it, goes at once. Whether it is ours is decided after links are resolved: `/var` is
    one to `/private/var` on macOS and, we assume, on iOS, so one path may have two spellings, and a link in our folders may lead out of them.
  - The client does not look whether there is room before it takes a photo. By then iOS has made the copy, and moving it takes none.
    The question itself is one Apple wants a reason for in the privacy manifest (E174.1, read), which is not given.
- **One answer to each question.** Whoever asked waits until iOS says how the menu or the picker ended: by the block of a button, by the
  delegate of the picker, or, for a sheet that is swiped down, by `presentationControllerDidDismiss:`, which by the header is not
  called for a sheet the program dismisses. The first word about a sheet counts and the others do not, so a sheet that goes after a
  choice takes nothing back, however long the photos take. No clock is involved: a photo in iCloud takes as long as it takes. What Apple does not
  say is whether anybody hears of a sheet that goes with its window. So whoever hears it is held by the sheet alone, and answers when iOS frees the
  sheet: the user is told that nothing could be opened. iOS frees a menu that was left and a picker that was swiped down or closed (tried); **that it frees
  one that goes with its window or that it refuses to show is an assumption.** A sheet on the screen and the
  `UIPresentationController` that presents it hold each other (read, `UIPresentationController.h`), and no header says who ends that. If nobody
  did, "Attach" and the button for the picture would do nothing until the next start. A sheet that UIKit refuses to show gets no such object
  from us: the client asks for it, to say where the menu hangs and to hear of a swipe, only once the sheet names who shows it. The menu does as
  soon as the call that shows it is back (tried), and by Apple's reference a popover may be set up then. A picker that a button of the menu opens does
  not yet (tried), so the client looks again when UIKit says that the sheet is shown. A photo whose loading iOS forgets counts as one that could
  not be read, in the same way.
  When the client stops, whoever waits is released at once, with the picker still open. The loading goes on until the process ends, which is within
  seconds: it answers with an `NSProgress` that can be cancelled, but no header says that this stops it.
- **The keyboard goes before a sheet comes.** The sheet takes it from the field, which loses the focus, and UIKit would bring it back after the
  sheet with no field that hears it (tried).
- **While the chosen photos are fetched the window says so**, with the card "Getting your files" over the composer, once that has taken 300 ms, and
  "Attach" is off. The delegate of the photo picker is the moment the user has chosen: `Sheet::has_photos` tells the open question
  (`Choices::choice_is_made` of `parties-phone`), and the answer follows with the last photo. What is chosen in Files is there with the answer.
  A picker that is left brings no card. How the state knows is in [08](08-client-design.md).
  A photo for the user's own picture shows nothing meanwhile, and "Attach" does nothing until it is here.
  The other way round "Change picture" does nothing while photos for a message are fetched: one question is open at a time.
- **No photo is taken for the user's own picture yet.** The window has the choice "Take a photo / Choose from photos" since Android's
  ([20](20-android-client.md) section 4, "A photo of oneself"; section 11 of `docs/design/specs/phone-people-and-you.md`) and shows it as soon as
  `takes_photos` in `src/files.rs` says yes. For that iOS needs: `FileService::photo`, which shows the system's own camera page, writes the photo into a file
  of its own (one of `temporary.rs`, so that a start deletes what is left) and says what became of it: `Ok(None)` when the user went back or has just
  refused the camera, `NoPhoto::NotAllowed` when it was refused before, `NoPhoto::NotOpened` when nothing opened; the window deletes the file. A yes only
  where a camera is there, so not in the simulator. The photo library at once for `FileRequest::Picture` where the camera is offered: the menu "Photo Library,
  Files" would ask the same thing twice. And a look at `Screen::dark_at_ear`: the page of the camera runs in our own process, and in a room that is heard at the ear a hand over the
  sensor would darken it, because the user's own camera in the room is off then.
- **Files that are saved** go into `Documents` without a question, under a name that is free there, by the rules Android has
  (`downloads.rs` of `parties-phone`). The application Files shows that folder as "On My iPhone / Parties", because of two keys in
  the `Info.plist`, and the window says so once in a run. The user may open, move and delete there what they like, and also sees
  the `.part` of a file that is on its way. The folder goes into the backups of the phone, and goes with the application.
- **Notifications** tell of a mention, of somebody who joins the user's room and of a stream that begins in it, while the user is not at the
  window: by the rules of `notices.rs` in `parties-phone`, which Android has too. They are made on the phone (`ios/notice_center.rs`), so they
  come only while the process runs, and take no entitlement, no key in the `Info.plist` and no entry in the privacy manifest. What each
  becomes is `notices.rs`, tested on every system. **None of it has run on iOS.**
  - Each of the three has a switch on the page "Notifications", and all are off in a new client, as on the desktop
    ([08](08-client-design.md) section 7). The page has no switch of a sound, for the client plays no interface sounds.
  - One for each party and kind, which the next takes the place of, and a thread for each party. A mention lights the screen up and makes the
    sound of the system; what happens in the room does neither (interruption level "passive"). Unlike on Android the user cannot turn the two
    on and off apart in the settings of the system, only in ours.
  - On a locked screen that hides previews stands what kind it is, and no name: each kind is a category of iOS with that text in place of the
    body, and the title is hidden with it (read, `UNNotificationCategory.h`). Whether previews are hidden is the user's setting; with
    "Always" the names stand on the locked screen. iOS is told of the categories before the first notification, and again when the language changed.
  - In the text of a notification iOS reads "%%" as "%" and takes out what else looks like a place for an argument (read, the reference of
    `body`), so a name with a "%" is written that way. The reference says nothing like that of a title, which is the name of the party.
  - While the user is at the window nothing is shown, and all that lie there go when they come back. An application in front of which the control
    centre lies is in the foreground for iOS, which then asks a delegate; it shows what the shared rule gives. The delegate is set before
    `UIApplicationMain`, because by the header it has to be there before the launch is over. A tap opens the application and does nothing else.
  - **iOS asks for the permission when the user turns the first of the three on**, at once, and never for a room (`permission.rs`): one of them is on, and the application is in front. While all are off nobody is asked. `parties-phone` says whether one is on
    (`NoticeDisplay::wanted`), after the turn of the window that changed it; "Do not disturb" changes nothing of it. The client asks once in a run.
    With a switch that is on since an earlier run it asks again at the start. iOS keeps the answer and asks nobody twice, so only a user who has
    not answered yet sees the question there, and the client writes nothing down. A refusal changes nothing else. **Known gap:** after a refusal the page of
    the settings is still there, its switches are on, and it does not say that nothing will come.
- **The bundle.** `bundle.sh simulator|device PROGRAM FOLDER [LICENCES]` checks for what the program was built, writes the version
  into the `Info.plist` (the one of the workspace, or `PARTIES_VERSION` and `PARTIES_BUILD`), for a phone also which Xcode it was made with, as Xcode does itself, puts the texts of the permissions beside it for each language
  (`l10n/<language>/ios-permissions.ftl`, [16](16-translation.md)), compiles the icon and the colour of the launch screen,
  and checks what came out. It signs with no identity. The simulator reads the entitlements from a section of the program
  ([spike 008](../spikes/008-ios-connection.md)), which the build puts there for the simulator alone. The identifier is
  `com.parties.ios`, the one of 1.x (D-53), and stands in `res/Info.plist` and nowhere else; Android has another.
- **The privacy manifest** gives Apple's reasons for two kinds of calls the program links: times of files (C617.1), and the clock that
  runs since the start of the phone (35F9.1). Looked up again on 2026-12-27 with `nm -u` in the release build: nothing of the settings
  (`NSUserDefaults`) and of the active keyboards is in it.
  No call for free space is in it either.
- **The database is the SQLite of iOS**, on iOS alone (`crates/parties-store/Cargo.toml`); every other client and the server carry their own. A SQLite of ours calls
  `statfs` and `fstatfs` to learn what kind of file system the database is on (seen in the program until 2026-12-27). Apple counts both as questions about free
  space, and none of its four reasons for those is true of us. An engineer of Apple says so of just this case
  ([forum, thread 861564](https://developer.apple.com/forums/thread/861564), read through a summary). `archive.sh` refuses a program that calls them.
  - **The version** goes with the system: 3.51.0 in iOS 26.5, in the simulator and in the files of an iPhone with 26.5.2 (read in both libraries, made from sources of 2025-06-12); 3.54.0 in the SDK
    of iOS 27.2. `rusqlite` without its own SQLite wants 3.45.3, and what our tables and statements need most is `STRICT`, of 3.37. All 36 functions of SQLite the program calls are in the library of 26.5 (compared).
  - **What Apple builds in another way** and we could have relied on, by the options in the library of 26.5: foreign keys are not on by themselves, and the store turns
    them on for each connection; there is no lock around a connection used by several threads at once, and the store asks for none and has one owner.
  - **Tried on the Mac**: the tests of `parties-store` against the SQLite of macOS 26.7, which is made from the same sources as that of iOS 26.5, all but the one of the keychain:
    `LIBSQLITE3_SYS_USE_PKG_CONFIG=1 cargo test -p parties-store`. The variable takes the library of the system in spite of `bundled`; no manifest changes for it.
- **The licences of others.** With the argument LICENCES `bundle.sh` puts that file into the bundle as `licences.json`, and `licences.rs` hands
  it to the window, which has it read when the user opens "Licences" under "About" ([08](08-client-design.md) says what is in it). Without the
  argument it says so and makes a bundle whose application offers no licences: right for a trial, not for one that is given to others.
  `cargo run -p parties-release -- licences ios --out FOLDER` writes the file ([11](11-quality-and-release.md), section 5.4), for a phone unless
  another target is named. It is made by hand before the bundle. Built, not run on iOS.
- **The signature for a phone.** `sign.sh APP [PROFILE]` signs that bundle with a development profile of whoever runs it: the one it is
  given, or the best of those Xcode keeps on the Mac. The program gets four entitlements, made from the profile: its identifier, the team,
  `get-task-allow` and a keychain group of its own. Then the signature is verified and the entitlements are read back. What does not fit is refused with a
  sentence. A signing that fails takes off all of the signature, an earlier one too; where it cannot, as in a folder that may not be written, it
  says that the bundle is not to be used. The script knows no team, and names none. Tried on a Mac with a made-up profile and a
  signature without an identity; **with a real profile and key it runs since 2026-12-26 ([spike 019](../spikes/019-ios-first-iphone.md)).**
- **The audio session belongs to `parties-audio`**, behind the seam `CallAudio` that Android has too: category, mode,
  routes, interruptions, a restart of the media services. The application makes an `IosBackend` and is told nothing;
  it says when it comes to the front (`Front`), so that a microphone which was refused behind a locked screen is
  tried within a second and not after its thirty, and whether iOS activates the session (`Activation`, the next point).
  The session is asked in this order: the permission (only for a microphone), the category, the activation, the route, the
  unit.
- **The voice room is a call of iOS**, through CallKit: iOS shows it on the locked screen and in the island, and "mute" and
  "end" there, on a headset or in a car act on the client. What CallKit is asked, told and answered is `voice_call.rs`, plain rules that
  are tested on every system; `ios/call_kit.rs` carries it out. **None of it has run on iOS.**
  - Entering a room is an outgoing call that starts by itself, without video, one at a time, and not in the list of recent calls. Nobody
    is ever called, and nothing rings. A call has one place for a name, so it is "room, party". Another room is another name of the same
    call, and a lost connection is nothing iOS hears of. A room entered while the last call still ends waits for that end.
    **Known:** nothing limits that wait. If iOS agreed to the end and never carries it out, the rooms after it have no call; each has its
    sound, from the backend after the five seconds below.
  - "End" in iOS stops the sound at once, before the server heard of it, and the window says nothing of that. Until the user is out of the room it
    has no new call, unless they press a room after the end, the same one or another: then the sound waits for iOS again, and the call begins when
    they are there. A room that was pressed before the end is over with it, for the end is the last press.
    **Known:** when the room pressed after the end belongs to another party and that one refuses, or the user leaves again, while the server of the first is still slow, a call
    begins for the room that was ended, and its sound with it: what the client hears is the same as when the user pressed that room again. It lasts until the
    first server answers the leave. A server that refuses the leave keeps the user in the room, and the window says that; the room is without sound and without a
    call then, until the user leaves it or goes to another. The server of this project has no reason to refuse one (read in its code).
    When one room is pressed before the end and another after it, and the task that watches the call sees neither the leave nor the moment between them
    (milliseconds, read in the code and not seen), the second press does not count as new: that room is without sound and without a call until the next press.
  - What the user does in iOS becomes an `Order`, as a button of Android's notification does. The client recognises the actions it asked for
    itself by their identifier, so nothing is sent back to where it came from. "Unmute" fails while a moderator muted the user, and every action
    fails after the client stopped. Each is answered in the call that brings it, so none is left without an answer.
  - A telephone call puts the room on hold: the sound stops, the user stays in the room and the server hears nothing of it. iOS takes the
    room back when the user ends the telephone call (assumed). When the other side hangs up, the room may stay on hold (assumed, from reports of
    developers), and the window has no button for that: the client then asks iOS to take it back, once `CXCallObserver` says that no other call is
    left. If iOS refuses, it asks again when the user presses or enters another room or comes to the window, and never while another call goes on.
    **Known:** the window says during a hold that Parties keeps trying to bring the sound back. It does not try then: iOS gives it back.
  - **iOS activates the session**, with the rank of a telephone call. The client is not to do it, and the session may not be active before (assumed,
    from reports of developers: iOS may then say nothing). So the sound is told from the press on the room, before a server answered, and again when it
    is over. The backend sets the category, waits in the place of the activation, and goes on the moment iOS says
    that the session is active: the audio thread asks for such news each round and not once a second. The window does not call that an error
    (`DeviceError::Awaited`).
  - The word may never come (assumed, from the same reports). **Five seconds** after it first asked the backend activates the session itself, as without CallKit: longer than a
    system that works takes, and short enough for a user who hears nothing not to leave. Chosen, not measured. After an interruption that is
    no call the wait begins anew. What the backend activated it gives back, and what iOS activated iOS ends.
  - A session iOS activated may be lost without a word, or the unit may not start in it. The backend then activates it itself, at once and
    without the five seconds: iOS says once for a call that it activated the session, so no word is on its way (assumed), and it is what the backend does
    without CallKit. If iOS says something later, that holds.
  - **When iOS refuses the call** the room goes on without one until it is left, the backend activates the session at once, and the user
    is told nothing. When iOS forgets the calls (`providerDidReset`) the client leaves a room that has one, as after "end" in iOS. A room
    without a call does not depend on iOS, and goes on.
  - **It is off where the region of the phone is mainland China**, and in the simulator (`call_rule.rs`); everything is as without CallKit then.
    That applications there may not use CallKit is read in a report of 2018-05-19 that quotes Apple's letter to developers
    ("apps cannot offer CallKit functionality in China", 9to5mac.com), not in a document of Apple. That it still holds, and that the region set in the phone is what counts, is
    assumed. That CallKit is of no use in the simulator is assumed too; the sound there stays the one that was tried.
  - The `Info.plist` has the background mode `voip` beside `audio`. By Apple's reference a request for a call is refused with `unentitled` most
    commonly because `voip` is missing there, and `CXError.h` has an error of its own for that. It takes no entitlement and no push.
- **One unit for both directions.** The seam `AudioBackend` opens capture and playback apart; the voice-processing unit
  is one unit with both. The backend shares it between the two streams. Its input is on only while a microphone is
  open, and can only be switched while the unit is not set up: a microphone that opens or closes leaves a short gap in
  what is heard. The rate is the one the unit says, and another rate of the hardware opens both streams again.
- **The camera** is the one of macOS (`parties-video`, `source::apple`): one module both build, with what a phone has to itself in
  `camera/ios.rs` and in three small rules that are tested on every system (`offered`, `reasons`, `upright`). **Written on 2026-12-27, and run on an iPhone the
  same day ([spike 020](../spikes/020-ios-camera-and-the-ear.md)): preview, sending and turning to the other camera work. Holding the phone another way and an interruption were not tried.** What is said here of iOS is read in Apple's headers where nothing else is said. The page is
  not here: it is the one of both phones ([08](08-client-design.md) sections 5.8 and 6).
  - **The button "Camera" is there where the phone has a camera** of those below. The client looks once, at the start, before the window
    (`VideoHost::has_camera`): it opens none and asks nobody. The log has "looked for a camera" with the time it took, because the start waits for it: 62 ms on an iPhone 15 Pro, once. The simulator has none, so
    the button is absent there.
  - **Which cameras.** The wide one at the front, then the wide one at the back, each with its side (`CameraSide`), and one on a cable, which has none.
    The names are those iOS gives them. The other lenses of the back are not offered. Listing them opens nothing and asks nothing.
  - **The picture stands upright however the phone is held**, also with its rotation locked: iOS says by how much the pictures of the camera that runs are
    to be turned to be level (`videoRotationAngleForHorizonLevelCapture`) and turns them itself. The angle is asked of that camera each time and
    not worked out, because it is another for the front than for the back. It takes neither the main thread nor a view. Four times a second the
    client looks whether it changed; what is seen of the moment iOS takes to turn a camera that runs is not known.
    Nor is it said whether the session counts as running in that moment, so one that does not run is left alone for three seconds after a turn (`upright::is_turning`).
    An interruption or an error that iOS names ends the camera at once then too.
    A turned phone gives a picture of the other shape, which goes the way of Android's: `SendConfig::upright_height`, and a new encoder with a keyframe.
    What is sent is never mirrored: the client takes the decision from iOS and says no. Mirroring one's own picture is the window's.
  - **The sound stays as it is.** The session of the camera has no microphone, and is told not to set the audio session of the program for a recording
    (`automaticallyConfiguresApplicationAudioSession`), which would be the default.
  - **The permission** is asked for when a camera is opened for the first time, and the opening waits for the answer, a minute at most. iOS asks once.
    A user who says no then is told apart (`NotAllowed`) from one who said it before (`NotAskedAgain`) and from a phone whose
    settings allow no camera (`Disabled`). The text is `camera` in `ios-permissions.ftl`.
    While the question is up the application is inactive and its window still shown, so the sheet and its opening stay. If the phone is locked meanwhile, or nobody answers
    for a minute, the sheet closes, and an answer that comes later opens nothing for long: **known gap**, a camera that is allowed after the phone was locked
    comes on for the moment it takes to open and goes off again, because an opening that waits for iOS is not taken back.
  - **The way to the settings** is `ios/phone_settings.rs`: the page of Parties in the settings of iOS (`UIApplicationOpenSettingsURLString`). It is offered to a user who said
    no before, and where the phone allows no camera at all (limits for a child, a managed phone), whose switch is elsewhere in the settings. **iOS ends an
    application whose permission is changed there** (known of iOS, not tried here), without a word to it. So the stay in the voice room is over, and the
    others see the user for up to thirty seconds more; a message that was not sent yet is lost, because drafts are in no database. The identity, the parties and
    the settings are kept. A user who comes back without a change finds everything as it was.
  - **When iOS takes the camera away** it says so with a notification and a reason, and the source ends with that: the application left the
    screen (`Closed`), another one has the camera (`InUse`), the phone is too hot or shows two applications at once
    (`Unavailable`). The first reason counts. An interruption that leaves the camera alone ends nothing. A session that is found standing still without
    a word, and not after a turn, is given half a second to say why, and is `Closed` after it. The source stops the session then, because iOS would start it again
    by itself when the interruption is over, and the user has to do that. What lies over the application for a moment ends the camera only if iOS ends it.
    The window turns the camera off as well when it is not shown any more ([08](08-client-design.md), "The camera of a phone"). Which of the two is first is not known:
    iOS takes the camera on a thread of its own, and lurq hands "background" on in the turn of the loop it came in. If iOS is first, the window still counts as shown, and the user
    is told with the reason of the camera instead of "Your camera was turned off.".
  - **A telephone call** that is taken puts Parties behind the call and the camera goes off with it. One that is taken in the banner of iOS leaves Parties in front: the room is on hold, and the
    camera goes on, because its session has no sound that the call could take. A FaceTime call takes the camera itself (`InUse`). All three are assumed.
  - **The mode** is chosen by the rule every client has (`choose_camera_mode`), from the modes of 16:9 the camera names, or from all where it
    names none of that shape. The rule alone takes the smallest picture that is high enough, which for 720 lines would be 1024 x 768 and not 1280 x 720 on a camera
    that has both. Of modes that are equal the first iOS lists is taken, and one that joins the pixels of the sensor (`videoBinned`) only where there is no other.
    How much of the sensor a mode sees is not looked at. The frame rate is fixed, also in the dark, as on a Mac.
  - **No copy** is made on the way to VideoToolbox of a picture that has the size of the share, is NV12 and is of BT.709. Another one is written anew first by VideoToolbox.
    The buffers are of a pool of the camera, and one that runs out of them gives no pictures: the client holds the newest, and three at most further on.
    How many iOS has is not said. The camera is asked for NV12 and for nothing else: the header of `videoSettings` names no key for Metal among those iOS takes.
    Nothing needs it today, for no picture of the camera goes to Metal: VideoToolbox encodes it, and copies it small for the window, into buffers of the client in the graphics
    memory and from there into memory. A window that is to draw the buffers of the camera itself needs them to be ones Metal reads. lurq draws nothing of a buffer that is not: it neither copies it nor tells the client
    (read, `create_macos_native_plane_texture` of 0.88.0).
  - The user's own picture is copied small for the window as on a Mac: at most 1280 x 720, or 720 x 1280 when it is upright. It is 1.4 MB a picture either way,
    at most seven of them (9.7 MB): four that VideoToolbox writes and three in memory. A picture of the usual 720 lines is copied at its own size.
  - iOS has no source for a screen or a window here, and the simulator has no camera (read), so there is nothing to share in it.
  - A photo taken with the camera, for the user's own picture or for a message, is not part of this. It follows.
- **What breaks opens again**, as on Android: an interruption closes the streams and the owner of the devices tries
  once a second, also after a refusal that depends on the background. An end that iOS never tells is found by asking
  for the sound every ten seconds, and a unit that calls nobody for three seconds is given up whatever it says.
- **A try must not harm what works**, nor go on for ever without a word (`device::ios::patience`). A microphone that is
  refused while the speakers run would stop them twice for each try, so it is tried again after thirty seconds, or when
  an interruption ends, the devices change or the application comes to the front. The window says meanwhile that the
  microphone is off, until it is back. After three units in a row that call nobody the next one waits thirty seconds too,
  and the window says that the sound is paused.
- **What hangs is left behind**: the thread of the devices waits a quarter of a second for a callback, and then never
  touches that unit again. The next stream makes a new one, and the log counts those that were left. After three the
  backend makes no other and lists no devices, which the window says, until the media services start anew.
- **The route**: a car (CarPlay) counts as a headset, so a call stays there. When iOS takes the sound from the device
  that was chosen, the client brings it back three times in a call, and then leaves it where iOS put it until the
  user chooses another device or the connected devices change. Where the sound goes, and what the user has to say in it,
  is the next part.
- **The software canceller and gain** are to be off on a phone, where the unit does the same. The settings are those of a
  computer, where both are off unless the user turns them on.
- **Noise suppression is that of the desktop**: the client carries the network of DeepFilterNet3 (D-47 in
  [12](12-decisions.md)), and voice activity goes by it. Its switch is on the page "Voice and audio" of the phone. It is built and linted for iOS and has not run there. Not known:
  whether an iPhone keeps up with it (a phone that is too slow is found out, and the microphone then passes as it is),
  what it takes of the battery, and what it does together with the suppression of the voice-processing unit.
- **What the phones share.** The layout knows neither iOS nor Android: it asks for the safe area, for "back", and for
  what the platform can do. What every client needs, a desktop too, is in `parties-shell`: when a change in a party is a
  notification, links from outside, and names of files. What only a phone needs is in `parties-phone`
  ([02](02-target-architecture.md) section 3), which `parties-android` and `parties-ios` use. On iOS it
  has run in the simulator. It has:
  - `client`: the engine, the client database and the window's feed put together, started and stopped. The application
    hands in its version, how long the client may take to stop, the keystore, the sound and the video;
  - `call`, `call_watch`, `orders`: which voice room the user is in, what a notification says of it, and what its buttons
    do. The display for the call is the only one that has to be there, because the same task carries out the buttons;
  - `notices`, `screen`, `secrets`: the other notifications, the screen while a stream is watched, and who may take a
    picture of the window. Each display may be absent; without the one for notices the window offers no settings for them;
  - `files`: a trait that answers what the window asks of files, puts a word into the window, and is told that the client
    ends. How a file is chosen is each application's own. Both use `choices` (the question that is open), `file_names`, and `downloads`
    (the place of a file that is saved);
  - `clipboard`, `links`, `zone`: texts, `parties://` links on their way into the window, the time zone;
  - `Services::licences`: how the file with the licences of others is read from the package: a file of the bundle, or an asset;
  - the texts of the notifications and of files, `l10n/en/phone.ftl` ([16](16-translation.md)).

  Of these `parties-ios` has all, the licences where its bundle has the file. Its display for the call is CallKit. A display
  may ask to be told that a call is coming (`CallDisplay::expect`), which only CallKit needs, and whether the settings want any notification
  (`NoticeDisplay::wanted`), which only iOS needs.

### Where the room is heard

The rule is one for every phone (D-52 in [12](12-decisions.md)); a computer knows nothing of it.

- **The default is a headset that is connected, and without one the ear.** The loudspeaker is taken by itself only by a phone that has no earpiece
  (`CallDevices::default_device`). On iOS the category is set without `DefaultToSpeaker` then, so that the sound of a voice chat ends at the
  receiver, and with it only while the loudspeaker is the device of the call. A headset that goes leaves the sound at the ear, also between the two looks of the client.
- **What the user chooses under "Sound" is for the stay in the room**, and is written nowhere. It ends with the room: when the user leaves it or goes to another,
  is put out, or the connection is lost for good. A session that comes back into the same room by itself goes on with the same stay. What is chosen on the way into a room is for
  that room. A headset that is connected takes the sound, whatever was chosen; when the device in use goes, the default takes it.
- **A phone has no saved output device**, and its settings have no row for one: the default and the choice for the stay decide. One that is in the
  database all the same is not asked for where the devices are those of a call (`Wanted::heard_on`). A computer goes by the saved one as before.
- **A stream the user opens is heard on the loudspeaker** when the room was heard at the ear, with sound of its own or without. When it is left or ends, the
  sound goes back to the ear, unless the user chose since: "Speaker" stays, "Phone" holds for that stream, and the next opening switches again. Another stream in its
  place is an opening. A headset is left alone; one that goes meanwhile leaves the sound at the ear. Another page, or the stream filling the phone or not, changes nothing.
  A stream that breaks off with the connection, or stands still, is neither an end nor an opening: the loudspeaker stays. The client does not watch by itself again
  after a lost connection, so once the session is back the watching is over, and the sound goes to the ear until the user presses "Watch".
- **The user's own camera does the same** while it is live in the room: not in the preview only they see, and not when the share was refused or did not begin. Any end of it is
  its end: the user, the background, another application, a moderator, the room, the connection. A lost connection ends every share and a session that is back brings none again, so the sound
  goes to the ear at once and not with the session. Turning to the other camera changes nothing. Who goes to a room of another party and comes back before their leave reached the
  first server finds the camera on there still, and the room loud, unless they chose on the way.
- **A stream and the camera are two reasons for one thing**: with both, the loudspeaker stays until the last of them ends, whichever came first. A choice of the user, or a headset that comes,
  ends both; a stream opened or a camera turned on after that is a new reason.
- **Where the rule lives**: `Stay` in `parties_core::audio`, a pure type. Not in the backend of the call: that one knows streams and devices, and a stream that is closed for a moment is no
  room that was left. The window tells it of a stream (`live/view/sound.rs`), because only the window knows what the user is watching. The session tells it of the camera
  (`session/video/share_rows.rs`), where the row of a share comes and goes, so that no end is missed and no page has to be open.
- **What the window shows** is the device the sound really goes to (`DeviceState::used`), and not the one that was asked for. The backend says of each change of the
  route that there is news, and the thread of the devices looks at once, not with the next second. It only looks: the client's own orders are such news too, so a
  device that did not open is tried again once a second as before, and at once only when the application said something of the activation (`News`).
- **"At the ear" is where the sound is**, not where it was sent: a headset that did not open, or from which the system took the sound for good, leaves it at the ear, and a stream that is
  opened then is loud. A device that was just chosen has three seconds to take the sound before the system counts as one that keeps it elsewhere (chosen, not measured).
- **What the user changes in the view iOS has of the call** counts as a choice made in the window, where it can be told from a move of the system: iOS gives the reason
  "override" for it (`AVAudioSessionRouteChangeReason`, 4) after the sound had arrived where the client sent it, and no other reason with it. **Known gap:**
  which reason that view gives was not seen on a phone. A change that comes with another one looks like a move of the system, and the client undoes it up to three times, as it
  does those. It cannot tell these two apart and does not guess. Assumed too: "Speaker" is chosen in the window, the category then has `DefaultToSpeaker`, and turning the
  loudspeaker off in the view of iOS may do nothing.
- **At the ear the screen goes dark**, as in a telephone call: the sensor is on (`UIDevice.proximityMonitoringEnabled`) while the user is in a voice room and the
  sound really goes to the ear, and off else, also while no sound is played at all. Off too while the user's own camera is on, in the sheet or in the room: nobody films
  with a phone at the ear, and a hand over the sensor would take their picture away. The rule is `Screen::dark_at_ear` in `parties-phone`, beside the light for a watched stream; what UIKit is told is `ios/screen.rs`.
- **CallKit** knows nothing of the route. By default iOS sends the sound of a call without video to the receiver, and now the client wants the same, so nothing moves as the
  call begins (assumed; before, the client had to move it to the loudspeaker).
- **The sound of a watched stream** goes through the same unit as the voices, so it is heard where the room is heard and cannot be sent elsewhere. That is why opening a stream moves the whole room.

**None of this has run on iOS.** The rules are tested on every system.

## 3. What a phone cannot do as a computer does

- **Outside of a voice room the system stops the application** soon after it leaves the screen. The connection ends
  after 30 seconds of silence. Messages and mentions do not arrive until the application is opened: that takes push
  notifications, and those take a relay run by the project ([09](09-feature-parity.md) section 9, question Q4).
  Notifications made on the phone itself work only while the user is in a voice room.
- **In a voice room** the background modes `audio` and `voip` are to keep the process and its network alive (assumed). That this holds for an hour
  behind a locked screen is what step 4 has to show. During a hold the client plays nothing, so `audio` alone gives no reason to keep it.
  Expected is that iOS lets it run on, because its call is still there (assumed). If it does not, the server gives the session up after
  30 seconds, and the client comes back into the room when it runs again.
- **The simulator** has no real microphone path, no echo and no locked screen worth measuring. Steps 3 and 4 need an
  iPhone, and an iPhone needs an application identifier and a development profile, which the owner makes.

## 4. Steps

Each ends in something to look at. A step starts when the one before was shown.

| # | Step | Shown by | Needs from the owner |
|---|---|---|---|
| 1 | **First window.** The program and its bundle, a lurq window with our theme and fixtures | A picture from the simulator, taken without its window; a report in `docs/spikes/` | Rust's iOS targets on the Mac, and leave to start a simulator. **Shown on 2026-12-23 with a probe, and on 2026-12-25 with the program and its bundle ([spike 013](../spikes/013-ios-client-in-the-simulator.md))** |
| 2 | **A connection.** Keychain, data directory, engine; joins a party on a test server and lists its rooms | A picture, and the log of the server | Leave for a simulator and a test server. **Shown on 2026-12-23 with a probe, and on 2026-12-25 with the program and the Keychain** |
| 3 | **Voice.** The voice-processing unit; first in the simulator with silent devices, then on an iPhone. **On an iPhone since 2026-12-26 ([spike 019](../spikes/019-ios-first-iphone.md))**: microphone and speaker open in a room. Echo, headsets and the change between them are still to be tried | Two people hear each other; echo over the loudspeaker is judged by ear | An iPhone, the identifier and the profile; leave for the microphone |
| 4 | **Voice in the background.** Locked screen, a phone call in between, headphones in and out, Wi-Fi to mobile data | An hour without a drop, from the log | Time with the phone. With and without CallKit: a telephone call that the user ends and one that the other side ends, both behind a locked screen |
| 5 | **The phone layout**, drawn in Mazok in `design/parties-phone.mazok`: three directions for the main screens (tabs as in November; one party with voice as a sheet; room and chat together), then every screen of the chosen one. **The owner chose the tabs; their screens are drawn** | The drawings | A look at the screens |
| 6 | **The layout built**: parties, rooms, chat, voice, settings; built and tested on Windows as an emulated phone first | Pictures at three sizes, then the simulator. Gone through in the simulator on 2026-12-25 | — |
| 7 | **Watching**: decoding with VideoToolbox, one stream filling the screen, turned sideways, several at once. One stream was watched in the simulator, upright and turned, on 2026-12-25 | A stream from a computer on the phone, with frame rate and temperature after 30 minutes | — |
| 8 | **Being a good application**: CallKit, files and photos in the chat, notifications in a voice room, links, copying a text. Written since 2026-12-24, CallKit since 2026-12-25. Files, photos, links and copying work in the simulator. On an iPhone the owner tried the locked screen in a room and says that it works; notifications have not been seen | A checklist gone through on the phone, with the call on the locked screen, in the island, on a headset and in a car | An answer about CallKit in China: whether the client is offered there, and whether the region of the phone is the right thing to go by |
| 9 | **The camera.** Written since 2026-12-27 (section 2): what is under the page, and the page of both phones hung in. **On an iPhone since 2026-12-27 ([spike 020](../spikes/020-ios-camera-and-the-ear.md))**; rows 13, 15 and 16 are still to be tried | A picture on another client; rows 12 to 16 of the trial below | Leave for the camera |
| 10 | **TestFlight**: signing, archive, privacy manifest, the workflow on GitHub. The scripts are written since 2026-12-27 ("To TestFlight" below). **2.0.0 (1) was sent the same day, and 2.0.0 (3) on 2026-12-28, which went to App Review the same day**; there is no workflow | A build in TestFlight | The entry of 1.x in App Store Connect (D-53), the profile, the word for each upload |

Step 5 depends on no other and can start as soon as it is known where to draw. Steps 7 to 9 can change places.

After the first version: sending the screen (ReplayKit), push notifications, iPad, passkeys and hardware keys.

### The first trial on an iPhone

Done for the first time on 2026-12-26 with Xcode 27.2, and with the camera on 2026-12-27; what was tried and what is still open is in
[spike 019](../spikes/019-ios-first-iphone.md) and [spike 020](../spikes/020-ios-camera-and-the-ear.md).

**The profile.** Where applications were put on the phone from this Mac before, a profile that fits may be there already
(seen): run `sign.sh` first, it says if there is none. Then, once (not tried): connect the phone and turn its developer mode on. In Xcode make an empty iOS App project with the
identifier `com.parties.ios`, choose your team, and press "Run" once. Xcode then registers the phone and the identifier, and makes the
certificate and the profile (assumed). It has to be the team 1.x belongs to, for the identifier is taken by that one. Xcode may
make a profile for any identifier instead, which `sign.sh` takes too.

**Build, sign, start**, in a terminal on the Mac itself: signing takes the unlocked login keychain, and over SSH it fails
(seen). In release, because the load and the battery of a debug build say nothing.

```sh
export IPHONEOS_DEPLOYMENT_TARGET=26.0
cargo build --release -p parties-ios --target aarch64-apple-ios
cargo run -p parties-release -- licences ios --out target/ios/licences
sh apps/parties-ios/bundle.sh device target/aarch64-apple-ios/release/parties-ios target/ios target/ios/licences/licences.json
sh apps/parties-ios/sign.sh target/ios/Parties.app
xcrun devicectl list devices                     # the identifier for PHONE below
xcrun devicectl device install app --device PHONE target/ios/Parties.app
xcrun devicectl device process launch --console --terminate-existing --device PHONE com.parties.ios 2>&1 | tee -i target/ios/parties.log
```

Parties takes the place of the empty application (assumed). **The log** is the standard error of the program, so it is in that terminal and the
file beside the bundle, and nowhere else: started with a finger, the application leaves none. Ctrl+C there goes to the application and is
expected to end it. Whether iOS suspends an application that a Mac started like any other is not known, so row 8 is done once more with a
start by finger.

The trials up to 2026-12-27 had the identifier `app.parties.client`. That application stays on the phone beside this one, with its own identity
and parties, until it is deleted by hand; while both are there, which of them opens a `parties://` link is not known.

**What to try**, in this order: rows 1 to 4 in one go at the Mac, then those that take a second person or time. What is only assumed about each is in section 7.

| # | Do | Should be seen |
|---|---|---|
| 1 | Start, make an identity, end the application and start it again | The window with its text and safe area; the second start knows the identity (Keychain) |
| 2 | Join a party with a join code | Its rooms and its chat |
| 3 | Enter a voice room, answer the question for the microphone, talk with a second client | One question, for the microphone, and none for notifications; both hear each other. The log has "whether iOS is told of the voice room" with `tells=true` |
| 4 | Without a headset, hold the phone to the ear. Then rest a finger on "Sound": the loudspeaker, back to the phone, a headset in and out. The same change in the view iOS has of the call. Open a stream and leave it | First at the ear, and the screen goes dark there and only there; the sound and the icon of "Sound" follow each time; the headset takes the sound and leaves it at the ear; what was changed in the view of iOS stays; the stream is loud and the ear has the room after it. Over the loudspeaker the other side hears no echo of itself |
| 5 | Lock the phone in the room; mute, unmute and end there | The call with room and party on the locked screen; mute is seen by the other client; "end" leaves the room |
| 6 | Take a telephone call in the room twice: one you end, one the other side ends. Once more with a Bluetooth headset, after "Phone" or "Speaker" was chosen beside it | The room is on hold and comes back by itself, both times. A headset that drops out for a moment during the telephone call counts as newly connected afterwards and takes the sound again; whether it drops out at all is to be seen |
| 7 | Watch a stream for 30 minutes, upright and turned | "watched stream" in the log: a `decoder` that begins with VideoToolbox and not OpenH264, `fps_decoded` near `fps_received`; the phone does not get hot |
| 8 | Ten minutes in the background: in a room, then outside of one | In the room the talk goes on. Outside the server ends the session, and the application connects again when it is opened |
| 9 | Send a photo and a file, save one that came | The other client shows them, the photo upright; the saved file is in Files under Parties |
| 10 | Turn "Mentions" on in the settings, on the page "Notifications". Then, in a room, with another application in front, let somebody mention you | iOS asks for notifications as the switch goes on, once, and not at the next start; one notification with sound; a tap opens Parties |
| 11 | Half an hour in a voice room with the phone locked: once on the cable for the log, once without it for the battery | "noise suppression works" in the log and no warning after it; how much the battery lost and how warm the phone is |
| 12 | In a room, tap "Camera" and allow it, look at yourself, turn round with the button on the picture and back, press "Start camera"; talk on. Then tap the lit "Camera" | One question, with our text, over a sheet that says "Starting the camera". Then your picture, upright, the front one as in a mirror, with "Only you see this", and nothing at the other client yet. After "Start camera" the button is lit and your tile shows you; the other client sees you upright, with text in the picture readable and not mirrored; the voice goes on, in the headset where one is in use. Without one it is at the ear up to "Start camera", also while you look at yourself, and on the loudspeaker from then on; the icon of "Sound" says so, and turning to the other camera does not move it. How long the voice is away as it moves is to be heard. The second tap ends the camera at once, the sign of iOS for it goes, and the ear has the room again. The log has "looked for a camera" with the time it took, and "the camera runs" with the mode |
| 13 | With the front and with the back, hold the phone upright, on its left side, on its right side and upside down, and turn it while it runs; once with the rotation of the phone locked. Without a headset, hold a hand over the top of the phone, in the sheet and in the room | The other client sees the picture upright each time, and how long it stands still while it turns. Your own tile turns with it. "the picture of the camera was turned" with the angle, once for each turn. Whether "the camera stands still while its picture is turned" is there too, and how often. The screen does not go dark under the hand, and does again once the camera is off |
| 14 | While it is sent, turn to the other camera and back, ten times, with the button on your tile | The stream stays the same for the other client; no turn takes longer than a second or two, and the button is pale meanwhile. The front one is a mirror for you, the back one is not |
| 15 | While it runs: pull the control centre and the notifications down; take no telephone call that comes; take one in the banner; lock the phone; go to another application; open the camera of the phone; take a FaceTime call. Come back after each of the last four, once at once and once after ten seconds. Then lock the phone with the sheet open | The first two and the call that is not taken change nothing, or the log has "the system interrupted the camera" with a reason. What the call in the banner does to the camera is to be seen. After the last four the stream is over for the other client, without a picture that stands still, and the talk goes on; Parties says once that your camera is off ("Your camera was turned off.", or why, if iOS was quicker than the window: write down which), the button is not lit, and the camera does not come on by itself. The sheet is gone, without a word. Before that, leave the sheet open and touch nothing for longer than the phone takes to lock itself: it does not |
| 16 | The first part before row 12, for iOS asks once: tap "Camera", lock the phone while iOS asks, unlock it and refuse. Tap "Camera" again, press "Open settings", allow it there and come back. At another time half an hour of camera in a room | The sheet goes without a word; the second time it says "Parties may not use the camera". The page of Parties in the settings opens. iOS is expected to end Parties as the switch moves: it starts anew, outside of the room, with everything else kept, and the camera works. Pictures at the rate that was chosen all the time, from the numbers of the stream; how warm the phone gets |
| 17 | With a second person who may read reports, on a phone too if there is one. Hold a message of the other and choose "Report", tap the note and write, send; then the same from a tap on the person. The other: "…" on the page of the party, "Reports", open one, "Go to message"; the tab "Parties", open the same report again, "Delete message", then "Dealt with"; on the second report "Kick" or "Ban". Go back once with the swipe from the edge at each step. Once more with the size of the text turned up in the settings of iOS as far as it goes | The field stays over the keyboard while it is written into, and "Send report" can be scrolled to; "Report sent." is said once. The other sees a point on "…" and the number beside "Reports" without doing anything. The tab "Parties" shows the list where it was. A swipe puts the sheet away first, then the report, then the list. The question before "Kick" and "Ban"; after it the person is gone. The sheet and the rows of the list grow with the text; the heads, the strip and the tabs do not (known) |

### To TestFlight

Written on 2026-12-27. The first four commands need no key and no account; the last is the owner's, **in a terminal on the Mac itself**: it takes the unlocked login
keychain and the account that is signed in to Xcode.

```sh
python3 .github/scripts/set_version.py 2.0.0      # what the program says of itself; "git restore Cargo.toml Cargo.lock apps/parties-android" takes it back
sh apps/parties-ios/build.sh
cargo run -p parties-release -- licences ios --out target/ios/licences
PARTIES_VERSION=2.0.0 PARTIES_BUILD=1 sh apps/parties-ios/bundle.sh device target/aarch64-apple-ios/release/parties-ios target/ios target/ios/licences/licences.json
sh apps/parties-ios/archive.sh check target/ios/Parties.app target/aarch64-apple-ios/release/parties-ios.dSYM target/ios
```

- **`check` writes `target/ios/Parties.ipa` and sends no build. `upload` in its place sends it, and nothing else does.** With both Xcode asks
  Apple for the certificate and the profile of the App Store and makes in the account what is missing (`-allowProvisioningUpdates`).
- **`set_version.py` comes first.** The version the program shows is compiled in, and `PARTIES_VERSION` changes the bundle alone. `build.rs` writes it into a section of the program,
  and `archive.sh` refuses one that says another version than its bundle. Without `PARTIES_VERSION`, as for a trial, both have the version of the workspace.
- **The number of the build** is a higher one for each upload of a version. App Store Connect refuses another: "must be greater than the previously uploaded version" (a text in Xcode 27.2, read). The version is higher than the one App Store Connect has; 1.x was 0.1 with build 1 in its sources.
- **What is refused**, before anything is signed: the version 0.0.0, a bundle without `licences.json`, a program with folders of a user
  of the Mac in it or one that calls `statfs`, one that was not optimized (the compiler says so in the debug information), and debug information of another program or without our own code.
  The same goes for a check whose tool fails, and for an application or debug information that lies in the archive of an earlier run, because that one goes first, with `Parties.ipa` and the log.
- **When Xcode fails**, no line of it is printed: it names people, teams and accounts in many ways. The script says where the log is, and which of five known causes it speaks of: no account in Xcode, no
  permission, no profile, a number of the build that is not higher, an identifier of another team. The patterns are texts of Xcode 27.2 (read in its files); none was seen in a real failure.
- **The folders.** A usual release build has 2,424 texts with a path below `/Users/`, nearly all of them source files in cargo's folder, some of C code, a few of our own
  repository or the toolchain. `build.sh` gives these folders short names, for Rust and C, and none is left (tried).
- **The debug information.** `build.sh` sets in its environment what the release of the client for macOS sets ([11](11-quality-and-release.md) section 5.8): line tables,
  packed into `parties-ios.dSYM`, and taken out of the program. The profile in `Cargo.toml` stays as it is, so no other program changes. The one for the iPhone has
  95.30 MB with it, and the folder 340 MB. Before, both measured with a SQLite of ours, it had 97.09 MB with it and 97.15 MB without. `dsymutil` leaves out units without a folder, so the repository is called `/parties` in it and not nothing (tried).
- **The archive** has the program signed for development, as one of Xcode's own; Xcode signs it anew for the App Store. It names the team and who signed, as Xcode's does,
  so it is not handed on, and neither is `target/ios/xcodebuild.log`.

| | State on 2026-12-27, Xcode 27.2 |
|---|---|
| `build.sh`; the bundle with 2.0.0 and 1 and without both; wrong versions refused | Run on the Mac |
| `set_version.py` with 2.0.0 before a build for the iPhone; the section of the program says 2.0.0 | Run on the Mac. The program was not started |
| `archive.sh`: each refusal, a tool that fails, both words, a signing and an export that fail, each known cause and an unknown one; the archive with its `Info.plist` and the UUID of its debug information | Run on the Mac with stand-ins for `sign.sh`, `codesign` and `xcodebuild` |
| Signing under `com.parties.ios`, `check` and `upload` with 2.0.0 (1) | Run by the owner on the Mac. The exported file has a valid signature of Apple Distribution, `beta-reports-active` and no `get-task-allow`; Xcode said "Upload succeeded" |
| What App Store Connect says of the build after it was processed, and an installation from TestFlight | Build 3 was taken and is installed from TestFlight on two iPhones (App Store Connect, 2026-12-28) |
| What App Store Connect has under `com.parties.ios` | There is an entry the team of the owner may send to: the upload was taken. Version 0.1 is in TestFlight, with two internal testers and an external group of seven (seen on 2026-12-28) |

## 5. What the App Store asks for

What is missing, drafts of the page and of the answers are in [app-store](../app-store/README.md). From the review guidelines, read on 2026-12-23:

| Rule | For us |
|---|---|
| 1.2, content of users | A way to filter, a way to report with an answer in good time, a way to block a person, and a published contact. Decided on 2026-12-27 (D-54): members report to the administrators of their server, and there is no blocking and no filter. Apple may still insist on both |
| 2.1, completeness | The reviewer needs a party they can enter: a server of ours with two join codes, a member's and an administrator's |
| 2.5.4, background | Background work only for what it is meant for; voice is named there |
| 5.1.1, accounts | An application that makes accounts must be able to delete them (seen in a summary only). We make none (D-54). Leaving a party has its server delete the membership |
| Encryption | We bring our own TLS and QUIC, so the declaration of 1.x ("no non-exempt encryption") is not taken over. See below |

**Encryption**, from Apple's pages, read on 2026-12-27, the second through a summary:

- The key `ITSAppUsesNonExemptEncryption` in the `Info.plist` answers a question. Without it App Store Connect asks it at every new version, and a build may
  stand as "Missing Compliance" until it is answered.
- Encryption of the system alone is exempt. "An industry standard algorithm, not provided within the Apple operating system" is our case (rustls and ring,
  in QUIC). For it Apple asks for the French declaration of encryption, and only if the application is distributed in France. The American
  classification (CCATS) is asked for with proprietary algorithms only.
- Apple does not say whether our case is YES or NO, nor anything of open source or of a difference between internal and external testers.

**It is a declaration of the owner, so the key is not there**, and they answer in App Store Connect. Once they have, it may go into `apps/parties-ios/res/Info.plist`,
which is its only place. The first release
goes without France, and the declaration there is started at once (2026-12-28, `docs/app-store/README.md` section 5).

## 6. Questions for the owner

| # | Question | Proposed |
|---|---|---|
| 1 | The oldest iOS | iOS 26: lurq promises only the newest, and one version back is what we can still try |
| 2 | iPad | Not in version one. An iPhone application starts on an iPad in a window; a layout of its own comes later |
| 3 | What version one can do with pictures | Watch streams and cameras. Its own camera right after the first TestFlight build, its own screen after launch |
| 4 | Which iPhone the trials run on | — |
| 5 | Messages while the application is closed | Not in version one: it takes a relay run by the project, for Android too |
| 6 | Reporting and blocking | Answered on 2026-12-27 (D-54): reports to the administrators of a server, no blocking |
| 7 | Where the phone screens are drawn, and which direction | Answered on 2026-12-23: in Mazok; tabs |
| 8 | The identifier of the application | Answered on 2026-12-27 (D-53): `com.parties.ios`, the one of 1.x, whose entry in App Store Connect 2.0 takes over |
| 9 | Who has 1.x from the App Store or TestFlight, besides the owner. The update leaves them a file with the old recovery phrase in Files (section 1, "Version 1.x") | Seen on 2026-12-28: six external testers without names have 0.1. The description for testers says that 2.0 starts anew; nobody can be written to one by one |

Answers are in [12](12-decisions.md) as D-43 and D-53.

## 7. Risks

| Risk | Answer |
|---|---|
| lurq on a phone: it draws and takes touch and text there ([spike 019](../spikes/019-ios-first-iphone.md)). It warned of rows that leave a hole while a chat is scrolled; whether that is seen, and the battery, are not known | A fast scroll through a long chat, and row 11 of the first trial |
| The voice-processing unit changes the volume of other sound, and gives its own sample rate | Step 3, on a real phone, before the layout is built |
| The backend for the sound was written from Apple's headers and guides. Assumed, and to be tried in step 3: the unit plays with its input off and does not make iOS ask; the order of the loudspeaker, the preferred microphone and the category moves the sound between loudspeaker, earpiece and headset; without `DefaultToSpeaker` the sound of the unit ends at the receiver; a change in the view iOS has of the call comes with the reason "override" alone; `UIDevice` takes the order for the sensor at any time and gives the screen back when it is taken back at the ear; the notification of an interruption, deprecated in iOS 27, still comes; asking for the sound during a telephone call is refused and disturbs nothing; the list of the inputs stays the same when only the route changes, and a device that goes is missing there by the poll after its notification; a car lists its microphone among the inputs; three seconds are enough for a unit to call for the first time; a new unit works beside one that hangs (`kAudioUnitErr_MultipleVoiceProcessors` says that some platforms refuse it); how long the gap is when a microphone opens | Step 3 with a list of these, on a real phone |
| When both directions keep failing and no interruption is told, the call is given up a second after the last try and begun again by the next (`CALL_LINGER` in `call/live.rs`). Each begin and end may stop and start the music of another application (assumed) | Step 3: music plays in another application while the sound of the client is refused, for example behind a locked screen; judged by ear and from the log |
| By the header a program may activate its session in the background only as the one that is now playing (`AVAudioSessionErrorCodeCannotInterruptOthers`). So after a telephone call behind a locked screen the sound may not come back until the user opens the application: the client tries once a second and is refused (assumed, from the header) | Since 2026-12-25 iOS activates the session for a call of CallKit, which is written and has not run. Without CallKit the gap stays: in China, in a room whose call iOS refused, and when iOS does not say that it activated the session. Step 4, with a telephone call behind a locked screen |
| CallKit was written from Apple's headers and reference (iOS 27.2). Read: the delegate is held weakly and called on the queue it was given; the answer to a request comes on the queue of the controller; a request iOS agrees to comes back as an action to perform; an action whose time is over is not to be answered; no date is "now". Assumed, and to be tried on a phone: an action comes back with the identifier it was asked with; the category is set by the time iOS activates the session, or may be set after; the unit starts in a session iOS activated, with the rate and period that were wished before; iOS says that the session is not active for every hold and every end; an interruption that comes with a hold is over when iOS activates the session again; five seconds are enough; "end" in iOS leaves the room before anything is heard again; a call that is asked for and ended at once leaves nothing on the screen; iOS shows a name of two names whole; asking for the hold to end when no other call is left disturbs nobody; an application that ends with a call leaves none behind; `CXCall.UUID` of our call is the identifier it was asked with, by which the client tells the calls of others from its own; no interruption is told after "end" in iOS, of which the window would say that the sound is paused; the question for the microphone and the one for notifications come while the first call starts | The same list as for the sound: a room entered, left and changed from the window and from the locked screen, mute from each side, a moderator's mute, a telephone call ended by either side and one of more than 30 seconds, a phone set to China. Also a room entered right after another was left: the client allows one group of calls (`maximumCallGroups`) and asks for the second call in the callback that carries out the end of the first, so iOS may answer `MaximumCallGroupsReached`, and that room goes without a call. And a room entered while the session the backend activated itself is still active: whether iOS says then that it activated the session for the new call |
| Known gaps of the sound in rare states of the device, found in review and left open. A unit that calls nobody only while its input is on keeps the speakers silent too, though they alone would play. After a third unit that hangs, a microphone may stay off until the user joins again or chooses a device, if the media services start anew within a second. An input that falls silent while the output runs is not noticed, and the window says nothing. No test covers that a unit that worked for a while clears the count of those that stood still. That a refused microphone comes back at once after unlocking is tested without a phone only | Step 3 shows whether iOS ever does this, before anything is built for it |
| The application was written from headers, Apple's reference and the source of lurq and winit. The views over a secret are in the picture iOS takes (tried in the simulator). Assumed: every window of the application is found through its scenes; the replaced answers of winit's controller are asked for again when the application says so; iOS reads the clipboard for us without holding the main thread; the notification of another time zone comes after a journey; Apple's rule about backups holds for all that is in the folder; the assembly of the AV1 decoder runs on every iPhone with iOS 26; 1 MB of stack is enough for the window on the main thread | An iPhone, with a list of these |
| Files and photos were written from the same. Seen in the simulator: a picker can be shown from the block of a button of the menu; the menu of an iPhone looks right; a swipe is told by one of the two delegates; the picker of files goes by itself after a choice; iOS frees a menu that was left and a picker that was swiped down or closed; a sent photo has no place. Assumed: iOS frees what goes with its window and what UIKit refused to show; the menu hangs right on a wide screen; iOS puts copies from Files into `tmp/com.parties.ios-Inbox`; the library hands over a type that is asked for by the name of its family ("public.image"); ImageIO says of real photos of an iPhone what its headers say, and the copy without a place has none; a JPEG of 12.5 million pixels is below 8 MB for nearly all photos; a photo of 100 million pixels can be decoded in the memory iOS gives | The same list, with photos of the phone itself, a live photo, a video and a photo that is in iCloud alone |
| Notifications were written from the same. Assumed, and to be tried in the simulator first: the delegate may be set, and the notifications of an earlier process taken away, before `UIApplicationMain`; iOS shows the question over the page of the settings, and after an answer gives it back in a later run without a question; a notification that arrives as the user comes to the window goes to the delegate or is taken away with the others; one that is shown right after the others were taken away stays, though by its reference iOS takes them away on another thread; the categories are there when the first notification needs them; the sound of a mention is heard while the voice-processing unit runs, and does not disturb the call; a passive notification leaves a locked screen dark; a "%" in a title is shown as it is | The same list, with two parties, each kind, a locked screen with previews and without, the control centre over the window, a tap with the application open and closed, and each answer to the question |
| The camera of iOS was written from Apple's headers and the bindings of `objc2`, and ran on an iPhone for half a minute ([spike 020](../spikes/020-ios-camera-and-the-ear.md)). Seen there: the angle may be set for a phone held upright, the turned pictures are taken by the encoder in hardware, the client finds the cameras in 62 ms, and the call goes on beside the camera. Still assumed: the rotation coordinator knows how the phone is held when it is made, and not a moment later; it may be asked from another thread than the main one, with no layer; the angle may be set while the session runs, and holds the pictures up for a moment only; the turned pictures keep their colours; every front camera is found as a wide one; the mode that is set stays although the session has settings of its own; a telephone call that is not taken leaves the camera alone; the number of an error for "the media services were reset" (-11819), which the bindings lack; iOS always says why within half a second; whether a session counts as running while its pictures are turned, and if not, that three seconds are enough; the buffers of the camera are in an `IOSurface` and can be read by Metal, though nobody asked for it, so that VideoToolbox reads them without a copy of its own; four held buffers starve no camera; a fixed rate in the dark is bright enough; the application stays in front while iOS asks for the camera, and comes back to it without having been in the background; iOS says "inactive" before it takes the camera of an application that leaves; a phone whose limits allow no camera still lists it; the page of the settings opens. The question of iOS holds up the preview for as long as it is open, a minute at most | Rows 12 to 16 of the first trial |
| The SQLite of iOS is another one than we test with everywhere else, and changes with the system. Assumed: iOS 26.0 to 26.4 have 3.51.0 too, whose sources are older than iOS 26.0; it gives the files of the database the protection every file gets; App Store Connect asks for no reason for calls inside of a library of iOS. On an iPhone it opened the database of an earlier build ([spike 020](../spikes/020-ios-camera-and-the-ear.md)) | The tests of `parties-store` on a Mac against each new version |
| iOS kills an application that uses too much memory or processor time in the background | The window is to draw nothing while it is not seen; whether it does on iOS is measured in step 4. So is the load of a voice room itself, of which a debug build in the simulator took about 30 % of a core |
| A screen reader cannot use the application | Known gap of lurq on iOS. Put upstream; it is not promised for version one |
