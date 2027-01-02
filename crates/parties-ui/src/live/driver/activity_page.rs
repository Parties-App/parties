//! Runs the page of an activity the user has open ([`keep_page`]), and no other.
//!
//! The window says which page it wants ([`PageWish`]), and the latest wish wins:
//! a page that is closed, or whose channel was left, is given up wherever it is,
//! also while its code is made ready. What the plugin draws goes to the board of
//! the page and not through the state of the window; only how far the page is
//! makes a turn. What a person does on it is a command like any other, and goes
//! from there to the plugin without a turn ([`PageDesk::takes`]): what they write
//! into a field is in no state, and nobody else hears of it.

mod course;
mod feed;
mod told;

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
};
use std::time::Instant;

use lurq::core::effect::Effect as Watch;
use parties_core::{
    Acted, PageContext, PageHand, PluginPage, PluginPageEnd, RunPage, SessionHandle,
    plugin_page::drawing::Size,
};
use parties_plugin_api::{Spent, page::Text};
use tokio::sync::{Notify, watch};

use self::course::{Course, Party};
use self::feed::{Feed, language};
use self::told::{Tell, Told};
use super::super::effect::Outcome;
use super::super::route::PageWish;
use super::super::view::{PageEnd, PageStage};
use super::{Input, Shared, lock, wishes::want};
use crate::commands::{ActivityCommand, Command};
use crate::components::plugin_page::{PageBoard, PageGiven, PageTexts};
use crate::model::PageNumber;
use crate::view_model::{ShellModel, activities::PageLook};

/// What lies between the turns of the window and the task that runs the page.
#[derive(Default)]
pub(super) struct PageDesk {
    wanted: watch::Sender<Option<PageWish>>,
    /// A turn was made: what the party says may be something else.
    turned: Notify,
    /// How the window shows a page, once it showed one.
    look: watch::Sender<Option<PageLook>>,
    /// What does to the page that runs what a person did.
    hand: Mutex<Option<(PageNumber, PageHand)>>,
    /// How often a plugin was told something.
    told: AtomicU64,
}

impl PageDesk {
    /// The window wants this page from now on, or none.
    pub fn keep(&self, wish: Option<PageWish>) {
        let is_open = wish.is_some();
        want(&self.wanted, wish);
        if is_open {
            self.turned.notify_one();
        }
    }

    /// Takes the commands that are for the page and not for the window.
    pub fn takes(&self, command: Command) -> Option<Command> {
        let Command::Activities(ActivityCommand::Act { page, action }) = command else {
            return Some(command);
        };
        let hand = lock(&self.hand).clone();
        let hand = hand.filter(|(number, _)| *number == page);
        // A link is not opened yet, and nobody is told of it.
        if hand.is_some_and(|(_, hand)| hand.act(action) == Acted::Told) {
            self.told.fetch_add(1, Ordering::AcqRel);
        }
        None
    }

    fn told(&self) -> u64 {
        self.told.load(Ordering::Acquire)
    }
}

/// Hears from the frame how large the page is and how it is to move.
pub(super) fn watch_page_look(shared: &Arc<Shared>, model: &ShellModel) -> Watch {
    let (shared, look) = (Arc::clone(shared), model.page_look_signal());
    Watch::new(move || {
        let look = look.get();
        if look.is_some() {
            want(&shared.page.look, look);
        }
    })
}

/// Runs the page the window wants, for as long as it wants it.
pub(super) async fn keep_page(shared: Arc<Shared>, model: ShellModel) {
    let mut wanted = shared.page.wanted.subscribe();
    let mut stopped = shared.stopped();
    while !*stopped.borrow() {
        let wish = wanted.borrow_and_update().clone();
        let runs = async {
            if let Some(wish) = &wish {
                run(&shared, &model, &mut wanted, wish).await;
            }
            // One that is over is wanted until the window heard of it.
            let other = |now: &Option<PageWish>| page_of(now) != page_of(&wish);
            wanted.wait_for(other).await.is_ok()
        };
        tokio::select! {
            _ = stopped.changed() => break,
            goes_on = runs => if !goes_on { break },
        }
        // What is wanted now is looked at above, whoever saw it first.
        wanted.mark_changed();
    }
}

fn page_of(wish: &Option<PageWish>) -> Option<PageNumber> {
    wish.as_ref().map(|wish| wish.page)
}

/// Makes no text: the files of the plugin are not here.
struct NoTexts;

impl PageTexts for NoTexts {
    fn tell(&self, _text: &Text, _to: &mut dyn core::fmt::Write) -> Option<Spent> {
        None
    }
}

/// The board of a page in the window, and the hand of it. Both go with this,
/// also when the task is dropped in the middle: the board holds what sends the
/// commands of the page, and that the window.
struct OnShow<'a> {
    shared: &'a Arc<Shared>,
    model: &'a ShellModel,
    page: PageNumber,
}

impl OnShow<'_> {
    fn board(&self, handle: &SessionHandle) -> PageBoard {
        let clock = handle.state().plugins.time.clone();
        let (model, desk, page) = (self.model.clone(), Arc::clone(&self.shared.page), self.page);
        let board = PageBoard::new(PageGiven {
            time: Arc::new(move || clock.now_ms()),
            texts: Arc::new(NoTexts),
            touch: false,
            acts: Arc::new(move |action| {
                let before = desk.told();
                let act = ActivityCommand::Act { page, action };
                model.dispatch(Command::Activities(act));
                desk.told() != before
            }),
        });
        self.model.set_page_board(Some((self.page, board.clone())));
        board
    }
}

