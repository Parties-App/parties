//! The button and its menu: when there is one, what stands in it, and who may
//! start what.

use parties_proto::limits::MAX_ACTIVITIES_STARTED;

use super::*;

const MAY_NOT: &str = "You may not use activities here";

#[test]
fn what_runs_comes_first_and_then_what_can_be_started() {
    let mut window = Window::open();
    window.party(|party| {
        for (id, name) in [("org.example.b", "backgammon"), ("org.example.z", "Zonk")] {
            add(&mut party.plugins, (id, name, "A game"), false);
        }
        run(
            party,
            vec![
                activity(1, "org.example.z", LOBBY, JONAS),
                saying(activity(2, MUSIC, LOBBY, ME), "Night Drive"),
                // Of another channel: no row of this menu.
                activity(3, POKER, STUDIO, JONAS),
            ],
        );
    });
    window.press(ActivityCommand::OpenMenu);
    let menu = window.menu();
    assert_eq!((menu.party, menu.room), (PartyId(1), RoomId(LOBBY)));
    assert_eq!(menu.name, "Lobby");
    let rows = menu.rows.iter();
    let rows: Vec<_> = rows
        .map(|row| (&row.name[..], &row.line[..], row.standing))
        .collect();
    assert_eq!(
        rows,
        [
            (
                "Music",
                "Started by Mila, Night Drive",
                ActivityStanding::Runs
            ),
            ("Zonk", "Started by Jonas", ActivityStanding::Runs),
            ("backgammon", "A game", ActivityStanding::CanStart),
            ("Poker", "Cards", ActivityStanding::CanStart),
        ]
    );
}

/// Nothing to start and nothing that runs, or a host that turned plugins off.
#[test]
fn there_is_no_button_without_anything_behind_it() {
    let mut window = Window::open();
    assert!(window.shown().offered);
    window.press(ActivityCommand::OpenMenu);
    window.party(|party| party.plugins.offered = false);
    assert_eq!(window.shown(), Activities::default());
    window.party(|party| party.plugins.offered = true);
    assert!(window.shown().offered);
    assert_eq!(window.shown().menu, None, "it does not open by itself");

    // None is on in this channel.
    window.party(|party| {
        let running = party.plugins.running.values();
        let elsewhere = running.map(|plugin| {
            let mut plugin = v2::Plugin::clone(plugin);
            plugin.channel_ids = vec![STUDIO];
            (plugin.id.clone(), plugin.into())
        });
        party.plugins.running = std::sync::Arc::new(elsewhere.collect());
    });
    assert!(!window.shown().offered);
    window.press(ActivityCommand::OpenMenu);
    assert_eq!(window.shown().menu, None);
    window.start(POKER);
    assert_eq!(window.asked, []);

    // What runs is reason enough.
    window.party(|party| run(party, vec![activity(1, POKER, LOBBY, JONAS)]));
    window.press(ActivityCommand::OpenMenu);
    assert_eq!(window.menu().rows.len(), 1);
}

/// The menu is of the channel the user is in, and goes when they leave it or
/// the window turns to something else.
#[test]
fn the_menu_goes_with_its_channel() {
    let leave: [fn(&mut Window); 4] = [
        |window| window.party(|party| people(party, &[(MY_SESSION, ME, STUDIO)])),
        |window| window.party(|party| people(party, &[])),
        |window| window.go(Command::ShowView(View::Home)),
        |window| window.sources.sessions.clear(),
    ];
    for leave in leave {
        let mut window = Window::open();
        window.press(ActivityCommand::OpenMenu);
        assert!(window.shown().menu.is_some());
        leave(&mut window);
        window.finish(Vec::new());
        assert_eq!(window.shown().menu, None);
        assert_eq!(window.view.activities.menu, None);
    }
}

