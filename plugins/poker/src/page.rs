//! What one sees of the table, and what one can press on it
//! (docs/design/specs/plugins.md, "Poker").
//!
//! The page remembers what the server part said last and nothing of the game
//! beside that. What is its own: what moves just now, how much somebody is
//! about to raise, what they pressed and is not answered yet, and whether the
//! session is open.
//!
//! | | |
//! |---|---|
//! | `place` | Which page there is for the room there is, and where everything lies |
//! | `motion` | What happened as one look of the table after the other |
//! | `moment` | The table as the page may say it is just now |
//! | `table`, `seats`, `cards`, `chips` | The scene |
//! | `bar`, `turn`, `raise`, `say` | The bar below it |
//! | `session` | Who won and lost what |
//! | `names`, `look` | What things are called, and their colours |

mod bar;
mod cards;
mod chips;
mod look;
mod moment;
mod motion;
pub mod names;
pub mod place;
mod raise;
mod say;
mod seats;
mod session;
mod table;
mod turn;

use parties_plugin::client::build::{
    Align, Justify, TextRole, button, column, row, share, stack, text,
};
use parties_plugin::client::{Client, ClientPart, Context, Event, EventOf, Node};
use parties_plugin::text::message;
use poker_rules::Action;

use crate::talk::{self, PokerTalk, Press, SessionState, State, Turn};
use bar::{Bar, Form};
use look::{Thing, heard, ivory_quiet, room};
use moment::Moment;
use motion::Film;
use names::{card_name, grouped, hand, next_second};
use place::Which;
use raise::Raising;
use session::Session;
use turn::TurnBar;

/// The server part answers sooner. When it does not, one can press again.
const ANSWERED_MS: u64 = 3_000;
/// Around everything, and between what lies beside each other.
const EDGE: f32 = 12.0;
/// The line over the upright table.
const HEAD: f32 = 36.0;
/// The panel of the session on the wide page.
const PANEL: f32 = 300.0;

/// What one can do on the page.
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// It goes to the server part as it is.
    Press(Press),
    /// So much is to be raised to, in this turn.
    RaiseTo(Turn, u64),
    OpenRaise(Turn),
    CloseRaise,
    OpenSession,
    CloseSession,
}

/// Something was pressed, and there is no answer yet.
#[derive(Clone, Copy)]
struct Pressed {
    press: Press,
    until_ms: u64,
}

#[derive(Default)]
pub struct Page {
    state: Option<State>,
    /// The session as it was before what happens on the table just now.
    told: Option<SessionState>,
    film: Film,
    raising: Option<Raising>,
    pressed: Option<Pressed>,
    is_session_open: bool,
    now_ms: u64,
}

impl ClientPart for Page {
    type Talk = PokerTalk;
    type Act = Act;

    fn open(_client: &mut Client<Self>) -> Self {
        Self::default()
    }

    fn update(&mut self, event: EventOf<Self>, client: &mut Client<Self>) {
        self.now_ms = client.now();
        self.film.goes_on(self.now_ms);
        match event {
            Event::Said(state) => self.hears(state, client.context().still),
            Event::Act(act) => self.does(act, client),
            Event::Context if client.context().still => self.film.rests(),
            Event::Context | Event::Woke | Event::Garbled(_) | Event::Members(_) => {}
        }
        if self.film.is_at_rest() {
            self.told = self.state.as_ref().map(|state| state.session.clone());
        }
        let pressed = self
            .pressed
            .filter(|pressed| pressed.until_ms > self.now_ms);
        self.pressed = pressed;
        if let Some(at) = self.next_change(client.context().me.id) {
            let ms = u32::try_from(at.saturating_sub(self.now_ms)).unwrap_or(u32::MAX);
            client.wake_after(ms);
        }
    }

    fn page(&self, context: &Context) -> Node<Act> {
        let size = (context.place.width, context.place.height);
        let all = stack()
            .key("page")
            .width(share(1.0))
            .height(share(1.0))
            .fill(room())
            .align(Align::End);
        let Some(state) = &self.state else {
            return all.into();
        };
        let moment = self.moment(state, context.me.id);
        let drawn = Drawn {
            page: self,
            moment,
            which: Which::of(size),
            size,
        };
        all.with_all(drawn.all()).with(drawn.heard()).into()
    }
}

impl Page {
    fn hears(&mut self, state: State, is_still: bool) {
        let turn = state.turn;
        if let Some(had) = self.state.take() {
            self.told = Some(had.session);
        }
        self.raising = self.raising.filter(|raising| raising.turn == turn);
        // Anything else may be the answer to what was no turn.
        self.pressed = self.pressed.filter(|pressed| {
            matches!(pressed.press.act, talk::Act::Play(_)) && pressed.press.seen == turn
        });
        self.film.shows(&state, self.now_ms, is_still);
        self.state = Some(state);
    }

