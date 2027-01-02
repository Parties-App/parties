//! A plugin with an activity that makes no sound, which `escape` cannot be: a
//! server part that can play has to ask for it, and what plays is ended
//! without a question (docs/architecture/21-plugins.md, section 6).
//!
//! It does what the arguments of any of its commands say: `status` with the id
//! of an activity and a text, or `end` with the id.

mod bindings {
    wit_bindgen::generate!({
        path: "../../crates/parties-plugin-api/wit",
        world: "server-part",
        generate_all,
    });
}

use bindings::parties::plugin::activities::{self, Status};
use bindings::parties::plugin::commands;
use bindings::parties::plugin::events::Event;
use bindings::parties::plugin::types::Text;
use wit_bindgen::StreamReader;

struct Quiet;

bindings::export!(Quiet with_types_in bindings);

impl bindings::Guest for Quiet {
    async fn run(mut events: StreamReader<Event>) -> Result<(), String> {
        while let Some(event) = events.next().await {
            if let Event::Command(command) = event {
                let answer = Text::Plain(obey(&command.arguments).to_owned());
                // Whoever gave it may wait no longer.
                let _ = commands::answer(command.id, Ok(&answer));
            }
        }
        Ok(())
    }
}

fn obey(order: &str) -> &'static str {
    let mut words = order.splitn(3, ' ');
    let what = words.next();
    let Some(activity) = words.next().and_then(|id| id.parse().ok()) else {
        return "which activity?";
    };
    match (what, words.next()) {
        (Some("status"), Some(text)) => {
            let status = Status {
                text: Text::Plain(text.to_owned()),
                progress: None,
            };
            activities::set_status(activity, Some(&status));
            "ok"
        }
        (Some("end"), None) => {
            activities::end(activity);
            "ok"
        }
        _ => "it does not know how",
    }
}
