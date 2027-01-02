//! "This session": who won and lost what, for how much one plays, who watches.
//! It lies beside the table, or over it as a panel.

use parties_plugin::MemberId;
use parties_plugin::client::build::{
    Align, Axis, Color, Justify, TextRole, ThemeColor, avatar, button, column, countdown, divider,
    row, scroll, share, text,
};
use parties_plugin::text::{MomentPart, message};

use super::Act;
use super::look::{Thing, ivory, ivory_quiet, lost, panel, plate, plate_line, who, won};
use super::names::{grouped, signed, time_left};
use crate::talk::{self, Balance, Growth, Press, State, Terms, Watchers};

/// How wide it is beside the table.
pub const WIDTH: f32 = 224.0;
/// So many pictures of watchers are beside each other.
const WATCHERS_IN_A_ROW: usize = 6;

pub struct Session<'a> {
    /// With what was won and lost as far as the table says it already.
    pub state: &'a State,
    pub me: MemberId,
    pub now_ms: u64,
    /// It lies over the table and can be closed.
    pub is_panel: bool,
    /// None while the server part has not answered.
    pub press: Option<&'a dyn Fn(talk::Act) -> Press>,
}

impl Session<'_> {
    pub fn drawn(&self, width: f32, height: f32) -> Thing {
        let own = self.state.seats.iter().find(|own| own.member == self.me);
        let leaves = self
            .press
            .filter(|_| own.is_some_and(|own| !own.leaves))
            .map(|press| {
                button(
                    message("leave-the-table"),
                    Act::Press(press(talk::Act::Leave)),
                )
                .key("session leave")
                .width(share(1.0))
                .height(36.0)
            });
        let session = &self.state.session;
        let people = session.people.iter().map(|balance| self.person(balance));
        // Who opened the page while the cards decide.
        let waits = session.people.is_empty() && !self.state.seats.is_empty();
        let waits = waits.then(|| quiet(message("session-when-over")));
        let all = scroll(Axis::Vertical)
            .key("session all")
            .width(share(1.0))
            .height(share(1.0))
            .gap(10.0)
            // The bar of the scroll lies over what is in it.
            .paddings(0.0, 8.0, 0.0, 0.0)
            .with_all(people)
            .with_all(waits)
            .with(quiet(
                message("session-hint").text("chips", grouped(self.state.terms.stack)),
            ))
            .with(divider().width(share(1.0)))
            .with_all(blinds(&self.state.terms, self.now_ms))
            .with_all(watchers(&self.state.watchers));
        column()
            .key("session")
            .width(width)
            .height(height)
            .padding(14.0)
            .gap(12.0)
            .fill(if self.is_panel { panel() } else { plate() })
            .border(plate_line())
            .radius(12.0)
            .with(self.head())
            .with(all)
            .with_all(leaves)
            .into()
    }

    fn head(&self) -> Thing {
        let since = message("session-since")
            .moment("since", self.state.session.since_ms, MomentPart::Time)
            .number("hands", self.state.session.hands);
        let words = column()
            .width(share(1.0))
            .gap(2.0)
            .with(
                text(message("this-session"))
                    .role(TextRole::Title)
                    .ink(ivory())
                    .lines(1),
            )
            .with(
                text(since)
                    .role(TextRole::Caption)
                    .ink(ivory_quiet())
                    .lines(1),
            );
        let closes = self.is_panel.then(|| {
            button(message("close"), Act::CloseSession)
                .key("close session")
                .icon("close")
                .bare()
                .width(36.0)
                .height(36.0)
        });
        row()
            .width(share(1.0))
            .gap(8.0)
            .with(words)
            .with_all(closes)
            .into()
    }

    fn person(&self, balance: &Balance) -> Thing {
        let sits = self.state.seats.iter();
        let is_here = sits.clone().any(|one| one.member == balance.member);
        let ink: Color = if is_here {
            ivory()
        } else {
            ThemeColor::QuietInk.into()
        };
        let chips = signed(balance.chips);
        let name = message("session-person")
            .member("who", balance.member)
            .text("chips", chips.clone())
            .number("buys", balance.buy_ins);
        let times = (balance.buy_ins > 1).then(|| {
            text::<Act>(message("bought-in").number("buys", balance.buy_ins))
                .role(TextRole::Detail)
                .ink(ivory_quiet())
                .lines(1)
        });
        let words = column()
            .width(share(1.0))
            .with(
                text(who(balance.member))
                    .role(TextRole::Label)
                    .ink(ink)
                    .lines(1),
            )
            .with_all(times);
        let color = match balance.chips {
            0 => ivory_quiet(),
            1.. => won(),
            _ => lost(),
        };
        row()
            .key(format!("person {}", balance.member))
            .name(name)
            .width(share(1.0))
            .gap(8.0)
            .align(Align::Center)
            .with(avatar(balance.member).width(24.0).height(24.0))
            .with(words)
            .with(text(chips).role(TextRole::Number).ink(color).lines(1))
            .into()
    }
}

fn quiet(words: parties_plugin::text::Message) -> Thing {
    text(words)
        .role(TextRole::Caption)
        .ink(ivory_quiet())
        .width(share(1.0))
        .into()
}

/// What they are, and when they grow.
fn blinds(terms: &Terms, now_ms: u64) -> Vec<Thing> {
    let blinds = message("blinds")
        .text("small", grouped(terms.blinds.small))
        .text("big", grouped(terms.blinds.big));
    let blinds = text(blinds).role(TextRole::Label).ink(ivory());
    let mut all = vec![blinds.width(share(1.0)).into()];
    all.extend(terms.growth.as_ref().map(|growth| grows(growth, now_ms)));
    all
}

/// The time is a clock, and a text where it stands still.
fn grows(growth: &Growth, now_ms: u64) -> Thing {
    let words = |id: &str| {
        message(id)
            .text("small", grouped(growth.to.small))
            .text("big", grouped(growth.to.big))
    };
    if growth.time.paused_at_ms.is_some() {
        let time = time_left(&growth.time, now_ms);
        return quiet(words("blinds-wait").text("time", time));
    }
    row()
        .width(share(1.0))
        .gap(8.0)
        .justify(Justify::Between)
        .align(Align::End)
        .with(quiet(words("blinds-next")))
        .with(
            countdown(growth.time.end_ms)
                .role(TextRole::Caption)
                .ink(ivory_quiet()),
        )
        .into()
}

/// The first of them with their pictures, and how many there are.
fn watchers(watchers: &Watchers) -> Vec<Thing> {
    if watchers.count == 0 {
        return Vec::new();
    }
    let count = text(message("watchers").number("people", watchers.count))
        .role(TextRole::Label)
        .ink(ivory());
    let rows = watchers.members.chunks(WATCHERS_IN_A_ROW).map(|members| {
        let pictures = members
            .iter()
            .map(|member| avatar(*member).width(24.0).height(24.0));
        row().gap(6.0).padding(2.0).with_all(pictures).into()
    });
    let mut all: Vec<Thing> = vec![count.into()];
    all.extend(rows);
    all
}
