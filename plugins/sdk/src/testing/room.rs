//! Both parts of a plugin in a test, with everybody who has a page open.

use std::collections::BTreeMap;

use super::{MAX_ROUNDS, TestPage, TestParty, TestServer};
use crate::client::ClientPart;
use crate::server::ServerPart;
use crate::{ActivityId, MemberId, ViewId};

/// An activity of the channel 1, its server part and its pages. What one says
/// is with the other when a method returns.
pub struct TestRoom<S: ServerPart, C: ClientPart<Talk = S::Talk>> {
    server: TestServer<S>,
    activity: ActivityId,
    pages: BTreeMap<ViewId, TestPage<C>>,
}

impl<S: ServerPart, C: ClientPart<Talk = S::Talk>> TestRoom<S, C> {
    /// Starts the plugin, and member 1 starts an activity.
    ///
    /// # Panics
    ///
    /// When the plugin does not start, or the party has no channel 1.
    #[must_use]
    pub fn new(party: TestParty) -> Self {
        let mut server = TestServer::new(party);
        let activity = server.start_activity(1, 1).expect("an activity");
        Self {
            server,
            activity,
            pages: BTreeMap::new(),
        }
    }

    /// The server part.
    #[must_use]
    pub fn server(&self) -> &TestServer<S> {
        &self.server
    }

    /// The activity.
    #[must_use]
    pub fn activity(&self) -> ActivityId {
        self.activity
    }

    /// Does something at the server part: a command, a voice that leaves.
    pub fn with_server<T>(&mut self, act: impl FnOnce(&mut TestServer<S>) -> T) -> T {
        let done = act(&mut self.server);
        self.carry();
        done
    }

    /// A member opens the page.
    pub fn open(&mut self, member: MemberId) -> ViewId {
        let view = self.server.open(self.activity, member);
        let party = self.server.party();
        let page = TestPage::of(party.member(member), party.clock.clone());
        self.pages.insert(view, page);
        self.carry();
        view
    }

    /// Somebody closes it.
    pub fn close(&mut self, view: ViewId) {
        self.pages.remove(&view);
        self.server.close(view);
        self.carry();
    }

    /// A page, to look at.
    ///
    /// # Panics
    ///
    /// When it is closed.
    #[must_use]
    pub fn page(&self, view: ViewId) -> &TestPage<C> {
        self.pages.get(&view).expect("an open page")
    }

    /// Does something on a page.
    ///
    /// # Panics
    ///
    /// When it is closed.
    pub fn at<T>(&mut self, view: ViewId, act: impl FnOnce(&mut TestPage<C>) -> T) -> T {
        let done = act(self.pages.get_mut(&view).expect("an open page"));
        self.carry();
        done
    }

    /// So much time passes for everybody.
    ///
    /// # Panics
    ///
    /// When the parts speak to each other without an end.
    pub fn pass(&mut self, ms: u64) {
        let end = self.server.party().now() + ms;
        loop {
            let of_pages = self.pages.values().filter_map(|page| page.next_wake(end));
            let Some(at) = of_pages.chain(self.server.next_alarm(end)).min() else {
                break;
            };
            self.server.party().clock.go_to(at);
            self.server.ring();
            self.pages.values_mut().for_each(TestPage::wake);
            self.carry();
        }
        self.server.party().clock.go_to(end);
    }

    /// The plugin is stopped and started again. Clients open their pages anew
    /// by themselves, and these are the same ones here under new numbers: the
    /// number of each page before and behind it.
    pub fn restart(&mut self) -> BTreeMap<ViewId, ViewId> {
        self.server.restart();
        let pages = std::mem::take(&mut self.pages).into_iter();
        let members: Vec<_> = pages.map(|(view, page)| (view, page.member())).collect();
        let reopened = members.into_iter();
        reopened
            .map(|(view, member)| (view, self.open(member)))
            .collect()
    }

    /// Brings everybody what was said to them, until nobody says anything.
    fn carry(&mut self) {
        for _ in 0..MAX_ROUNDS {
            let mut is_quiet = true;
            for (view, page) in &mut self.pages {
                for data in self.server.party().world().said_to(*view) {
                    is_quiet = false;
                    page.hear_bytes(&data);
                }
                for data in page.said_bytes() {
                    is_quiet = false;
                    self.server.say_bytes(*view, &data);
                }
            }
            let party = self.server.party();
            let open = &party.world().views;
            self.pages.retain(|view, _| open.contains_key(view));
            if is_quiet {
                return;
            }
        }
        panic!("the parts answer each other without an end");
    }
}
