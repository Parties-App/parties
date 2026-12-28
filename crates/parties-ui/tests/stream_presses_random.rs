//! A headless test of the rule that a press on a button that changes what is
//! watched does what the button said when the pointer or the keyboard came to
//! it, or nothing, and that the keyboard is always somewhere: a mouse with its
//! wheel, a finger and a keyboard at random in the strip, the room and the bars
//! of the canvas, while streams end, begin and leave the canvas by themselves.
//! It says its seed and its steps where it fails.

mod common;

use common::{
    Harness,
    canvas::Bounds,
    dice::Dice,
    on_cell,
    presses::{
        At, BAR, BRING_BACK, Does, SIZES, Shows, at_rest, begin, end, key_down, key_up,
        keyboard_on, leave, own_diagnostics, picture_at, press_here, room_tile, said_at,
        said_by_the_keyboard, share_too, shared, tab_to, tap, tapped_at, tile, turn_to, under,
        watched, window_moving,
    },
    strip,
};
use lurq::app::events::ScrollPhase;
use parties_ui::{
    Command, ShellModel,
    model::{RoomStream, StreamName},
    view_model::watched::{SAME_PLACE, SAME_PLACE_OF_A_FINGER},
};

/// More of both find more: 40 seeds take a minute.
const SEEDS: u64 = 3;
const STEPS: usize = 90;

/// How often each kind of press has to happen in a window.
const LEAST: usize = 1;

/// How often each did something, so that the test is about something.
#[derive(Debug, Default)]
struct Counts {
    mouse: usize,
    finger: usize,
    keyboard: usize,
    /// A press of the mouse in the bar of a stream.
    bar: usize,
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
    /// What the button under it said when the mouse came to it, or when it was
    /// last seen at rest after a press of the mouse.
    seen: Option<Does>,
    /// Something changed under the mouse by itself since it moved.
    moved: bool,
    /// Where the mouse and the finger pressed something that counted, while a
    /// second press may follow.
    pressed: Option<At>,
    tapped: Option<At>,
    /// Where the mouse pressed last: the next press there may be the second one
    /// of a double click, which has a meaning of its own on a picture.
    clicked: Option<At>,
    /// The picture the mouse went to, or that a press of it brought there.
    picture: Option<StreamName>,
    log: Vec<String>,
}

fn apart(one: At, other: At) -> f32 {
    (one.0 - other.0).hypot(one.1 - other.1)
}

impl Play {
    fn new(seed: u64, streams: usize, size: (u32, u32), moving: bool) -> Self {
        let mut dice = Dice::new(seed);
        let on_canvas: Vec<usize> = (0..dice.next(4)).collect();
        let mut shell = window_moving(streams, &on_canvas, size, moving);
        let shares = dice.next(2) == 0;
        if shares {
            share_too(&mut shell);
        }
        Self {
            shell,
            log: vec![format!(
                "seed {seed}, {streams} streams at {size:?}, moving: {moving}, the user shares: \
                 {shares}"
            )],
            dice,
            ended: Vec::new(),
            mouse: None,
            seen: None,
            moved: false,
            pressed: None,
            tapped: None,
            clicked: None,
            picture: None,
        }
    }

    fn shows(&self) -> Shows {
        Shows::of(&self.shell.model)
    }

    fn fills_the_screen(&self) -> bool {
        self.shows().watching.full_screen.is_some()
    }

    /// What the window shows once it did what `does` says.
    fn after(&self, does: Option<Does>) -> Shows {
        let Some(does) = does else {
            return self.shows();
        };
        let model = ShellModel::new(self.shell.model.snapshot());
        model.dispatch(does.command());
        Shows::of(&model)
    }

