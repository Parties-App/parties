//! A headless test of the rule that a press on a button that changes what is
//! watched does what the button said when it was last seen at rest, or
//! nothing: a mouse, a finger and a keyboard at random, while streams end and
//! begin by themselves. It says its seed and its steps where it fails.

mod common;

use common::{
    Harness,
    presses::{
        At, Does, SIZES, at_rest, begin, end, key_down, key_up, press_here, room_tile, said_at,
        said_by_the_keyboard, shared, tap, tile, turn_to, under, watched, window,
    },
    strip,
};
use lurq::app::events::ScrollPhase;
use parties_ui::{
    model::RoomStream,
    view_model::watched::{SAME_PLACE, SAME_PLACE_OF_A_FINGER},
};

/// More of both find more: 40 seeds take a few minutes.
const SEEDS: u64 = 1;
const STEPS: usize = 60;

/// How often each kind of press has to happen in a window.
const LEAST: usize = 1;

struct Dice(u64);

impl Dice {
    fn next(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 >> 33).expect("31 bits") % below
    }

    fn part(&mut self) -> f32 {
        0.05 + self.next(90) as f32 / 100.0
    }

    fn one_of<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.next(of.len())]
    }
}

/// How often each did something, so that the test is about something.
#[derive(Debug, Default)]
struct Counts {
    mouse: usize,
    finger: usize,
    keyboard: usize,
    /// A press on something that came under the pointer by itself.
    moved: usize,
}

struct Play {
    shell: Harness,
    dice: Dice,
    /// The streams that ended, to begin again.
    ended: Vec<RoomStream>,
    /// Where the mouse is, unless a finger was there last.
    mouse: Option<At>,
    /// What the button under it said when it was last seen at rest.
    seen: Option<Does>,
    /// Something else came under the mouse since it moved.
    moved: bool,
    /// Where the mouse and the finger pressed something that counted, while a
    /// second press may follow.
    pressed: Option<At>,
    tapped: Option<At>,
    log: Vec<String>,
}

fn apart(one: At, other: At) -> f32 {
    (one.0 - other.0).hypot(one.1 - other.1)
}

impl Play {
    fn new(seed: u64, streams: usize, size: (u32, u32)) -> Self {
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let on_canvas: Vec<usize> = (0..dice.next(3)).collect();
        Self {
            shell: window(streams, &on_canvas, size),
            log: vec![format!("seed {seed}, {streams} streams at {size:?}")],
            dice,
            ended: Vec::new(),
            mouse: None,
            seen: None,
            moved: false,
            pressed: None,
            tapped: None,
        }
    }

    /// A place on a tile, on one of its buttons more often than beside them,
    /// or for the mouse on the way back in the bar of a stream.
    fn place(&mut self, by_mouse: bool) -> At {
        let streams = shared(&self.shell);
        let stream = self.dice.one_of(&streams);
        let part = (self.dice.part(), self.dice.part());
        if watched(&self.shell).is_empty() {
            let at = strip::point(&mut self.shell, &room_tile(stream), part);
            let (_, y, _, height) = self.shell.bounds("room");
            // The list of the room has the last ones further down.
            return match at.1 < y + height - 20.0 {
                true => at,
                false => strip::point(&mut self.shell, &room_tile(streams[0]), part),
            };
        }
        let id = tile(stream);
        if !strip::whole(&mut self.shell, &id) {
            self.pointer_is_elsewhere();
            turn_to(&mut self.shell, stream);
        }
        let id = match self.dice.next(6) {
            0 => id,
            1 | 2 if self.shell.exists(&format!("{id}-add")) => format!("{id}-add"),
            3 if by_mouse => {
                self.pointer_is_elsewhere();
                self.shell.over_any_stream();
                at_rest(&mut self.shell);
                match self.shell.exists("stream-back") {
                    true => "stream-back".to_owned(),
                    false => id,
                }
            }
            _ => format!("{id}-button"),
        };
        assert!(self.shell.exists(&id), "no {id}: {:#?}", self.log);
        strip::point(&mut self.shell, &id, part)
    }

    /// A mouse is on its way somewhere: what is pressed after it is no second
    /// half of a press before.
    fn pointer_is_elsewhere(&mut self) {
        (self.pressed, self.tapped) = (None, None);
    }

    /// The pointer goes somewhere, and whoever moves it sees what is there.
    fn moves(&mut self) {
        let at = self.place(true);
        self.shell.move_to(at);
        at_rest(&mut self.shell);
        self.log.push(format!("move to {at:?}"));
        self.pressed.take_if(|press| apart(*press, at) > SAME_PLACE);
        self.tapped = None;
        (self.mouse, self.moved) = (Some(at), false);
        self.seen = said_at(&mut self.shell, at);
    }