    fn does(&mut self, act: Act, client: &mut Client<Self>) {
        let Some(turn) = self.state.as_ref().map(|state| state.turn) else {
            return;
        };
        match act {
            Act::Press(press) => {
                // What the client part cannot even keep did not happen.
                if self.pressed.is_none() && client.send(&press).is_ok() {
                    self.pressed = Some(Pressed {
                        press,
                        until_ms: self.now_ms + ANSWERED_MS,
                    });
                }
            }
            Act::RaiseTo(seen, to) if seen == turn => {
                let raising = self.raising.unwrap_or(Raising::new(turn));
                self.raising = Some(Raising {
                    to: Some(to),
                    ..raising
                });
            }
            Act::OpenRaise(seen) if seen == turn => {
                let raising = self.raising.unwrap_or(Raising::new(turn));
                self.raising = Some(Raising {
                    is_open: true,
                    ..raising
                });
            }
            Act::RaiseTo(..) | Act::OpenRaise(_) => {}
            Act::CloseRaise => {
                self.raising = self.raising.map(|raising| Raising {
                    is_open: false,
                    ..raising
                });
            }
            Act::OpenSession => self.is_session_open = true,
            Act::CloseSession => self.is_session_open = false,
        }
    }

    fn moment<'a>(&'a self, state: &'a State, me: parties_plugin::MemberId) -> Moment<'a> {
        Moment {
            state,
            look: self.film.look(),
            me,
            now_ms: self.now_ms,
        }
    }

    /// What the user did in this turn, which is not answered yet.
    fn done(&self) -> Option<Action> {
        match self.pressed?.press.act {
            talk::Act::Play(action) => Some(action),
            _ => None,
        }
    }

    /// When the page is another one though nothing happened.
    fn next_change(&self, me: parties_plugin::MemberId) -> Option<u64> {
        let state = self.state.as_ref()?;
        let moment = self.moment(state, me);
        let is_turn = moment.own_turn().is_some() && self.done().is_none();
        let said = (!is_turn).then(|| say::say(&moment, self.done()));
        let time = said.and_then(|say| say.time);
        let second = time.and_then(|time| next_second(&time, self.now_ms));
        let pressed = self.pressed.map(|pressed| pressed.until_ms);
        [second, pressed, self.film.next()]
            .into_iter()
            .flatten()
            .min()
    }
}

#[cfg(test)]
impl Page {
    pub fn told(&self) -> Option<&State> {
        self.state.as_ref()
    }

    /// What it was told last, when nothing is on its way.
    pub fn at_rest(&self) -> Option<&State> {
        self.state.as_ref().filter(|_| self.film.is_at_rest())
    }

    /// How long from now on what happened is shown yet.
    pub fn busy_ms(&self, now_ms: u64) -> u64 {
        self.film
            .ends_at()
            .map_or(0, |end| end.saturating_sub(now_ms))
    }
}

/// The page while it is made.
struct Drawn<'a> {
    page: &'a Page,
    moment: Moment<'a>,
    which: Which,
    size: (f32, f32),
}

