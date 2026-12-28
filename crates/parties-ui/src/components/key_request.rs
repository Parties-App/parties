//! The foot of the left panel: the voice block, and above it, while the party
//! in view lacks a hardware key of the user, the card that asks for one touch
//! of it (`docs/design/specs/hardware-key-touch.md`).
//!
//! Whether the card stands is the state's to say. Here is what it looks like
//! and how it comes and goes: the list above gives it its room, and neither
//! the card nor the voice block ever does.

use std::sync::Mutex;

use lurq::{
    app::{component::Component, ctx::Ctx},
    components::{Column, Row, Stack},
    layout::{Alignment, layout_kind::Justify},
    node::Element,
};

use super::{
    control::{Named, Role, Said},
    icon::{Icon, icon},
    key_button::{KeyButton, KeyButtonProps, Place},
    surface::{FILL, surfaced},
    tokens,
    voice_block::VoiceBlock,
};
use crate::{
    commands::Command,
    model::{KeyRequest, KeyRequestLine, KeyTouch, TouchPhase},
    msg,
    theme::{
        Animated, Enter, Exit, TextRole, Tokens,
        motion::KeyRequestLines,
        typography::{excerpt, fixed, text},
    },
    view_model::{ShellModel, watched::lock},
};

const PADDING: f32 = 10.0;
/// Height of the title, and of the two lines with the space between them.
const TITLE: f32 = 18.0;
const LINE: f32 = 16.0;
const LINE_GAP: f32 = 2.0;
const BUTTON: f32 = 34.0;

/// How the card came to stand where it does.
#[derive(Default)]
struct Standing {
    /// The panel was drawn before: what was there with its first picture came
    /// in with the view and not by itself.
    drawn: bool,
    stands: bool,
    /// The card as it came in, as long as it is as high as it was then. The
    /// movement keeps its last pose, and with it that height: a card that
    /// got another one lets go of it.
    came_in: Option<KeyRequestLines>,
}

impl Standing {
    /// The card is `now` as high as that, or is not there. Returns how it
    /// comes in, where it does.
    fn follow(&mut self, now: Option<KeyRequestLines>) -> Option<KeyRequestLines> {
        let came_in = if self.stands { self.came_in } else { now };
        self.came_in = came_in.filter(|_| self.drawn && came_in == now);
        self.stands = now.is_some();
        self.drawn = true;
        self.came_in
    }
}

pub(crate) struct PanelFoot {
    standing: Mutex<Standing>,
}

impl Component for PanelFoot {
    type Props = ShellModel;

