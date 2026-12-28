//! Walks at random over what a user does and what others do to their
//! streams: whatever came before, Back and Forward lead somewhere, and what
//! is recorded is what is shown. The seeds are fixed, so a walk that fails
//! fails again; it says its seed and its steps.

use super::*;
use crate::live::SessionKey;
use crate::live::view::WatchedStream;
use crate::model::MAX_WATCHED;

/// A second voice room.
const DEN: u64 = 52;
const WALKS: u64 = 96;
const STEPS: usize = 40;
/// The people who share: a screen each, and some of them a camera. More
/// streams than may be watched.
const SHARERS: core::ops::Range<u64> = 100..107;
const WITH_CAMERA: core::ops::Range<u64> = 100..104;

type Shared = (u64, VideoKind);

/// What happens at one step.
#[derive(Clone, Debug)]
enum Step {
    /// The user does this.
    Do(Command),
    /// Somebody begins to share, or ends it.
    Toggles(Shared),
    /// The user is in this room now, where nobody shares yet, or in none.
    IsIn(Option<u64>),
}

/// Numbers that look random and are the same for the same seed (SplitMix64).
struct Dice(u64);

impl Dice {
    fn below(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((mixed ^ (mixed >> 31)) % sides as u64) as usize
    }

    fn one_of<T: Clone>(&mut self, of: &[T]) -> T {
        of[self.below(of.len())].clone()
    }
}

/// How many of the streams there are a walk goes over. With few of them it
/// often comes upon what it had before; only with all is the canvas full.
const POOLS: [usize; 4] = [2, 3, 4, usize::MAX];

fn everything_shared() -> Vec<Shared> {
    let screens = SHARERS.map(|owner| (owner, VideoKind::Screen));
    let cameras = WITH_CAMERA.map(|owner| (owner, VideoKind::Camera));
    screens.chain(cameras).collect()
}

const fn name((owner, kind): Shared) -> crate::model::StreamName {
    let source = match kind {
        VideoKind::Screen => StreamSource::Screen,
        VideoKind::Camera => StreamSource::Camera,
    };
    (UserId(owner), source)
}

/// The same place: a canvas that is brought back has another number.
fn same(one: Place, other: Place) -> bool {
    match (one, other) {
        (
            Place::Party(party, PartyPlace::Canvas(canvas)),
            Place::Party(other_party, PartyPlace::Canvas(other)),
        ) => party == other_party && canvas.has_streams_of(&other),
        _ => one == other,
    }
}

/// The parties, with the user in `room` and these streams in it.
fn world(room: Option<u64>, shared: &[Shared]) -> Sources {
    let mut sources = two_parties();
    // Whichever party is in front, the room is of this one.
    sources.microphone = room.map(|_| SessionKey(1));
    let night = data(&mut sources);
    let mut channels: Vec<_> = night.channels.values().map(|it| (**it).clone()).collect();
    channels.push(channel(DEN, ChannelKind::Voice, "Den"));
    night.channels = table(channels, |channel| channel.id);
    let everything = everything_shared();
    let track = |of: &Shared| everything.iter().position(|it| it == of).expect("known") as u32 + 1;
    let streams = shared.iter().map(|it| stream(track(it), it.0, it.1));
    in_lobby(night, vec![], streams.collect());
    let states = night.voice_states.values();
    let states = states.filter_map(|state| {
        let mut state = (**state).clone();
        state.channel_id = room?;
        Some(state)
    });
    night.voice_states = table(states.collect(), |state| state.session_id);
    sources
}

struct Walk {
    dice: Dice,
    /// The streams there are in this walk.
    pool: Vec<Shared>,
    room: Option<u64>,
    shared: Vec<Shared>,
    sources: Sources,
    view: ViewState,
    first: Place,
    /// The most windows of streams that were open at once.
    most_apart: usize,
    /// How often one of several windows went by itself.
    one_went: usize,
}

/// What went wrong, if anything did.
type Checked<T = ()> = Result<T, String>;

fn check(holds: bool, otherwise: impl FnOnce() -> String) -> Checked {
    if holds { Ok(()) } else { Err(otherwise()) }
}

impl Walk {
    fn new(seed: u64) -> Self {
        let pool = everything_shared().into_iter();
        let pool: Vec<Shared> = pool.take(POOLS[seed as usize % POOLS.len()]).collect();
        let sources = world(Some(LOBBY), &pool);
        let view = at_home(&sources);
        let first = place(&view, &sources);
        Self {
            dice: Dice(seed),
            room: Some(LOBBY),
            shared: pool.clone(),
            pool,
            sources,
            view,
            first,
            most_apart: 0,
            one_went: 0,
        }
    }

