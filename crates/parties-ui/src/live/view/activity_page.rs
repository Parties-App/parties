//! The page of an activity the user has open, and what leads to one: a voice
//! channel they go into for it, and the question whether they want it.
//!
//! There is one at a time. It is of the voice channel the user is in and goes
//! with it. What the plugin draws is not in here: a task of the driver runs the
//! page and feeds what draws it, and this says only which one is wanted and how
//! far it is.

use parties_core::{PageCodeName, PluginPageEnd, RunPageError};
use parties_store::settings::TrustedPlugin;

use super::{Press, StartNumber, ViewState};
use crate::live::source::SessionKey;
use crate::model::{ActivityRef, CenterView, OnCanvas, PageNumber};

/// What a page is of.
#[derive(Clone, Debug, PartialEq)]
pub struct PageOf {
    pub session: SessionKey,
    pub activity: ActivityRef,
    /// The voice channel it runs in.
    pub room: u64,
    /// The code the user said yes to, and nothing newer.
    pub code: PageCodeName,
    /// The plugin, and who made it.
    pub plugin: TrustedPlugin,
    pub names: PageNames,
}

/// What the frame says after the activity is gone too. As long as it is there,
/// these follow it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageNames {
    pub activity: String,
    pub channel: String,
    pub started_by: String,
}

/// How far a page is.
#[derive(Clone, Debug, PartialEq)]
pub enum PageStage {
    /// It was opened a moment ago.
    Opening,
    /// What it needs is fetched and made ready. In percent.
    GettingReady {
        done: u8,
        waits: bool,
    },
    /// It was live, and the party starts its plugin again.
    StartingAgain,
    /// What is drawn is live.
    Open,
    /// It was drawn and broke off: nobody hears of what is done on it until it is
    /// open again.
    Away,
    Over(PageEnd),
}

/// Why nothing of a page runs any more.
#[derive(Clone, Debug, PartialEq)]
pub enum PageEnd {
    /// It never began.
    NotRun(RunPageError),
    Page(PluginPageEnd),
    /// A member ended the activity for everybody.
    EndedBy(String),
}

/// The page the user has open. One that is opened again after it was over is
/// another one, by its number.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenPage {
    number: PageNumber,
    pub of: PageOf,
    /// It is open on the canvas; otherwise it was put away into its line.
    pub in_front: bool,
    /// The user opened it after the streams that are on the canvas.
    pub opened_last: bool,
    /// The user gave it the whole screen ([`Self::fills_screen`]).
    was_given_screen: bool,
    /// The code the user wants although Parties ended while it had it.
    pub all_the_same: Option<PageCodeName>,
    pub stage: PageStage,
}

impl OpenPage {
    pub const fn number(&self) -> PageNumber {
        self.number
    }

    pub const fn is_over(&self) -> bool {
        matches!(self.stage, PageStage::Over(_))
    }

    /// Whether the page has the whole screen. One that is over says in the window
    /// what became of it.
    pub const fn fills_screen(&self) -> bool {
        self.was_given_screen && self.in_front && !self.is_over()
    }

    /// The activity is not there any more. A page that is over for another reason is
    /// over for that one now: what its frame said of trying again or of the others is
    /// not so any longer. One that runs hears it from the engine.
    pub fn activity_is_gone(&mut self) {
        if self.is_over() && !matches!(self.stage, PageStage::Over(PageEnd::EndedBy(_))) {
            self.stage = PageStage::Over(PageEnd::Page(PluginPageEnd::ActivityEnded));
        }
    }
}

/// A page that opens when the user has come into its voice channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AheadPage {
    pub session: SessionKey,
    pub activity: ActivityRef,
    pub room: u64,
    /// The press that takes the user there.
    pub press: u32,
    /// Until when they are waited for, once the party said that they are there.
    pub until_ms: Option<i64>,
    /// They pressed a stream since: that was opened last, whenever the page comes.
    pub stream_since: bool,
}

/// The question whether a page is to be opened, and what it was asked about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskedPage {
    pub session: SessionKey,
    pub activity: ActivityRef,
    pub plugin: TrustedPlugin,
}

/// The page that is open, and what leads to one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageView {
    open: Option<OpenPage>,
    pub ahead: Option<AheadPage>,
    /// What the dialog that is open asks about.
    pub asked: Option<AskedPage>,
    /// The start whose page opens as soon as it runs: what the user pressed last,
    /// of all that leads to a page. Any other opens its line only.
    pub starts: Option<StartNumber>,
    /// The number of the last page.
    last: u64,
}

impl PageView {
    pub const fn open(&self) -> Option<&OpenPage> {
        self.open.as_ref()
    }

