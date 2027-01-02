//! One page from the call that opened it to its end.
//!
//! It goes in rounds. Each fetches the parts the plugin has now and compiles
//! the code, opens a link and has the page run for as long as the link is and
//! the parts stay the same. A link that begins anew has a new run of the same
//! code; other parts are a new round, while what was drawn last stands still.

use core::convert::Infallible;
use std::sync::Arc;

use parties_plugin_host::client::{Next, OpenError, PageEnd, PageStart, Sounding};
use parties_proto::plugins::page::ArrivedPicture;
use tokio::runtime::Handle;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::{sleep, sleep_until, timeout};

use super::Place;
use super::code::{UsedCode, words};
use super::instance::{self, Instance};
use super::rounds::Rounds;
use super::sounds::Sounds;
use super::standing::{Standing, Wanted, behind, end_of, may_be_told_more, reason_away, standing};
use crate::limits::{PAGE_END_WITHIN, PAGE_RETRY_MIN};
use crate::page::{OpenPageError, Page, PageEvent, PageState};
use crate::parts::PluginAssets;
use crate::plugin_page::board::{Board, Plain};
use crate::plugin_page::{PageCodeName, PageContext, PluginPageEnd, PluginPageState, RunPage};
use crate::session::parts::Asker;
use crate::session::{SessionHandle, SessionReader};
use crate::state::SessionState;

/// See the module.
pub(super) struct Driver {
    runtime: Handle,
    /// Set when the engine ends.
    shutdown: watch::Receiver<bool>,
    pub(super) session: SessionHandle,
    pub(super) reader: SessionReader,
    pub(super) activity_id: u64,
    pub(super) board: Arc<Board>,
    pub(super) context: watch::Receiver<PageContext>,
    rounds: Rounds,
    /// The only code the page is wanted of, if it is wanted of no other.
    pub(super) only: Option<PageCodeName>,
    /// The parts it began with, if it is wanted with no others.
    pub(super) first: Option<Wanted>,
    /// For whom the next parts are asked for: first for the person who opened
    /// the page.
    pub(super) asks: Asker,
    /// The plugin of the activity, once that was seen.
    pub(super) plugin: Option<String>,
    pub(super) used: Option<Used>,
    pub(super) link: Option<Page>,
    pub(super) instance: Option<Instance>,
    /// The run before, until nothing of it is left.
    pub(super) closing: Option<JoinHandle<PageEnd>>,
    /// Whether some code of it ran, and what that drew may still be shown.
    pub(super) has_run: bool,
    sounds: Sounds,
    /// What its runs had of them together.
    sounding: Sounding,
    /// Free again after all of the above is gone.
    pub(super) place: Place,
}

/// The parts the page runs on.
pub(super) struct Used {
    pub parts: Wanted,
    pub code: UsedCode,
    pub assets: Arc<PluginAssets>,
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
    /// It is time to look for room for a picture.
    AsksAgain,
}

/// What comes after a step.
#[derive(PartialEq)]
enum Then {
    GoOn,
    /// The plugin has other parts.
    NewRound,
}

impl Driver {
    pub fn new(
        session: SessionHandle,
        runtime: &Handle,
        shutdown: watch::Receiver<bool>,
        board: Arc<Board>,
        wanted: &RunPage,
        place: Place,
    ) -> Self {
        Self {
            runtime: runtime.clone(),
            shutdown,
            reader: session.reader(),
            session,
            activity_id: wanted.activity_id,
            only: wanted.only,
            first: None,
            asks: Asker::Person,
            context: board.context(),
            board,
            rounds: Rounds::default(),
            plugin: None,
            used: None,
            link: None,
            instance: None,
            closing: None,
            has_run: false,
            sounds: Sounds::new(&place.sounds),
            sounding: Sounding::default(),
            place,
        }
    }

    /// Runs the page until it is over, which is said when nothing of it is
    /// left.
    pub async fn drive(mut self) {
        let board = Arc::clone(&self.board);
        let _ends = Ends(Arc::clone(&board));
        let mut shutdown = self.shutdown.clone();
        let end = tokio::select! {
            biased;
            () = board.stopped() => PluginPageEnd::Closed,
            _ = shutdown.wait_for(|is_ending| *is_ending) => PluginPageEnd::Closed,
            end = self.live() => end,
        };
        self.close().await;
        self.let_go().await;
        drop(self);
        board.end(end);
    }

    /// Lets go of the parts it ran on. The pictures of what is drawn stay.
    pub(super) async fn let_go(&mut self) {
        if let Some(used) = self.used.take() {
            used.code.release().await;
        }
    }

    async fn live(&mut self) -> PluginPageEnd {
        let Err(end) = self.go_round().await;
        end
    }