    /// The streams in windows of their own.
    fn apart(&self) -> Vec<Shared> {
        let apart = self.view.watched.iter().filter(|it| it.popped_out);
        apart.map(WatchedStream::shared).collect()
    }

    /// One of the watched streams, on the canvas or in a window of its own as
    /// `apart` says, if any is there.
    fn one_watched(&mut self, apart: bool) -> Option<Shared> {
        let watched = self.view.watched.iter();
        let there = watched.filter(|it| it.popped_out == apart);
        let there: Vec<Shared> = there.map(WatchedStream::shared).collect();
        (!there.is_empty()).then(|| self.dice.one_of(&there))
    }

    fn next_step(&mut self) -> Step {
        let stream = self.dice.one_of(&self.pool);
        let name = name(stream);
        let watch = Command::WatchStream(name.0, name.1);
        Step::Do(match self.dice.below(46) {
            0..=2 => watch,
            3..=8 => Command::AddStream(name),
            9 | 10 => Command::LeaveStream(name),
            11 => Command::CloseStream,
            12 | 13 => Command::PopOutStream(name),
            14 => Command::ReturnStream(name),
            15 => Command::SetStreamFullscreen(Some(name)),
            16 => Command::SetStreamFullscreen(None),
            17 | 18 => Command::ShowRoom,
            19 => Command::SelectChannel(ChannelId(self.dice.one_of(&[GENERAL, CLIPS]))),
            20 => Command::ShowView(self.dice.one_of(&[
                View::Home,
                View::Settings,
                View::Party(FILMS),
            ])),
            21..=25 => Command::ShowView(View::Party(NIGHT)),
            26..=28 => Command::GoBack,
            29 | 30 => Command::GoForward,
            31..=33 => return Step::Toggles(stream),
            34..=40 => Command::PopOutStream(self.one_watched(false).map_or(name, self::name)),
            41 | 42 => Command::ReturnStream(self.one_watched(true).map_or(name, self::name)),
            43 | 44 => Command::LeaveStream(self.one_watched(true).map_or(name, self::name)),
            _ => return Step::IsIn(self.dice.one_of(&[None, Some(LOBBY), Some(DEN)])),
        })
    }

    fn place(&self) -> Place {
        place(&self.view, &self.sources)
    }

    fn take(&mut self, step: Step) -> Checked {
        let (before, taken) = (self.apart(), step.clone());
        self.goes(step)?;
        let after = self.apart();
        self.most_apart = self.most_apart.max(after.len());
        self.one_went += usize::from(!after.is_empty() && after.len() + 1 == before.len());
        // A window goes with what is about its stream or its room, and with
        // nothing else: the canvas and its history have no part in it.
        let closes = |stream: Shared| match &taken {
            Step::Do(Command::LeaveStream(of) | Command::ReturnStream(of)) => *of == name(stream),
            Step::Do(_) => false,
            Step::Toggles(of) => *of == stream,
            Step::IsIn(_) => true,
        };
        let lost = before.into_iter().filter(|it| !after.contains(it));
        let wrongly: Vec<Shared> = lost.filter(|it| !closes(*it)).collect();
        check(wrongly.is_empty(), || {
            format!("{taken:?} closed the windows of {wrongly:?}")
        })
    }

    fn goes(&mut self, step: Step) -> Checked {
        match step {
            Step::Do(command @ (Command::GoBack | Command::GoForward)) => {
                self.press_and_return(command)?;
            }
            Step::Do(command) => {
                turn(&mut self.view, &self.sources, command);
            }
            Step::Toggles(stream) => {
                let before = self.shared.len();
                self.shared.retain(|it| *it != stream);
                if self.shared.len() == before && self.room.is_some() {
                    self.shared.push(stream);
                }
                self.world_changed();
            }
            Step::IsIn(room) if room != self.room => {
                self.room = room;
                self.shared.clear();
                self.world_changed();
                if room.is_some() {
                    self.shared.clone_from(&self.pool);
                    self.world_changed();
                }
            }
            Step::IsIn(_) => {}
        }
        self.holds()
    }

    fn world_changed(&mut self) {
        self.sources = world(self.room, &self.shared);
        chat_upkeep(&mut self.view, &self.sources);
        stream_upkeep(&mut self.view, &self.sources);
        let shown = project(&self.sources, &self.view, NOW);
        note_place(&mut self.view, &self.sources, &shown);
    }