    /// A button in the bar of a stream on the canvas, for the mouse that comes
    /// to it by way of the picture; or the one that brings streams back.
    fn on_canvas(&mut self) -> Option<String> {
        let canvas = self.shell.model.canvas();
        if canvas.is_empty() {
            return self.shell.exists(BRING_BACK).then(|| BRING_BACK.to_owned());
        }
        let stream = self.dice.one_of(&canvas);
        let picture = on_cell("stream-view", stream);
        let on_picture = strip::point(&mut self.shell, &picture, (0.5, 0.6));
        self.shell.move_to(on_picture);
        at_rest(&mut self.shell);
        let id = on_cell(self.dice.one_of(&BAR), stream);
        self.shell.exists(&id).then_some(id)
    }

    /// A place on a tile of the room, or on the button there that is about the
    /// user's own share.
    fn in_the_room(&mut self) -> At {
        let streams = shared(&self.shell);
        let stream = self.dice.one_of(&streams);
        let part = (self.dice.part(), self.dice.part());
        let own = own_diagnostics(stream);
        let id = match self.shell.exists(&own) && self.dice.next(2) == 0 {
            true => own,
            false => room_tile(stream),
        };
        let at = strip::point(&mut self.shell, &id, part);
        let (_, y, _, height) = self.shell.bounds("room");
        // The list of the room has the last ones further down.
        match at.1 < y + height - 20.0 {
            true => at,
            false => strip::point(&mut self.shell, &room_tile(streams[0]), part),
        }
    }

    /// A place on a tile, on one of its buttons more often than beside them,
    /// or for the mouse on a button of the canvas.
    fn place(&mut self, by_mouse: bool) -> At {
        if watched(&self.shell).is_empty() {
            return self.in_the_room();
        }
        let part = (self.dice.part(), self.dice.part());
        if by_mouse && self.dice.next(2) == 0 {
            self.pointer_is_elsewhere();
            if let Some(id) = self.on_canvas() {
                return strip::point(&mut self.shell, &id, part);
            }
        }
        let stream = self.dice.one_of(&shared(&self.shell));
        let id = tile(stream);
        if !strip::whole(&mut self.shell, &id) {
            self.pointer_is_elsewhere();
            turn_to(&mut self.shell, stream);
        }
        let id = match self.dice.next(5) {
            0 => id,
            1 | 2 if self.shell.exists(&format!("{id}-add")) => format!("{id}-add"),
            _ => format!("{id}-button"),
        };
        assert!(self.shell.exists(&id), "no {id}: {:#?}", self.log);
        strip::point(&mut self.shell, &id, part)
    }

    /// A mouse is on its way somewhere: what is pressed after it is no second
    /// half of a press before.
    fn pointer_is_elsewhere(&mut self) {
        (self.pressed, self.tapped, self.clicked) = (None, None, None);
    }

    /// The pointer goes somewhere, and whoever moves it sees what is there.
    fn moves(&mut self) {
        let at = self.place(true);
        self.shell.move_to(at);
        at_rest(&mut self.shell);
        self.pressed.take_if(|press| apart(*press, at) > SAME_PLACE);
        self.clicked.take_if(|press| apart(*press, at) > SAME_PLACE);
        self.tapped = None;
        self.picture = picture_at(&mut self.shell, at);
        (self.mouse, self.moved) = (Some(at), false);
        self.seen = said_at(&mut self.shell, at);
        self.log
            .push(format!("move to {at:?}, which says {:?}", self.seen));
    }

