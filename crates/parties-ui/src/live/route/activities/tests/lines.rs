//! The lines in the list of channels.

use super::*;

/// What the lines of a channel say, of the party in front.
fn lines(window: &Window, room: u64) -> Vec<String> {
    let shown = window.shown();
    let lines = shown.in_room(RoomId(room)).map(|room| room.lines.iter());
    lines
        .into_iter()
        .flatten()
        .map(|line| line.text.clone())
        .collect()
}

#[test]
fn a_line_says_the_status_of_the_moment_in_every_voice_channel() {
    let mut window = Window::open();
    assert_eq!(window.shown().rooms, []);
    window.party(|party| {
        run(
            party,
            vec![
                activity(1, POKER, LOBBY, JONAS),
                saying(activity(2, MUSIC, LOBBY, ME), "Night Drive"),
                saying(activity(3, POKER, STUDIO, JONAS), "4 at the table"),
            ],
        );
    });
    // By its name while it says nothing, and in the order they were started.
    assert_eq!(lines(&window, LOBBY), ["Poker", "Night Drive"]);
    assert_eq!(lines(&window, STUDIO), ["4 at the table"]);
    let shown = window.shown();
    assert_eq!(shown.in_room(RoomId(STUDIO)).unwrap().name, "Studio");

    window.party(|party| {
        let now = saying(activity(3, POKER, STUDIO, JONAS), "Jonas won");
        run(party, vec![now]);
    });
    assert_eq!(lines(&window, LOBBY), [""; 0]);
    assert_eq!(lines(&window, STUDIO), ["Jonas won"]);

    // The user is in no voice channel, and sees them all the same.
    window.party(|party| people(party, &[]));
    assert_eq!(lines(&window, STUDIO), ["Jonas won"]);
}

#[test]
fn the_lines_are_of_the_party_in_front() {
    let mut window = Window::open();
    let other = session(9, 2, party_data("Old Guild"));
    window.sources.sessions.push(other);
    window.party(|party| run(party, vec![activity(1, POKER, LOBBY, JONAS)]));
    assert_eq!(lines(&window, LOBBY), ["Poker"]);
    window.view.front = Some(2);
    window.view.view = View::Party(PartyId(2));
    window.finish(Vec::new());
    assert_eq!(window.shown().rooms, []);
}

/// A plugin says it: one line that turns nothing, whatever it holds.
#[test]
fn the_words_of_a_plugin_break_no_line() {
    let hostile = "won\n\n\tthe\u{202E}pot\0\u{200B} \u{1b}[31m";
    let mut window = Window::open();
    window.press(ActivityCommand::OpenMenu);
    window.party(|party| {
        run(
            party,
            vec![saying(activity(1, POKER, LOBBY, JONAS), hostile)],
        );
    });
    let line = lines(&window, LOBBY).remove(0);
    let row = window.row(POKER).line;
    for text in [&line, &row] {
        let odd = |c: char| c.is_control() || ('\u{200B}'..='\u{202E}').contains(&c);
        assert!(!text.contains(odd), "{text:?}");
        assert!(text.contains("won"), "{text:?}");
    }
    // One that says only what is not drawn goes by its name.
    window.party(|party| {
        run(
            party,
            vec![saying(activity(1, POKER, LOBBY, JONAS), " \n\u{200B} ")],
        );
    });
    assert_eq!(lines(&window, LOBBY), ["Poker"]);
}

/// Who started it, whoever leads the channel, and for what plays sound whoever
/// may mute: the rule of the server.
#[test]
fn a_line_has_a_menu_for_whoever_may_end_it() {
    let can_end = |window: &Window| -> Vec<bool> {
        let shown = window.shown();
        let lines = &shown.in_room(RoomId(LOBBY)).expect("lines").lines;
        lines.iter().map(|line| line.can_end).collect()
    };
    let mut window = Window::open();
    window.party(|party| {
        run(
            party,
            vec![
                activity(1, POKER, LOBBY, ME),
                activity(2, POKER, LOBBY, JONAS),
                activity(3, MUSIC, LOBBY, JONAS),
            ],
        );
    });
    assert_eq!(can_end(&window), [true, false, false]);
    window.press(ActivityCommand::OpenLineMenu(of_party(2)));
    assert_eq!(window.shown().line_menu, None);

    window.party(|party| allow(party, Permissions::MUTE_MEMBERS));
    assert_eq!(can_end(&window), [true, false, true]);
    window.party(|party| allow(party, Permissions::MANAGE_CHANNELS));
    assert_eq!(can_end(&window), [true, true, true]);

    window.press(ActivityCommand::OpenLineMenu(of_party(2)));
    assert_eq!(window.shown().line_menu, Some(of_party(2)));
    // The right goes with the menu open.
    let rights = Permissions::MANAGE_CHANNELS | Permissions::MUTE_MEMBERS;
    window.party(|party| forbid(party, rights));
    assert_eq!(window.shown().line_menu, None);
    window.party(|party| allow(party, rights));
    assert_eq!(window.shown().line_menu, None, "it does not open by itself");

    // And so does the activity.
    window.press(ActivityCommand::OpenLineMenu(of_party(1)));
    window.party(|party| run(party, Vec::new()));
    assert_eq!(window.view.activities.line_menu, None);
}

/// One menu at a time.
#[test]
fn the_menus_close_each_other() {
    let mut window = Window::open();
    window.party(|party| run(party, vec![activity(1, POKER, LOBBY, ME)]));
    window.press(ActivityCommand::OpenMenu);
    window.press(ActivityCommand::OpenLineMenu(of_party(1)));
    let shown = window.shown();
    assert_eq!((shown.menu, shown.line_menu), (None, Some(of_party(1))));
    window.press(ActivityCommand::OpenMenu);
    assert_eq!(window.shown().line_menu, None);
    window.go(Command::TogglePartyMenu);
    assert_eq!(window.shown().menu, None);
    assert!(window.state().party_menu_open);
}
