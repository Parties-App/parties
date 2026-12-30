//! Whom a running plugin hears of when they come into its voice channels and
//! leave them. What hears is played by the test.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use parties_perm::{ChannelId, Permissions};
use parties_plugin_host::Usage;
use parties_plugin_host::world::{Passage, Presence};
use parties_proto::v2::{self, ChannelKind, client_frame::Body};
use parties_server::plugins::RunState;
use parties_testkit::TestPlugin;
use proptest::prelude::*;

use super::common::plugins::runs;
use super::common::{Client, Harness, Login};
use super::{MUSIC, channels, enable};

/// Stands among what the plugin heard where it is to ask anew.
const CONFIGURED: &str = "configured";

/// What the plugin heard and was not looked at yet.
#[derive(Clone, Default)]
struct Heard(Arc<Mutex<Vec<String>>>);

impl Heard {
    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().expect("a list"))
    }
}

struct Rooms {
    h: Harness,
    owner: Client,
    /// The plugin is on for the first two.
    on: ChannelId,
    second: ChannelId,
    off: ChannelId,
    heard: Heard,
}

/// The plugin runs, and says so.
fn starts(h: &mut Harness, heard: &Heard) {
    let heard = heard.clone();
    let hear = move |passage: Passage| {
        let (word, Presence { channel, member }) = match passage {
            Passage::Joined(presence) => ("in", presence),
            Passage::Left(presence) => ("out", presence),
        };
        let line = format!("{word} {channel} {}", member.name);
        heard.0.lock().expect("a list").push(line);
    };
    let usage = Usage {
        memory: 0,
        memory_limit: 0,
        disk: 0,
        disk_limit: 0,
        processor: Duration::ZERO,
        running: Duration::ZERO,
    };
    let run = h.plugin_run(MUSIC);
    h.plugin_became(MUSIC, run, runs(usage, hear));
}

fn rooms() -> Rooms {
    let (mut h, owner) = Harness::open();
    let [on, second, off] =
        ["on", "second", "off"].map(|name| h.create_channel(owner, ChannelKind::Voice, name, None));
    h.install(owner, &TestPlugin::new(MUSIC, "1.0.0"));
    h.ok(owner, channels(&[on, second]));
    h.ok(owner, enable(true));
    let heard = Heard::default();
    starts(&mut h, &heard);
    Rooms {
        h,
        owner,
        on,
        second,
        off,
        heard,
    }
}

fn there(h: &mut Harness, channel: ChannelId) -> Vec<String> {
    let run = h.plugin_run(MUSIC);
    let there = h.plugin_asks(MUSIC, run, |world| world.in_voice(channel.0));
    let there = there.expect("it is wanted").into_iter();
    there.map(|member| member.name).collect()
}

fn kick(member: Client) -> Body {
    Body::KickMember(v2::KickMember {
        user_id: member.user.0,
    })
}

fn shift(member: Client, to: ChannelId) -> Body {
    Body::MoveMember(v2::MoveMember {
        user_id: member.user.0,
        channel_id: to.0,
        session_id: 0,
    })
}

#[test]
fn it_hears_who_comes_and_goes_where_it_is_on_and_of_nobody_else() {
    let Rooms {
        mut h,
        owner,
        on,
        second,
        off,
        heard,
    } = rooms();
    let ada = h.join(2, "Ada");
    let (a, b) = (on.0, second.0);
    h.join_voice(ada, off);
    assert!(heard.take().is_empty(), "it is not on there");
    h.join_voice(ada, on);
    assert_eq!(heard.take(), [format!("in {a} Ada")]);
    // Muted, and joined once more: nobody came.
    h.ok(
        ada,
        Body::SetVoiceState(v2::SetVoiceState {
            self_muted: Some(true),
            ..Default::default()
        }),
    );
    h.join_voice(ada, on);
    assert!(heard.take().is_empty());
    h.join_voice(ada, second);
    assert_eq!(
        heard.take(),
        [format!("out {a} Ada"), format!("in {b} Ada")]
    );
    h.ok(owner, shift(ada, on));
    assert_eq!(
        heard.take(),
        [format!("out {b} Ada"), format!("in {a} Ada")]
    );
    h.ok(owner, shift(ada, off));
    assert_eq!(heard.take(), [format!("out {a} Ada")]);
    h.ok(owner, shift(ada, on));
    assert_eq!(heard.take(), [format!("in {a} Ada")]);
    h.ok(ada, Body::LeaveVoice(v2::LeaveVoice {}));
    assert_eq!(heard.take(), [format!("out {a} Ada")]);
    h.check();
}

