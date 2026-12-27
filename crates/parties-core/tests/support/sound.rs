//! Synthetic sound for the tests of voice, of music and of the sound of a
//! share: a tone for a virtual microphone, and how much of a tone a virtual
//! pair of speakers played.
//!
//! No test compares samples: between the microphone and the speakers lie
//! a lossy codec, a jitter buffer and two clocks. What survives all of
//! them is the energy at the frequency that was sent, so that is what is
//! measured.

use core::f64::consts::TAU;
use core::future::Future;
use core::panic::Location;
use core::time::Duration;

use parties_audio::device::virtual_device::VirtualBackend;

use super::{STEP, soon};

/// The rate of the virtual devices.
pub const RATE: f64 = 48_000.0;

/// The amplitude of the test tones: loud enough to open the gate, far
/// from clipping.
pub const TONE_AMPLITUDE: f32 = 0.3;

/// An amplitude at a tone's frequency above which the tone was played.
/// A tone of [`TONE_AMPLITUDE`] comes out of the mixer at about twice
/// that, even with gaps: this is a tenth of it.
pub const HEARD: f64 = 0.05;

/// An amplitude below which there is nothing at a frequency: what the
/// codec leaves next to a tone is far below it.
pub const SILENT: f64 = 0.01;

/// `seconds` of a sine of `hz`, mono at 48 kHz.
pub fn tone(hz: f64, seconds: f64) -> Vec<f32> {
    let samples = (seconds * RATE) as usize;
    (0..samples)
        .map(|n| (f64::from(TONE_AMPLITUDE) * (TAU * hz * n as f64 / RATE).sin()) as f32)
        .collect()
}

/// The amplitude of the component of `hz` in the left channel of what was
/// played, see [`level`].
pub fn amplitude(stereo: &[f32], hz: f64) -> f64 {
    level(stereo, 0, hz)
}

/// The amplitude of the component of `hz` on one channel (0 left, 1 right) of
/// what was played: interleaved stereo at 48 kHz. 0 for nothing.
///
/// It is the correlation with a sine and a cosine of that frequency over
/// the whole block, which is one bin of a Fourier transform. A tone that
/// runs through the block gives its amplitude; one that runs through half
/// of it gives half.
pub fn level(stereo: &[f32], channel: usize, hz: f64) -> f64 {
    let frames = stereo.len() / 2;
    if frames == 0 {
        return 0.0;
    }
    let (mut sine, mut cosine) = (0.0_f64, 0.0_f64);
    for (n, frame) in stereo.chunks_exact(2).enumerate() {
        let phase = TAU * hz * n as f64 / RATE;
        let sample = f64::from(frame[channel]);
        sine += sample * phase.sin();
        cosine += sample * phase.cos();
    }
    2.0 * sine.hypot(cosine) / frames as f64
}

/// The [`level`] of each piece of 50 ms.
fn levels(stereo: &[f32], channel: usize, hz: f64) -> Vec<f64> {
    let pieces = stereo.chunks_exact(2 * 2_400);
    pieces.map(|piece| level(piece, channel, hz)).collect()
}

/// The mean [`level`] of pieces of 50 ms. Sound that a late thread leaves out
/// or conceals moves the phase of a tone: in the level of a whole second what
/// is before and after cancels, here one piece is spoiled. It falls with every
/// piece that does not hold the tone.
pub fn presence(stereo: &[f32], channel: usize, hz: f64) -> f64 {
    let pieces = levels(stereo, channel, hz);
    if pieces.is_empty() {
        return 0.0;
    }
    pieces.iter().sum::<f64>() / pieces.len() as f64
}

/// The [`level`] of the piece of 50 ms in the middle: a piece that a late
/// thread left silent, or whose tone a concealed frame moved, does not change
/// it while most pieces hold the tone.
pub fn steady(stereo: &[f32], channel: usize, hz: f64) -> f64 {
    let mut pieces = levels(stereo, channel, hz);
    if pieces.is_empty() {
        return 0.0;
    }
    pieces.sort_by(f64::total_cmp);
    pieces[pieces.len() / 2]
}