    fn presses(&mut self, counts: &mut Counts) {
        let Some(at) = self.mouse else {
            return self.moves();
        };
        let before = watched(&self.shell);
        press_here(&mut self.shell, at);
        let after = watched(&self.shell);
        let seen = self.seen;
        self.log
            .push(format!("press what said {seen:?}: {before:?} to {after:?}"));
        let meant = seen.map_or(before.clone(), |does| does.to(&before));
        if self.pressed.is_some() {
            assert_eq!(after, before, "a second press: {:#?}", self.log);
        } else if self.moved {
            assert!(after == before || after == meant, "{:#?}", self.log);
            counts.moved += 1;
        } else {
            assert_eq!(after, meant, "{:#?}", self.log);
        }
        if after != before {
            counts.mouse += 1;
            (self.pressed, self.seen) = (Some(at), None);
        }
    }

    /// Longer than a second press may take: who looks has seen what became of
    /// the first one.
    fn waits(&mut self) {
        strip::later(&mut self.shell);
        at_rest(&mut self.shell);
        self.log.push("wait".to_owned());
        (self.pressed, self.tapped) = (None, None);
        self.looks();
    }

    /// What is under a mouse that rests is seen, where nothing moved there by
    /// itself.
    fn looks(&mut self) {
        if let Some(at) = self.mouse.filter(|_| !self.moved) {
            self.seen = said_at(&mut self.shell, at);
        }
    }

    fn under_the_mouse(&mut self) -> Option<(String, At)> {
        under(&mut self.shell, self.mouse?)
    }

    /// Tiles came, went or moved, and `before` was under the mouse. In the
    /// room all of them are laid out anew.
    fn moves_by_itself(&mut self, before: Option<(String, At)>) {
        let in_the_room = watched(&self.shell).is_empty();
        self.moved |= in_the_room || before != self.under_the_mouse();
    }

    fn ends(&mut self) {
        let rooms = self.shell.model.snapshot().voice_rooms;
        if rooms[0].streams.len() > 2 {
            let stream = rooms[0].streams[self.dice.next(rooms[0].streams.len())].clone();
            let name = (stream.owner, stream.source);
            let before = self.under_the_mouse();
            end(&mut self.shell, name);
            self.log.push(format!("{name:?} ends"));
            self.ended.push(stream);
            self.moves_by_itself(before);
        }
    }

    fn begins(&mut self) {
        if let Some(stream) = self.ended.pop() {
            let place = self.dice.next(shared(&self.shell).len() + 1);
            self.log
                .push(format!("{:?} begins at {place}", stream.owner));
            let before = self.under_the_mouse();
            begin(&mut self.shell, stream, place);
            self.moves_by_itself(before);
        }
    }

    /// The wheel, where the pointer is.
    fn turns(&mut self) {
        let Some(at) = self.mouse else {
            return;
        };
        let by = self.dice.next(900) as f32 - 450.0;
        self.shell
            .tree
            .scroll(at.0, at.1, by, 0.0, ScrollPhase::Scroll);
        at_rest(&mut self.shell);
        self.log.push(format!("turn by {by}"));
        if self.pressed.is_none() {
            self.looks();
        }
    }

    /// Whether the keyboard is on a button of the tile that is at `at`.
    fn keyboard_is_at(&mut self, at: At) -> bool {
        let Some(on) = said_by_the_keyboard(&self.shell) else {
            return false;
        };
        let (Does::Watch(stream) | Does::Add(stream) | Does::Stop(stream)) = on;
        let id = tile(stream);
        self.shell.exists(&id) && {
            let (x, _, width, _) = self.shell.bounds(&id);
            (x..x + width).contains(&at.0)
        }
    }

    fn taps(&mut self, counts: &mut Counts) {
        let at = self.place(false);
        // The mouse is elsewhere when a finger comes.
        self.shell.tree.mouse_leave_window();
        at_rest(&mut self.shell);
        (self.mouse, self.seen, self.pressed) = (None, None, None);
        for _ in 0..=self.dice.next(3) {
            let (before, said) = (watched(&self.shell), said_at(&mut self.shell, at));
            let by_ring = said.is_some() && self.keyboard_is_at(at);
            tap(&mut self.shell, at);
            let after = watched(&self.shell);
            self.log.push(format!(
                "tap on {said:?} at {at:?}: {before:?} to {after:?}"
            ));
            let second = self
                .tapped
                .is_some_and(|tap| apart(tap, at) <= SAME_PLACE_OF_A_FINGER);
            let meant = said.filter(|_| !second);
            let meant = meant.map_or(before.clone(), |does| does.to(&before));
            // Buttons that only the ring of the keyboard shows go as the
            // finger comes, and the tap opens the tile.
            let opens = by_ring && after == before;
            assert!(after == meant || opens, "{:#?}", self.log);
            if after != before {
                counts.finger += 1;
                self.tapped = Some(at);
            }
        }
    }

