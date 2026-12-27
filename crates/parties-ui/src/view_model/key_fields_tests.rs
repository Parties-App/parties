//! The window while the state of a dialog about a key is being written.
//!
//! The core writes from a thread of its own, and the window may render
//! between any two of its writes. Here it does so after every one: the
//! thread that writes stands still inside the write until a pass was made.

use std::{
    cell::Cell,
    panic::resume_unwind,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, SyncSender},
    },
};

use lurq::{
    app::{App, Tree, component::Component, ctx::Ctx},
    components::Column,
    node::Element,
};

use super::*;
use crate::{
    Shell,
    fixtures::{Pictures, glass_home},
    model::{KeyKind, KeyStep, KeyTask, PinAsked, ShellState},
    theme,
};

const WIDTH: u32 = 1440;
const HEIGHT: u32 = 900;

/// The code a security key types when nothing waits for its touch.
const CODE: &str = "cccccbdefghijklnrtuvcbdefghijklnrtuvcbdefghi";

const PLUG_IN: KeyStep = KeyStep::PlugIn { taken_out: true };
const PIN: KeyStep = KeyStep::Pin {
    why: PinAsked::First,
    attempts_left: 8,
};
const WRONG: KeyStep = KeyStep::Pin {
    why: PinAsked::Wrong,
    attempts_left: 7,
};
const NEW_PIN: KeyStep = KeyStep::NewPin {
    least: 4,
    refused: false,
};
const REFUSED: KeyStep = KeyStep::NewPin {
    least: 4,
    refused: true,
};

const FIRST_OF: [(KeyStep, &str); 2] = [(WRONG, "key-pin-input"), (REFUSED, "key-new-pin-input")];

fn dialog(step: KeyStep, opening: u32) -> KeyDialog {
    KeyDialog::of_step(KeyKind::HardwareKey, KeyTask::Unlock, step, opening)
}

/// The same dialog while the key has the PIN.
fn checking(mut dialog: KeyDialog) -> KeyDialog {
    match &mut dialog {
        KeyDialog::Pin(pin) => pin.checking = true,
        KeyDialog::SetPin(pin) => pin.checking = true,
        other => panic!("no PIN is asked for: {other:?}"),
    }
    dialog
}

/// What the thread that writes says.
enum Writing {
    /// Another write was made; it goes on once it is told to. While the
    /// `text` of a field is being delivered, nothing can be typed into it:
    /// a key would wait for the end of the write.
    Wrote {
        text: bool,
    },
    Done,
}

thread_local! {
    /// This thread is the one that writes. The window writes too, what is
    /// typed, and stops nowhere.
    static WRITES: Cell<bool> = const { Cell::new(false) };
}

/// Says that the thread that writes is done as it goes, also where it goes
/// with a panic: the window would wait for its next write for ever.
struct SaysDone(SyncSender<Writing>);

impl Drop for SaysDone {
    fn drop(&mut self) {
        // Nobody listens any more where the window has panicked.
        let _ = self.0.send(Writing::Done);
    }
}

/// Where the thread that writes stops after each write.
struct Stops {
    say: SyncSender<Writing>,
    go_on: Mutex<Receiver<()>>,
}

impl Stops {
    fn stop(&self, text: bool) {
        if !WRITES.get() {
            return;
        }
        self.say
            .send(Writing::Wrote { text })
            .expect("the window listens");
        let go_on = self.go_on.lock().expect("one thread writes");
        go_on.recv().expect("the window goes on");
    }
}

/// Hears of every write to the fields and to their dialog as long as its
/// tree is there.
struct Ear;

#[derive(Clone)]
struct EarProps {
    model: ShellModel,
    stops: Arc<Stops>,
}

impl PartialEq for EarProps {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.stops, &other.stops)
    }
}

impl Component for Ear {
    type Props = EarProps;

    fn create(ctx: &mut Ctx) -> Self {
        let EarProps { model, stops } = ctx.props::<EarProps>().clone();
        let fields = &model.inner.key_fields;
        for place in &fields.pins {
            let (text, left, round) = (stops.clone(), stops.clone(), stops.clone());
            ctx.watch(&place.text, move |_| text.stop(true));
            ctx.watch(&place.left, move |_| left.stop(false));
            ctx.watch(&place.round, move |_| round.stop(false));
        }
        let caret = stops.clone();
        ctx.watch(&fields.caret, move |_| caret.stop(false));
        ctx.watch(&model.inner.signals.key_dialog, move |_| stops.stop(false));
        Self
    }

    fn render(&self, _ctx: &mut Ctx) -> impl Into<Element> {
        Column::new()
    }
}

/// The window on Home with a dialog about a key.
struct Window {
    app: App,
    tree: Tree,
    model: ShellModel,
    height: u32,
}

impl Window {
    fn on(dialog: KeyDialog) -> Self {
        let mut state = glass_home(&Pictures::none());
        state.key_dialog = Some(dialog);
        let model = ShellModel::with_handler(state, Arc::new(|_: &ShellModel, _| {}));
        let mut app = App::new();
        theme::install(&mut app);
        app.theme().set_reduced_motion(Some(true));
        let mut tree = Tree::new();
        theme::motion::install(&mut tree);
        tree.resize(WIDTH, HEIGHT);
        tree.mount_root::<Shell>(&mut app, model.clone());
        let mut window = Self {
            app,
            tree,
            model,
            height: HEIGHT,
        };
        window.pass();
        window
    }

