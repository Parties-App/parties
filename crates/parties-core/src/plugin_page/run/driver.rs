//! One page from the call that opened it to its end.
//!
//! It goes in rounds. Each fetches the parts the plugin has now and compiles
//! the code, opens a link and has the page run for as long as the link is and
//! the parts stay the same. A link that begins anew has a new run of the same
//! code; other parts are a new round, while what was drawn last stands still.

use core::convert::Infallible;
use std::sync::Arc;

use parties_plugin_host::client::{Next, OpenError, PageEnd, PageStart, Sending};
use parties_proto::plugins::page::ArrivedPicture;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep, timeout};

use super::code::{UsedCode, words};
use super::instance::{self, Instance};
use super::standing::{Standing, Wanted, behind, end_of, may_be_told_more, reason_away, standing};
use super::{Hash, Place};
use crate::engine::Shared;
use crate::limits::{MAX_PAGE_ATTEMPTS, PAGE_END_WITHIN, PAGE_RETRY_MIN, PAGE_STAYED};
use crate::page::{OpenPageError, Page, PageEvent, PageState};
use crate::parts::PluginAssets;
use crate::plugin_page::board::{Board, Plain};
use crate::plugin_page::{PageContext, PluginPageEnd, PluginPageState, RunPage};
use crate::session::{SessionHandle, SessionReader};
use crate::state::SessionState;

/// See the module.
pub(super) struct Driver {
    pub(super) shared: Arc<Shared>,
    pub(super) session: SessionHandle,
    pub(super) reader: SessionReader,
    pub(super) activity_id: u64,
    pub(super) board: Arc<Board>,
    pub(super) context: watch::Receiver<PageContext>,
    /// The person wants the code there is now although Parties ended with it.
    pub(super) all_the_same: bool,
    /// The code they said it of.
    pub(super) trusted: Option<Hash>,
    rounds: Rounds,
    /// The plugin of the activity, once that was seen.
    pub(super) plugin: Option<String>,
    pub(super) used: Option<Used>,
    pub(super) link: Option<Page>,
    pub(super) instance: Option<Instance>,
    /// The run before, until nothing of it is left.
    pub(super) closing: Option<JoinHandle<PageEnd>>,
}

/// The parts the page runs on.
pub(super) struct Used {
    pub parts: Wanted,
    pub code: UsedCode,
    pub assets: Arc<PluginAssets>,
}

/// How often the page began a round, and since when it is open in this one.
#[derive(Default)]
struct Rounds {
    count: u32,
    since: Option<Instant>,
}

/// The page is over by the time this goes, whatever became of its task.
struct Ends(Arc<Board>);

impl Drop for Ends {
    fn drop(&mut self) {
        self.0.end(PluginPageEnd::OurFault);
    }
}

/// What happens to a page that has a link.
enum Step {
    Heard(Option<PageEvent>),
    Said(Next),
    Changed(Option<Arc<SessionState>>),
    Turned,
}

/// What comes after a step.
#[derive(PartialEq)]
enum Then {
    GoOn,
    /// The plugin has other parts.
    NewRound,
}

impl Rounds {
    /// Another one begins.
    fn begin(&mut self) -> Result<(), PluginPageEnd> {
        let since = self.since.take();
        if since.is_some_and(|since| since.elapsed() >= PAGE_STAYED) {
            self.count = 0;
        }
        if self.count >= MAX_PAGE_ATTEMPTS {
            return Err(PluginPageEnd::GaveUp);
        }
        self.count += 1;
        Ok(())
    }

    /// The page has drawn something.
    fn opened(&mut self) {
        self.since.get_or_insert_with(Instant::now);
    }
}

impl Driver {
    pub fn new(
        session: SessionHandle,
        shared: &Arc<Shared>,
        board: Arc<Board>,
        wanted: &RunPage,
    ) -> Self {
        Self {
            shared: Arc::clone(shared),
            reader: session.reader(),
            session,
            activity_id: wanted.activity_id,
            context: board.context(),
            board,
            all_the_same: wanted.all_the_same,
            trusted: None,
            rounds: Rounds::default(),
            plugin: None,
            used: None,
            link: None,
            instance: None,
            closing: None,
        }
    }

