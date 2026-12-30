use std::time::Duration;

use super::*;
use crate::held::Holding;

const ACTIVITY: ActivityId = 7;
const MS: Duration = Duration::from_millis(1);

struct Player {
    sounds: Sounds,
    start: Instant,
    position: Position,
    ids: SoundId,
}

impl Player {
    fn new(layout: Layout) -> Self {
        let mut player = Self {
            sounds: Sounds::default(),
            start: Instant::now(),
            position: Position::default(),
            ids: 0,
        };
        player.play(layout, 0);
        player
    }

    fn at(&self, ms: u32) -> Instant {
        self.start + MS * ms
    }

    fn play(&mut self, layout: Layout, ms: u32) -> SoundId {
        let held = Holding::default().hold(most_waiting(layout)).expect("room");
        self.ids += 1;
        let now = self.at(ms);
        self.position = self.sounds.start(ACTIVITY, self.ids, layout, held, now);
        self.ids
    }

    /// Writes so many samples of each channel, as far as there is room.
    fn write(&mut self, layout: Layout, samples: usize) -> usize {
        let len = samples * channels(layout) * SAMPLE_LEN;
        match self.sounds.room(self.ids, Waker::noop()) {
            Room::Bytes(room) => {
                let len = len.min(room);
                self.sounds.write(self.ids, &vec![1; len]);
                len
            }
            _ => 0,
        }
    }

    fn frames(&mut self, ms: u32) -> usize {
        self.sounds.due(self.at(ms)).len()
    }

    fn finished(&mut self, ms: u32) -> Vec<EndReason> {
        let ends = self.sounds.finished(self.at(ms)).into_iter();
        ends.map(|end| end.reason).collect()
    }
}

#[test]
fn the_frames_come_at_the_pace_of_the_sound() {
    let mut player = Player::new(Layout::Stereo);
    player.write(Layout::Stereo, 48_000);
    let mut sent = 0;
    for ms in 0..=990 {
        sent += player.frames(ms);
        // The first at once and one every 20 ms.
        assert_eq!(sent, ms as usize / 20 + 1, "{ms}");
        assert_eq!(player.position.ms(), sent as u64 * 20);
    }
    assert_eq!(player.frames(5000), 0);
    assert_eq!(player.sounds.next_at(), None);
}

#[test]
fn a_frame_has_the_samples_as_they_were_written() {
    let mut player = Player::new(Layout::Stereo);
    let samples: Vec<i16> = (0..1920).map(|sample| sample - 960).collect();
    let bytes: Vec<u8> = samples
        .iter()
        .flat_map(|sample| sample.to_le_bytes())
        .collect();
    // However it is cut.
    for part in bytes.chunks(7) {
        player.sounds.write(1, part);
    }
    let frames = player.sounds.due(player.start);
    let expected = Frame {
        sound: 1,
        activity: ACTIVITY,
        samples,
    };
    assert_eq!(frames, [expected]);
}

#[test]
fn no_more_than_two_seconds_wait() {
    for (layout, most) in [(Layout::Mono, 192_000), (Layout::Stereo, 384_000)] {
        let mut player = Player::new(layout);
        assert_eq!(player.write(layout, 200_000), most);
        assert_eq!(player.sounds.room(1, Waker::noop()), Room::Full);
        player.sounds.write(1, &[1; 100]);
        assert_eq!(player.sounds.room(1, Waker::noop()), Room::Full);
        // What was sent makes room, and nothing else does.
        assert_eq!(player.frames(0), 1);
        let frame = most / 100;
        assert_eq!(player.sounds.room(1, Waker::noop()), Room::Bytes(frame));
    }
}

#[test]
fn a_sound_that_was_late_does_not_hurry_for_long() {
    let mut player = Player::new(Layout::Mono);
    player.write(Layout::Mono, 96_000);
    assert_eq!(player.frames(0), 1);
    // A hundred milliseconds are made up for.
    assert_eq!(player.frames(120), 6);
    // Half a second is not.
    assert_eq!(player.frames(700), 1);
    assert_eq!(player.frames(719), 0);
    assert_eq!(player.frames(720), 1);
}

