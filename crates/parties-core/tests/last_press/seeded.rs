//! Runs nobody thought of: presses, servers that answer, refuse, put off,
//! keep silent or forget, connections that end and requests that are given
//! up, in an order that follows from the number of the run.

use core::sync::atomic::{AtomicUsize, Ordering};

use parties_audio::device::virtual_device::{MAX_FED_SAMPLES, VirtualBackend};
use parties_audio::device::{AudioBackend, DeviceChoice};

use super::*;

/// How many runs there are.
const RUNS: u64 = 480;

/// The numbers of a run (SplitMix64).
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, count: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        mixed ^= mixed >> 31;
        usize::try_from(mixed % count as u64).expect("below a count")
    }

    fn one_of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.below(all.len())]
    }
}

const TOLD: [Told; 9] = [
    Told::Everything,
    Told::Everything,
    Told::Nothing,
    Told::Forget,
    Told::Unsaid,
    Told::ToWait,
    Told::Refuse,
    Told::LeavesWait,
    Told::RefuseLeaves,
];

fn run_number(number: u64) -> Run {
    let mut numbers = Numbers(number);
    let start = numbers.one_of(&[None, Some(0), Some(1)]);
    let silent = numbers.one_of(&TOLD);
    let mut steps = Vec::new();
    for _ in 0..4 + numbers.below(5) {
        let site = numbers.below(2);
        match numbers.below(8) {
            0..=3 => {
                let press = [Press::Room, Press::Stage, Press::Leave][numbers.below(3)];
                steps.push(Step::Press(press(site)));
            }
            4 | 5 => steps.push(Step::Tell(site, numbers.one_of(&TOLD))),
            6 => {
                // It lets the session back in, unless a later step says no.
                let told = numbers.one_of(&[Told::Everything, Told::ToWait]);
                steps.extend([Step::Lost(site), Step::Tell(site, told)]);
            }
            _ => steps.push(Step::Wait),
        }
    }
    steps.extend([answers(0), answers(1)]);
    (start, silent, steps)
}

/// What the user says: one tone, for as long as the test runs.
pub struct Voice {
    devices: VirtualBackend,
    /// A second of the tone. It holds whole periods, so that the next one
    /// goes on where it ends. All that is said would be too much to work out
    /// here: that takes a worker of the runtime from the sessions for long.
    second: Vec<f32>,
    /// How much of the second was said last.
    said: AtomicUsize,
}

impl Voice {
    fn new(devices: VirtualBackend) -> Self {
        Self {
            devices,
            second: support::sound::tone(440.0, 1.0),
            said: AtomicUsize::new(0),
        }
    }

    /// Goes on with the tone where it was left off. The microphone keeps no
    /// more than a minute of what is still to be said, so this is called
    /// again and again.
    pub fn goes_on(&self) {
        loop {
            let said = self.said.load(Ordering::Relaxed);
            let rest = &self.second[said..];
            let taken = self.devices.feed_capture(rest);
            let said = (said + taken) % self.second.len();
            self.said.store(said, Ordering::Relaxed);
            if taken < rest.len() {
                return;
            }
        }
    }
}

/// How long a client waits for an answer that gives up on a request soon.
pub const SOON: Duration = Duration::from_millis(200);

/// A user who talks, and whose client waits so long for an answer.
pub fn talks(seed: u8, patience: Duration) -> (Client, Voice) {
    let mut config = support::config();
    config.request_timeout = patience;
    let devices = VirtualBackend::null();
    let client = Client::with_audio(seed, config, devices.clone());
    let audio = client.engine.audio();
    // A sine is noise to the suppressor: it would be taken out.
    audio.update_settings(|settings| settings.noise_suppression = false);
    let voice = Voice::new(devices);
    voice.goes_on();
    (client, voice)
}

/// Wherever a run ends, the user is there for everybody, is heard there, and
/// nothing of them goes anywhere else.
#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
async fn the_user_is_in_one_room_and_heard_in_no_other_whatever_happens() {
    all_end_well((0..RUNS).map(run_number).collect(), true).await;
}

/// The microphone keeps a minute of what it is fed: whoever talks for longer
/// is heard all the same, and the tone has no break in it.
#[test]
fn a_voice_goes_on_for_longer_than_the_microphone_keeps() {
    let mut devices = VirtualBackend::null();
    let capture = devices.open_capture(&DeviceChoice::Default);
    let mut capture = capture.expect("the microphone");
    capture.stream.start().expect("starts");
    let voice = Voice::new(devices.clone());
    // Not a whole number of seconds, nor of periods.
    let mut block = [0.0; 4_703];
    let blocks = 50;
    // The first minute ends with a whole second. The first seam within one is
    // where the second refill begins, so that has to be heard as well.
    let refills = 2 * blocks * block.len();
    let mut heard = Vec::new();
    while heard.len() <= MAX_FED_SAMPLES + refills {
        voice.goes_on();
        for _ in 0..blocks {
            devices.advance(block.len());
            assert_eq!(capture.samples.read(&mut block), block.len());
            heard.extend(block);
        }
    }
    let tone = support::sound::tone(440.0, 1.0);
    let whole = tone.iter().cycle();
    let breaks = whole.zip(&heard).position(|(said, heard)| said != heard);
    assert_eq!(breaks, None);
}