    fn presses(&mut self, counts: &mut Counts) {
        let Some(at) = self.mouse else {
            return self.moves();
        };
        let (before, seen) = (self.shows(), self.seen);
        let meant = self.after(seen);
        press_here(&mut self.shell, at);
        let mut after = self.shows();
        self.log.push(format!(
            "press what said {seen:?}: {:?} to {after:?}",
            before
        ));
        // One on a picture that came by itself does nothing.
        let filled = after.watching.full_screen;
        let went_there = !self.moved || filled.is_some() && filled == self.picture;
        if self.clicked.is_some() && went_there && !matches!(seen, Some(Does::Fill(_))) {
            after.watching.full_screen = None;
        }
        if after != before || filled.is_some() {
            self.picture = filled.or_else(|| picture_at(&mut self.shell, at));
        }
        self.clicked = Some(at);
        if self.pressed.is_some() {
            assert_eq!(after, before, "a second press: {:#?}", self.log);
        } else if self.moved {
            assert!(after == before || after == meant, "{:#?}", self.log);
            counts.moved += 1;
        } else {
            assert_eq!(after, meant, "{:#?}", self.log);
        }
        if after == before {
            return;
        }
        counts.mouse += 1;
        // What its own press made of it is there for all to see.
        self.moved = false;
        if seen.is_some_and(Does::changes_watching) {
            (self.pressed, self.seen) = (Some(at), None);
        } else {
            // It is there still, and says the opposite.
            self.seen = said_at(&mut self.shell, at);
        }
        let in_the_strip = self.shell.exists("stream-strip") && {
            let (_, y, ..) = self.shell.bounds("stream-strip");
            at.1 >= y
        };
        counts.bar += usize::from(!before.watching.streams.is_empty() && !in_the_strip);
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

    /// What is under a mouse that rests is seen, where nothing changed there by
    /// itself.
    fn looks(&mut self) {
        if let Some(at) = self.mouse.filter(|_| !self.moved) {
            self.seen = said_at(&mut self.shell, at);
        }
    }

    /// What is under the mouse, where, and what it says.
    fn is_under_the_mouse(&mut self) -> (Option<(String, Bounds)>, Option<Does>) {
        let shell = &mut self.shell;
        self.mouse
            .map_or((None, None), |at| (under(shell, at), said_at(shell, at)))
    }

    /// Something happens that is no press of the mouse. What is under it may
    /// be something else then, and the keyboard is somewhere still.
    fn by_itself(&mut self, happens: impl FnOnce(&mut Self)) {
        let had_the_keyboard = self.shell.focused().is_some() && self.shell.ringed();
        let stood = self.is_under_the_mouse();
        let on_a_tile = matches!(&stood.0, Some((id, _)) if id.starts_with("strip"));
        let streams = (watched(&self.shell), shared(&self.shell));
        let watching = self.shows().watching;
        happens(self);
        // The strip may turn by itself and end up where it was, and a bar waits
        // as a whole when one of its buttons changes.
        self.moved |= stood != self.is_under_the_mouse()
            || match on_a_tile {
                true => streams != (watched(&self.shell), shared(&self.shell)),
                false => watching != self.shows().watching,
            };
        // The whole screen is another view, which Tab enters anew.
        let has_the_keyboard = self.shell.focused().is_some() || self.fills_the_screen();
        assert!(!had_the_keyboard || has_the_keyboard, "{:#?}", self.log);
    }

    fn ends(&mut self) {
        let rooms = self.shell.model.snapshot().voice_rooms;
        if rooms[0].streams.len() > 2 {
            let stream = rooms[0].streams[self.dice.next(rooms[0].streams.len())].clone();
            let name = (stream.owner, stream.source);
            self.log.push(format!("{name:?} ends"));
            self.by_itself(|play| end(&mut play.shell, name));
            self.ended.push(stream);
        }
    }

    fn begins(&mut self) {
        if let Some(stream) = self.ended.pop() {
            let place = self.dice.next(shared(&self.shell).len() + 1);
            self.log
                .push(format!("{:?} begins at {place}", stream.owner));
            self.by_itself(|play| begin(&mut play.shell, stream, place));
        }
    }

    /// A stream is watched no more, and shared still.
    fn leaves(&mut self) {
        let watched = watched(&self.shell);
        if !watched.is_empty() {
            let stream = self.dice.one_of(&watched);
            self.log.push(format!("{stream:?} leaves by itself"));
            self.by_itself(|play| leave(&mut play.shell, stream));
        }
    }

    /// The wheel, where the pointer is. The hand that turns it means what comes.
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
        let on_a_tile = under(&mut self.shell, at);
        if on_a_tile.is_some_and(|(id, _)| !id.starts_with("stream-view")) {
            self.moved = false;
        }
        if self.pressed.is_none() {
            self.looks();
        }
    }

