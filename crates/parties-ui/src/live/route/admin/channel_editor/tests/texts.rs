//! The name and the topic of a channel: a save sends what the user changed
//! and nothing else.

use super::*;

/// The only change is this name of the Lobby.
fn named(name: &str, base_revision: u64) -> v2::UpdateChannel {
    v2::UpdateChannel {
        channel_id: LOBBY,
        base_revision,
        name: Some(name.to_owned()),
        ..v2::UpdateChannel::default()
    }
}

#[test]
fn a_new_topic_does_not_send_a_name_that_somebody_else_changed() {
    let mut page = Page::open();
    page.lobby(|row| row.name = "Foyer".to_owned());
    page.shows(LOBBY, "Foyer");
    page.writes(|held| held.admin_channel_topic = " Doors open ".to_owned());
    let (_, update) = page.commit().expect("a topic");
    let only = v2::UpdateChannel {
        channel_id: LOBBY,
        base_revision: 2,
        topic: Some("Doors open".to_owned()),
        ..v2::UpdateChannel::default()
    };
    assert_eq!(update, only);
}

#[test]
fn a_space_at_the_end_of_the_name_is_no_change() {
    let mut page = Page::open();
    page.types("Lobby ");
    // The next word may follow the space.
    page.shows(LOBBY, "Lobby ");
    page.lobby(|row| row.topic = "Doors open".to_owned());
    page.shows(LOBBY, "Lobby ");
    page.lobby(|row| row.name = "Foyer".to_owned());
    page.shows(LOBBY, "Foyer");

    page.types("Foyer ");
    assert!(page.commit().is_none());
    page.shows(LOBBY, "Foyer");

    // Typed and entered in one turn.
    page.writes(|held| held.admin_channel_name = "Foyer ".to_owned());
    assert!(page.commit().is_none());
}

#[test]
fn a_name_that_was_typed_stays_while_somebody_changes_the_channel() {
    let mut page = Page::open();
    page.types("Hall");
    page.lobby(|row| row.name = "Foyer".to_owned());
    page.shows(LOBBY, "Hall");
    let (_, update) = page.commit().expect("a name");
    assert_eq!(update, named("Hall", 2));
}

/// Back to the name that the party still has: once the save is over it is
/// another.
#[test]
fn what_is_typed_while_a_name_is_on_its_way_stays() {
    let mut page = Page::open();
    page.types("Foyer ");
    let (ask, update) = page.commit().expect("a name");
    assert_eq!(update, named("Foyer", 1));
    page.shows(LOBBY, "Foyer");
    page.types("Lobby");
    page.lobby(|row| row.name = "Foyer".to_owned());
    page.answers(ask.then, Ok(Answer::Saved(2)));
    page.shows(LOBBY, "Lobby");
    let (_, update) = page.commit().expect("the name back");
    assert_eq!(update, named("Lobby", 2));
}

#[test]
fn a_name_that_was_refused_stays_and_is_sent_once_more() {
    let mut page = Page::open();
    page.types("Foyer");
    let (ask, first) = page.commit().expect("a name");
    page.answers(ask.then, Err(RequestError::TimedOut));
    page.shows(LOBBY, "Foyer");
    let (_, second) = page.commit().expect("the same once more");
    assert_eq!(second, first);
}

/// Somebody gives the Lobby another name before the answer comes, or while
/// none does: the one that was sent is over, and no save sends it again.
#[test]
fn a_name_the_party_took_is_over_before_the_answer() {
    for result in [Ok(Answer::Saved(2)), Err(RequestError::TimedOut)] {
        let mut page = Page::open();
        page.types("Foyer");
        let (ask, _) = page.commit().expect("a name");
        page.lobby(|row| row.name = "Foyer".to_owned());
        page.lobby(|row| row.name = "Garden".to_owned());
        page.shows(LOBBY, "Garden");
        page.answers(ask.then, result);
        page.shows(LOBBY, "Garden");
        page.writes(|held| held.admin_channel_topic = "Roses".to_owned());
        let (_, update) = page.commit().expect("a topic");
        assert_eq!(update.name, None);
    }
}

