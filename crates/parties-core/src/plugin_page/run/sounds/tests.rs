use std::sync::atomic::{AtomicU32, Ordering};

use parties_audio::sounds::MAX_PLUGIN_SOUND_PEAK;
use parties_proto::bytes::Bytes;
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};

use super::*;

/// A file of so many samples, each of this value.
fn wav(samples: u32, value: i16) -> Vec<u8> {
    let mut file = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0".to_vec();
    file.extend(48_000_u32.to_le_bytes());
    file.extend(96_000_u32.to_le_bytes());
    file.extend([2, 0, 16, 0]);
    file.extend(b"data");
    file.extend((samples * 2).to_le_bytes());
    file.extend((0..samples).flat_map(|_| value.to_le_bytes()));
    file
}

fn assets(files: impl IntoIterator<Item = (&'static str, Vec<u8>)>) -> Arc<PluginAssets> {
    let files = files.into_iter();
    let files = files.map(|(name, file)| (name.to_owned(), Bytes::from(file)));
    Arc::new(PluginAssets {
        files: files.collect(),
    })
}

#[test]
fn a_sound_is_read_once_and_is_no_louder_than_it_may_be() {
    let mut sounds = Sounds::new(&SoundRoom::default());
    let first = assets([("deal.wav", wav(480, i16::MAX))]);
    let sound = sounds.ask("deal.wav", &first).expect("it is heard");
    assert_eq!(sound.samples().len(), 480);
    let most = MAX_PLUGIN_SOUND_PEAK + 1e-6;
    assert!(sound.samples().iter().all(|sample| *sample <= most));
    let again = sounds.ask("deal.wav", &first).expect("it is heard");
    assert_eq!(again.samples().as_ptr(), sound.samples().as_ptr());
    // The same name in another version of the plugin is another sound.
    let other = assets([("deal.wav", wav(10, 1))]);
    let other = sounds.ask("deal.wav", &other).expect("it is heard");
    assert_eq!(other.samples().len(), 10);
}

/// Counts what one thread writes into the log.
struct Lines(Arc<AtomicU32>);

impl Subscriber for Lines {
    fn enabled(&self, _: &Metadata<'_>) -> bool {
        true
    }
    fn event(&self, _: &Event<'_>) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }
    fn record(&self, _: &Id, _: &Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn enter(&self, _: &Id) {}
    fn exit(&self, _: &Id) {}
}

/// What is not there or cannot be played is silent, and in the log once.
#[test]
fn what_cannot_be_played_is_silent_and_told_once() {
    let whole = wav(480, 1);
    let long = wav(3 * 48_000 + 1, 1);
    let mut stereo = whole.clone();
    stereo[22] = 2;
    let assets = assets([
        ("whole.wav", whole.clone()),
        ("half.wav", whole[..100].to_vec()),
        ("long.wav", long),
        ("stereo.wav", stereo),
        ("empty.wav", Vec::new()),
        ("picture.wav", b"\x89PNG\r\n\x1a\n".to_vec()),
    ]);
    for name in ["half", "long", "stereo", "empty", "picture", "missing"] {
        let mut sounds = Sounds::new(&SoundRoom::default());
        let lines = Arc::new(AtomicU32::new(0));
        tracing::subscriber::with_default(Lines(Arc::clone(&lines)), || {
            // It is no end of the others.
            assert!(sounds.ask("whole.wav", &assets).is_some());
            assert_eq!(lines.load(Ordering::Relaxed), 0);
            let name = format!("{name}.wav");
            for _ in 0..3 {
                assert_eq!(sounds.ask(&name, &assets), None, "{name}");
                assert_eq!(sounds.kept.len(), 1, "{name}");
                sounds.no_sound();
            }
            assert!(sounds.ask("whole.wav", &assets).is_some());
        });
        assert_eq!(lines.load(Ordering::Relaxed), 1, "{name}");
    }
}

/// Where there is no room to keep one it is heard all the same.
#[test]
fn all_pages_together_keep_no_more_than_there_is_room_for() {
    let room = SoundRoom::default();
    let names = ["a.wav", "b.wav", "c.wav", "d.wav", "e.wav"];
    let longest = assets(names.map(|name| (name, wav(3 * 48_000, 1))));
    let mut pages: Vec<_> = (0..4).map(|_| Sounds::new(&room)).collect();
    for page in &mut pages {
        for name in names {
            assert!(page.ask(name, &longest).is_some());
        }
    }
    let kept = |pages: &[Sounds]| {
        let all = pages.iter().flat_map(|page| page.kept.values());
        all.map(|kept| size_of_val(kept.sound.samples()))
            .sum::<usize>()
    };
    let least = MAX_KEPT_SOUNDS_LEN - 3 * 48_000 * 4;
    assert!((least..=MAX_KEPT_SOUNDS_LEN).contains(&kept(&pages)));
    // The room of a page is free again once it is closed.
    pages.remove(0);
    let before = kept(&pages);
    let last = pages.last_mut().expect("a page");
    assert!(last.ask("a.wav", &longest).is_some());
    assert!(kept(&pages) > before);
}
