//! What a plugin knows of the rooms once it has taken everything: an answer is
//! never followed by somebody who came or went before it and whose way back is
//! told to nobody.

use std::collections::BTreeSet;

use proptest::prelude::*;

use super::*;

/// A number of people that cannot all be remembered.
const CROWD: u64 = MAX_LATE_PEOPLE as u64 + 1;

#[test]
fn whoever_is_forgotten_at_the_bound_is_asked_for_after_all_that_waits() {
    let now = Instant::now();
    // The first event of the run still waits.
    let mut queues = Queues::new(Vec::new(), now);
    for id in 0..MAX_EVENTS as u64 {
        queues.passed(joined(id), now);
    }
    for id in 0..MAX_LATE_PEOPLE as u64 {
        queues.passed(left(id), now);
    }
    queues.passed(joined(CROWD), now);
    let events = told(&mut queues, now);
    assert_eq!(events.len(), 1 + MAX_EVENTS + 1);
    assert_eq!(events[..2], ["configured", "joined-0"]);
    assert_eq!(events[MAX_EVENTS..], ["joined-1023", "configured"]);
}

/// Somebody comes, the channel is taken away and given back, and they left in
/// between, which nobody tells.
#[test]
fn a_channel_given_back_is_asked_for_after_who_came_into_it_before() {
    let now = Instant::now();
    let mut queues = begun(now);
    queues.configured(now);
    queues.passed(joined(1), now);
    queues.configured(now);
    queues.configured(now);
    let events = told(&mut queues, now);
    assert_eq!(events, ["configured", "joined-1", "configured"]);
}

#[test]
fn the_first_that_waits_keeps_its_place_and_only_the_second_moves() {
    let now = Instant::now();
    let mut queues = begun(now);
    queues.configured(now);
    for id in 1..=3 {
        queues.command(command(id), now).expect("room");
        queues.passed(joined(id), now);
        queues.configured(now);
    }
    let expected = [
        "configured",
        "command-1",
        "joined-1",
        "command-2",
        "joined-2",
        "command-3",
        "joined-3",
        "configured",
    ];
    assert_eq!(told(&mut queues, now), expected);
    assert_eq!(queues.ordinary, 0);
}

#[test]
fn it_stands_also_behind_those_who_found_no_room() {
    let now = Instant::now();
    let mut queues = begun(now);
    queues.activity_started(activity(1), now);
    queues.view_opened(view(1), now).expect("room");
    let _ = told(&mut queues, now);
    for id in 0..MAX_EVENTS as u64 {
        queues.command(command(id), now).expect("room");
    }
    queues.configured(now);
    queues.passed(joined(1), now);
    queues.configured(now);
    queues.passed(joined(2), now);
    // Told where they stand already, before the question.
    queues.passed(left(1), now);
    queues.configured(now);
    queues.view_closed(1, now);
    queues.activity_ended(1, now);
    let events = told(&mut queues, now);
    let expected = [
        "configured",
        "closed-1",
        "ended-1",
        "left-1",
        "joined-2",
        "configured",
    ];
    assert_eq!(events[MAX_EVENTS..], expected);
    assert_eq!((queues.ordinary, queues.late.len()), (0, 0));
}

#[test]
fn the_first_keeps_its_place_among_those_who_found_no_room() {
    let now = Instant::now();
    let mut queues = begun(now);
    for id in 0..MAX_EVENTS as u64 {
        queues.command(command(id), now).expect("room");
    }
    for id in 1..=3 {
        queues.passed(joined(id), now);
        queues.configured(now);
    }
    let expected = [
        "joined-1",
        "configured",
        "joined-2",
        "joined-3",
        "configured",
    ];
    assert_eq!(told(&mut queues, now)[MAX_EVENTS..], expected);
}

type Place = (ChannelId, MemberId);

#[derive(Clone, Debug)]
enum Step {
    /// Comes when they are not there, and else goes.
    Pass {
        channel: ChannelId,
        member: MemberId,
    },
    /// More come than are remembered, and some of them go again.
    Crowd {
        stay: u64,
    },
    /// The plugin is on for these from now on.
    On {
        channels: BTreeSet<ChannelId>,
    },
    /// Only its settings are others.
    Settings,
    /// Commands until one is refused.
    Fill,
    Take {
        count: usize,
    },
}

