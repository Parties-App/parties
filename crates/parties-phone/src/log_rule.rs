//! Which events the log of a phone takes: those at [`LEVEL`] or above, of
//! whatever crate, and nothing of winit.
//!
//! winit writes whole events of the window into its warnings, and the event of
//! a key has the text that was typed: a join code, a message, a recovery
//! phrase. No client logs those
//! (`docs/architecture/02-target-architecture.md` section 7). Which of its
//! lines does that differs between the phones and is told where each opens its
//! log. All of winit is left out, at any level: the next version may say it
//! somewhere else.
//!
//! What a line looks like and where it goes is the application's to say.

use tracing::{Level, Subscriber};
use tracing_subscriber::filter::{FilterExt as _, LevelFilter, filter_fn};
use tracing_subscriber::layer::SubscriberExt as _;
use tracing_subscriber::{Layer, Registry};

/// The most that is logged, of the client, the window toolkit and every
/// other crate. There is no switch for more, unlike on the desktop: below
/// this level the toolkit writes a line for every pass.
const LEVEL: Level = Level::INFO;

/// Whether an event is one of winit's, whose warnings have what is typed.
fn is_of_winit(target: &str) -> bool {
    target == "winit" || target.starts_with("winit::")
}

/// A subscriber that gives `lines` the events the log takes and no other.
pub fn subscriber<L>(lines: L) -> impl Subscriber + Send + Sync
where
    L: Layer<Registry> + Send + Sync,
{
    let not_of_winit = filter_fn(|event| !is_of_winit(event.target())).with_max_level_hint(LEVEL);
    let taken = LevelFilter::from_level(LEVEL).and(not_of_winit);
    tracing_subscriber::registry().with(lines.with_filter(taken))
}

#[cfg(test)]
mod tests {
    use std::fmt::{Debug, Write as _};
    use std::sync::{Arc, Mutex, PoisonError};

    use tracing::Event;
    use tracing::field::Field;
    use tracing_subscriber::layer::Context;

    use super::*;

    /// Keeps the events it is given: the level, the target and the fields of
    /// each.
    #[derive(Clone, Default)]
    struct Kept(Arc<Mutex<Vec<String>>>);

    impl<S: Subscriber> Layer<S> for Kept {
        fn on_event(&self, event: &Event<'_>, _context: Context<'_, S>) {
            let mut line = format!("{} {}", event.metadata().level(), event.metadata().target());
            event.record(&mut |_: &Field, value: &dyn Debug| {
                write!(line, " {value:?}").expect("a text takes everything");
            });
            self.0
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(line);
        }
    }

    /// What the log takes of the events `run` makes.
    fn taken(run: impl FnOnce()) -> Vec<String> {
        let kept = Kept::default();
        tracing::subscriber::with_default(subscriber(kept.clone()), run);
        let lines = kept.0.lock().unwrap_or_else(PoisonError::into_inner);
        lines.clone()
    }

    #[test]
    fn what_happened_is_taken_of_every_crate_and_no_detail() {
        let lines = taken(|| {
            tracing::info!(target: "parties_phone::client", "started");
            tracing::debug!(target: "parties_phone::client", "the client's detail");
            tracing::warn!(target: "lurq::app", "the toolkit's warning");
            tracing::debug!(target: "lurq::reactivity", "a pass settled");
        });
        assert_eq!(
            lines,
            [
                "INFO parties_phone::client started",
                "WARN lurq::app the toolkit's warning",
            ]
        );
    }

    #[test]
    fn nothing_of_winit_is_taken_at_any_level() {
        let lines = taken(|| {
            tracing::warn!(
                target: "winit::platform_impl::ios::app_state",
                "processing non `RedrawRequested` event after the main event loop: {:#?}",
                "KeyboardInput { event: KeyEvent { text: Some(\"typed\") } }"
            );
            tracing::error!(target: "winit::platform_impl::ios::app_state", "typed");
            tracing::info!(target: "winit::platform_impl::ios::app_state", "typed");
            tracing::debug!(target: "winit::window", "typed");
            tracing::trace!(target: "winit::window", "typed");
            tracing::error!(target: "winit", "typed");
            tracing::warn!(target: "winit", "typed");
            tracing::info!(target: "winit", "typed");
        });
        assert_eq!(lines, [""; 0]);
    }

    #[test]
    fn a_crate_whose_name_only_begins_like_winit_is_taken() {
        let lines = taken(|| tracing::warn!(target: "winit_of_another", "its own warning"));
        assert_eq!(lines, ["WARN winit_of_another its own warning"]);
    }
}
