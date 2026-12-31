//! How often a page begins anew with other parts before it is given up.

use tokio::time::Instant;

use crate::limits::{MAX_PAGE_ATTEMPTS, PAGE_STAYED};
use crate::plugin_page::PluginPageEnd;

/// The rounds a page began, and since when it is open in this one.
#[derive(Default)]
pub(super) struct Rounds {
    count: u32,
    since: Option<Instant>,
}

impl Rounds {
    /// Another one begins.
    pub fn begin(&mut self) -> Result<(), PluginPageEnd> {
        if self.count >= MAX_PAGE_ATTEMPTS {
            return Err(PluginPageEnd::GaveUp);
        }
        self.count += 1;
        Ok(())
    }

    /// The page has drawn something.
    pub fn opened(&mut self) {
        self.since.get_or_insert_with(Instant::now);
    }

    /// This one is over. After one in which the page was open for long enough
    /// it has all of them again.
    pub fn end(&mut self) {
        let since = self.since.take();
        if since.is_some_and(|since| since.elapsed() >= PAGE_STAYED) {
            self.count = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use tokio::time::sleep;

    use super::*;

    /// So many rounds and one more, and all of them again for a page that was
    /// open for long enough, and not for one that waited as long.
    #[tokio::test(start_paused = true)]
    async fn a_page_begins_so_many_rounds() {
        let mut rounds = Rounds::default();
        for _ in 0..MAX_PAGE_ATTEMPTS - 1 {
            assert_eq!(rounds.begin(), Ok(()));
            rounds.end();
        }
        sleep(2 * PAGE_STAYED).await;
        assert_eq!(rounds.begin(), Ok(()));
        rounds.opened();
        sleep(PAGE_STAYED / 2).await;
        // What it draws later is not when it opened.
        rounds.opened();
        sleep(PAGE_STAYED / 2).await;
        rounds.end();
        for _ in 0..MAX_PAGE_ATTEMPTS {
            assert_eq!(rounds.begin(), Ok(()));
        }
        rounds.opened();
        sleep(PAGE_STAYED - Duration::from_secs(1)).await;
        rounds.end();
        // Its plugin was away for as long, and the page not open.
        sleep(PAGE_STAYED).await;
        assert_eq!(rounds.begin(), Err(PluginPageEnd::GaveUp));
    }
}