    fn create(_ctx: &mut Ctx) -> Self {
        Self {
            standing: Mutex::default(),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let model = ctx.props::<ShellModel>().clone();
        let request = model.key_request();
        let lines = request.as_ref().map(lines);
        let comes_in = lock(&self.standing).follow(lines);
        // It is there without the card too. The toolkit finds where the
        // keyboard was by the way to it: with nothing in the place of a card
        // that went, the next Tab goes to the voice block, and not to
        // wherever in it the same way leads.
        let mut place = Column::new().width(FILL).keeps_leaving();
        if let (Some(request), Some(lines)) = (&request, lines) {
            place = place.child(slot(&tokens, &model, request, lines, comes_in));
        }
        Column::new()
            .width(FILL)
            .child(place)
            .child(ctx.mount_keyed::<VoiceBlock>("voice-block", model))
    }
}

fn lines(request: &KeyRequest) -> KeyRequestLines {
    if request.line().is_some() {
        KeyRequestLines::Two
    } else {
        KeyRequestLines::One
    }
}

/// The place of the card with the gap under it, which comes and goes with it.
fn slot(
    tokens: &Tokens,
    model: &ShellModel,
    request: &KeyRequest,
    lines: KeyRequestLines,
    comes_in: Option<KeyRequestLines>,
) -> Column {
    let slot = Column::new()
        .key("key-request-slot")
        .width(FILL)
        .height(lines.slot_height())
        .flex_shrink(0.0)
        .clip()
        .leaving(tokens.motion, Exit::KeyRequest(lines));
    let card = card(tokens, model, request, lines);
    match comes_in {
        Some(lines) => slot
            .entering(tokens.motion, Enter::KeyRequest(lines))
            .child(card.entering(tokens.motion, Enter::KeyRequestCard)),
        None => slot.child(card),
    }
}

fn card(
    tokens: &Tokens,
    model: &ShellModel,
    request: &KeyRequest,
    lines: KeyRequestLines,
) -> Column {
    surfaced!(
        Column::new()
            .id("key-request")
            .width(FILL)
            .height(lines.height())
            .flex_shrink(0.0)
            .padding(PADDING)
            .spacing(PADDING),
        tokens.block
    )
    .role(Role::Group)
    .called(&request.whole())
    .child(words(tokens, request, lines))
    .child(buttons(model, request.key, request.touch))
}

/// The mark, the title and the line under it. All of it, whatever is cut
/// off, is in the tooltip.
fn words(tokens: &Tokens, request: &KeyRequest, lines: KeyRequestLines) -> Element {
    let failed = request.touch.failed && !request.touch.is_under_way();
    let mark = if failed {
        icon(Icon::Info, 16.0, tokens.text_secondary)
    } else {
        icon(Icon::Key, 16.0, tokens.accent)
    };
    let mut said = Column::new().flex(1.0).spacing(LINE_GAP).child(
        excerpt(TextRole::Label, tokens.text, &request.title())
            .id("key-request-title")
            .height(TITLE)
            .describe("a11y_live", "polite"),
    );
    if let Some(line) = request.line() {
        said = said.child(second_line(tokens, &line, failed));
    }
    let height = match lines {
        KeyRequestLines::One => TITLE,
        KeyRequestLines::Two => TITLE + LINE_GAP + LINE,
    };
    Stack::new()
        .width(FILL)
        .height(height)
        .child(
            Row::new()
                .width(FILL)
                .spacing(8.0)
                .align_items(Alignment::Start)
                .child(
                    Row::new()
                        .size(16.0, TITLE)
                        .align_items(Alignment::Center)
                        .justify(Justify::Center)
                        .child(mark),
                )
                .child(said),
        )
        .named(&request.whole())
}

/// The second line. `failed` for the advice after a try that came to
/// nothing, while nothing is asked for again.
fn second_line(tokens: &Tokens, line: &KeyRequestLine, failed: bool) -> Element {
    const ID: &str = "key-request-line";
    let color = if failed {
        tokens.text_secondary
    } else {
        tokens.text_muted
    };
    let name = |name: &str| excerpt(TextRole::Caption, color, name);
    match line {
        KeyRequestLine::Parties(parties) => text(TextRole::Caption, color, parties)
            .id(ID)
            .height(LINE)
            .into(),
        KeyRequestLine::Advice(words) => name(words).id(ID).height(LINE).into(),
        KeyRequestLine::Key { name: key, more } => {
            let row = Row::new().id(ID).width(FILL).height(LINE).child(name(key));
            match more {
                // The space before it is no part of a text.
                Some(more) => row.child(Row::new().width(MORE_GAP)).child(fixed(
                    TextRole::Caption,
                    color,
                    more,
                )),
                None => row,
            }
            .into()
        }
    }
}

/// A space of the line between the name of the key and what follows it.
const MORE_GAP: f32 = 4.0;

fn buttons(model: &ShellModel, key: u32, touch: KeyTouch) -> Row {
    let button = |id: &'static str, word, command, recommended, at_once| {
        Element::component_keyed::<KeyButton>(
            id,
            KeyButtonProps {
                model: model.clone(),
                id: id.to_owned(),
                place: Place::Card(BUTTON),
                recommended,
                word,
                command,
                at_once,
            },
        )
    };
    let (word, dismiss, link) = match touch.phase {
        TouchPhase::Ready => (
            msg::key_touch_later(),
            Some(Command::PutOffKeyLink),
            Some(Command::LinkKey(key)),
        ),
        TouchPhase::Waits => (msg::key_touch_later(), None, None),
        TouchPhase::Asked(_) => (msg::common_cancel(), Some(Command::KeyDialogCancel), None),
        TouchPhase::Answered(_) => (msg::common_cancel(), None, None),
    };
    // "Cancel" comes with a press of the other button.
    let is_cancel = touch.is_under_way();
    Row::new()
        .width(FILL)
        .spacing(6.0)
        .child(button(
            "key-request-dismiss",
            word,
            dismiss,
            false,
            is_cancel,
        ))
        .child(button(
            "key-request-link",
            touch.link_label(),
            link,
            true,
            true,
        ))
}

#[cfg(test)]
mod tests {
    use super::{KeyRequestLines::*, *};

    #[test]
    fn a_card_that_was_there_with_the_view_does_not_come_in() {
        let mut standing = Standing::default();
        assert_eq!(standing.follow(Some(One)), None);
        assert_eq!(standing.follow(Some(One)), None);
        assert_eq!(standing.follow(None), None);
        // The next one does, and stays the one that did.
        assert_eq!(standing.follow(Some(One)), Some(One));
        assert_eq!(standing.follow(Some(One)), Some(One));
    }

    #[test]
    fn a_card_that_gets_another_height_lets_go_of_the_one_it_came_with() {
        let mut standing = Standing::default();
        standing.follow(None);
        assert_eq!(standing.follow(Some(One)), Some(One));
        assert_eq!(standing.follow(Some(Two)), None);
        assert_eq!(
            standing.follow(Some(One)),
            None,
            "it does not come in again"
        );
        standing.follow(None);
        assert_eq!(standing.follow(Some(Two)), Some(Two));
    }
}