    /// A place for a finger: on a tile, or on a picture where its bar would be.
    fn place_of_a_tap(&mut self) -> At {
        let canvas = self.shell.model.canvas();
        if canvas.is_empty() || self.dice.next(2) == 0 {
            return self.place(false);
        }
        let picture = on_cell("stream-view", self.dice.one_of(&canvas));
        let (x, y, width, height) = self.shell.bounds(&picture);
        (x + width * self.dice.part(), y + height - 30.0)
    }

    fn taps(&mut self, counts: &mut Counts) {
        let at = self.place_of_a_tap();
        // The mouse is elsewhere when a finger comes.
        self.shell.tree.mouse_leave_window();
        at_rest(&mut self.shell);
        (self.mouse, self.seen, self.pressed) = (None, None, None);
        for _ in 0..=self.dice.next(3) {
            let (before, said) = (self.shows(), tapped_at(&mut self.shell, at));
            let by_ring = said.is_some() && self.shell.ringed();
            let second = self
                .tapped
                .is_some_and(|tap| apart(tap, at) <= SAME_PLACE_OF_A_FINGER);
            let meant = self.after(said.filter(|_| !second));
            tap(&mut self.shell, at);
            let mut after = self.shows();
            self.log.push(format!(
                "tap on {said:?} at {at:?}: {before:?} to {after:?}"
            ));
            if !matches!(said, Some(Does::Fill(_))) {
                // Two taps on the picture that came fill the screen with it.
                after.watching.full_screen = None;
            }
            // Buttons that only the ring of the keyboard shows go as the
            // finger comes, and the tap brings them again.
            let opens = by_ring && after == before;
            assert!(after == meant || opens, "{:#?}", self.log);
            if after != before {
                counts.finger += 1;
                if said.is_some_and(Does::changes_watching) {
                    self.tapped = Some(at);
                }
            }
            self.back_into_the_window();
        }
    }

    /// Puts the keyboard on one of the buttons, as Tab does.
    fn keyboard_goes(&mut self) {
        let streams = shared(&self.shell);
        let stream = self.dice.one_of(&streams);
        let canvas = self.shell.model.canvas();
        let id = if watched(&self.shell).is_empty() {
            let own = own_diagnostics(stream);
            match self.shell.exists(&own) {
                true => own,
                false => room_tile(stream),
            }
        } else if self.dice.next(2) == 0 && canvas.is_empty() {
            BRING_BACK.to_owned()
        } else if self.dice.next(2) == 0 && !canvas.is_empty() {
            let (what, stream) = (self.dice.one_of(&BAR), self.dice.one_of(&canvas));
            if !tab_to(&mut self.shell, what, stream) {
                tab_to(&mut self.shell, "stream-back", stream);
            }
            return;
        } else {
            let (add, button) = (
                format!("{}-add", tile(stream)),
                format!("{}-button", tile(stream)),
            );
            match self.dice.next(3) == 0 && self.shell.exists(&add) {
                true => add,
                false => button,
            }
        };
        strip::focus(&mut self.shell, &id);
        at_rest(&mut self.shell);
    }

    /// A key goes down on what has the keyboard, and does what that says.
    fn presses_key(&mut self, key: &str, counts: &mut Counts) -> Option<Does> {
        let (before, said) = (self.shows(), said_by_the_keyboard(&self.shell));
        let meant = self.after(said);
        let on = keyboard_on(&self.shell);
        self.log
            .push(format!("{key:?} on {on:?}, {said:?}: {before:?}"));
        self.by_itself(|play| key_down(&mut play.shell, key));
        let after = self.shows();
        assert_eq!(after, meant, "{:#?}", self.log);
        counts.keyboard += usize::from(after != before);
        said
    }

    /// `keys` are held, and the system repeats one of them. Each had its press.
    fn holds(&mut self, keys: &[&str]) {
        for _ in 0..self.dice.next(5) {
            match self.dice.next(5) {
                0 => self.ends(),
                1 => self.leaves(),
                2 => self.waits(),
                _ => {}
            }
            let before = self.shows();
            let key = self.dice.one_of(keys);
            key_down(&mut self.shell, key);
            self.log.push(format!("{key:?} is held"));
            assert_eq!(self.shows(), before, "{:#?}", self.log);
        }
    }