impl Drop for OnShow<'_> {
    fn drop(&mut self) {
        *lock(&self.shared.page.hand) = None;
        self.model.set_page_board(None);
    }
}

/// The size of a page that was never shown.
const NEVER_SHOWN: PageLook = PageLook {
    place: (960.0, 600.0),
    still: false,
};

/// The window is dark in every light it has.
fn context(look: PageLook, seen: bool) -> PageContext {
    PageContext {
        place: Size {
            width: look.place.0,
            height: look.place.1,
        },
        touch: false,
        dark: true,
        still: look.still,
        seen,
        language: language().to_owned(),
    }
}

fn party_of(handle: &SessionHandle, wish: &PageWish) -> Party {
    let state = handle.state();
    let plugins = &state.plugins;
    let runs = plugins.running.contains_key(&wish.plugin);
    Party {
        number: state.server_session_id,
        is_there: state.connection.is_connected(),
        prepares: plugins.activities.contains(wish.activity) && !runs,
    }
}

/// Runs the page of `wish` until it is over or another one is wanted.
async fn run(
    shared: &Arc<Shared>,
    model: &ShellModel,
    wanted: &mut watch::Receiver<Option<PageWish>>,
    wish: &PageWish,
) {
    let tells = |stage| {
        let page = wish.page;
        let stands = Outcome::ActivityPage { page, stage };
        shared.background(model, Input::Outcome(stands));
    };
    let handle = shared.engine();
    let handle = handle.and_then(|engine| Shared::handle(&engine, wish.session));
    let Some(handle) = handle else {
        tells(PageStage::Over(PageEnd::Page(PluginPageEnd::Closed)));
        return;
    };
    let mut looks = shared.page.look.subscribe();
    let look = looks.borrow_and_update().unwrap_or(NEVER_SHOWN);
    let mut is_seen = wish.seen;
    let begins = context(look, is_seen);
    let mut told = Told::new(begins.clone());
    let page = handle.run_page(RunPage {
        activity_id: wish.activity,
        context: begins,
        all_the_same: wish.all_the_same,
        only: Some(wish.code),
    });
    let mut page: PluginPage = match page {
        Ok(page) => page,
        Err(why) => {
            tells(PageStage::Over(PageEnd::NotRun(why)));
            return;
        }
    };
    let on_show = OnShow {
        shared,
        model,
        page: wish.page,
    };
    let mut feed = Feed::new(on_show.board(&handle), wish.seen);
    let mut course = Course::new(Instant::now());
    let mut said = PageStage::Opening;
    loop {
        let now = Instant::now();
        let (stage, again) = course.goes(&page.state(), party_of(&handle, wish), now);
        if stage != said {
            said = stage.clone();
            let is_over = matches!(stage, PageStage::Over(_));
            if is_over {
                // Nothing of it runs while the window says why.
                drop(page);
                drop(on_show);
                tells(stage);
                return;
            }
            tells(stage);
        }
        let look = looks.borrow_and_update().unwrap_or(NEVER_SHOWN);
        let waits = match told.goes(context(look, is_seen), now) {
            Tell::Nothing => None,
            Tell::Now(fits) => {
                // The language of the window is a tag there is.
                let _ = page.set_context(fits);
                None
            }
            Tell::At(due) => Some(due),
        };
        let again = again.into_iter().chain(waits).min();
        tokio::select! {
            changed = wanted.changed() => {
                let now = wanted.borrow_and_update().clone();
                match now.filter(|now| changed.is_ok() && now.page == wish.page) {
                    Some(now) => {
                        is_seen = now.seen;
                        feed.is_seen(is_seen, shared, (wish, &page));
                    }
                    None => return,
                }
            }
            news = page.next() => if let Some(news) = news {
                *lock(&shared.page.hand) = Some((wish.page, page.hand()));
                feed.takes(&news, shared, (wish, &page));
                let wanted = page_of(&wanted.borrow());
                let host = shared.options.page_sounds.as_deref();
                plays(host, (wish.page, wanted), news.sounds);
            },
            () = shared.page.turned.notified() => feed.looks_around(shared, (wish, &page)),
            Ok(()) = looks.changed() => {}
            () = until(again) => {}
        }
    }
}

/// Gives the host what this page is heard with, for the window makes no sound by
/// itself. By now that may want another page or none, and then this one is silent,
/// also when what it said came first.
fn plays<Sound>(
    host: Option<impl Fn(Sound)>,
    (page, wanted): (PageNumber, Option<PageNumber>),
    sounds: Vec<Sound>,
) {
    if let Some(host) = host.filter(|_| wanted == Some(page)) {
        sounds.into_iter().for_each(host);
    }
}

/// For ever where there is nothing to wait for.
async fn until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at.into()).await,
        None => core::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    #[test]
    fn only_a_page_that_is_wanted_still_is_heard() {
        let heard = RefCell::new(Vec::new());
        let host = |sound: &'static str| heard.borrow_mut().push(sound);
        let (page, next) = (PageNumber(1), PageNumber(2));
        plays(Some(&host), (page, None), vec!["closed"]);
        plays(Some(&host), (page, Some(next)), vec!["another"]);
        plays(Some(&host), (page, Some(page)), vec!["a", "b"]);
        assert_eq!(*heard.borrow(), ["a", "b"]);
    }
}