    /// Runs the page until it is over, which is said when nothing of it is
    /// left.
    pub async fn drive(mut self, place: Place, sending: Sending) {
        let board = Arc::clone(&self.board);
        let _ends = Ends(Arc::clone(&board));
        let mut shutdown = self.shared.shutdown();
        let end = tokio::select! {
            biased;
            () = board.stopped() => PluginPageEnd::Closed,
            _ = shutdown.wait_for(|is_ending| *is_ending) => PluginPageEnd::Closed,
            end = self.live(&sending) => end,
        };
        self.close().await;
        if let Some(used) = self.used.take() {
            used.code.release().await;
        }
        drop((self, place));
        board.end(end);
    }

    async fn live(&mut self, sending: &Sending) -> PluginPageEnd {
        let Err(end) = self.go_round(sending).await;
        end
    }

    async fn go_round(&mut self, sending: &Sending) -> Result<Infallible, PluginPageEnd> {
        loop {
            self.rounds.begin()?;
            let parts = self.wanted().await?;
            if self.prepare(&parts).await? {
                self.connect().await?;
                self.follow(sending).await?;
                self.close().await;
            } else {
                // The plugin is gone or another. The state says so in a moment.
                sleep(PAGE_RETRY_MIN).await;
            }
        }
    }

    /// Ends the run and the link. What was drawn stays.
    async fn close(&mut self) {
        self.link = None;
        self.halt().await;
    }

    /// Ends the run, and waits for that however often it is asked to.
    async fn halt(&mut self) {
        if let Some(instance) = self.instance.take() {
            self.board.say(Plain::halts);
            self.closing = Some(self.shared.runtime.spawn(instance.page.close()));
        }
        if let Some(closing) = &mut self.closing {
            // It fails only with the runtime.
            let _ = closing.await;
            self.closing = None;
        }
    }

    pub(super) fn stands(&self, state: PluginPageState) {
        self.board.say(|plain| plain.stands(state));
    }

    // --------------------------------------------------------------- the link

    async fn connect(&mut self) -> Result<(), PluginPageEnd> {
        self.stands(PluginPageState::Connecting);
        loop {
            let language = self.context.borrow().language.clone();
            let opened = self.session.open_page(self.activity_id, &language).await;
            match opened {
                Ok(link) => {
                    self.link = Some(link);
                    return Ok(());
                }
                Err(OpenPageError::NotConnected) => {}
                Err(OpenPageError::NotOffered) => return Err(PluginPageEnd::NotFound),
                Err(OpenPageError::TooMany) => return Err(PluginPageEnd::TooMany),
                Err(OpenPageError::NoSuchSession) => return Err(self.left()),
                Err(OpenPageError::Language) => return Err(PluginPageEnd::OurFault),
            }
            let is_settled = |state: &SessionState| {
                state.connection.is_connected() || reason_away(state).is_some()
            };
            let state = self.reader.wait_for(is_settled).await;
            if state.is_none_or(|state| reason_away(&state).is_some()) {
                return Err(self.left());
            }
            sleep(PAGE_RETRY_MIN).await;
        }
    }

    /// Carries what is said until the plugin has other parts.
    async fn follow(&mut self, sending: &Sending) -> Result<(), PluginPageEnd> {
        while let Some(link) = &mut self.link {
            let instance = &mut self.instance;
            // What the page has not taken waits at the link, and then at the
            // server.
            let may_hear = instance.as_ref().is_none_or(Instance::has_room);
            let said = async {
                match instance {
                    Some(instance) => instance.next().await,
                    None => core::future::pending().await,
                }
            };
            let step = tokio::select! {
                event = link.next(), if may_hear => Step::Heard(event),
                next = said => Step::Said(next),
                state = self.reader.changed() => Step::Changed(state),
                _ = self.context.changed() => Step::Turned,
            };
            let then = match step {
                Step::Heard(event) => {
                    let event = event.ok_or(PluginPageEnd::Closed)?;
                    self.hear(event, sending).await?
                }
                Step::Said(next) => self.say(next)?,
                Step::Changed(state) => {
                    let state = state.ok_or_else(|| self.left())?;
                    self.look(&state).await
                }
                Step::Turned => {
                    if let Some(instance) = &self.instance {
                        instance.turn(self.context.borrow_and_update().clone());
                    }
                    Then::GoOn
                }
            };
            if then == Then::NewRound {
                return Ok(());
            }
        }
        Ok(())
    }