fn step() -> impl Strategy<Value = Step> {
    let channel = 1..3u64;
    let channels = prop::collection::btree_set(channel.clone(), 0..=2);
    prop_oneof![
        24 => (channel, 0..3u64).prop_map(|(channel, member)| Step::Pass { channel, member }),
        3 => (0..=CROWD).prop_map(|stay| Step::Crowd { stay }),
        8 => channels.prop_map(|channels| Step::On { channels }),
        4 => Just(Step::Settings),
        3 => Just(Step::Fill),
        8 => (1..6usize).prop_map(|count| Step::Take { count }),
        1 => Just(Step::Take { count: MAX_EVENTS }),
    ]
}

/// The voice channels, a plugin that does what the interface says, and what is
/// between them.
struct Party {
    queues: Queues,
    now: Instant,
    there: BTreeSet<Place>,
    on: BTreeSet<ChannelId>,
    /// What the plugin believes of the channels it is on for.
    believed: BTreeSet<Place>,
}

impl Party {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            queues: Queues::new(Vec::new(), now),
            now,
            there: BTreeSet::new(),
            on: BTreeSet::from([1]),
            believed: BTreeSet::new(),
        }
    }

    /// Those the server names when it is asked.
    fn answer(&self) -> BTreeSet<Place> {
        let there = self.there.iter();
        there
            .filter(|(channel, _)| self.on.contains(channel))
            .copied()
            .collect()
    }

    fn pass(&mut self, channel: ChannelId, id: MemberId) {
        let presence = Presence {
            channel,
            member: member(id),
        };
        let passage = if self.there.remove(&(channel, id)) {
            Passage::Left(presence)
        } else {
            self.there.insert((channel, id));
            Passage::Joined(presence)
        };
        if self.on.contains(&channel) {
            self.queues.passed(passage, self.now);
        }
    }

    fn does(&mut self, step: Step) {
        match step {
            Step::Pass { channel, member } => self.pass(channel, member),
            Step::Crowd { stay } => {
                let crowd = 100..100 + CROWD;
                crowd.clone().for_each(|id| self.pass(1, id));
                crowd.skip(stay as usize).for_each(|id| self.pass(1, id));
            }
            Step::On { channels } => {
                self.on = channels;
                self.queues.configured(self.now);
            }
            Step::Settings => self.queues.configured(self.now),
            Step::Fill => while self.queues.command(command(0), self.now).is_ok() {},
            Step::Take { count } => drop(self.takes(count)),
        }
    }

    /// The plugin takes so many events, if there are so many.
    fn takes(&mut self, count: usize) -> Vec<Event> {
        let mut taken = Vec::new();
        while taken.len() < count {
            let Some((event, _)) = self.queues.take(self.now) else {
                break;
            };
            match &event {
                Event::Configured => self.believed = self.answer(),
                Event::VoiceJoined(presence) => {
                    self.believed.insert((presence.channel, presence.member.id));
                }
                Event::VoiceLeft(presence) => {
                    self.believed
                        .remove(&(presence.channel, presence.member.id));
                }
                _ => {}
            }
            taken.push(event);
        }
        taken
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn whoever_takes_everything_knows_who_is_there(
        steps in prop::collection::vec(step(), 1..60),
    ) {
        let mut party = Party::new();
        for step in steps {
            party.does(step);
            let configured = party.queues.waiting().filter(|event| is_configured(event));
            prop_assert!(configured.count() <= 2);
        }
        let rest = party.takes(usize::MAX);
        prop_assert_eq!(&party.believed, &party.answer());
        let asked = rest.iter().rposition(is_configured);
        for event in &rest[asked.map_or(0, |index| index + 1)..] {
            if let Event::VoiceJoined(presence) | Event::VoiceLeft(presence) = event {
                prop_assert!(party.on.contains(&presence.channel), "{:?} after the last answer", event);
            }
        }
        prop_assert_eq!((party.queues.ordinary, party.queues.late.len()), (0, 0));
    }
}