#[test]
fn a_sound_with_nothing_to_play_waits_for_more() {
    let mut player = Player::new(Layout::Mono);
    player.write(Layout::Mono, 1000);
    assert_eq!(player.frames(0), 1);
    // 40 samples are no frame while more may come.
    assert_eq!(player.frames(1000), 0);
    player.write(Layout::Mono, 48_000);
    let sent: usize = (1000..1200).map(|ms| player.frames(ms)).sum();
    assert_eq!(sent, 10);
}

#[test]
fn a_pause_sends_nothing_and_is_not_made_up_for() {
    let mut player = Player::new(Layout::Mono);
    player.write(Layout::Mono, 48_000);
    assert_eq!(player.frames(0), 1);
    player.sounds.pause(1);
    assert_eq!(player.sounds.next_at(), None);
    assert_eq!(player.frames(60), 0);
    assert_eq!(player.position.ms(), 20);
    let now = player.at(70);
    player.sounds.resume(1, now);
    let sent: usize = (70..170).map(|ms| player.frames(ms)).sum();
    assert_eq!(sent, 5);
    // Whoever pauses all the time is not faster for it.
    let mut sent = 0;
    for ms in 170..370 {
        player.sounds.pause(1);
        let now = player.at(ms);
        player.sounds.resume(1, now);
        sent += player.frames(ms);
    }
    assert_eq!(sent, 10);
}

#[test]
fn a_sound_is_finished_when_all_of_it_was_heard() {
    let mut player = Player::new(Layout::Mono);
    player.write(Layout::Mono, 1000);
    player.sounds.write(1, &[1]);
    assert_eq!(player.finished(500), []);
    player.sounds.close(1);
    assert_eq!(player.frames(500), 1);
    assert_eq!(player.finished(500), []);
    let last = player.sounds.due(player.at(520));
    // The rest of the frame is silence, and half a sample is nothing.
    assert_eq!(
        last[0]
            .samples
            .iter()
            .filter(|sample| **sample != 0)
            .count(),
        40
    );
    assert_eq!(last[0].samples.len(), 960);
    assert_eq!(player.position.ms(), 1000 / 48);
    assert_eq!(player.finished(539), []);
    assert_eq!(player.sounds.next_at(), Some(player.at(540)));
    assert_eq!(player.finished(540), [EndReason::Finished]);
    assert_eq!(player.finished(541), []);
    assert_eq!(player.sounds.over().len(), 1);
    assert_eq!(player.sounds.room(1, Waker::noop()), Room::Over);
}

#[test]
fn many_short_sounds_are_no_faster_than_one_long_one() {
    let mut player = Player::new(Layout::Mono);
    let mut sent = 0;
    for ms in 0..200 {
        player.write(Layout::Mono, 960);
        sent += player.frames(ms);
        assert!(player.sounds.stop(player.ids).is_some());
        player.play(Layout::Mono, ms);
    }
    assert_eq!(sent, 10);
}

#[test]
fn an_end_has_its_reason_and_comes_once() {
    let mut player = Player::new(Layout::Mono);
    let end = |sound, reason| SoundEnd {
        activity: ACTIVITY,
        sound,
        reason,
    };
    assert_eq!(player.sounds.stop(9), None);
    let stopped = end(1, EndReason::Stopped);
    assert_eq!(player.sounds.stop(1), Some(stopped));
    assert_eq!(player.sounds.stop(1), None);
    assert_eq!(player.sounds.cut_off(ACTIVITY), None);
    player.play(Layout::Mono, 0);
    let cut_off = end(2, EndReason::CutOff);
    assert_eq!(player.sounds.cut_off(ACTIVITY), Some(cut_off));
    assert_eq!(player.sounds.over(), [stopped, cut_off]);
    assert_eq!(player.sounds.over(), []);
    player.play(Layout::Mono, 0);
    player.sounds.cut_off_all();
    assert_eq!(player.sounds.over(), [end(3, EndReason::CutOff)]);
    // Nothing is remembered of an activity that is gone.
    assert!(player.sounds.free_at.is_empty());
}
