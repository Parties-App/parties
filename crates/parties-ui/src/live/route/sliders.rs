//! What the sliders of the window hold.

use parties_store::settings as stored;

use super::{front, save, video};
use crate::live::effect::Effect;
use crate::live::project::{mbps, sensitivity_db, volume_percent};
use crate::live::source::Sources;
use crate::live::view::{Owned, ViewState};

/// The settings a slider of the window holds: the sliders write their
/// values themselves, without a command. Returns the effect that keeps
/// them, when one moved.
pub fn slider_settings(sources: &Sources, view: &ViewState, owned: &Owned) -> Vec<Effect> {
    // The sensitivity and the output volume are the engine's: a slider
    // that shows something else than the engine has was moved.
    let mut audio = sources.audio.settings;
    if owned.sensitivity_db != sensitivity_db(audio.sensitivity) {
        let floor = *stored::SENSITIVITY_RANGE.start();
        let db = owned
            .sensitivity_db
            .clamp(floor, *stored::SENSITIVITY_RANGE.end());
        audio.sensitivity = (db - floor) as f32 / -(floor as f32);
    }
    if owned.output_volume != volume_percent(audio.output_volume) {
        audio.output_volume = owned.output_volume.clamp(
            i32::from(*stored::VOLUME_RANGE.start()),
            i32::from(*stored::VOLUME_RANGE.end()),
        ) as f32
            / 100.0;
    }
    let mut effects = Vec::new();
    if audio != sources.audio.settings {
        effects.push(Effect::SetAudio(audio));
    }
    // The slider of the open card of a member: how loud they are for the
    // user.
    if let (Some(user), Some(volume), Some((_, session))) =
        (view.profile_card, owned.card_volume, front(view, sources))
        && volume != volume_percent(sources.audio.user(session.key, user).volume)
    {
        effects.push(Effect::SetUserVolume {
            session: session.key,
            user,
            volume: volume.clamp(0, crate::model::ProfileCard::VOLUME_MAX) as f32 / 100.0,
        });
    }
    // The slider of the stream on show: how loud its sound is.
    effects.extend(video::stream_volume(sources, view, owned.stream_volume));
    effects.extend(save(sources, |settings| {
        // The slider holds whole Mbps; the bitrate on record changes only
        // when the slider says something else than it shows.
        if owned.share_bitrate_mbps != mbps(settings.video.share_bitrate_kbps) {
            settings.video.share_bitrate_kbps = u32::try_from(owned.share_bitrate_mbps.max(0))
                .unwrap_or(0)
                .saturating_mul(1000)
                .clamp(
                    *stored::SHARE_BITRATE_RANGE.start(),
                    *stored::SHARE_BITRATE_RANGE.end(),
                );
        }
        if owned.sound_volume != i32::from(settings.app.notification_volume) {
            settings.app.notification_volume = u16::try_from(owned.sound_volume.max(0))
                .unwrap_or(u16::MAX)
                .clamp(*stored::VOLUME_RANGE.start(), *stored::VOLUME_RANGE.end());
        }
    }));
    effects
}

#[cfg(test)]
mod tests {
    use super::super::write_through;
    use super::*;
    use crate::live::project::project;
    use crate::live::testing::{NOW, one_party};

    #[test]
    fn the_sliders_are_saved_when_they_moved() {
        let mut sources = one_party();
        let view = ViewState::new(true, "Mila");
        let shown = project(&sources, &view, NOW);
        let mut owned = Owned::of(&shown);
        assert!(slider_settings(&sources, &view, &owned).is_empty());

        owned.sensitivity_db = -20;
        owned.output_volume = 350;
        owned.share_bitrate_mbps = 12;
        let effects = slider_settings(&sources, &view, &owned);
        // The sensitivity and the output volume are the engine's, which keeps
        // them itself; the bitrate is a row of the database.
        let [Effect::SetAudio(audio), Effect::SaveSettings(saved)] = &effects[..] else {
            panic!("the engine's settings and the database's were expected, not {effects:?}");
        };
        assert_eq!(sensitivity_db(audio.sensitivity), -20);
        assert_eq!(audio.output_volume, 2.0, "brought into its range");
        assert_eq!(saved.video.share_bitrate_kbps, 12_000);
        assert_eq!(
            saved.voice, sources.client.settings.voice,
            "the window does not write the engine's settings as well"
        );
        write_through(&mut sources, &effects);
        let voice = project(&sources, &view, NOW).voice;
        assert_eq!((voice.sensitivity_db, voice.output_volume), (-20, 200));
        // What the sliders show now is what the engine has: nothing moved.
        let owned = Owned::of(&project(&sources, &view, NOW));
        assert!(slider_settings(&sources, &view, &owned).is_empty());
        // A bitrate the slider only rounds is left as it is on record.
        sources.client.settings.video.share_bitrate_kbps = 7400;
        let mut owned = Owned::of(&project(&sources, &view, NOW));
        owned.share_bitrate_mbps = 7;
        assert!(slider_settings(&sources, &view, &owned).is_empty());
    }
}
