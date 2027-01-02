use parties_audio::device::Direction;
use parties_audio::device::virtual_device::VirtualBackend;

use super::*;

mod plugins;

fn output(backend: &VirtualBackend) -> CueOutput {
    let devices = backend.clone();
    CueOutput::start(Box::new(move || {
        let clock = devices.clone();
        CueDevices {
            backend: Box::new(devices),
            pace: Some(Box::new(move |frames| clock.advance(frames))),
        }
    }))
    .expect("a thread")
}

/// Waits until the virtual speakers have played something audible.
fn heard(backend: &VirtualBackend) -> f32 {
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut peak = 0.0_f32;
    while Instant::now() < deadline && peak < 0.01 {
        std::thread::sleep(Duration::from_millis(5));
        for sample in backend.take_played() {
            peak = peak.max(sample.abs());
        }
    }
    peak
}

#[test]
fn a_cue_reaches_the_speakers_and_the_device_closes_after_it() {
    let backend = VirtualBackend::null();
    backend.record_playback(true);
    let output = output(&backend);
    assert_eq!(backend.opened(Direction::Playback), 0, "nothing played yet");

    output.play(Cue::Mute, 1.0);
    assert!(heard(&backend) >= 0.01, "the cue is audible");
    assert_eq!(backend.opened(Direction::Playback), 1);

    // A second cue while the first still sounds uses the same stream.
    output.play(Cue::Unmute, 1.0);
    assert!(heard(&backend) >= 0.01);
    assert_eq!(backend.opened(Direction::Playback), 1);
    output.stop();
    // Stopped: nothing more is played, and asking is harmless.
    output.play(Cue::Deafen, 1.0);
    let _ = backend.take_played();
    std::thread::sleep(Duration::from_millis(50));
    assert!(backend.take_played().is_empty());
}

#[test]
fn a_device_at_another_rate_gets_the_cue_resampled() {
    let backend = VirtualBackend::null();
    backend.set_rates(48_000, 44_100);
    backend.record_playback(true);
    let output = output(&backend);
    output.play(Cue::JoinChannel, 1.0);
    assert!(heard(&backend) >= 0.01);
    output.stop();
}

#[test]
fn at_volume_zero_the_cue_is_silent() {
    let backend = VirtualBackend::null();
    backend.record_playback(true);
    let output = output(&backend);
    output.play(Cue::Mute, 0.0);
    let deadline = Instant::now() + Duration::from_millis(300);
    let mut peak = 0.0_f32;
    let mut frames = 0;
    while Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(5));
        for sample in backend.take_played() {
            peak = peak.max(sample.abs());
            frames += 1;
        }
    }
    assert!(frames > 0, "the stream ran");
    assert!(peak < 1e-6, "and played silence: {peak}");
    output.stop();
}

#[test]
fn the_ring_is_kept_ahead_of_the_first_callback_and_of_the_period() {
    // 40 ms for WASAPI's usual period of 10 ms, and for a device that
    // does not say: 30 ms for the first callback, two ticks more.
    assert_eq!(target_frames(48_000, Some(480)), 1_920);
    assert_eq!(target_frames(48_000, None), 1_920);
    // Three periods of a device that takes more at a time.
    assert_eq!(target_frames(48_000, Some(1_024)), 3_552);
    // Never more than the ring holds, less 10 ms.
    assert_eq!(target_frames(48_000, Some(4_800)), 4_320);
}

#[test]
fn a_cue_plays_whole_through_callbacks_as_wasapi_makes_them() {
    use parties_audio::constants::volume_position_to_gain;

    let backend = VirtualBackend::null();
    backend.record_playback(true);
    let bank = Arc::new(SoundBank::embedded().expect("the cues"));
    let mut mixing = Mixing {
        player: CuePlayer::new(Arc::clone(&bank)),
        block: vec![0.0_f32; MAX_FRAMES * 2],
        resampled: vec![0.0_f32; RESAMPLED_FRAMES * 2],
        dropouts: DropoutLog::new(DROPOUT_LOG_INTERVAL),
    };
    let mut devices: Box<dyn AudioBackend> = Box::new(backend.clone());
    let mut device = open_device(&mut *devices).expect("the virtual speakers");
    mixing.player.play(Cue::JoinChannel);
    let now = Instant::now();
    assert!(serve(&mut device, &mut mixing, now, &mut None));
    assert!(device.started);
    // Filled before the start: the first callback takes the whole
    // buffer of WASAPI, a little more than two periods.
    assert_eq!(device.stream.samples.queued(), 1_920 * 2);
    backend.advance(1_056);
    // Then a period at a time, the thread looking after each.
    let cue = bank.samples(Cue::JoinChannel);
    while !mixing.player.is_idle() {
        assert!(serve(&mut device, &mut mixing, now, &mut None));
        backend.advance(480);
    }
    // What is left of it in the ring.
    backend.advance(device.stream.samples.queued() / 2);
    assert_eq!(device.stream.samples.stats().underflow(), 0);
    assert_eq!(mixing.dropouts.flush(), None, "nothing ran dry");
    // What was played is the cue, from its first sample, without a gap.
    let played = backend.take_played();
    let gain = volume_position_to_gain(1.0);
    assert!(played.len() / 2 >= cue.len());
    for (index, &sample) in cue.iter().enumerate() {
        assert_eq!(played[index * 2], sample * gain, "frame {index}");
    }

    // A device held up past what was queued ran dry, and says so: the
    // first time at once, then together with what follows, at most
    // every interval.
    for _ in 0..2 {
        assert!(serve(&mut device, &mut mixing, now, &mut None));
        backend.advance(2_400);
    }
    assert!(serve(&mut device, &mut mixing, now, &mut None));
    assert_eq!(device.underflow_seen, 2 * 480 * 2);
    let dropouts = mixing.dropouts.flush().expect("the second dropout");
    assert_eq!(dropouts.count, 1);
    assert_eq!(dropouts.lost_ms(), 10);
}