impl Drawn<'_> {
    fn all(&self) -> Vec<Thing> {
        let state = self.moment.state;
        let press = |act| Press {
            seen: state.turn,
            stack: state.terms.stack,
            act,
        };
        // What one pressed is answered first.
        let press: Option<&dyn Fn(talk::Act) -> Press> =
            self.page.pressed.is_none().then_some(&press);
        let (is_beside, form) = match self.which {
            Which::Wide { is_beside } => (is_beside, Form::Lying),
            Which::Upright => (false, Form::Upright),
            Which::Small => (false, Form::Small),
            Which::Less => return vec![self.too_small()],
        };
        let is_over = self.page.is_session_open && !is_beside;
        let bar = self.bar(press);
        let (width, height) = (self.size.0 - 2.0 * EDGE, self.size.1 - 2.0 * EDGE);
        let sits_down = press
            .filter(|_| state.you.sit_down && !is_over)
            .map(|press| move |seat| press(talk::Act::SitDown(seat)));
        let sits_down = sits_down
            .as_ref()
            .map(|press| press as &dyn Fn(poker_rules::Seat) -> Press);
        let table = table::scene_of(self.moment, self.which, sits_down);
        let beside = if is_beside {
            session::WIDTH + EDGE
        } else {
            0.0
        };
        // While one raises, the table needs that room more.
        let has_head = form != Form::Lying && !bar.is_raising();
        let head = has_head.then(|| self.head());
        let play = column()
            .key("play")
            .width(share(1.0))
            .height(share(1.0))
            .gap(EDGE)
            .with_all(head)
            .with(table)
            .with(bar.drawn(form, width - beside));
        let session = |is_panel| Session {
            state,
            told: self.page.told.as_ref().unwrap_or(&state.session),
            me: self.moment.me,
            now_ms: self.moment.now_ms,
            is_panel,
            press,
        };
        let page = row()
            .key("page row")
            .width(share(1.0))
            .height(share(1.0))
            .padding(EDGE)
            .gap(EDGE)
            .with(play)
            .with_all(is_beside.then(|| session(false).drawn(session::WIDTH, height)));
        let mut all = vec![page.into()];
        if is_over {
            // As large as it is and no more: the bar below it stays free.
            let high = height - bar.height(form) - EDGE;
            let wide = if form == Form::Lying { PANEL } else { width };
            all.push(inset(session(true).drawn(wide, high)));
        } else if has_head || form == Form::Lying && !is_beside {
            all.push(inset(opens_session()));
        }
        all
    }

    fn bar<'b>(&'b self, press: Option<&'b dyn Fn(talk::Act) -> Press>) -> Bar<'b> {
        let moment = &self.moment;
        if let (Some(choices), Some(press), Some(hand)) = (moment.own_turn(), press, moment.hand())
        {
            let turn = moment.state.turn;
            return Bar::Turn(TurnBar {
                choices,
                small_blind: hand.seen.table.small_blind,
                time: hand.time,
                raising: self.page.raising.unwrap_or(Raising::new(turn)),
                press,
            });
        }
        Bar::Say {
            say: say::say(moment, self.page.done()),
            stack: moment.state.terms.stack,
            press,
        }
    }

    /// The blinds over the upright table. "Session" lies beside them, later on
    /// the page than what one does in a turn, for Tab goes by that.
    fn head(&self) -> Thing {
        let blinds = self.moment.state.terms.blinds;
        let words = message("blinds")
            .text("small", grouped(blinds.small))
            .text("big", grouped(blinds.big));
        row()
            .key("head")
            .height(HEAD)
            .align(Align::Center)
            .with(
                text(words)
                    .role(TextRole::Label)
                    .ink(ivory_quiet())
                    .lines(1),
            )
            .into()
    }

    /// No table fits. Whose turn it is goes before that.
    fn too_small(&self) -> Thing {
        let moment = &self.moment;
        let turn = moment.own_turn().and(moment.hand());
        let line = |words: &str, role| {
            text::<Act>(message(words))
                .role(role)
                .text_align(parties_plugin::client::build::TextAlign::Center)
        };
        column()
            .key("too small")
            .width(share(1.0))
            .height(share(1.0))
            .padding(EDGE)
            .gap(8.0)
            .align(Align::Center)
            .justify(Justify::Center)
            .with_all(turn.map(|hand| table::your_turn(&hand.time)))
            .with(line("more-room", TextRole::Heading).ink(look::ivory()))
            .with(line("more-room-hint", TextRole::Body).ink(ivory_quiet()))
            .into()
    }

    /// What is read out when it changes: that it is one's turn, the cards that
    /// come on the table, and who wins with what.
    fn heard(&self) -> Thing {
        let moment = &self.moment;
        let turn = moment.own_turn().map(|choices| {
            message("heard-turn")
                .number("count", choices.call)
                .text("chips", grouped(choices.call))
                .into()
        });
        let board = moment.table().map_or(&[][..], |table| &table.board);
        let cards = (0..5).map(|at| {
            let card = board.get(at).filter(|_| at < moment.look.board);
            heard(&format!("card {at}"), card.copied().map(card_name))
        });
        let has_won = !moment.won().is_empty();
        let who = has_won.then(|| say::who_wins(moment).into());
        let with = say::winning_hand(moment).map(|called| hand(called).into());
        column()
            .key("heard")
            .width(0.0)
            .height(0.0)
            .with(heard("turn", turn))
            .with_all(cards)
            .with(heard("winner", who))
            .with(heard("hand", with))
            .into()
    }
}

/// What lies over the page, at its upper right corner.
fn inset(over: Thing) -> Thing {
    column().padding(EDGE).with(over).into()
}

fn opens_session() -> Thing {
    button(message("session"), Act::OpenSession)
        .key("open session")
        .quiet()
        .height(HEAD)
        .into()
}