    /// The page with this number, if it is the one that is open.
    pub fn named(&mut self, number: PageNumber) -> Option<&mut OpenPage> {
        self.open.as_mut().filter(|page| page.number == number)
    }

    pub const fn open_mut(&mut self) -> Option<&mut OpenPage> {
        self.open.as_mut()
    }

    /// Whether the page of this activity is open. One that is over is not: the line
    /// of its activity opens it anew. The same number in another session of the
    /// party may be another activity.
    pub fn is_open(&self, session: SessionKey, activity: ActivityRef) -> bool {
        let open = self.open.as_ref().filter(|page| !page.is_over());
        open.is_some_and(|page| (page.of.session, page.of.activity) == (session, activity))
    }

    /// The page of `of` takes the place of the one that was open. `all_the_same`:
    /// the code the user wants although Parties ended while it had it.
    fn begin(&mut self, of: PageOf, all_the_same: Option<PageCodeName>) {
        self.last = self.last.wrapping_add(1);
        self.open = Some(OpenPage {
            number: PageNumber(self.last),
            of,
            in_front: true,
            opened_last: true,
            was_given_screen: false,
            all_the_same,
            stage: PageStage::Opening,
        });
    }

    fn bring_to_front(&mut self) {
        if let Some(page) = &mut self.open {
            page.in_front = true;
            page.opened_last = true;
        }
    }

    /// Gives the whole screen to the page with this number, if it is on the canvas.
    /// It is what was opened last then.
    pub(super) fn fill_screen(&mut self, number: PageNumber) {
        if let Some(page) = self.named(number).filter(|page| page.in_front) {
            page.was_given_screen = true;
            page.opened_last = true;
        }
    }

    pub(super) const fn leave_screen(&mut self) {
        if let Some(page) = &mut self.open {
            page.was_given_screen = false;
        }
    }

    /// The user pressed a stream: it was opened after the page, and after the one
    /// that is on its way, and is not under a page that has the whole screen.
    pub fn stream_opened(&mut self) {
        self.leave_screen();
        if let Some(page) = &mut self.open {
            page.opened_last = false;
        }
        if let Some(ahead) = &mut self.ahead {
            ahead.stream_since = true;
        }
    }

    /// The page goes into its line and runs on: the tiles are wanted in the middle
    /// of the room. One that is over has nothing to go on with and is closed.
    pub fn put_away(&mut self) {
        self.open.take_if(|page| page.is_over());
        if let Some(page) = &mut self.open {
            page.in_front = false;
        }
    }

    /// Closes the page that is open. The streams beside it stay where they are.
    pub fn close(&mut self) {
        self.open = None;
    }

    /// How far a page is. One that is not open any more says nothing, and
    /// neither does one that is over.
    pub fn stands(&mut self, number: PageNumber, stage: PageStage) {
        if let Some(page) = self.named(number).filter(|page| !page.is_over()) {
            page.stage = stage;
        }
    }

    /// The press that was to lead to a page did not take the user there.
    pub fn did_not_come(&mut self, press: u32) {
        self.ahead = self.ahead.filter(|ahead| ahead.press != press);
    }
}

impl ViewState {
    /// Opens the page of `of` on the canvas, beside the streams that are there.
    pub fn begin_page(&mut self, of: PageOf, all_the_same: Option<PageCodeName>) {
        self.show_the_room();
        self.activities.pages.begin(of, all_the_same);
    }

    /// The page that is open comes back onto the canvas.
    pub fn bring_page_to_front(&mut self) {
        self.show_the_room();
        self.activities.pages.bring_to_front();
    }

    /// What is drawn of what is open on the canvas: the window said whether that has
    /// room for a page beside pictures.
    pub fn on_canvas(&self) -> OnCanvas {
        let page = self.activities.pages.open().filter(|page| page.in_front);
        let page = page.map(|page| page.opened_last);
        OnCanvas::of(page, self.watched.has_canvas(), self.canvas_holds_both)
    }

    /// The user wants the tiles in the middle of the room: nobody is watched there
    /// any more, and a page goes into its line.
    pub fn show_tiles(&mut self) {
        let page = self.activities.pages.open();
        if let Some(page) = page.filter(|page| page.in_front) {
            self.pressed(Press::AgainstPage(page.of.session, page.of.activity));
        }
        self.watched.clear_canvas();
        self.activities.pages.put_away();
    }

    fn show_the_room(&mut self) {
        self.close_menus();
        self.party_settings = None;
        self.center = CenterView::Room;
        // The card lies over the tiles that go.
        self.share_diagnostics = None;
    }
}
