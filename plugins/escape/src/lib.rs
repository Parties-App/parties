//! A plugin that does what it must not (docs/architecture/21-plugins.md,
//! sections 4.2 and 4.3).
//!
//! It does what the messages of a page say, one word for what and the rest for
//! how, and answers the page with what came of it. What it is told to do and
//! what must come of it is in `crates/parties-plugin-host/tests/`.
//!
//! It does what its setting `orders` says as well, one after the other with a
//! `;` between, when it starts and whenever it finds others there, and writes
//! what came of each into its log
//! (`crates/parties-server/tests/net_plugins/`). A member has it do something
//! with the command `obey`, and hears from `where` how a command reached it.
//! It answers no other command.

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

use bindings::parties::plugin::events::Event;
use bindings::parties::plugin::settings::{self, Value};
use bindings::parties::plugin::types::Text;
use bindings::parties::plugin::{commands, views};
use wit_bindgen::StreamReader;

/// The most events it remembers.
const REMEMBERED: usize = 4096;

struct Escape;

bindings::export!(Escape with_types_in bindings);

/// What the plugin knows between two messages.
#[derive(Default)]
struct State {
    /// The orders it followed last. It is told of its settings at the start of a
    /// run too, and may be told of one change twice.
    followed: Option<String>,
    /// The events so far, a word for each.
    heard: Vec<String>,
    /// It goes on after `stopping`.
    stubborn: bool,
    /// It gives each activity a long line, ends it and starts the next.
    floods: bool,
    /// It says something to each page as soon as it hears of it.
    greets: bool,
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
        follow_orders(&mut state).await?;
        while let Some(event) = events.next().await {
            if state.heard.len() < REMEMBERED {
                state.heard.push(party::word_for(&event));
            }
            match event {
                Event::ViewMessage(message) => {
                    let text = String::from_utf8_lossy(&message.data).into_owned();
                    if text.starts_with("pressed ") {
                        party::pressed(&message, &text);
                        continue;
                    }
                    let answer = if text == "whose" {
                        party::origin_of(&message)
                    } else {
                        obey(&mut state, text).await?
                    };
                    // The page may be closed by now.
                    let _ = views::send(message.view, answer.as_bytes());
                }
                Event::ActivityStarted(activity) if state.floods => {
                    party::replace(&activity).await;
                }
                Event::ViewOpened(view) if state.greets => {
                    let _ = views::send(view.id, b"hello");
                }
                Event::Configured => follow_orders(&mut state).await?,
                Event::Command(command) if command.name == "obey" => {
                    let answer = obey(&mut state, command.arguments).await?;
                    // Whoever gave it may wait no longer.
                    let _ = commands::answer(command.id, Ok(&Text::Plain(answer)));
                }
                Event::Command(command) if command.name == "where" => {
                    let place = Text::Plain(party::place_of(&command));
                    let _ = commands::answer(command.id, Ok(&place));
                }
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

async fn follow_orders(state: &mut State) -> Result<(), String> {
    let Some(Value::Text(orders)) = settings::get("orders") else {
        return Ok(());
    };
    if state.followed.as_ref() == Some(&orders) {
        return Ok(());
    }
    state.followed = Some(orders.clone());
    for order in orders.split(';') {
        let answer = obey(state, order.to_owned()).await?;
        println!("{order}: {answer}");
    }
    Ok(())
}

async fn obey(state: &mut State, text: String) -> Result<String, String> {
    let words: Vec<&str> = text.split(' ').collect();
    Ok(match words.as_slice() {
        ["heard"] => state.heard.join(" "),
        ["say", ..] => text,
        ["trap"] => unreachable!("it was told to"),
        ["give-up", reason @ ..] => return Err(reason.join(" ")),
        ["give-up-after", words @ ..] => return Err(party::ask(words).await),
        ["exit", code] => std::process::exit(number(code) as i32),
        ["stubborn"] => {
            state.stubborn = true;
            "ok".to_owned()
        }
        ["flood"] => {
            state.floods = true;
            "ok".to_owned()
        }
        ["greet"] => {
            state.greets = true;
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
    })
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