    fn pass(&mut self) {
        self.tree.pass_headless(&mut self.app);
    }

    fn focused(&self) -> Option<String> {
        let id = self.tree.focused_element()?.id()?;
        Some(id.to_owned())
    }

    fn type_text(&mut self, text: &str) {
        for letter in text.chars().map(String::from) {
            self.tree
                .key_down(letter.clone(), letter.clone(), false, false, false);
            self.tree
                .key_up(letter.clone(), letter, false, false, false);
            self.pass();
        }
    }

    fn typed(&self, field: PinField) -> String {
        self.model.pin_field(field).get_untracked()
    }

    /// Whether the key has the PIN and the field is off.
    fn checks(&self) -> bool {
        match self.model.snapshot().key_dialog {
            Some(KeyDialog::Pin(pin)) => pin.checking,
            Some(KeyDialog::SetPin(pin)) => pin.checking,
            _ => false,
        }
    }

    /// Renders the dialog, whoever has heard of the last write by now: the
    /// layer it lies in follows the size of the window.
    fn render_anew(&mut self) {
        self.height = if self.height == HEIGHT {
            HEIGHT + 2
        } else {
            HEIGHT
        };
        self.tree.resize(WIDTH, self.height);
        self.pass();
    }

    /// Has another thread `write`, and renders after each of its writes and
    /// then does `then`, where a key can be pressed. Returns what `write`
    /// does, and panics where it did.
    fn while_writing<T: Send>(
        &mut self,
        write: impl FnOnce(&ShellModel) -> T + Send,
        mut then: impl FnMut(&mut Self),
    ) -> T {
        let (say, heard) = mpsc::sync_channel(0);
        let (go_on, told) = mpsc::sync_channel(0);
        let stops = Arc::new(Stops {
            say: say.clone(),
            go_on: Mutex::new(told),
        });
        let mut ear = Tree::new();
        let model = self.model.clone();
        ear.mount_root::<Ear>(
            &mut self.app,
            EarProps {
                model: model.clone(),
                stops,
            },
        );
        std::thread::scope(|scope| {
            let writer = scope.spawn(move || {
                let _done = SaysDone(say);
                WRITES.set(true);
                write(&model)
            });
            // They go with a panic of the window: the writer waits no more.
            let (heard, go_on) = (heard, go_on);
            while let Ok(Writing::Wrote { text }) = heard.recv() {
                self.render_anew();
                if !text {
                    then(self);
                }
                go_on.send(()).expect("the writer waits");
            }
            writer.join().unwrap_or_else(|panic| resume_unwind(panic))
        })
    }
}

/// The state with `dialog`, as the driver writes it.
fn write(model: &ShellModel, dialog: KeyDialog) {
    let base = model.snapshot();
    let state = ShellState {
        key_dialog: Some(dialog),
        ..base.clone()
    };
    model.apply_over(&base, state);
}

/// The caret is in the field as a PIN is asked for, wherever between the
/// writes the window rendered: after a PIN the key refused, and after a wait,
/// whose dialog has a button and no field. While the field is off it is not
/// sent there.
#[test]
fn the_caret_is_in_the_field_as_a_pin_is_asked_for() {
    let mut lost = Vec::new();
    for (step, field) in FIRST_OF {
        for before in [checking(dialog(step, 1)), dialog(PLUG_IN, 1)] {
            let from = format!("{before:?}");
            let mut window = Window::on(before);
            let next = dialog(step, 2);
            window.while_writing(
                move |model| write(model, next),
                |window| {
                    if window.checks() {
                        assert_eq!(window.focused(), None, "{from}: the field is off");
                    }
                },
            );
            window.pass();
            let focused = window.focused();
            window.type_text("3");
            let typed = window.typed(PinField::First);
            if (focused.as_deref(), typed.as_str()) != (Some(field), "3") {
                lost.push(format!(
                    "{field} after {from}: {focused:?} has the keyboard, {typed:?} is typed"
                ));
            }
        }
    }
    assert!(lost.is_empty(), "{}", lost.join("\n"));
}

/// What is typed while the field is emptied stays, in the order it was
/// typed: a PIN is asked for anew, or the code of a key is taken back.
#[test]
fn what_is_typed_while_a_field_is_emptied_stays() {
    for (asked, field, code) in [
        (PIN, PinField::First, false),
        (PIN, PinField::First, true),
        (NEW_PIN, PinField::First, false),
        (NEW_PIN, PinField::First, true),
        (NEW_PIN, PinField::Again, true),
    ] {
        let mut window = Window::on(dialog(asked, 1));
        if field == PinField::Again {
            window.model.enter_in_pin(Some(&dialog(asked, 1)));
            window.pass();
        }
        window.type_text(if code { CODE } else { "9999" });
        let mut digits = ('0'..='9').cycle();
        let mut wanted = String::new();
        let type_one = |window: &mut Window| {
            let digit = digits.next().expect("without end");
            wanted.push(digit);
            window.type_text(&digit.to_string());
        };
        if code {
            let taken = window.while_writing(ShellModel::take_typed_pin, type_one);
            assert_eq!(taken, Some(TypedPin::Code(field)));
        } else {
            let next = dialog(asked, 2);
            window.while_writing(move |model| write(model, next), type_one);
        }
        window.pass();
        assert!(!wanted.is_empty());
        assert_eq!(
            window.typed(field),
            wanted,
            "{asked:?} {field:?}, a code: {code}"
        );
    }
}
