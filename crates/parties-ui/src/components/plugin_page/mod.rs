//! The page of a plugin (`docs/architecture/21-plugins.md` section 5.2),
//! drawn with the things of the client: a [`Page`] in, and what a person did
//! on it out.
//!
//! Whoever opens a page has a [`PageBoard`]. It gives the board the page, the
//! files of its pictures, the people it shows and what makes texts of its
//! messages, from any thread but the window's: texts and the measures of
//! pictures are made there. [`PluginPageView`] shows the board in the place it
//! is given, and knows no session.
//!
//! # How a new page changes only what differs
//!
//! Every node is a component of its own ([`node`]), known by its key, that
//! hears of nothing but itself. A new page wakes those the
//! [`Difference`](parties_plugin_api::page::Difference) to the one that is drawn
//! names, and what holds one that came, went or moved. The toolkit carries the
//! rest over as it is: what is under the pointer, has the focus, is scrolled or
//! is being pressed stays so, for as long as it is in the same parent.
//!
//! # When it is drawn
//!
//! A page changes as often as it likes and may be made to hurt. So all pages
//! together have a third of the time of the window's thread ([`turns`]), and
//! each has its turn: the board keeps the newest page, and draws it then. Of
//! two thousand nodes that changed each is not drawn by itself but all as one
//! ([`shown`]), and pictures of members that come are drawn some after the
//! others ([`faces`]).
//!
//! # What a person puts in
//!
//! What is in a field, where a slider stands and whether a switch is on is kept
//! beside the page ([`controls`]): the person and the page both have a say in it.
//!
//! # What lies in a scene
//!
//! The same components, scaled as a whole ([`scene`]), each in two boxes that turn
//! and move it ([`thing`]). Who moves, from where and whether at all is known for
//! the whole page ([`flights`]), and the toolkit does it, without a render.

mod bar;
mod board;
mod content;
mod controls;
mod cuts;
#[cfg(test)]
pub(crate) mod dice;
mod faces;
mod field_view;
mod flights;
mod focus;
mod heart;
mod hint;
mod holders;
mod letters;
mod look;
mod moving;
mod node;
mod on_screen;
mod pictures;
mod place;
mod pose;
mod progress;
mod scene;
mod shown;
mod slider_view;
mod switch_view;
mod symbols;
mod tab_order;
mod thing;
mod turns;
mod used;
mod weight;
mod words;

use std::sync::Arc;

use lurq::{
    app::{component::Component, ctx::Ctx},
    components::Stack,
    layout::StackAlignment,
    node::Element,
};
use parties_plugin_api::page::Action;

pub use self::board::{PageBoard, PagePerson};
pub use self::moving::PartyTime;
pub use self::symbols::{SYMBOLS, symbol};
pub use self::turns::PageTurns;
pub use self::words::PageTexts;
use self::{
    cuts::Cuts,
    focus::Heir,
    heart::Heart,
    node::{NodeProps, NodeView, id_of},
    scene::Within,
};
use super::{surface::FILL, tokens};

/// Hears what a person did on a page, and answers whether it was taken. It is not
/// when the page is not live, or when too much waits for its plugin already. For
/// a link that is [`Action::Pressed`] as well: nothing is opened here, and
/// `PluginPage::act` of `parties-core` answers with the link whoever shows the
/// page then asks about.
pub type PageActs = Arc<dyn Fn(Action) -> bool + Send + Sync>;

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
pub struct PluginPageView;

impl Component for PluginPageView {
    type Props = PageBoard;

    fn create(_ctx: &mut Ctx) -> Self {
        Self
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        // All that is drawn of a board is of that alone: of another one nothing
        // is taken over.
        let board = ctx.props::<PageBoard>().clone();
        Element::component_keyed::<BoardView>(board.board().number.to_string(), board)
    }
}

struct BoardView(PageBoard);

impl Component for BoardView {
    type Props = PageBoard;

    fn create(ctx: &mut Ctx) -> Self {
        let board = ctx.props::<PageBoard>().clone();
        board.board().begins();
        Self(board)
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let board = &self.0;
        let (focus, place) = (&board.board().focus, &board.board().place);
        focus.page.get();
        if focus.goes_to(&Heir::Page) {
            ctx.focus(place);
            focus.forget();
        }
        let is_still = tokens(ctx).motion.is_reduced();
        if board.board().flights.stills(is_still) {
            board.board().asks_for_turn();
        }
        let root = board.root().map(|(key, stand)| {
            let props = NodeProps {
                board: board.clone(),
                key: Arc::clone(&key),
                stand,
                within: Within::Page(Cuts::of_page(place)),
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
            .ref_element(place.clone())
            .focusable(true)
            .clip()
            .stack_align(StackAlignment::TopStart)
            .with_children(root)
            .child(Element::component_keyed::<Heart>("heart", board.clone()))
    }

    fn after_layout(&self) {
        self.0.keyboard_arrives();
    }

    fn on_unmounted(&self) {
        self.0.board().focus.forget();
    }
}
