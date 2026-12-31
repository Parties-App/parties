//! The page of a plugin (`docs/architecture/21-plugins.md` section 5.2),
//! drawn with the things of the client: a [`Page`] in, and what a person did
//! on it out.
//!
//! Whoever opens a page has a [`PageBoard`]. It gives the board the page, what
//! differs from the one before, the files of its pictures, the people it shows
//! and what makes texts of its messages, from any thread but the window's:
//! texts and the measures of pictures are made there. [`PluginPageView`] shows
//! the board in the place it is given, and knows no session.
//!
//! # How a new page changes only what differs
//!
//! Every node is a component of its own ([`node`]), known by its key, that
//! hears of nothing but itself. A new page wakes those the
//! [`Difference`](parties_plugin_api::page::Difference) names, and what holds
//! one that came, went or moved. The toolkit carries the rest over as it is:
//! what is under the pointer, has the focus, is scrolled or is being pressed
//! stays so, for as long as it is in the same parent.
//!
//! # What is not drawn yet
//!
//! Scenes, fields, sliders, switches and the ring of a progress. Each leaves
//! its place empty: [`node::absent`].

mod board;
mod focus;
mod holders;
mod look;
mod moving;
mod node;
mod pictures;
mod place;
mod shown;
mod symbols;
mod used;
mod words;

use std::sync::Arc;

use lurq::{
    app::{component::Component, ctx::Ctx},
    components::Stack,
    core::ElementRef,
    layout::StackAlignment,
    node::Element,
};
use parties_plugin_api::page::Action;

pub use self::board::{PageBoard, PagePerson};
pub use self::moving::PartyTime;
pub use self::symbols::{SYMBOLS, symbol};
pub use self::words::PageTexts;
use self::{
    focus::Heir,
    moving::Heart,
    node::{NodeProps, NodeView, id_of},
};
use super::surface::FILL;

/// Hears what a person did on a page. For a link that is
/// [`Action::Pressed`] as well: nothing is opened here, and
/// `PluginPage::act` of `parties-core` answers with the link whoever shows the
/// page then asks about.
pub type PageActs = Arc<dyn Fn(Action) + Send + Sync>;

/// What a page is shown with for as long as it is open.
pub struct PageGiven {
    /// The time of the party, which clocks and bars go by.
    pub time: PartyTime,
    /// What makes texts of the messages of the page.
    pub texts: Arc<dyn PageTexts>,
    /// A finger presses here and no pointer: what can be pressed is larger.
    pub touch: bool,
    /// Hears what a person does.
    pub acts: PageActs,
}

/// Shows the page of a [`PageBoard`] in the whole place it lies in, and
/// nothing outside of it.
pub struct PluginPageView {
    place: ElementRef,
    board: PageBoard,
}

impl Component for PluginPageView {
    type Props = PageBoard;

    fn create(ctx: &mut Ctx) -> Self {
        let board = ctx.props::<PageBoard>().clone();
        board.board().focus.forget();
        Self {
            place: ElementRef::new(),
            board,
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let board = ctx.props::<PageBoard>().clone();
        let focus = &board.board().focus;
        focus.page.get();
        if focus.goes_to(&Heir::Page) {
            ctx.focus(&self.place);
            focus.forget();
        }
        let root = board.root().map(|(key, stand)| {
            let props = NodeProps {
                board: board.clone(),
                key: Arc::clone(&key),
                stand,
            };
            let id = id_of(&key);
            Element::component_keyed::<NodeView>(key, props).id(id)
        });
        // What a page draws ends here: its shadows, its rings, and what is
        // larger than the place it has.
        Stack::new()
            .class("plugin-page")
            .width(FILL)
            .height(FILL)
            // Tab does not stop at it: it has the focus while nothing else
            // that had it is left.
            .ref_element(self.place.clone())
            .focusable(true)
            .clip()
            .stack_align(StackAlignment::TopStart)
            .with_children(root)
            .child(Element::component_keyed::<Heart>("heart", board))
    }

    fn on_unmounted(&self) {
        self.board.board().focus.forget();
    }
}
