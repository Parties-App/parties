//! Where the sound of a call goes: to a headset that comes, away from one that
//! goes, and where the user sends it in the client or in a view of the system.

use super::*;

#[test]
fn a_headset_that_is_connected_takes_the_call_and_nothing_loops() {
    let mut client = Client::in_a_room();
    assert_eq!(client.listen(&specific("speaker")), Ok(()));
    // The system sends the sound to a headset that comes.
    {
        let mut world = client.phone.world();
        world.headset = Some(buds());
        world.on_speaker = false;
        world.preferred = None;
    }
    client.told(Event::RouteMoved);
    client.phone.done();
    // The user chose the loudspeaker, so only the speakers open again.
    assert_eq!(client.poll(), [Direction::Playback]);
    assert_eq!(client.listen(&specific("speaker")), Ok(()));
    assert!(client.phone.world().on_speaker);
    for _ in 0..3 {
        client.told(Event::RouteMoved);
        assert_eq!(client.poll(), []);
    }
    assert!(client.runs());
    // Asked for, the headset is used with its microphone.
    assert_eq!(client.listen(&specific("bluetooth:Buds")), Ok(()));
    assert!(!client.phone.world().on_speaker);
    assert_eq!(client.phone.world().preferred, Some(buds()));
    assert_eq!(client.poll(), []);
}

#[test]
fn the_loudspeaker_needs_another_category() {
    let mut client = Client::in_a_room();
    assert_eq!(client.heard_on().as_deref(), Some("earpiece"));
    assert_eq!(client.listen(&specific("speaker")), Ok(()));
    assert!(client.phone.done().contains(&"category"));
    assert_eq!(client.heard_on().as_deref(), Some("speaker"));
    assert_eq!(client.listen(&specific("earpiece")), Ok(()));
    assert_eq!(client.heard_on().as_deref(), Some("earpiece"));
}

#[test]
fn a_headset_that_goes_leaves_the_sound_at_the_ear() {
    let mut client = Client::new();
    client.phone.world().headset = Some(buds());
    // As the session is set up for the headset, before anybody orders again.
    assert_eq!(client.listen(&DeviceChoice::Default), Ok(()));
    assert_eq!(client.heard_on().as_deref(), Some("bluetooth:Buds"));
    client.phone.world().headset = None;
    client.told(Event::DeviceGone);
    assert_eq!(client.heard_on().as_deref(), Some("earpiece"));
}

#[test]
fn a_way_chosen_in_a_view_of_the_system_is_told_at_once_and_not_undone() {
    let mut client = Client::in_a_room();
    client.phone.world().on_speaker = true;
    client.told(Event::RouteOverridden);
    assert_eq!(client.devices.news(), Some(News::OfTheRoute));
    assert_eq!(client.poll(), []);
    assert_eq!(client.devices.news(), None);
    let backend = client.devices.backend();
    let speaker = Some(DeviceId::new("speaker"));
    assert_eq!(backend.router.used(), speaker);
    assert_eq!(AudioBackend::chosen_elsewhere(backend), speaker);
    assert_eq!(AudioBackend::chosen_elsewhere(backend), None, "said once");
    // What the client orders itself is told to nobody.
    assert_eq!(client.listen(&specific("speaker")), Ok(()));
    client.told(Event::RouteOverridden);
    assert_eq!(client.poll(), []);
    let backend = client.devices.backend();
    assert_eq!(AudioBackend::chosen_elsewhere(backend), None);
}

#[test]
fn a_system_that_undoes_the_route_each_time_does_not_reopen_the_speakers_for_ever() {
    for talks in [true, false] {
        let mut client = Client::new();
        client.phone.world().headset = Some(buds());
        if talks {
            assert_eq!(client.talk(), Ok(()));
        }
        assert_eq!(client.listen(&specific("speaker")), Ok(()));
        let undone = |client: &mut Client, rounds: u32| {
            let mut opened = 0;
            for _ in 0..rounds {
                // It followed.
                assert_eq!(client.poll(), []);
                {
                    let mut world = client.phone.world();
                    world.on_speaker = false;
                    world.preferred = None;
                }
                client.told(Event::RouteMoved);
                if client.poll() == [Direction::Playback] {
                    opened += 1;
                    assert_eq!(client.listen(&specific("speaker")), Ok(()));
                }
            }
            opened
        };
        assert_eq!(undone(&mut client, 10), route::MOST_RETURNS);
        assert!(client.runs());
        // The user chooses, and it is tried anew.
        assert_eq!(client.listen(&specific("bluetooth:Buds")), Ok(()));
        assert_eq!(client.listen(&specific("speaker")), Ok(()));
        assert_eq!(undone(&mut client, 10), route::MOST_RETURNS);
    }
}

#[test]
fn headphones_unplugged_while_the_ports_are_read_are_not_listed() {
    let client = Client::new();
    client.phone.world().headset = Some(NamedPort {
        port: Port::Headphones,
        name: "Headphones".to_owned(),
    });
    let default = || {
        let list = client.devices.backend().devices(Direction::Playback);
        list.expect("listed").default.map(|id| id.0)
    };
    assert_eq!(default().as_deref(), Some("wired"));
    client.phone.world().unplugs_while_read = true;
    assert_eq!(default().as_deref(), Some("earpiece"));
    assert_eq!(default().as_deref(), Some("earpiece"));
}