#[test]
fn a_burst_of_cues_is_bounded() {
    let backend = VirtualBackend::null();
    let output = output(&backend);
    for _ in 0..(CUE_QUEUE * 8) {
        output.play(Cue::UserJoined, 1.0);
    }
    output.stop();
}

#[test]
fn a_device_that_is_gone_is_given_up_and_the_next_cue_opens_one() {
    let backend = VirtualBackend::null();
    backend.record_playback(true);
    let output = output(&backend);
    output.play(Cue::JoinChannel, 1.0);
    assert!(heard(&backend) >= 0.01);
    backend.set_stream_status(Direction::Playback, StreamStatus::Lost);
    // Nothing says when the thread has seen it, so it is asked until it has.
    let deadline = Instant::now() + Duration::from_secs(10);
    while backend.opened(Direction::Playback) < 2 {
        assert!(Instant::now() < deadline, "no other device is opened");
        output.play(Cue::Mute, 1.0);
        std::thread::sleep(Duration::from_millis(5));
    }
    let _ = backend.take_played();
    assert!(heard(&backend) >= 0.01, "the next cue is audible");
    output.stop();
}

/// The virtual speakers, opened and not started, and a cue that waits.
fn playing(backend: &VirtualBackend) -> (Open, Mixing) {
    let bank = Arc::new(SoundBank::embedded().expect("the cues"));
    let mut mixing = Mixing {
        player: CuePlayer::new(bank),
        block: vec![0.0_f32; MAX_FRAMES * 2],
        resampled: vec![0.0_f32; RESAMPLED_FRAMES * 2],
        dropouts: DropoutLog::new(DROPOUT_LOG_INTERVAL),
    };
    let mut devices: Box<dyn AudioBackend> = Box::new(backend.clone());
    let device = open_device(&mut *devices).expect("the virtual speakers");
    mixing.player.play(Cue::JoinChannel);
    (device, mixing)
}

/// A headset that becomes the default while a cue plays does not cut it.
#[test]
fn a_changed_default_does_not_end_a_cue() {
    let backend = VirtualBackend::null();
    let (mut device, mut mixing) = playing(&backend);
    let now = Instant::now();
    assert!(serve(&mut device, &mut mixing, now, &mut None));
    backend.set_stream_status(Direction::Playback, StreamStatus::Invalidated);
    assert!(serve(&mut device, &mut mixing, now, &mut None));
    for status in [StreamStatus::Lost, StreamStatus::Failed] {
        backend.set_stream_status(Direction::Playback, status);
        assert!(!serve(&mut device, &mut mixing, now, &mut None));
    }
}

#[test]
fn the_time_a_device_takes_to_start_is_not_held_against_it() {
    let backend = VirtualBackend::null();
    let (mut device, mut mixing) = playing(&backend);
    // As if everything since had been the start.
    let before = Instant::now()
        .checked_sub(STALLED)
        .expect("the machine runs longer");
    assert!(serve(&mut device, &mut mixing, before, &mut None));
    assert!(serve(&mut device, &mut mixing, Instant::now(), &mut None));
    // Nor when the first callback came before the start returned.
    backend.advance(480);
    assert!(serve(&mut device, &mut mixing, before, &mut None));
    assert!(serve(&mut device, &mut mixing, Instant::now(), &mut None));
}

#[test]
fn a_device_that_takes_nothing_any_more_is_given_up() {
    let backend = VirtualBackend::null();
    let (mut device, mut mixing) = playing(&backend);
    let start = Instant::now();
    let almost = STALLED - Duration::from_millis(1);
    assert!(serve(&mut device, &mut mixing, start, &mut None));
    assert!(serve(&mut device, &mut mixing, start + almost, &mut None));
    // It was slow and is not gone: the time begins anew.
    backend.advance(480);
    let woke = start + almost;
    assert!(serve(&mut device, &mut mixing, woke, &mut None));
    assert!(serve(&mut device, &mut mixing, woke + almost, &mut None));
    assert!(!serve(&mut device, &mut mixing, woke + STALLED, &mut None));
}
