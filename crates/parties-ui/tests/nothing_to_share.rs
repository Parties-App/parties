//! The window of a client that can share nothing: it offers no share, and
//! what is left closes up.

mod common;

use common::{Harness, close};
use parties_ui::{
    Command,
    fixtures::{self, Pictures},
    model::{SettingsPage, ShellState},
    view_model::Abilities,
};

/// The window on `state` of a client that shares nothing.
fn without_shares(state: ShellState) -> Harness {
    let mut shell = Harness::with(state);
    shell.model.set_abilities(Abilities {
        shares: false,
        ..Abilities::ALL
    });
    shell.pass();
    shell
}

#[test]
fn the_voice_block_has_no_stream_button_and_ends_below_the_controls() {
    let room = || fixtures::glass_stream_camera(&Pictures::none());
    let mut usual = Harness::with(room());
    let (_, _, _, with_button) = usual.bounds("voice-block");
    let (_, _, _, button) = usual.bounds("stream-button");

    let mut shell = without_shares(room());
    assert!(!shell.exists("stream-button"));
    let (_, top, _, height) = shell.bounds("voice-block");
    // The button and the gap above it are gone, and nothing is left of them.
    assert!(close(height, with_button - button - 10.0), "{height}");
    let (_, usual_top, _, _) = usual.bounds("voice-block");
    assert!(close(top + height, usual_top + with_button));

    // Nor does its menu open by itself.
    shell.model.dispatch(Command::ToggleStreamMenu);
    shell.pass();
    assert!(!shell.exists("stream-menu"));
    // What others share is watched as everywhere.
    assert!(shell.exists("stream-view"));
}

#[test]
fn the_settings_have_no_page_about_video_and_sharing() {
    let state = || fixtures::glass_settings(&Pictures::none(), SettingsPage::VoiceAndAudio);
    let row = |page: SettingsPage| format!("settings-{}", page.slug());
    let mut usual = Harness::with(state());
    assert!(usual.exists(&row(SettingsPage::VideoAndSharing)));

    let mut shell = without_shares(state());
    for page in SettingsPage::ALL {
        let there = page != SettingsPage::VideoAndSharing;
        assert_eq!(shell.exists(&row(page)), there, "{page:?}");
    }
}

/// What the client says of a codec it has no decoder for stands where the
/// picture would be.
#[test]
fn a_stream_that_cannot_be_decoded_says_so_where_its_picture_would_be() {
    const SAID: &str = "This device cannot decode H.265 right now. The stream will switch.";
    let mut shell = without_shares(fixtures::glass_stream(&Pictures::none()));
    assert!(!shell.exists("stream-problem"));
    let mut state = shell.model.snapshot();
    let view = state.watching.streams.first_mut().expect("on show");
    view.problem = SAID.to_owned();
    shell.model.apply(state);
    shell.pass();
    assert_eq!(shell.text("stream-problem"), SAID);
    let (x, y, width, height) = shell.bounds("stream-view");
    let (left, top, wide, high) = shell.bounds("stream-problem");
    assert!(left >= x && left + wide <= x + width);
    assert!(top >= y && top + high <= y + height);
}
