//! Several streams on the canvas, behind the window and end to end: two
//! members of a voice room of the real server in process share a screen with
//! sound, and a third watches both at once, by commands and by presses in the
//! strip of its window.
//!
//! What the third client receives is read from its engine: which streams it
//! decodes and whose. What it hears is read from virtual speakers, on which
//! each of the two has tones of its own.
//!
//! Nothing here opens a window, a screen, a camera or a graphics card: the
//! clients share small test patterns and run on the software codecs.

#![cfg(feature = "live")]

mod common;
mod live_support;

use core::time::Duration;
use std::sync::Arc;

use common::{Harness, own_window::Desk, strip};
use live_support::video::*;
use live_support::{Live, POLL, Setup, soon, sound};
use parties_audio::device::virtual_device::VirtualBackend;
use parties_ui::Command;
use parties_ui::model::{ShellState, StreamName, StreamSource, StreamView};
use parties_video::stream_audio::{SyntheticStreamAudio, SyntheticTone};

/// The frequencies the shares of the two have on the left.
const FIRST_HZ: f32 = 440.0;
const SECOND_HZ: f32 = 700.0;

/// How long nothing must happen for it to count as not happening: a stream
/// that is still watched delivers a dozen pictures in this time.
const QUIET: Duration = Duration::from_millis(500);

/// A client whose shares have a tone of `left_hz`.
async fn sharer(seed: u8, name: &'static str, left_hz: f32) -> Live {
    let tone = SyntheticTone {
        left_hz,
        ..SyntheticTone::DEFAULT
    };
    client_on(
        seed,
        name,
        host().with_stream_audio(Arc::new(SyntheticStreamAudio::new(tone))),
    )
    .await
}

/// Whose streams the engine of `live` receives the pictures of, and how many
/// it has decoded of each.
fn received(live: &Live) -> Vec<(u64, u64)> {
    let sessions = live.reader.engine().sessions.clone();
    let sessions = sessions
        .iter()
        .filter_map(|session| live.reader.session(session.id));
    let mut streams: Vec<(u64, u64)> = sessions
        .flat_map(|session| session.video_diagnostics().watched.clone())
        .map(|stream| (stream.user_id, stream.stats.pictures_decoded))
        .collect();
    streams.sort_unstable();
    streams
}

/// Waits until the engine of `live` receives the pictures of the streams
/// `wanted` and of no other.
async fn receives(live: &Live, wanted: &[StreamName]) {
    let mut wanted: Vec<u64> = wanted.iter().map(|(owner, _)| owner.0).collect();
    wanted.sort_unstable();
    soon(async {
        loop {
            let now = received(live);
            let decoding = now.iter().all(|(_, pictures)| *pictures > 0);
            let whose: Vec<u64> = now.into_iter().map(|(user, _)| user).collect();
            if decoding && whose == wanted {
                return;
            }
            tokio::time::sleep(POLL).await;
        }
    })
    .await;
}

/// Waits until each of the two tones is heard, or not heard, as `wanted`
/// says of the first and the second.
async fn hears(speakers: &VirtualBackend, wanted: (bool, bool)) {
    let is = |level: f64, heard: bool| {
        if heard {
            level > sound::HEARD
        } else {
            level < sound::SILENT
        }
    };
    soon(async {
        loop {
            let _ = speakers.take_played();
            tokio::time::sleep(Duration::from_millis(300)).await;
            let played = speakers.take_played();
            let level = |hz: f32| sound::amplitude(&played, f64::from(hz));
            if is(level(FIRST_HZ), wanted.0) && is(level(SECOND_HZ), wanted.1) {
                return;
            }
        }
    })
    .await;
}

/// Waits until the one who shares is told that `count` watch.
async fn told_of(sharer: &Live, count: u32) {
    let me = sharer.state().me.user;
    sharer
        .until("how many watch", |state| {
            stream_of(state, me, StreamSource::Screen)
                .is_some_and(|stream| stream.watching == Some(count))
        })
        .await;
}

/// The pictures the window has of `stream` go on.
async fn moves(viewer: &Live, stream: StreamName, what: &str) {
    let drawn = numbers_on_show(&viewer.model, stream.0, stream.1, 4).await;
    assert_moving(&drawn, what);
}

/// Whether the window has a picture of `stream`.
fn drawn(viewer: &Live, stream: StreamName) -> bool {
    viewer.model.stream_surface(stream.0, stream.1).is_some()
}

/// Two who share a screen with sound each, and one who watches.
struct Three {
    /// The first who shares, and the one who watches.
    stage: Stage,
    sara: Live,
    /// Where the one who watches hears.
    speakers: VirtualBackend,
}