/// The rule of the server, as the row says it, while the menu is open.
#[test]
fn who_may_not_start_reads_why() {
    let cannot = |words: &str| (ActivityStanding::CannotStart, words.to_owned());
    let mut window = Window::open();
    window.press(ActivityCommand::OpenMenu);

    window.party(|party| forbid(party, Permissions::USE_AUX_AUDIO));
    assert_eq!(
        window.stands(MUSIC),
        cannot("You may join here, but not start")
    );
    assert_eq!(window.stands(POKER).0, ActivityStanding::CanStart);
    window.start(MUSIC);
    assert_eq!(window.asked, []);

    window.party(|party| allow(party, Permissions::USE_AUX_AUDIO));
    assert_eq!(window.stands(MUSIC).0, ActivityStanding::CanStart);
    let mute = |party: &mut PartyData, muted| {
        let mut me = v2::Member::clone(party.own());
        me.server_muted = muted;
        party.members = vec![(ME, me)].into_iter().collect();
    };
    window.party(|party| mute(party, true));
    assert_eq!(
        window.stands(MUSIC),
        cannot("You are muted here, so you cannot start it")
    );
    assert_eq!(window.stands(POKER).0, ActivityStanding::CanStart);
    window.party(|party| mute(party, false));
    assert_eq!(window.stands(MUSIC).0, ActivityStanding::CanStart);

    // In this channel only.
    window.party(|party| forbid_in(party, STUDIO));
    assert_eq!(window.stands(POKER).0, ActivityStanding::CanStart);
    window.party(|party| forbid_in(party, LOBBY));
    assert_eq!(window.stands(POKER), cannot(MAY_NOT));
    assert_eq!(window.stands(MUSIC), cannot(MAY_NOT));
    window.start(POKER);
    assert_eq!(window.asked, []);
}

/// The right goes while the party is asked: the row waits for the answer.
#[test]
fn a_start_under_way_outlasts_the_right() {
    let mut window = Window::open();
    window.press(ActivityCommand::OpenMenu);
    window.start(POKER);
    window.party(|party| forbid(party, Permissions::USE_ACTIVITIES));
    assert_eq!(window.stands(POKER).0, ActivityStanding::Starting);
    window.answers_start(Err(denied()));
    assert_eq!(
        window.stands(POKER),
        (ActivityStanding::CannotStart, MAY_NOT.to_owned())
    );
}

/// As many as the party takes of one member, wherever they run.
#[test]
fn who_has_enough_running_ends_one_first() {
    let mut window = Window::open();
    window.press(ActivityCommand::OpenMenu);
    let own = |count: usize| {
        let ids = 0..u64::try_from(count).unwrap();
        ids.map(|id| activity(id + 1, "org.example.gone", STUDIO, ME))
            .collect::<Vec<_>>()
    };
    window.party(|party| run(party, own(MAX_ACTIVITIES_STARTED - 1)));
    assert_eq!(window.stands(POKER).0, ActivityStanding::CanStart);
    window.party(|party| run(party, own(MAX_ACTIVITIES_STARTED)));
    let words = format!("You have {MAX_ACTIVITIES_STARTED} running. End one first.");
    assert_eq!(window.stands(POKER), (ActivityStanding::CannotStart, words));
}

/// One that stops, or whose face is not here, is not offered; what it runs
/// stays as long as the party says it does.
#[test]
fn a_plugin_that_is_not_there_is_not_offered() {
    let mut window = Window::open();
    window.press(ActivityCommand::OpenMenu);
    window.party(|party| {
        let faces = std::sync::Arc::make_mut(&mut party.plugins.faces);
        faces.remove(MUSIC);
        let running = std::sync::Arc::make_mut(&mut party.plugins.running);
        running.remove(POKER);
        run(party, vec![activity(1, MUSIC, LOBBY, JONAS)]);
    });
    let rows = window.menu().rows;
    let rows: Vec<_> = rows
        .iter()
        .map(|row| (&row.name[..], row.activity))
        .collect();
    assert_eq!(rows, [("An activity", Some(1))]);
}