    /// Enter or Space goes down on a button and is held for a while, in which
    /// streams end and time passes, and now and then the other one after it.
    fn holds_a_key(&mut self, counts: &mut Counts) {
        self.by_itself(Self::keyboard_goes);
        let mut keys = ["Enter", " "];
        if self.dice.next(2) == 0 {
            keys.reverse();
        }
        let said = self.presses_key(keys[0], counts);
        // A button that changes nothing that is watched hears every repeat.
        if said.is_some_and(Does::changes_watching) {
            self.holds(&keys[..1]);
            // The keyboard is on a button of a stream, or on somebody's tile.
            let second = said_by_the_keyboard(&self.shell).is_some() && self.dice.next(2) == 0;
            let said = second.then(|| self.presses_key(keys[1], counts)).flatten();
            if said.is_some_and(Does::changes_watching) {
                self.holds(&keys);
            }
        }
        for key in keys {
            key_up(&mut self.shell, key);
        }
        if self.pressed.is_none() {
            self.looks();
        }
    }

    /// A press on the whole screen, or beside the card of a share, is another
    /// matter: the window is as it was before the next step.
    fn back_into_the_window(&mut self) {
        let Shows { watching, share } = self.shows();
        if watching.full_screen.is_none() && share.is_none() {
            return;
        }
        self.log.push("back into the window".to_owned());
        self.by_itself(|play| {
            if watching.full_screen.is_some() {
                play.shell.key("Escape");
            }
            if share.is_some() {
                play.shell
                    .model
                    .dispatch(Command::SetShareDiagnostics(None));
            }
            at_rest(&mut play.shell);
        });
        if self.pressed.is_none() {
            self.looks();
        }
    }

    fn step(&mut self, counts: &mut Counts) {
        self.back_into_the_window();
        match self.dice.next(18) {
            0..=3 => self.moves(),
            4..=6 => self.presses(counts),
            7 => self.waits(),
            8 => self.ends(),
            9 | 10 => {
                self.ends();
                self.presses(counts);
            }
            11 => {
                self.leaves();
                self.presses(counts);
            }
            12 => self.begins(),
            13 => self.turns(),
            14 | 15 => self.taps(counts),
            _ => self.holds_a_key(counts),
        }
    }
}

/// Plays in a window of `size` on a room with `streams` streams. In one that is
/// `moving` a press comes while what the one before did still moves and fades,
/// now and then: whoever plays is quicker than the window.
fn play(streams: usize, size: (u32, u32), moving: bool) {
    let mut counts = Counts::default();
    for seed in 1..=SEEDS {
        let mut play = Play::new(seed * 10 + streams as u64, streams, size, moving);
        for _ in 0..STEPS {
            play.step(&mut counts);
            if moving {
                let millis = play.dice.one_of(&[0, 20, 60, 150, 500]);
                play.shell.advance(millis);
            }
        }
    }
    let Counts {
        mouse,
        finger,
        keyboard,
        bar,
        moved,
    } = counts;
    let least = [mouse, finger, keyboard, bar, moved].into_iter().min();
    assert!(least >= Some(LEAST), "too little happened: {counts:?}");
}

#[test]
fn a_press_does_what_its_button_said_with_three_streams() {
    play(3, SIZES[0], false);
}

#[test]
fn a_press_does_what_its_button_said_with_five_streams_in_a_small_window() {
    play(5, SIZES[1], false);
}

#[test]
fn a_press_does_what_its_button_said_with_six_streams() {
    play(6, SIZES[0], false);
}

#[test]
fn a_press_does_what_its_button_said_with_eight_streams_in_a_small_window() {
    play(8, SIZES[1], false);
}

#[test]
fn a_press_does_what_its_button_said_while_the_streams_still_move() {
    play(5, SIZES[0], true);
}