/// What takes somebody out of their room, by the owner's hand or not.
type TakesOut = fn(&mut Harness, Client, Client);

/// Every way out of a room that nobody walks by themselves. The name is there
/// also for somebody who is no member any more.
#[test]
fn it_hears_of_whoever_is_taken_out_of_a_room() {
    let Rooms {
        mut h,
        owner,
        on,
        heard,
        ..
    } = rooms();
    let everyone = h.everyone();
    let (connect, none) = (Permissions::CONNECT, Permissions::EMPTY);
    let ways: [(&str, TakesOut); 4] = [
        ("Ada", |h, owner, member| {
            h.ok(owner, kick(member));
        }),
        ("Bob", |h, _, member| h.disconnect(member)),
        ("Cleo", |h, owner, member| {
            let user_id = member.user.0;
            h.ok(
                owner,
                Body::DisconnectMember(v2::DisconnectMember {
                    user_id,
                    session_id: 0,
                }),
            );
        }),
        ("Dan", |h, _, member| {
            h.ok(member, Body::LeaveServer(v2::LeaveServer {}));
        }),
    ];
    let mut seed = 2;
    for (name, leaves) in ways {
        let member = h.join(seed, name);
        seed += 1;
        h.join_voice(member, on);
        leaves(&mut h, owner, member);
        let expected = [
            format!("in {} {name}", on.0),
            format!("out {} {name}", on.0),
        ];
        assert_eq!(heard.take(), expected);
    }
    let eve = h.join(seed, "Eve");
    h.join_voice(eve, on);
    heard.take();
    h.overwrite_role(owner, on, everyone, none, connect);
    assert_eq!(
        heard.take(),
        [format!("out {} Eve", on.0)],
        "the right is gone"
    );
    h.overwrite_role(owner, on, everyone, none, none);

    // The channel itself goes: first those in it, then it, and with that it
    // is told to ask again where it is on.
    h.join_voice(eve, on);
    heard.take();
    let id = parties_plugin_api::manifest::PluginId::parse(MUSIC).expect("an id");
    let told = |h: &Harness| h.plugins.runs.wanted[&id].configuration;
    let before = told(&h);
    let channel_id = on.0;
    h.ok(owner, Body::DeleteChannel(v2::DeleteChannel { channel_id }));
    assert_eq!(heard.take(), [format!("out {} Eve", on.0)]);
    assert_eq!(told(&h), before + 1);
    h.check();
}

/// A person is in a room or not, with however many devices.
#[test]
fn a_member_with_two_devices_comes_once_and_goes_once() {
    let Rooms {
        mut h,
        owner,
        on,
        second,
        heard,
        ..
    } = rooms();
    let phone = h.join(2, "Ada");
    let desk = h.login(2, &Login::named("Ada")).expect("a second device");
    let (a, b) = (on.0, second.0);
    h.join_voice(phone, on);
    assert_eq!(heard.take(), [format!("in {a} Ada")]);
    h.join_voice(desk, on);
    assert!(heard.take().is_empty());
    assert_eq!(there(&mut h, on), ["Ada"]);
    h.disconnect(phone);
    assert!(heard.take().is_empty(), "the other one is still there");
    h.join_voice(desk, second);
    assert_eq!(
        heard.take(),
        [format!("out {a} Ada"), format!("in {b} Ada")]
    );

    // Both are moved at once.
    let phone = h.login(2, &Login::named("Ada")).expect("again");
    h.join_voice(phone, second);
    assert!(heard.take().is_empty());
    h.ok(owner, shift(desk, on));
    let mut both = heard.take();
    both.sort();
    assert_eq!(both, [format!("in {a} Ada"), format!("out {b} Ada")]);
    h.check();
}

