//! What becomes of a page when its stream ends: the tables of
//! `docs/architecture/21-plugins.md` section 6.
//!
//! A page is opened again [`MAX_PAGE_ATTEMPTS`] times by itself. What counts,
//! and what gives them back:
//!
//! | The stream went because | The next time it is asked for |
//! |---|---|
//! | the server ended or reset it, or said nothing | is one of them, after a wait that grows |
//! | the plugin was started again on the same connection | is one of them too, and waits for the news that it runs |
//! | the connection was lost | is none, and comes at once: when the session is back, or, if the plugin does not run then, with the news that it does |
//! | the connection was lost before the server answered one of them | is none, and that one is given back |
//!
//! All of them are given back by a page that was open for [`PAGE_STAYED`],
//! however its stream went. A server that lets a page open and drops the
//! connection is asked once on every connection, and how often there is a new
//! one is for the session to say
//! ([`ReconnectPolicy`](crate::ReconnectPolicy)).

use core::time::Duration;

use parties_proto::codes::StreamResetCode;
use parties_proto::v2::{PageEnd, PageEndReason};

use super::PageOver;
use crate::limits::{
    MAX_PAGE_ATTEMPTS, PAGE_RETRY_MAX, PAGE_RETRY_MIN, PAGE_STAYED, RATE_RETRY_MAX, RATE_RETRY_MIN,
    RATE_RETRY_UNSAID,
};

/// How the stream of a page ended.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum StreamEnd {
    /// The server said why.
    Said(PageEnd),
    /// It reset the stream; `None` for a code this version does not know.
    Reset(Option<StreamResetCode>),
    /// It ended the stream without a word, or did not say in time that the page
    /// is open.
    Silence,
    /// It broke a rule of the stream.
    BrokeRule,
}

/// What the client knows of the plugin of a page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Known {
    /// It runs.
    pub runs: bool,
    /// How often the client learned that since the page is there.
    pub news: u64,
}

/// What follows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Next {
    /// The page is asked for after this wait.
    Ask(Duration),
    /// Not before the client learns that the plugin runs.
    Wait,
    Over(PageOver),
}

/// What an end means by itself.
enum Meaning {
    Over(PageOver),
    /// The page is opened again, and not before this wait.
    Again(Duration),
    WithPlugin,
}

/// How often a page was opened again, and what the client knew when it was.
#[derive(Debug, Default)]
pub(crate) struct Life {
    /// How often it was opened again since it last stayed.
    attempts: u32,
    /// The news of the plugin there were when it was last asked for.
    news: u64,
    /// It was asked for although no news had come.
    unbidden: bool,
    /// What it is asked for with now is one of the attempts.
    is_attempt: bool,
    /// It was not asked for on this connection yet.
    is_first: bool,
}

impl Life {
    /// Somebody wants the page, or it is the first time on a connection. That
    /// is no attempt.
    pub fn asked(&mut self, known: Known) -> Next {
        self.news = known.news;
        self.unbidden = false;
        self.is_attempt = false;
        self.is_first = false;
        Next::Ask(Duration::ZERO)
    }

    /// The connection was lost, and the stream with it. `lasted` is how long
    /// the page was open, if it was.
    pub fn disconnected(&mut self, lasted: Option<Duration>) {
        match lasted {
            Some(lasted) => self.stayed(lasted),
            // Nobody said what became of it.
            None if self.is_attempt => self.attempts = self.attempts.saturating_sub(1),
            None => {}
        }
        self.is_attempt = false;
    }

    /// There is a new connection. A plugin that does not run is not asked for
    /// a page.
    pub fn connected(&mut self, known: Known) -> Next {
        if known.runs {
            self.asked(known)
        } else {
            self.is_first = true;
            Next::Wait
        }
    }

    /// The stream ended, and the connection did not. `lasted` is how long the
    /// page was open, if it was.
    pub fn ended(&mut self, end: &StreamEnd, lasted: Option<Duration>, known: Known) -> Next {
        self.is_attempt = false;
        if let Some(lasted) = lasted {
            self.unbidden = false;
            self.stayed(lasted);
        }
        match meaning(end) {
            Meaning::Over(why) => Next::Over(why),
            Meaning::Again(wait) => self.again(wait, known),
            Meaning::WithPlugin if known.runs && (known.news > self.news || !self.unbidden) => {
                let is_news = known.news > self.news;
                let next = self.again(Duration::ZERO, known);
                self.unbidden = !is_news;
                next
            }
            Meaning::WithPlugin => Next::Wait,
        }
    }

    /// The page waits for its plugin. What follows once the client learned that
    /// it runs.
    pub fn waits(&mut self, known: Known) -> Option<Next> {
        let is_news = known.runs && known.news > self.news;
        is_news.then(|| {
            if self.is_first {
                self.asked(known)
            } else {
                self.again(Duration::ZERO, known)
            }
        })
    }

    /// A page that stayed so long has all attempts again.
    fn stayed(&mut self, lasted: Duration) {
        if lasted >= PAGE_STAYED {
            self.attempts = 0;
        }
    }

    fn again(&mut self, wait: Duration, known: Known) -> Next {
        if self.attempts >= MAX_PAGE_ATTEMPTS {
            return Next::Over(PageOver::GaveUp);
        }
        let grown = PAGE_RETRY_MIN * 2_u32.pow(self.attempts);
        self.attempts += 1;
        self.news = known.news;
        self.unbidden = false;
        self.is_attempt = true;
        Next::Ask(grown.min(PAGE_RETRY_MAX).max(wait))
    }
}

/// How long a server that is asked too often wants a page to wait.
fn wait_of(end: &PageEnd) -> Duration {
    match end.retry_after_ms {
        0 => RATE_RETRY_UNSAID,
        said => Duration::from_millis(said.into()).clamp(RATE_RETRY_MIN, RATE_RETRY_MAX),
    }
}

fn meaning(end: &StreamEnd) -> Meaning {
    use StreamResetCode::{Cancelled, LimitExceeded, Malformed, NotAllowed};

    match end {
        StreamEnd::Said(said) => match said.reason() {
            PageEndReason::NotFound => Meaning::Over(PageOver::NotFound),
            PageEndReason::NotAllowed => Meaning::Over(PageOver::NotAllowed),
            PageEndReason::Over => Meaning::Over(PageOver::Ended),
            PageEndReason::Broken => Meaning::Over(PageOver::Broken),
            PageEndReason::NotRunning | PageEndReason::Restarted => Meaning::WithPlugin,
            PageEndReason::TooSlow => Meaning::Again(Duration::ZERO),
            PageEndReason::RateLimited => Meaning::Again(wait_of(said)),
            // A reason of a later version reads as unspecified.
            PageEndReason::Busy | PageEndReason::Unspecified => Meaning::Over(PageOver::Busy),
        },
        // Too slow to hear why; or the place of the page before this one is
        // not free yet at the server.
        StreamEnd::Reset(Some(Cancelled | LimitExceeded)) | StreamEnd::Silence => {
            Meaning::Again(Duration::ZERO)
        }
        StreamEnd::Reset(Some(NotAllowed)) => Meaning::Over(PageOver::NotAllowed),
        StreamEnd::Reset(Some(Malformed)) => Meaning::Over(PageOver::Broken),
        StreamEnd::Reset(_) => Meaning::Over(PageOver::Busy),
        StreamEnd::BrokeRule => Meaning::Over(PageOver::ServerFault),
    }
}

#[cfg(test)]
mod tests;
