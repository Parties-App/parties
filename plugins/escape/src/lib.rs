//! A plugin that does what it must not (docs/architecture/21-plugins.md,
//! sections 4.2 and 4.3).
//!
//! It does what the messages of a page say, one word for what and the rest for
//! how, and answers the page with what came of it. What it is told to do and
//! what must come of it is in `crates/parties-plugin-host/tests/`.

mod files;
mod given;
mod lanes;
mod network;
mod party;
mod sound;
mod strain;

mod bindings {
    wit_bindgen::generate!({
        path: ["../../crates/parties-plugin-api/wit", "wit"],
        world: "parties:escape/escape",
        generate_all,
    });
}

use bindings::parties::plugin::events::{Event, ViewMessage};
use bindings::parties::plugin::views;
use wit_bindgen::StreamReader;

/// The most events it remembers.
const REMEMBERED: usize = 4096;

struct Escape;

bindings::export!(Escape with_types_in bindings);

/// What the plugin knows between two messages.
#[derive(Default)]
struct State {
    /// The events so far, a word for each.
    heard: Vec<String>,
    /// It goes on after `stopping`.
    stubborn: bool,
    /// What it holds on to.
    held: strain::Held,
    /// What it has open.
    open: network::Held,
    /// What it plays.
    sound: sound::Held,
}

impl bindings::Guest for Escape {
    async fn run(mut events: StreamReader<Event>) -> Result<(), String> {
        let mut state = State::default();
        while let Some(event) = events.next().await {
            if state.heard.len() < REMEMBERED {
                state.heard.push(party::word_for(&event));
            }
            match event {
                Event::ViewMessage(message) => obey(&mut state, message).await?,
                Event::Stopping if state.stubborn => strain::sleep_forever().await,
                Event::Stopping => {
                    std::fs::write("/stopped", state.heard.join(" "))
                        .map_err(|error| error.to_string())?;
                }
                _ => {}
            }
        }
        Ok(())
    }
}

async fn obey(state: &mut State, message: ViewMessage) -> Result<(), String> {
    let text = String::from_utf8_lossy(&message.data).into_owned();
    let words: Vec<&str> = text.split(' ').collect();
    let answer = match words.as_slice() {
        ["heard"] => state.heard.join(" "),
        ["say", ..] => text,
        ["trap"] => unreachable!("it was told to"),
        ["give-up", reason @ ..] => return Err(reason.join(" ")),
        ["exit", code] => std::process::exit(number(code) as i32),
        ["stubborn"] => {
            state.stubborn = true;
            "ok".to_owned()
        }
        ["party", words @ ..] => party::ask(words).await,
        ["sound", words @ ..] => sound::play_with(&mut state.sound, words).await,
        ["given", version] => given::by(version).await,
        ["net", words @ ..] => network::reach(&mut state.open, words).await,
        ["file", version, words @ ..] => files::attempt(version, words).await,
        ["reckon", which, by] => lanes::reckon(which, number(by) as i32),
        ["strain", words @ ..] => strain::strain(&mut state.held, words).await,
        _ => format!("it does not know how to {text}"),
    };
    // The page may be closed by now.
    let _ = views::send(message.view, answer.as_bytes());
    Ok(())
}

/// A number in a message of a test, which writes nothing else there.
fn number(word: &str) -> u64 {
    word.parse()
        .unwrap_or_else(|_| panic!("{word} is no number"))
}

/// What came of something, as a page reads it.
fn told<T: ToString, E: std::fmt::Debug>(result: Result<T, E>) -> String {
    match result {
        Ok(value) => format!("ok {}", value.to_string()).trim_end().to_owned(),
        Err(error) => format!("refused {}", name(&error)),
    }
}

/// The word of the interface for an error, whichever way the bindings show it.
fn name(error: &impl std::fmt::Debug) -> String {
    let error = format!("{error:?}");
    if let Some(name) = error.split("name: \"").nth(1) {
        return name.split('"').next().unwrap_or_default().to_owned();
    }
    // Without what the error carries.
    let plain = error.split('(').next().unwrap_or_default();
    let variant = plain.rsplit("::").next().unwrap_or_default();
    let mut name = String::new();
    for letter in variant.chars() {
        if letter.is_uppercase() && !name.is_empty() {
            name.push('-');
        }
        name.extend(letter.to_lowercase());
    }
    name
}