/// The answer and the changes after it are one story: whatever happens, who the
/// plugin believes to be there is who is there.
#[test]
fn what_it_was_answered_and_what_it_hears_afterwards_is_who_is_there() {
    let Rooms {
        mut h,
        owner,
        on,
        off,
        heard,
        ..
    } = rooms();
    let ada = h.join(2, "Ada");
    let bob = h.join(3, "Bob");
    h.join_voice(ada, off);
    // It is turned on for another channel, where somebody is already.
    let id = parties_plugin_api::manifest::PluginId::parse(MUSIC).expect("an id");
    let told = |h: &Harness| h.plugins.runs.wanted[&id].configuration;
    let before = told(&h);
    h.ok(owner, channels(&[on, off]));
    assert_eq!(told(&h), before + 1, "it is to ask again");
    // Somebody comes before it asks and somebody after it did.
    h.join_voice(bob, off);
    let mut believed: BTreeSet<String> = there(&mut h, off).into_iter().collect();
    h.join_voice(ada, on);
    h.join_voice(owner, off);
    for line in heard.take() {
        let words: Vec<&str> = line.split(' ').collect();
        if words[1] != off.0.to_string() {
            continue;
        }
        if words[0] == "in" {
            believed.insert(words[2].to_owned());
        } else {
            assert!(believed.remove(words[2]), "it never heard of {}", words[2]);
        }
    }
    let there: BTreeSet<String> = there(&mut h, off).into_iter().collect();
    assert_eq!(believed, there);
    assert_eq!(there.len(), 2);

    // Turned off there, it hears no more of it.
    h.ok(owner, channels(&[on]));
    h.join_voice(ada, off);
    assert_eq!(heard.take(), [format!("out {} Ada", on.0)]);
}

/// One that is being started again has nobody to tell.
#[test]
fn only_a_plugin_that_runs_hears_anything() {
    let Rooms {
        mut h,
        owner,
        on,
        heard,
        ..
    } = rooms();
    let ada = h.join(2, "Ada");
    let run = h.plugin_run(MUSIC);
    h.plugin_became(MUSIC, run, RunState::Preparing);
    h.join_voice(ada, on);
    assert!(heard.take().is_empty());
    assert_eq!(there(&mut h, on), ["Ada"], "it can ask");
    starts(&mut h, &heard);
    h.ok(owner, enable(false));
    h.join_voice(owner, on);
    assert!(heard.take().is_empty(), "it is off");
}

/// Something three members with two devices each can do, and the owner.
#[derive(Clone, Debug)]
enum Step {
    Join {
        device: usize,
        room: usize,
    },
    Leave {
        device: usize,
    },
    Move {
        device: usize,
        room: usize,
    },
    Lost {
        device: usize,
    },
    /// The plugin is on for the rooms whose bit is set.
    On {
        rooms: u8,
    },
    Restart,
}

fn step() -> impl Strategy<Value = Step> {
    let (device, room) = (0..6usize, 0..3usize);
    prop_oneof![
        6 => (device.clone(), room.clone()).prop_map(|(device, room)| Step::Join { device, room }),
        2 => device.clone().prop_map(|device| Step::Leave { device }),
        3 => (device.clone(), room).prop_map(|(device, room)| Step::Move { device, room }),
        2 => device.prop_map(|device| Step::Lost { device }),
        2 => (0..8u8).prop_map(|rooms| Step::On { rooms }),
        1 => Just(Step::Restart),
    ]
}

