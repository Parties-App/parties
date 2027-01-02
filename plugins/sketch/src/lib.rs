//! A client part (docs/architecture/21-plugins.md, section 5) that does what
//! the messages of its server part say, right and wrong: one word for what and
//! the rest for how. What must come of it is in
//! `crates/parties-plugin-host/tests/pages/`.
//!
//! By itself it greets the user, sends what is pressed, and shows what it is
//! answered.

mod bindings {
    wit_bindgen::generate!({
        path: "../../crates/parties-plugin-api/wit",
        world: "parties:plugin/client-part",
        generate_all,
    });
}

mod draw;
mod list;
mod strain;

use std::cell::RefCell;

use bindings::parties::plugin::{client, time};
use bindings::{Guest, Input};

use draw::Drawing;

struct Sketch;

bindings::export!(Sketch with_types_in bindings);

#[derive(Default)]
struct State {
    /// The user.
    name: String,
    /// What the server part answered last.
    answer: String,
    /// What it heard since it was last asked, a word for each.
    heard: Vec<String>,
    /// Nobody sees it, and it did not say so to the others yet.
    is_unseen: bool,
    drawing: Drawing,
    /// How long it takes for each Enter.
    slow_ms: u64,
    /// How long it works each time it is woken, again and again, and the sound
    /// it asks for then.
    rings: Option<(u64, String)>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

impl Guest for Sketch {
    fn update(input: Input) -> bool {
        STATE.with_borrow_mut(|state| state.update(input))
    }

    fn page() -> Vec<bindings::parties::plugin::ui::Node> {
        STATE.with_borrow_mut(|state| state.drawing.page(&state.name, &state.answer))
    }
}

impl State {
    fn update(&mut self, input: Input) -> bool {
        let heard = match input {
            Input::Context(context) => {
                self.name = context.me.name;
                // The only word it hears before the first page.
                if context.language == "x-quiet" {
                    // It says who the user is, and has nothing to show.
                    client::send(self.name.as_bytes());
                    return false;
                }
                strain::obey(&context.language);
                self.is_unseen = !context.seen;
                if context.seen {
                    "context".to_owned()
                } else {
                    "context:unseen".to_owned()
                }
            }
            Input::Message(data) => {
                return self.obey(&String::from_utf8(data).expect("a text"));
            }
            Input::Members(members) => format!("members:{}", members.len()),
            Input::Tick if let Some((ms, sound)) = &self.rings => {
                client::wake_after(0);
                strain::work(*ms);
                let at = time::now();
                let is_taken = client::cue(sound);
                let said = is_taken.then(|| format!("rang {at}"));
                client::send(said.as_deref().unwrap_or("quiet").as_bytes());
                return false;
            }
            Input::Tick => {
                self.answer = "awake".to_owned();
                self.heard.push("tick".to_owned());
                return true;
            }
            Input::Room => "room".to_owned(),
            Input::Pressed(key) => {
                client::send(format!("pressed {key}").as_bytes());
                format!("pressed:{key}")
            }
            Input::Typed((key, text)) => format!("typed:{key}:{text}"),
            Input::Entered((key, text)) => {
                strain::work(self.slow_ms);
                format!("entered:{key}:{text}")
            }
            Input::Moved((key, value)) => format!("moved:{key}:{value}"),
            Input::Toggled((key, on)) => format!("toggled:{key}:{on}"),
            Input::MovedTo((key, before)) => {
                if let Drawing::List(list) = &mut self.drawing {
                    list.move_to(&key, before.as_deref());
                }
                let before = before.as_deref().unwrap_or("the end");
                self.answer = format!("{key} moved");
                self.heard.push(format!("moved-to:{key}:{before}"));
                return true;
            }
        };
        let is_first = self.heard.is_empty() && heard.starts_with("context");
        self.heard.push(heard);
        is_first
    }

    fn obey(&mut self, text: &str) -> bool {
        let (what, how) = text.split_once(' ').unwrap_or((text, ""));
        let number = |word: usize| {
            let word = how.split(' ').nth(word).unwrap_or_default();
            word.parse::<usize>().unwrap_or_default()
        };
        match what {
            // The page shows this from now on.
            "answer" => how.clone_into(&mut self.answer),
            "draw" => self.drawing = Drawing::of(how),
            // It says that nothing changed.
            "remember" => {
                how.clone_into(&mut self.answer);
                return false;
            }
            "heard" => {
                let heard = std::mem::take(&mut self.heard).join(" ");
                client::send(heard.as_bytes());
                return false;
            }
            // A page nobody sees says so to all the others, once.
            "unseen" => {
                if std::mem::take(&mut self.is_unseen) {
                    client::send(b"pressed unseen");
                }
                return false;
            }
            // What it heard, on the page.
            "show" => self.answer = std::mem::take(&mut self.heard).join(" "),
            // So many messages of so many bytes, and how many were sent.
            "send" => {
                let data = vec![b'x'; number(1)];
                let sent = (0..number(0)).filter(|_| client::send(&data)).count();
                self.heard.push(format!("sent:{sent}"));
                return false;
            }
            "wake" => {
                for ms in how.split(' ') {
                    client::wake_after(ms.parse().expect("a number"));
                }
                return false;
            }
            "cue" => {
                let (count, name) = how.split_once(' ').expect("a name");
                let count = count.parse::<usize>().expect("a number");
                let taken = (0..count).filter(|_| client::cue(name)).count();
                self.heard.push(format!("cued:{taken}"));
                return false;
            }
            "ring" => {
                let (ms, sound) = how.split_once(' ').expect("a name");
                self.rings = Some((ms.parse().expect("a number"), sound.to_owned()));
                client::wake_after(0);
                return false;
            }
            // It takes so long for each Enter from now on.
            "slow" => self.slow_ms = number(0) as u64,
            "time" => {
                client::send(time::now().to_string().as_bytes());
                return false;
            }
            _ => strain::obey(text),
        }
        true
    }
}