    /// What holds after every step.
    fn holds(&self) -> Checked {
        let watched = &self.view.watched;
        let streams: Vec<Shared> = watched.iter().map(WatchedStream::shared).collect();
        check(streams.len() <= MAX_WATCHED, || {
            format!("too many: {streams:?}")
        })?;
        let twice = (1..streams.len()).any(|at| streams[..at].contains(&streams[at]));
        check(!twice, || format!("one of them twice: {streams:?}"))?;
        let full = watched.full_screen();
        let on_canvas = |full| watched.on_canvas().any(|it| it.shared() == full);
        check(full.is_none_or(on_canvas), || {
            format!("{full:?} fills the screen and is not on the canvas")
        })?;
        self.is_recorded()
    }

    fn is_recorded(&self) -> Checked {
        let (recorded, shown) = (self.view.history.here(), self.place());
        check(recorded.is_some_and(|it| same(it, shown)), || {
            format!("recorded {recorded:?}, shown {shown:?}")
        })
    }

    /// Presses Back or Forward, and says whether the window moved.
    fn press(&mut self, command: Command) -> Checked<bool> {
        let before = self.place();
        // As a turn does, but for what is recorded: that is looked at before
        // the turn notes where the window is.
        route(&mut self.view, &self.sources, command, NOW);
        chat_upkeep(&mut self.view, &self.sources);
        stream_upkeep(&mut self.view, &self.sources);
        self.is_recorded()?;
        let shown = project(&self.sources, &self.view, NOW);
        note_place(&mut self.view, &self.sources, &shown);
        Ok(!same(before, self.place()))
    }

    /// The same, and tries what must follow: the other way leads back to
    /// where the window was, and a press that did not move it was at the
    /// end, where no other moves it.
    fn press_and_return(&mut self, command: Command) -> Checked {
        let before = self.place();
        let moved = self.press(command.clone())?;
        let kept = self.view.clone();
        if moved {
            let other = match command {
                Command::GoBack => Command::GoForward,
                _ => Command::GoBack,
            };
            self.press(other)?;
            let back = self.place();
            check(same(back, before), || {
                format!("{command:?} and the other way lead from {before:?} to {back:?}")
            })?;
        } else {
            let moves = self.press(command.clone())?;
            check(!moves, || {
                format!("{command:?} moved nothing before the end")
            })?;
        }
        self.view = kept;
        Ok(())
    }

    /// Presses one of the two until the window stays, and says where it was.
    fn press_to_the_end(&mut self, command: &Command) -> Checked<Vec<Place>> {
        let mut places = vec![self.place()];
        while self.press(command.clone())? {
            places.push(self.place());
            check(places.len() <= 2 * STEPS, || {
                format!("{command:?} finds no end")
            })?;
        }
        let moves = self.press(command.clone())?;
        check(!moves, || {
            format!("{command:?} moved nothing before the end")
        })?;
        Ok(places)
    }

    /// All the way back, and forward again.
    fn there_and_back(&mut self) -> Checked {
        self.press_to_the_end(&Command::GoForward)?;
        let mut back = self.press_to_the_end(&Command::GoBack)?;
        let last = back.last().copied();
        check(last == Some(self.first), || {
            format!("Back ends at {last:?}")
        })?;
        back.reverse();
        let forward = self.press_to_the_end(&Command::GoForward)?;
        let retraced = forward.len() == back.len()
            && (forward.iter().zip(&back)).all(|(one, other)| same(*one, *other));
        check(retraced, || {
            format!("back over {back:?}\nforward over {forward:?}")
        })
    }
}

#[test]
fn whatever_came_before_back_and_forward_lead_somewhere_and_are_recorded_as_shown() {
    let (mut most_apart, mut one_went) = (0, 0);
    for seed in 0..WALKS {
        let mut walk = Walk::new(seed);
        let mut steps = Vec::new();
        let walked = (0..STEPS)
            .try_for_each(|_| {
                let step = walk.next_step();
                steps.push(step.clone());
                walk.take(step)
            })
            .and_then(|()| walk.there_and_back());
        if let Err(wrong) = walked {
            let steps: Vec<String> = steps.iter().map(|step| format!("{step:?}")).collect();
            panic!("seed {seed}: {wrong}\nafter\n{}", steps.join("\n"));
        }
        most_apart = most_apart.max(walk.most_apart);
        one_went += walk.one_went;
    }
    assert!(most_apart > 2, "{most_apart} windows at once at most");
    // Else nothing is said of what happens to the others then.
    assert!(
        one_went > 20,
        "one of several windows went {one_went} times"
    );
}