/// Brings the three into one room, on identities from `seed` on.
async fn three(seed: u8) -> Three {
    let speakers = VirtualBackend::null();
    speakers.record_playback(true);
    let viewer = Live::with(Setup {
        identity: Some(seed + 2),
        name: "Jonas",
        video: Some(host()),
        audio: Some(speakers.clone()),
        ..Setup::default()
    })
    .await;
    let stage = Stage::with(seed, sharer(seed + 1, "Mila", FIRST_HZ).await, viewer).await;
    let (mila, viewer) = (&stage.mila, &stage.jonas);
    let sara = sharer(seed + 3, "Sara", SECOND_HZ).await;
    let link = invite(mila).await;
    join(&sara, &link).await;
    sara.dispatch(Command::JoinRoom(stage.room));
    sara.until("the three of them in the room", |state| {
        own_room(state).is_some_and(|room| room.members.len() == 3)
    })
    .await;

    let shared_by = |live: &Live| screen_of(live.state().me.user);
    let (first, second) = (shared_by(mila), shared_by(&sara));
    share(mila, StreamSource::Screen).await;
    share(&sara, StreamSource::Screen).await;
    viewer
        .until("two shares with their sound", |state| {
            let sounds = |name: StreamName| stream_of(state, name.0, name.1);
            [first, second]
                .into_iter()
                .all(|name| sounds(name).is_some_and(|stream| stream.sound))
        })
        .await;
    Three {
        stage,
        sara,
        speakers,
    }
}

impl Three {
    /// The streams of the two.
    fn shared(&self) -> [StreamName; 2] {
        [&self.stage.mila, &self.sara].map(|live| screen_of(live.state().me.user))
    }

    /// Ends the test: nothing went wrong on the way.
    async fn stop(self) {
        self.stage.jonas.settled().await;
        for live in [&self.stage.mila, &self.stage.jonas, &self.sara] {
            assert_eq!(failures(&live.state()), [""; 0]);
        }
        self.sara.core.stop().await;
        self.stage.stop().await;
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_streams_are_watched_at_once_and_each_is_left_alone() {
    let three = three(90).await;
    let [first, second] = three.shared();
    let (mila, viewer) = (&three.stage.mila, &three.stage.jonas);
    let (sara, speakers) = (&three.sara, &three.speakers);

    // ----- Both at once: the pictures and the sound of each -----
    viewer.dispatch(Command::WatchStream(first.0, first.1));
    receives(viewer, &[first]).await;
    let kept = surface(&viewer.model, first.0, first.1).await;
    viewer.dispatch(Command::AddStream(second));
    receives(viewer, &[first, second]).await;
    moves(viewer, first, "the first of two").await;
    moves(viewer, second, "the second of two").await;
    hears(speakers, (true, true)).await;
    assert!(
        surface(&viewer.model, first.0, first.1).await == kept,
        "the first is on the surface it had when the second came"
    );
    told_of(mila, 1).await;
    told_of(sara, 1).await;

    // ----- One of them muted: the other is heard on -----
    viewer.dispatch(Command::SetStreamMuted(first, true));
    hears(speakers, (false, true)).await;
    viewer.dispatch(Command::SetStreamMuted(first, false));
    viewer.dispatch(Command::SetStreamVolume(second, 0));
    hears(speakers, (true, false)).await;
    viewer.dispatch(Command::SetStreamVolume(second, 100));
    hears(speakers, (true, true)).await;

    // ----- One on the whole screen: no pictures of the other, its sound
    // goes on -----
    viewer.dispatch(Command::SetStreamFullscreen(Some(second)));
    receives(viewer, &[second]).await;
    tokio::time::sleep(QUIET).await;
    assert!(!drawn(viewer, first), "nothing is drawn of the other");
    let whose: Vec<u64> = received(viewer).iter().map(|(user, _)| *user).collect();
    assert_eq!(whose, [second.0.0], "and nothing received");
    hears(speakers, (true, true)).await;
    // Who shares still counts a viewer: the sound is one.
    told_of(mila, 1).await;
    viewer.dispatch(Command::SetStreamFullscreen(None));
    receives(viewer, &[first, second]).await;
    moves(viewer, first, "the first, brought back").await;
    moves(viewer, second, "the second, back in its cell").await;

    // ----- One is left: only that one's data stops -----
    let kept = surface(&viewer.model, second.0, second.1).await;
    viewer.dispatch(Command::LeaveStream(first));
    receives(viewer, &[second]).await;
    told_of(mila, 0).await;
    hears(speakers, (false, true)).await;
    assert!(!drawn(viewer, first));
    assert_moving(&numbers(&kept, 4).await, "the one that stayed");
    told_of(sara, 1).await;

    // ----- One ends by itself, with another beside it -----
    viewer.dispatch(Command::AddStream(first));
    receives(viewer, &[first, second]).await;
    sara.dispatch(Command::ChooseShare(StreamSource::Screen));
    viewer
        .until("the stream that ended off the canvas", |state| {
            state.watching.streams.len() == 1
        })
        .await;
    receives(viewer, &[first]).await;
    hears(speakers, (true, false)).await;

    // ----- The canvas is left: nothing is received -----
    viewer.dispatch(Command::CloseStream);
    receives(viewer, &[]).await;
    hears(speakers, (false, false)).await;
    told_of(mila, 0).await;

    three.stop().await;
}

/// Presses the button `which` of the tile of `stream`, and waits until the
/// canvas is `then`.
async fn pressed(
    (viewer, window): (&Live, &mut Harness),
    stream: StreamName,
    which: &str,
    then: &[StreamName],
) {
    let (owner, source) = stream;
    let tile = format!("strip-stream-{}-{}", owner.0, source.slug());
    window.pass();
    strip::press(window, &tile, which);
    viewer
        .until("what the press asked for", |state| {
            let canvas = state.watching.on_canvas();
            canvas.map(StreamView::name).eq(then.iter().copied())
        })
        .await;
    window.pass();
}

/// The window of the one who watches, on the live client: each press goes
/// through the client to the server and back into the strip.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_buttons_of_the_strip_watch_one_add_one_and_leave_one() {
    let three = three(100).await;
    let [first, second] = three.shared();
    let viewer = &three.stage.jonas;
    let mut window = Harness::on_model(viewer.model.clone(), false);
    viewer.dispatch(Command::WatchStream(first.0, first.1));
    receives(viewer, &[first]).await;

    pressed((viewer, &mut window), second, "add", &[first, second]).await;
    receives(viewer, &[first, second]).await;
    told_of(&three.stage.mila, 1).await;
    told_of(&three.sara, 1).await;
    pressed((viewer, &mut window), first, "button", &[second]).await;
    receives(viewer, &[second]).await;
    told_of(&three.stage.mila, 0).await;
    hears(&three.speakers, (false, true)).await;
    // "Watch" takes the place of the other.
    pressed((viewer, &mut window), first, "button", &[first]).await;
    receives(viewer, &[first]).await;
    hears(&three.speakers, (true, false)).await;
    told_of(&three.sara, 0).await;
    // From its own window it comes back by the strip, and the last one that
    // is left gives the room its tiles again.
    viewer.dispatch(Command::PopOutStream(first));
    let apart = |state: &ShellState| state.watching.apart().count() == 1;
    viewer.until("the stream in its own window", apart).await;
    pressed((viewer, &mut window), first, "button", &[first]).await;
    pressed((viewer, &mut window), first, "button", &[]).await;
    receives(viewer, &[]).await;
    assert!(!window.exists("stream-strip") && window.exists("streams-grid"));
    three.stop().await;
}

/// Two of three streams are in windows of their own: each gets its pictures,
/// and goes on when the other closes.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn streams_in_windows_of_their_own_go_on_beside_each_other_and_after_one_closed() {
    let three = three(110).await;
    let [first, second] = three.shared();
    let (mila, viewer) = (&three.stage.mila, &three.stage.jonas);
    start_camera(mila).await;
    let camera = (first.0, StreamSource::Camera);
    let is_shared = |state: &ShellState| stream_of(state, camera.0, camera.1).is_some();
    viewer
        .until("the camera beside the shares", is_shared)
        .await;
    let mut desk = Desk::new(Harness::on_model(viewer.model.clone(), false));

