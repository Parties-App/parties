//! Streams in windows of their own while another party is in front than that of
//! the room they are of, and as the user leaves everything.

use super::super::super::project::project;
use super::*;

/// Somebody who shares a screen on track 6.
const MARC: u64 = 11;
const HIS: StreamName = (UserId(MARC), StreamSource::Screen);
const NIGHT_SHIFT: PartyId = PartyId(1);
/// Where the voice of the user is.
const CINEMA: PartyId = PartyId(2);

/// Two parties: Night Shift (1) in front, and the user's voice in the
/// Lobby of Cinema Sunday (2), sharing a screen there.
pub(super) fn voice_elsewhere() -> Sources {
    let mut sources = sources(vec![
        (1, "Night Shift", Some(party_data("Night Shift"))),
        (2, "Cinema Sunday", Some(party_data("Cinema Sunday"))),
    ]);
    in_lobby(
        &mut sources.sessions[1].data,
        vec![(VideoKind::Screen, 9)],
        Vec::new(),
    );
    sources.microphone = Some(SessionKey(2));
    sources
}

/// The same, with a screen each of Jonas and Marc there and none of the user.
fn sources_of_two() -> Sources {
    let mut sources = voice_elsewhere();
    let screens = vec![with_sound(5, JONAS), with_sound(6, MARC)];
    in_lobby(&mut sources.sessions[1].data, Vec::new(), screens);
    sources
}

/// Both screens in windows of their own, and then Night Shift in front.
fn both_apart(sources: &Sources) -> ViewState {
    let mut view = on_party();
    go(&mut view, sources, Command::ShowView(View::Party(CINEMA)));
    go(&mut view, sources, watch(JONAS));
    go(&mut view, sources, Command::AddStream(HIS));
    for name in [SCREEN, HIS] {
        go(&mut view, sources, Command::PopOutStream(name));
    }
    let other = Command::ShowView(View::Party(NIGHT_SHIFT));
    go(&mut view, sources, other);
    stream_upkeep(&mut view, sources);
    view
}

/// Who shares what is in a window of its own, and what is on the canvas.
fn places(view: &ViewState) -> (Vec<u64>, Vec<u64>) {
    let of = |apart: bool| {
        let watched = view.watched.iter();
        let these = watched.filter(move |stream| stream.popped_out == apart);
        these.map(|stream| stream.owner).collect()
    };
    (of(true), of(false))
}

#[test]
fn windows_stay_with_the_room_of_the_voice_and_are_drawn() {
    let sources = sources_of_two();
    let view = both_apart(&sources);
    assert_eq!(view.front, Some(NIGHT_SHIFT.0));
    assert_eq!(places(&view), (vec![JONAS, MARC], vec![]));
    let wishes = stream_wishes(&view, &sources);
    assert_eq!(wishes.len(), 2);
    assert!(wishes.iter().all(|wish| wish.pictures));
    // Each finds its stream in what the window is told.
    let state = project(&sources, &view, NOW);
    let elsewhere = state.voice_elsewhere.as_ref();
    let room = state.me.room_of_voice(&state.voice_rooms, elsewhere);
    let room = room.expect("the room of the voice");
    for name in [SCREEN, HIS] {
        assert!(room.stream(name).is_some());
        assert!(state.watching.get(name).is_some());
    }
}

/// There is no canvas to come back to but that of its room, and a stream nobody
/// sees could not be left either.
#[test]
fn a_stream_that_comes_back_brings_its_room_into_view() {
    let sources = sources_of_two();
    let shows_the_room = |view: &ViewState| {
        let at = (view.front, view.view, view.center);
        at == (Some(CINEMA.0), View::Party(CINEMA), CenterView::Room)
    };
    let mut view = both_apart(&sources);
    go(&mut view, &sources, Command::ReturnStream(HIS));
    assert!(shows_the_room(&view));
    assert_eq!(places(&view), (vec![JONAS], vec![MARC]));

    let mut view = both_apart(&sources);
    go(&mut view, &sources, Command::ReturnStreams);
    assert!(shows_the_room(&view));
    assert_eq!(places(&view), (vec![], vec![JONAS, MARC]));

    // One that is closed leaves the main window where it is, and so does a word
    // about one that has no window.
    let mut view = both_apart(&sources);
    go(&mut view, &sources, Command::LeaveStream(HIS));
    assert_eq!(places(&view), (vec![JONAS], vec![]));
    let before = view.clone();
    go(&mut view, &sources, Command::ReturnStream(HIS));
    assert_eq!(view, before);
    // In the party of the room the middle stays what it was.
    go(&mut view, &sources, Command::ShowView(View::Party(CINEMA)));
    go(&mut view, &sources, Command::ShowChat);
    go(&mut view, &sources, Command::ReturnStream(SCREEN));
    assert_eq!(view.center, CenterView::Chat);
    assert_eq!(places(&view), (vec![], vec![JONAS]));
}

/// The client has no "sign out". What takes the user out of the party of their
/// voice, or off this device, takes the connection, and all the windows with it.
#[test]
fn all_windows_go_with_the_party_and_with_the_identity() {
    let sources = sources_of_two();
    // As the driver has them after it: the session ended.
    let mut without_cinema = sources_of_two();
    without_cinema.sessions.remove(1);
    without_cinema.microphone = None;
    let mut signed_out = sources_of_two();
    signed_out.sessions.clear();
    signed_out.microphone = None;

    // Left while it is in front, or taken off the list from Home.
    let mut view = both_apart(&sources);
    go(&mut view, &sources, Command::ShowView(View::Party(CINEMA)));
    go(&mut view, &sources, Command::AskLeaveParty);
    let effects = go(&mut view, &sources, Command::AcceptPrompt);
    assert!(matches!(effects[..], [Effect::LeaveParty { party: 2, .. }]));
    stream_upkeep(&mut view, &without_cinema);
    assert!(view.watched.is_empty());

    let mut view = both_apart(&sources);
    go(&mut view, &sources, Command::AskForgetParty(CINEMA));
    let effects = go(&mut view, &sources, Command::AcceptPrompt);
    assert!(matches!(
        effects[..],
        [Effect::ForgetParty { party: 2, .. }]
    ));
    stream_upkeep(&mut view, &without_cinema);
    assert!(view.watched.is_empty());

    let mut view = both_apart(&sources);
    go(&mut view, &sources, Command::UseAnotherIdentity);
    let effects = go(&mut view, &sources, Command::AcceptPrompt);
    assert_eq!(effects, [Effect::RemoveIdentity]);
    stream_upkeep(&mut view, &signed_out);
    assert!(view.watched.is_empty());
    let removed = Outcome::IdentityRemoved(Ok(()));
    settle(&mut view, &signed_out, removed, NOW);
    let state = project(&signed_out, &view, NOW);
    assert!(state.watching.streams.is_empty());
    assert_eq!(state.voice_elsewhere, None);
}