    /// The link says this.
    async fn hear(&mut self, event: PageEvent, sending: &Sending) -> Result<Then, PluginPageEnd> {
        match event {
            PageEvent::Began => {
                self.halt().await;
                let state = self.reader.snapshot();
                if self.is_outdated(&state) {
                    return Ok(Then::NewRound);
                }
                self.begin(&state, sending).await?;
            }
            PageEvent::Room => {
                if let (Some(instance), Some(link)) = (&mut self.instance, &self.link) {
                    instance.send(link);
                }
            }
            PageEvent::Message(message) => {
                if let Some(instance) = &mut self.instance {
                    let heard = instance.hear(&message);
                    heard.map_err(|_| PluginPageEnd::ServerFault)?;
                }
            }
            PageEvent::Picture(picture) => self.keep(&picture),
            PageEvent::Over(over) => return Err(self.settled(end_of(over)).await),
        }
        Ok(Then::GoOn)
    }

    /// Runs the code for a link that is new to the plugin.
    async fn begin(
        &mut self,
        state: &SessionState,
        sending: &Sending,
    ) -> Result<(), PluginPageEnd> {
        let host = self.shared.plugin_pages.codes.host().await?;
        let used = self.used.as_ref().ok_or(PluginPageEnd::OurFault)?;
        let code = used.code.get().ok_or(PluginPageEnd::OurFault)?;
        let context = self.context.borrow_and_update().clone();
        let clock = state.plugins.time.clone();
        let start = PageStart {
            code,
            context: instance::context(instance::me(state), context),
            now: Arc::new(move || clock.now_ms().unwrap_or(0)),
            sending: sending.clone(),
        };
        let page = host.open(start).map_err(|error: OpenError| {
            // There is a place for every page there may be.
            tracing::error!(%error, "a page of a plugin does not begin");
            PluginPageEnd::OurFault
        })?;
        self.instance = Some(Instance::new(page, Arc::clone(&used.assets), state));
        Ok(())
    }

    /// A picture of the plugin came, or is none any more.
    fn keep(&self, picture: &ArrivedPicture) {
        let name = &picture.name;
        if !self.instance.as_ref().is_some_and(|page| page.shows(name)) {
            return;
        }
        let room = &self.shared.plugin_pages.given;
        let keep = || {
            let kept = room.keep(picture.file.as_ref()?);
            if kept.is_none() {
                tracing::warn!("a picture of a plugin has no room beside those of the other pages");
            }
            kept
        };
        self.board.say(|plain| plain.picture(name, keep));
    }

    // --------------------------------------------------------------- the page

    /// The page says this.
    fn say(&mut self, next: Next) -> Result<Then, PluginPageEnd> {
        let mut news = match next {
            Next::News(news) => news,
            Next::Ended(end) => {
                self.instance = None;
                return Err(end_of_run(&end));
            }
        };
        let (Some(instance), Some(link)) = (&mut self.instance, &self.link) else {
            return Ok(Then::GoOn);
        };
        instance.say(&mut news, link);
        if let Some(fault) = &news.fault {
            tracing::debug!(fault = %words(fault), "a page of a plugin broke a rule");
        }
        if news.page.is_some() {
            self.drew();
        }
        self.sound(&news.sounds);
        Ok(Then::GoOn)
    }

    /// It has a new page: that is live now, and needs what it names.
    fn drew(&mut self) {
        let (Some(instance), Some(link)) = (&mut self.instance, &self.link) else {
            return;
        };
        let page = instance.page.page_to_keep();
        let names = page.names();
        instance.ask_pictures(&names.given, link);
        let members = instance.name(names.members, &self.reader.snapshot());
        let hand = instance.page.hand();
        self.rounds.opened();
        self.board.say(|plain| {
            if let Some(members) = members {
                plain.names(members);
            }
            let acts = Box::new(move |action| hand.act(action));
            plain.shows(Arc::clone(&page), &instance.assets, acts);
        });
    }

    fn sound(&self, sounds: &[String]) {
        let Some(instance) = self.instance.as_ref().filter(|_| !sounds.is_empty()) else {
            return;
        };
        self.board.say(|plain| {
            for name in sounds {
                if let Some(file) = instance.assets.files.get(name) {
                    plain.sound(name, file);
                }
            }
        });
    }

    // -------------------------------------------------------------- the party

    /// The state of the session is another.
    async fn look(&mut self, state: &SessionState) -> Then {
        let is_open = |link: &Page| matches!(link.state(), PageState::Open | PageState::Over(_));
        if self.link.as_ref().is_some_and(|link| !is_open(link)) {
            // The plugin will not know this run any more.
            self.halt().await;
        }
        if self.is_outdated(state) {
            return Then::NewRound;
        }
        if let Some(instance) = &mut self.instance {
            let context = || self.context.borrow().clone();
            if let Some(members) = instance.look(state, context) {
                self.board.say(|plain| plain.names(members));
            }
        }
        Then::GoOn
    }