/// The plugin as it should be written: it asks when it is told to, and from
/// then on goes by what it hears.
#[derive(Default)]
struct Believes {
    /// The settings and channels it was last told of.
    configuration: Option<u64>,
    there: BTreeSet<(u64, String)>,
}

impl Believes {
    /// What whoever runs the plugin does after every change: behind all that
    /// was heard before it comes `configured`.
    fn is_told(&mut self, h: &Harness, heard: &Heard) {
        let mut wanted = h.plugins.runs.wanted.values();
        let configuration = wanted.next().map(|run| run.configuration);
        if self.configuration != configuration {
            self.configuration = configuration;
            let line = CONFIGURED.to_owned();
            heard.0.lock().expect("a list").push(line);
        }
    }

    fn listens(&mut self, h: &mut Harness, heard: &Heard) {
        for line in heard.take() {
            if line == CONFIGURED {
                self.there = is_there(h);
                continue;
            }
            let mut words = line.split(' ');
            let (word, room, name) = (words.next(), words.next(), words.next());
            let room: u64 = room.expect("a room").parse().expect("a number");
            let person = (room, name.expect("a name").to_owned());
            if word == Some("in") {
                self.there.insert(person);
            } else {
                self.there.remove(&person);
            }
        }
    }
}

/// Who is in the rooms the plugin is on for, as it is answered.
fn is_there(h: &mut Harness) -> BTreeSet<(u64, String)> {
    let run = h.plugin_run(MUSIC);
    let rooms = h.plugin_asks(MUSIC, run, |world| {
        let rooms = world.channels().into_iter();
        let people = rooms.flat_map(|room| {
            let people = world.in_voice(room.id).into_iter();
            people.map(move |member| (room.id, member.name))
        });
        people.collect()
    });
    rooms.expect("it is wanted")
}

/// Signs in one of the six devices, of which each of three members has two.
fn signs_in(h: &mut Harness, device: usize) -> Client {
    let (seed, name) = [(2, "Ada"), (3, "Bob"), (4, "Cleo")][device % 3];
    h.login(seed, &Login::named(name)).expect("admitted")
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 64, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn whoever_goes_by_the_answer_and_the_events_is_never_wrong(
        steps in prop::collection::vec((step(), any::<bool>()), 1..40)
    ) {
        let Rooms { mut h, owner, on, second, off, heard } = rooms();
        let rooms = [on, second, off];
        let mut devices: Vec<Client> = (0..6).map(|device| signs_in(&mut h, device)).collect();
        let mut plugin = Believes::default();
        for (step, looks) in steps {
            match step {
                Step::Join { device, room } => h.join_voice(devices[device], rooms[room]),
                Step::Leave { device } => {
                    h.ok(devices[device], Body::LeaveVoice(v2::LeaveVoice {}));
                }
                // Refused when they are in no room.
                Step::Move { device, room } => drop(h.request(owner, shift(devices[device], rooms[room]))),
                Step::Lost { device } => {
                    h.disconnect(devices[device]);
                    devices[device] = signs_in(&mut h, device);
                }
                Step::On { rooms: bits } => {
                    let on: Vec<ChannelId> = (0..3).filter(|bit| bits >> bit & 1 == 1).map(|bit| rooms[bit]).collect();
                    h.ok(owner, channels(&on));
                }
                Step::Restart => {
                    let run = h.plugin_run(MUSIC);
                    h.plugin_became(MUSIC, run, RunState::Preparing);
                    starts(&mut h, &heard);
                    // A new run begins with `configured`.
                    plugin.configuration = None;
                }
            }
            plugin.is_told(&h, &heard);
            if looks {
                plugin.listens(&mut h, &heard);
                prop_assert_eq!(&plugin.there, &is_there(&mut h));
            }
        }
    }
}