    async fn go_round(&mut self) -> Result<Infallible, PluginPageEnd> {
        loop {
            // What has become of its activity says more than that it is enough.
            let parts = self.wanted().await?;
            self.rounds.begin()?;
            if self.prepare(&parts).await? {
                self.connect().await?;
                self.follow().await?;
                self.close().await;
            } else {
                // The plugin is gone or another. The state says so in a moment.
                sleep(PAGE_RETRY_MIN).await;
            }
            self.rounds.end();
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
            self.closing = Some(self.runtime.spawn(instance.page.close()));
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
    async fn follow(&mut self) -> Result<(), PluginPageEnd> {
        while let Some(link) = &mut self.link {
            let instance = &mut self.instance;
            // What the page has not taken waits at the link, and then at the
            // server.
            let may_hear = instance.as_ref().is_none_or(Instance::has_room);
            let asks_again_at = instance.as_ref().and_then(Instance::asks_again_at);
            let is_time = async {
                match asks_again_at {
                    Some(at) => sleep_until(at).await,
                    None => core::future::pending().await,
                }
            };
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
                () = is_time => Step::AsksAgain,
            };
            let then = match step {
                Step::Heard(event) => {
                    let event = event.ok_or(PluginPageEnd::Closed)?;
                    self.hear(event).await?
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
                Step::AsksAgain => {
                    if let Some(instance) = instance {
                        instance.ask_again(&self.place.given, link);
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
    async fn hear(&mut self, event: PageEvent) -> Result<Then, PluginPageEnd> {
        match event {
            PageEvent::Began => {
                self.halt().await;
                let state = self.reader.snapshot();
                if self.is_outdated(&state) {
                    return Ok(Then::NewRound);
                }
                self.begin(&state).await?;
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
    async fn begin(&mut self, state: &SessionState) -> Result<(), PluginPageEnd> {
        let host = self.place.pages.codes.host().await?;
        let used = self.used.as_ref().ok_or(PluginPageEnd::OurFault)?;
        let code = used.code.opens().await.ok_or(PluginPageEnd::OurFault)?;
        let context = self.context.borrow_and_update().clone();
        let clock = state.plugins.time.clone();
        let start = PageStart {
            code,
            context: instance::context(instance::me(state), context),
            now: Arc::new(move || clock.now_ms().unwrap_or(0)),
            sending: self.place.sending.clone(),
            sounding: self.sounding.clone(),
        };
        let page = host.open(start).map_err(|error: OpenError| {
            // There is a place for every page there may be.
            tracing::error!(%error, "a page of a plugin does not begin");
            PluginPageEnd::OurFault
        })?;
        self.instance = Some(Instance::new(page, Arc::clone(&used.assets), state));
        self.has_run = true;
        Ok(())
    }

    /// A picture of the plugin came, or is none any more.
    fn keep(&mut self, picture: &ArrivedPicture) {
        let name = &picture.name;
        let instance = self.instance.as_mut();
        let Some(instance) = instance.filter(|instance| instance.shows(name)) else {
            return;
        };
        let mut homeless = None;
        let keep = || {
            let file = picture.file.as_ref()?;
            let kept = self.place.given.keep(file);
            if kept.is_none() {
                homeless = Some(file.len());
                tracing::debug!("a picture of a plugin finds no room beside those of the others");
            }
            kept
        };
        self.board.say(|plain| plain.picture(name, keep));
        instance.has_picture(name, homeless);
    }

    // --------------------------------------------------------------- the page

    /// The page says this.
    fn say(&mut self, next: Next) -> Result<Then, PluginPageEnd> {
        let mut news = match next {
            Next::News(news) => news,
            Next::Ended(end) => {
                self.instance = None;
                self.board.say(Plain::halts);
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
        if news.no_sound {
            self.sounds.no_sound();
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

    fn sound(&mut self, names: &[String]) {
        let Some(instance) = &self.instance else {
            return;
        };
        for name in names {
            if let Some(sound) = self.sounds.ask(name, &instance.assets) {
                self.board
                    .say(|plain| plain.sound(name, sound, &self.board));
            }
        }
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
pub(super) mod tests {
    use super::*;
    use crate::plugin_page::drawing::Size;

    pub fn context() -> PageContext {
        PageContext {
            place: Size {
                width: 1.0,
                height: 1.0,
            },
            touch: false,
            dark: false,
            still: false,
            seen: true,
            language: "en".to_owned(),
        }
    }

    /// Whatever becomes of the task of a page, whoever draws it hears the end.
    #[tokio::test]
    async fn a_page_whose_task_is_gone_is_over() {
        let board = Arc::new(Board::new(context()));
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