    viewer.dispatch(Command::WatchStream(second.0, second.1));
    for stream in [first, camera] {
        viewer.dispatch(Command::AddStream(stream));
        viewer.dispatch(Command::PopOutStream(stream));
    }
    let apart = |count: usize| move |state: &ShellState| state.watching.apart().count() == count;
    viewer.until("two in windows of their own", apart(2)).await;
    receives(viewer, &[first, second, camera]).await;
    for stream in [first, second, camera] {
        moves(viewer, stream, "one of three").await;
    }
    hears(&three.speakers, (true, true)).await;
    desk.pass();
    assert_eq!(desk.streams(), [first, camera]);
    for window in &mut desk.windows {
        window.pass();
        assert_eq!(window.pictures(), 1, "{:?}", window.stream);
    }

    // The main window goes elsewhere: what it draws is not received, and the
    // windows go on.
    viewer.dispatch(Command::ShowChat);
    receives(viewer, &[first, camera]).await;
    moves(viewer, first, "in its window").await;
    moves(viewer, camera, "in its window").await;

    // One is closed: it is received no more, and the other is as it was.
    let kept = surface(&viewer.model, camera.0, camera.1).await;
    desk.of(first).click_control("pop-out-close");
    viewer.until("one window", apart(1)).await;
    desk.pass();
    assert_eq!((desk.streams(), desk.opened), (vec![camera], 2));
    receives(viewer, &[camera]).await;
    hears(&three.speakers, (false, true)).await;
    assert_moving(&numbers(&kept, 4).await, "the one that stayed");
    assert_eq!(desk.of(camera).pictures(), 1);
    three.stop().await;
}
