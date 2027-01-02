use super::*;
use crate::sounds::{Cue, CuePlayer, MAX_PLAYING_CUES, SoundBank};

fn pcm(values: impl IntoIterator<Item = i16>) -> Vec<u8> {
    values.into_iter().flat_map(i16::to_le_bytes).collect()
}

fn peak(samples: &[f32]) -> f32 {
    samples
        .iter()
        .fold(0.0, |most, sample| most.max(sample.abs()))
}

/// How loud the loudest 50 ms are, which is what a short sound is heard as.
fn level(samples: &[f32]) -> f32 {
    let energy = |part: &[f32]| part.iter().map(|sample| sample * sample).sum::<f32>();
    let parts = samples.windows(2400).step_by(480);
    (parts.map(energy).fold(0.0, f32::max) / 2400.0).sqrt()
}

fn bank() -> SoundBank {
    SoundBank::embedded().expect("the cues of the repository")
}

fn player() -> CuePlayer {
    CuePlayer::new(Arc::new(bank()))
}

/// A second of the loudest wave there is.
fn loudest() -> PluginSound {
    let wave = (0..48_000).map(|at| if at % 96 < 48 { i16::MAX } else { i16::MIN });
    PluginSound::from_pcm(&pcm(wave))
}

#[test]
fn whatever_the_file_holds_it_is_no_louder_than_the_sounds_of_the_client() {
    let bank = bank();
    let own = |of: fn(&[f32]) -> f32| {
        let each = Cue::ALL.iter().map(|cue| of(bank.samples(*cue)));
        each.fold(0.0, f32::max)
    };
    let loudest = loudest();
    let (loud, sharp) = (level(loudest.samples()), peak(loudest.samples()));
    assert!(sharp <= MAX_PLUGIN_SOUND_PEAK + 1e-6, "{sharp}");
    assert!(sharp <= own(peak), "{sharp} against {}", own(peak));
    assert!(loud <= own(level), "{loud} against {}", own(level));
    // All of it is turned down by the same.
    let sound = PluginSound::from_pcm(&pcm([16_384, -32_768, 0]));
    assert_eq!(sound.samples(), [0.05, -0.1, 0.0]);
}

#[test]
fn a_quiet_sound_stays_as_it_is() {
    let sound = PluginSound::from_pcm(&pcm([328, -3276]));
    assert_eq!(sound.samples(), [328.0 / 32768.0, -3276.0 / 32768.0]);
    // Half a sample at the end is none.
    assert_eq!(PluginSound::from_pcm(&[1, 0, 7]).samples().len(), 1);
    assert!(PluginSound::from_pcm(&[]).samples().is_empty());
}

#[test]
fn a_sound_of_a_plugin_plays_once_beside_those_of_the_client_at_their_volume() {
    let sound = PluginSound::from_pcm(&pcm([3000; 1000]));
    let heard = |volume: f32, with_cue: bool, with_sound: bool| {
        let mut player = player();
        player.set_volume(volume);
        assert!(!with_cue || player.play(Cue::Mute));
        assert!(!with_sound || player.play_plugin(sound.clone()));
        let mut heard = vec![0.0_f32; 1200];
        for block in heard.chunks_exact_mut(480) {
            player.mix_into(block, 1);
        }
        player.mix_into(&mut heard[960..], 1);
        (heard, player.is_idle())
    };
    let (alone, is_idle) = heard(1.0, false, true);
    let gain = crate::constants::volume_position_to_gain(1.0);
    assert!(is_idle && peak(&alone[1000..]) == 0.0, "it ended");
    for (at, &value) in alone[..1000].iter().enumerate() {
        assert!((value - sound.samples()[at] * gain).abs() < 1e-6, "{at}");
    }
    let (cue, _) = heard(1.0, true, false);
    let (both, _) = heard(1.0, true, true);
    for at in 0..1200 {
        assert!((both[at] - cue[at] - alone[at]).abs() < 1e-6, "{at}");
    }
    assert_eq!(peak(&heard(0.0, false, true).0), 0.0);
}

/// Whatever plugins play, each sound of the client has its voice.
#[test]
fn so_many_sounds_of_plugins_play_at_once_and_take_no_voice_of_the_client() {
    let mut player = player();
    for _ in 0..MAX_PLAYING_PLUGIN_SOUNDS {
        assert!(player.play_plugin(loudest()));
    }
    assert!(!player.play_plugin(loudest()), "one more is not heard");
    for _ in 0..MAX_PLAYING_CUES {
        assert!(player.play(Cue::Mute));
    }
    player.stop_all();
    assert!(player.is_idle());
    // Nor do the sounds of the client take one of theirs.
    for _ in 0..MAX_PLAYING_CUES {
        assert!(player.play(Cue::Mute));
    }
    assert!(player.play_plugin(loudest()));
    assert!(!player.is_idle());
}