/// What the virtual speakers are handed during `time`, from now.
pub async fn listen(devices: &VirtualBackend, time: Duration) -> Vec<f32> {
    let _ = devices.take_played();
    tokio::time::sleep(time).await;
    devices.take_played()
}

/// Waits until the speakers play more than `least` of each of two tones, one
/// on the left and one on the right. Says what they played when they do not.
#[track_caller]
pub fn hears(
    devices: &VirtualBackend,
    [left_hz, right_hz]: [f64; 2],
    least: f64,
) -> impl Future<Output = ()> {
    let step = Location::caller();
    async move {
        let mut heard = Vec::new();
        let both = async {
            loop {
                let played = listen(devices, Duration::from_millis(300)).await;
                let left = presence(&played, 0, left_hz);
                let right = presence(&played, 1, right_hz);
                heard.push([left, right]);
                if left > least && right > least {
                    return;
                }
            }
        };
        let in_time = tokio::time::timeout(STEP, both).await.is_ok();
        assert!(
            in_time,
            "{step} waited for {least} of each tone and heard {heard:.3?}"
        );
    }
}

/// Waits for a second of what the speakers play that satisfies `wanted`, and
/// returns it: on a machine that is busy a second with gaps says nothing.
#[track_caller]
pub fn hears_a_second(
    devices: &VirtualBackend,
    wanted: impl Fn(&[f32]) -> bool,
) -> impl Future<Output = Vec<f32>> {
    soon(async move {
        loop {
            let played = listen(devices, Duration::from_secs(1)).await;
            if wanted(&played) {
                return played;
            }
        }
    })
}

/// What there is in what was played that silence has not: some of one of two
/// tones, on either side, or any other sound. `None` for silence. Speakers
/// that were handed no samples say nothing, so that is not silence.
fn sound_in(stereo: &[f32], tones: [f64; 2]) -> Option<String> {
    if stereo.is_empty() {
        return Some("no samples".to_owned());
    }
    for (channel, hz) in [0, 1]
        .into_iter()
        .flat_map(|side| tones.map(|hz| (side, hz)))
    {
        let level = level(stereo, channel, hz);
        if level >= SILENT {
            return Some(format!("{level:.4} of {hz} Hz on channel {channel}"));
        }
    }
    let peak = peak(stereo);
    (peak >= 0.02).then(|| format!("a peak of {peak:.4}"))
}

/// Waits until the speakers play nothing of two tones, nor anything else, for
/// `time`: what was on its way has run out, however late. Says what they
/// played when they do not fall silent.
#[track_caller]
pub fn falls_silent(
    devices: &VirtualBackend,
    tones: [f64; 2],
    time: Duration,
) -> impl Future<Output = ()> {
    let step = Location::caller();
    async move {
        let mut heard = Vec::new();
        let silence = async {
            while let Some(sound) = sound_in(&listen(devices, time).await, tones) {
                heard.push(sound);
            }
        };
        let in_time = tokio::time::timeout(STEP, silence).await.is_ok();
        assert!(
            in_time,
            "{step} waited for {time:?} of silence and heard {heard:?}"
        );
    }
}

/// Checks that the speakers play nothing of two tones, on either side, nor
/// anything else, for `time` from the first samples they are handed: on a
/// machine that is busy these may take a while.
#[track_caller]
pub fn hears_nothing(
    devices: &VirtualBackend,
    tones: [f64; 2],
    time: Duration,
) -> impl Future<Output = ()> {
    let step = Location::caller();
    let _ = devices.take_played();
    let first = soon(async {
        loop {
            let played = devices.take_played();
            if !played.is_empty() {
                return played;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    });
    async move {
        let mut played = first.await;
        tokio::time::sleep(time).await;
        played.extend(devices.take_played());
        if let Some(sound) = sound_in(&played, tones) {
            panic!("{step} heard {sound}");
        }
    }
}

/// The largest sample of what was played: 0 when nothing at all was.
pub fn peak(stereo: &[f32]) -> f32 {
    stereo
        .iter()
        .fold(0.0, |peak, sample| peak.max(sample.abs()))
}