    /// Enter or Space goes down on a button and is held for a while, in which
    /// streams end and time passes.
    fn holds_a_key(&mut self, counts: &mut Counts) {
        let streams = shared(&self.shell);
        let id = tile(self.dice.one_of(&streams));
        let id = match self.dice.next(3) {
            _ if watched(&self.shell).is_empty() => room_tile(self.dice.one_of(&streams)),
            0 if self.shell.exists(&format!("{id}-add")) => format!("{id}-add"),
            _ => format!("{id}-button"),
        };
        let stood = self.under_the_mouse();
        strip::focus(&mut self.shell, &id);
        at_rest(&mut self.shell);
        // A tile comes into view with the keyboard, some of them only with the
        // key, and moves what is under the mouse.
        self.moved |= stood != self.under_the_mouse();
        let key = self.dice.one_of(&["Enter", " "]);
        let (before, said) = (watched(&self.shell), said_by_the_keyboard(&self.shell));
        key_down(&mut self.shell, key);
        let mut after = watched(&self.shell);
        self.log
            .push(format!("{key:?} on {said:?}: {before:?} to {after:?}"));
        let meant = said.map_or(before.clone(), |does| does.to(&before));
        assert_eq!(after, meant, "{:#?}", self.log);
        assert!(self.shell.focused().is_some(), "{:#?}", self.log);
        counts.keyboard += usize::from(after != before);
        // What a key brought under the mouse is nothing the mouse pointed at.
        let turned = before.is_empty() != after.is_empty();
        self.moved |= turned || stood != self.under_the_mouse();
        for _ in 0..self.dice.next(5) {
            match self.dice.next(4) {
                0 => self.ends(),
                1 => self.waits(),
                _ => {}
            }
            let left = shared(&self.shell);
            after.retain(|stream| left.contains(stream));
            key_down(&mut self.shell, key);
            self.log.push("the key is held".to_owned());
            if said.is_some() {
                assert_eq!(watched(&self.shell), after, "{:#?}", self.log);
            }
        }
        key_up(&mut self.shell, key);
        if self.pressed.is_none() {
            self.looks();
        }
    }

    /// Two presses on the picture that came put it on the whole screen, where
    /// no tile is.
    fn back_into_the_window(&mut self) {
        if !self.shell.exists("room-header") {
            self.shell.key("Escape");
            at_rest(&mut self.shell);
            self.log.push("back from the whole screen".to_owned());
            if self.pressed.is_none() {
                self.looks();
            }
        }
    }

    fn step(&mut self, counts: &mut Counts) {
        self.back_into_the_window();
        match self.dice.next(16) {
            0..=3 => self.moves(),
            4..=7 => self.presses(counts),
            8 => self.waits(),
            9 => self.ends(),
            10 => {
                self.ends();
                self.presses(counts);
            }
            11 => self.begins(),
            12 => self.turns(),
            13 | 14 => self.taps(counts),
            _ => self.holds_a_key(counts),
        }
    }
}

/// Plays in a window of `size` on a room with `streams` streams.
fn play(streams: usize, size: (u32, u32)) {
    let mut counts = Counts::default();
    for seed in 1..=SEEDS {
        let mut play = Play::new(seed * 10 + streams as u64, streams, size);
        for _ in 0..STEPS {
            play.step(&mut counts);
        }
    }
    let Counts {
        mouse,
        finger,
        keyboard,
        moved,
    } = counts;
    let least = [mouse, finger, keyboard, moved].into_iter().min();
    assert!(least >= Some(LEAST), "too little happened: {counts:?}");
}

#[test]
fn a_press_does_what_its_button_said_with_three_streams() {
    play(3, SIZES[0]);
}

#[test]
fn a_press_does_what_its_button_said_with_five_streams_in_a_small_window() {
    play(5, SIZES[1]);
}

#[test]
fn a_press_does_what_its_button_said_with_six_streams() {
    play(6, SIZES[0]);
}

#[test]
fn a_press_does_what_its_button_said_with_eight_streams_in_a_small_window() {
    play(8, SIZES[1]);
}