    /// Whether the plugin runs with other parts than the page has. All else is
    /// for the link to say.
    fn is_outdated(&self, state: &SessionState) -> bool {
        match standing(state, self.activity_id) {
            Standing::Runs(parts) => self.used.as_ref().is_none_or(|used| used.parts != parts),
            Standing::Over(end) => end == PluginPageEnd::NoPage,
            Standing::Waits | Standing::Missing => false,
        }
    }

    /// The end this turns out to be: what is behind it may be on its way.
    pub(super) async fn settled(&mut self, end: PluginPageEnd) -> PluginPageEnd {
        // Nothing it draws now is of any use.
        self.halt().await;
        if !may_be_told_more(&end) {
            return end;
        }
        let plugin = self.plugin.as_deref();
        let is_told = |state: &SessionState| behind(&end, state, plugin).is_some();
        let _ = timeout(PAGE_END_WITHIN, self.reader.wait_for(is_told)).await;
        behind(&end, &self.reader.snapshot(), plugin).unwrap_or(end)
    }

    /// The session is over.
    pub(super) fn left(&self) -> PluginPageEnd {
        let reason = reason_away(&self.reader.snapshot());
        PluginPageEnd::Left(reason.unwrap_or(crate::DisconnectReason::Local))
    }
}

fn end_of_run(end: &PageEnd) -> PluginPageEnd {
    tracing::info!(end = %words(end), "a page of a plugin ended");
    match end {
        PageEnd::Closed => PluginPageEnd::Closed,
        PageEnd::NoAnswer => PluginPageEnd::NoAnswer,
        PageEnd::BrokeOff(_) => PluginPageEnd::BrokeOff,
        PageEnd::Faults(_) => PluginPageEnd::WrongPages,
        PageEnd::Host => PluginPageEnd::OurFault,
    }
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use super::*;
    use crate::plugin_page::drawing::Size;

    /// So many rounds and one more, and all of them again for a page that was
    /// open for long enough, and not for one that waited as long.
    #[tokio::test(start_paused = true)]
    async fn a_page_begins_so_many_rounds() {
        let mut rounds = Rounds::default();
        for _ in 0..MAX_PAGE_ATTEMPTS - 1 {
            assert_eq!(rounds.begin(), Ok(()));
        }
        sleep(2 * PAGE_STAYED).await;
        assert_eq!(rounds.begin(), Ok(()));
        rounds.opened();
        sleep(PAGE_STAYED / 2).await;
        // What it draws later is not when it opened.
        rounds.opened();
        sleep(PAGE_STAYED / 2).await;
        for _ in 0..MAX_PAGE_ATTEMPTS {
            assert_eq!(rounds.begin(), Ok(()));
        }
        rounds.opened();
        sleep(PAGE_STAYED - Duration::from_secs(1)).await;
        assert_eq!(rounds.begin(), Err(PluginPageEnd::GaveUp));
    }

    /// Whatever becomes of the task of a page, whoever draws it hears the end.
    #[tokio::test]
    async fn a_page_whose_task_is_gone_is_over() {
        let context = PageContext {
            place: Size {
                width: 1.0,
                height: 1.0,
            },
            touch: false,
            dark: false,
            still: false,
            language: "en".to_owned(),
        };
        let board = Arc::new(Board::new(context));
        let ends = Ends(Arc::clone(&board));
        let task = tokio::spawn(async move {
            let _ends = ends;
            core::future::pending::<()>().await;
        });
        task.abort();
        board.over().await;
        assert_eq!(
            board.state(),
            PluginPageState::Over(PluginPageEnd::OurFault)
        );
    }

    #[test]
    fn every_end_of_a_run_is_an_end_of_the_page() {
        let ends = [
            (PageEnd::Closed, PluginPageEnd::Closed),
            (PageEnd::NoAnswer, PluginPageEnd::NoAnswer),
            (PageEnd::BrokeOff("why".to_owned()), PluginPageEnd::BrokeOff),
            (PageEnd::Host, PluginPageEnd::OurFault),
        ];
        for (run, end) in ends {
            assert_eq!(end_of_run(&run), end);
        }
    }
}