/// The party had it, and somebody gave the Lobby another name before the window
/// looked: the answer says that what was sent is over, and not what was typed
/// since.
#[test]
fn a_save_that_ended_well_lets_go_of_what_it_sent() {
    let ok = || Ok(Answer::Saved(2));
    let cases = [
        (None, ok(), "Garden"),
        (Some("Foyer "), ok(), "Garden"),
        (Some("Hall"), ok(), "Hall"),
        (None, Err(RequestError::TimedOut), "Foyer"),
    ];
    for (typed_since, result, shown) in cases {
        let mut page = Page::open();
        page.types("Foyer");
        let (ask, _) = page.commit().expect("a name");
        if let Some(name) = typed_since {
            page.types(name);
        }
        page.lobby(|row| {
            row.name = "Garden".to_owned();
            row.revision += 1;
        });
        page.answers(ask.then, result);
        page.shows(LOBBY, shown);
        page.writes(|held| held.admin_channel_topic = "Roses".to_owned());
        let (_, update) = page.commit().expect("a topic");
        let sent = Some(shown.to_owned()).filter(|name| name != "Garden");
        assert_eq!(update.name, sent, "{typed_since:?}");
    }
}

/// A space that was typed since stays, for the next word may follow it.
#[test]
fn a_space_typed_during_a_save_stays_after_it() {
    for is_answer_first in [false, true] {
        let mut page = Page::open();
        page.types("Foyer");
        let (ask, _) = page.commit().expect("a name");
        page.types("Foyer ");
        if is_answer_first {
            page.answers(ask.then.clone(), Ok(Answer::Saved(2)));
        }
        page.lobby(|row| row.name = "Foyer".to_owned());
        if !is_answer_first {
            page.answers(ask.then, Ok(Answer::Saved(2)));
        }
        page.shows(LOBBY, "Foyer ");
        assert!(page.commit().is_none());
    }
}

/// A second request would name the revision that the first one ends.
#[test]
fn a_name_that_is_on_its_way_is_not_sent_again() {
    let mut page = Page::open();
    page.types("Foyer");
    let (first, _) = page.commit().expect("a name");
    assert!(page.commit().is_none());
    page.types("Foyer ");
    assert!(page.commit().is_none());
    page.shows(LOBBY, "Foyer");
    // The topic is another thing.
    page.writes(|held| held.admin_channel_topic = "Doors open".to_owned());
    let (_, update) = page.commit().expect("a topic");
    assert_eq!(
        (update.name, update.topic.as_deref()),
        (None, Some("Doors open"))
    );
    // Nor is another name.
    page.types("Hall");
    let (second, update) = page.commit().expect("another name");
    assert_eq!(update, named("Hall", 1));
    // The end of the first save says nothing of the second.
    page.answers(first.then, Err(RequestError::TimedOut));
    page.shows(LOBBY, "Hall");
    assert!(page.commit().is_none());
    page.answers(second.then, Err(RequestError::TimedOut));
    page.shows(LOBBY, "Hall");
    let (_, update) = page.commit().expect("the same once more");
    assert_eq!(update.name.as_deref(), Some("Hall"));
}

/// The name that the party still has, sent while another is on its way: it is
/// not there before the other one was.
#[test]
fn a_name_that_is_sent_back_is_not_over_at_once() {
    let mut page = Page::open();
    page.types("Foyer");
    page.commit().expect("a name");
    page.types("Lobby");
    let (_, update) = page.commit().expect("the name back");
    assert_eq!(update, named("Lobby", 1));
    page.lobby(|row| row.name = "Foyer".to_owned());
    page.shows(LOBBY, "Lobby");
}

/// The press was drawn for the Lobby, and another channel is on show by now.
#[test]
fn an_override_is_set_where_it_was_pressed() {
    let mut page = Page::open();
    let everyone = RoleId(data(&mut page.sources).everyone_role_id);
    page.select(LOUNGE);
    let effects = page.allows(LOBBY, everyone, Permissions::CONNECT);
    let [Effect::Request(ask)] = effects.as_slice() else {
        panic!("one request: {effects:?}");
    };
    let PartyRequest::SetOverwrite(set) = &ask.request else {
        panic!("not an override: {:?}", ask.request);
    };
    assert_eq!(set.channel_id, LOBBY);
    // The list of the Lounge stays as it is.
    assert_eq!(page.view.admin.extra_overrides, []);
}
