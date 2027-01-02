//! What a page was told of its place, and when it is told of another.

use std::time::{Duration, Instant};

use parties_core::PageContext;

/// The page is told of another size so often at most, while the window is being
/// resized. The last one is always told.
const CONTEXT_EVERY: Duration = Duration::from_millis(100);

/// What the page knows.
pub(super) struct Told {
    context: PageContext,
    /// When it was told that. What it began with holds up nothing.
    at: Option<Instant>,
}

/// What to do for a page to know what fits it.
#[derive(Debug, PartialEq)]
pub(super) enum Tell {
    /// It knows.
    Nothing,
    /// It is to be told of this, and counts as told.
    Now(PageContext),
    /// It is soon enough then.
    At(Instant),
}

impl Told {
    pub fn new(context: PageContext) -> Self {
        Self { context, at: None }
    }

    /// This fits the page now.
    pub fn goes(&mut self, fits: PageContext, now: Instant) -> Tell {
        if fits == self.context {
            return Tell::Nothing;
        }
        // What may be heard of it goes by whether it is seen, so that waits for
        // nothing.
        let may_wait = fits.seen == self.context.seen;
        let due = self.at.map(|at| at + CONTEXT_EVERY);
        if let Some(due) = due.filter(|due| may_wait && *due > now) {
            return Tell::At(due);
        }
        self.context = fits.clone();
        self.at = Some(now);
        Tell::Now(fits)
    }
}

#[cfg(test)]
mod tests {
    use parties_core::plugin_page::drawing::Size;

    use super::*;

    fn context(width: f32, seen: bool) -> PageContext {
        PageContext {
            place: Size {
                width,
                height: 600.0,
            },
            touch: false,
            dark: true,
            still: false,
            seen,
            language: "en".to_owned(),
        }
    }

    #[test]
    fn sizes_wait_for_each_other_and_the_last_is_told() {
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        let mut told = Told::new(context(1.0, true));
        assert_eq!(told.goes(context(1.0, true), start), Tell::Nothing);
        let second = Tell::Now(context(2.0, true));
        assert_eq!(told.goes(context(2.0, true), start), second);
        let waits = Tell::At(after(100));
        assert_eq!(told.goes(context(3.0, true), after(1)), waits);
        assert_eq!(told.goes(context(4.0, true), after(99)), waits);
        let last = Tell::Now(context(4.0, true));
        assert_eq!(told.goes(context(4.0, true), after(100)), last);
        assert_eq!(told.goes(context(4.0, true), after(101)), Tell::Nothing);
    }

    #[test]
    fn that_a_page_is_seen_or_not_waits_for_nothing() {
        let start = Instant::now();
        let after = |ms| start + Duration::from_millis(ms);
        let mut told = Told::new(context(1.0, true));
        for (ms, width, seen) in [(0, 2.0, true), (1, 2.0, false), (2, 3.0, true)] {
            let fits = context(width, seen);
            assert_eq!(told.goes(fits.clone(), after(ms)), Tell::Now(fits), "{ms}");
        }
        // A size waits after it as after another size.
        let waits = Tell::At(after(102));
        assert_eq!(told.goes(context(4.0, true), after(3)), waits);
    }
}
