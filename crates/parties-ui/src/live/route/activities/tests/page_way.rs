//! The way to a page in another voice channel: the user goes there first, and it
//! opens when they have come.

use super::page::{asking, trusting};
use super::*;
use crate::live::limits::PAGE_ROOM_WITHIN;
use crate::live::testing::{channel, table};
use crate::model::{StreamSource, UserId};
use parties_proto::v2::ChannelKind;

#[test]
fn it_opens_from_another_channel_once_the_user_is_there() {
    let mut window = trusting();
    window.open_page(2);
    assert_eq!(window.page(), None, "the user is not there yet");
    let [(number, room)] = window.joins()[..] else {
        panic!("one join");
    };
    assert_eq!(room, STUDIO);
    // The party says so beside its answer, whichever comes first.
    window.joined(number, Ok(()));
    assert_eq!(window.page(), None);
    window.is_in(STUDIO);
    assert_eq!(window.in_front(), Some(2));
}

/// Refused, taken back, or the user is elsewhere by then: nothing opens then, and
/// nothing when they come into the channel later.
#[test]
fn nothing_opens_later_when_the_user_did_not_come() {
    let ways: [fn(&mut Window, u32); 5] = [
        |window, number| window.joined(number, Err(denied())),
        |window, _| window.go(Command::LeaveRoom),
        |window, _| window.go(Command::JoinRoom(RoomId(LOBBY))),
        |window, _| window.go(Command::ShowChat),
        |window, _| window.go(Command::ShowView(View::Home)),
    ];
    for (at, way) in ways.into_iter().enumerate() {
        let mut window = trusting();
        window.open_page(2);
        let (number, _) = window.joins()[0];
        way(&mut window, number);
        window.joined(number, Ok(()));
        window.is_in(STUDIO);
        window.go(Command::ShowRoom);
        assert_eq!(window.page(), None, "{at}");
    }
}

/// A later press leads elsewhere, and that way was gone: whoever brings the user
/// into the channel after all opens nothing for them.
#[test]
fn a_later_press_on_a_channel_takes_the_way_to_a_page_back() {
    const ATTIC: u64 = 53;
    let mut window = trusting();
    window.party(|party| {
        let attic = channel(ATTIC, ChannelKind::Voice, "Attic");
        let rooms = party.channels.values().map(|one| v2::Channel::clone(one));
        party.channels = table(rooms.chain([attic]).collect(), |channel| channel.id);
    });
    window.open_page(2);
    let (first, _) = window.joins()[0];
    window.go(Command::JoinRoom(RoomId(ATTIC)));
    let [(second, ATTIC)] = window.joins()[..] else {
        panic!("one join");
    };
    window.joined(first, Ok(()));
    window.joined(second, Ok(()));
    window.is_in(ATTIC);
    window.is_in(STUDIO);
    assert_eq!(window.page(), None);
}

/// The line of the page that is open is the way back to it: the channel that was
/// pressed meanwhile would take it away.
#[test]
fn who_is_on_the_way_elsewhere_comes_back_to_the_page_that_is_open() {
    let mut window = trusting();
    window.open_page(1);
    let page = window.number();
    window.open_page(2);
    let (first, _) = window.joins()[0];
    window.open_page(1);
    let [(second, LOBBY)] = window.joins()[..] else {
        panic!("a join back");
    };
    window.joined(first, Ok(()));
    window.joined(second, Ok(()));
    window.is_in(LOBBY);
    assert_eq!((window.in_front(), window.number()), (Some(1), page));

    // The party is ahead of its word of where the user is.
    window.open_page(2);
    let (third, _) = window.joins()[0];
    window.joined(third, Ok(()));
    window.open_page(1);
    window.is_in(STUDIO);
    assert_eq!(
        window.page(),
        None,
        "they did not ask for the other any more"
    );
}

/// Also while its plugin does not run, for it is waited for.
#[test]
fn who_is_on_the_way_elsewhere_comes_back_while_the_plugin_starts_again() {
    let mut window = trusting();
    window.open_page(1);
    let page = window.number();
    window.open_page(2);
    let (first, _) = window.joins()[0];
    window.party(|party| {
        std::sync::Arc::make_mut(&mut party.plugins.running).remove(POKER);
    });
    window.open_page(1);
    let [(second, LOBBY)] = window.joins()[..] else {
        panic!("a join back");
    };
    window.joined(first, Ok(()));
    window.joined(second, Ok(()));
    window.is_in(LOBBY);
    assert_eq!((window.in_front(), window.number()), (Some(1), page));
}

/// The press that came last counts, also where it asks a question first.
#[test]
fn a_question_takes_the_way_to_another_page_back() {
    let mut window = asking();
    window.open_page(2);
    let (number, _) = window.joins()[0];
    window.joined(number, Ok(()));
    window.open_page(1);
    window.go(Command::CancelPrompt);
    window.is_in(STUDIO);
    assert!(
        window.view.prompt.is_none(),
        "they said no to what they see"
    );
}

/// The press that was for the page stays one for it: a stream of the channel the
/// user is leaving changes nothing about where they are going.
#[test]
fn a_stream_on_the_way_does_not_take_the_page_back() {
    let mut window = trusting();
    window.streams(1);
    window.open_page(2);
    let (number, _) = window.joins()[0];
    window.go(Command::WatchStream(UserId(21), StreamSource::Screen));
    window.joined(number, Ok(()));
    window.is_in(STUDIO);
    assert_eq!(window.in_front(), Some(2));
}

#[test]
fn who_is_not_seen_in_the_channel_in_time_is_not_waited_for() {
    let mut window = trusting();
    window.open_page(2);
    let (number, _) = window.joins()[0];
    window.joined(number, Ok(()));
    let wait = i64::try_from(PAGE_ROOM_WITHIN.as_millis()).unwrap();
    let due = window.view.activities.next_due();
    assert_eq!(due, Some(NOW + wait), "a turn is made then");
    rooms_upkeep(&mut window.view, &window.sources, NOW + wait);
    window.is_in(STUDIO);
    assert_eq!(window.page(), None);
}
