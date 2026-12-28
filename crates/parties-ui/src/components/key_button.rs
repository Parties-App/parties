//! A button that asks for a key or ends that, in the card of the left panel
//! and in the row of the key.
//!
//! It becomes another button where it was pressed: "Link key" is "Cancel" then,
//! and "Cancel" is "Later". The second half of a double click, or a second
//! Enter, would do the opposite of the first. So a button whose word changed
//! takes no press for a moment ([`WORD_RESTS`]), and a key that is held down
//! presses it once ([`ShellModel::command_once`]).

use std::sync::{Arc, Mutex};

use lurq::{
    app::{
        component::Component,
        ctx::{Ctx, Timeout},
    },
    components::Button,
    core::Signal,
    layout::Alignment,
    node::Element,
};

use super::{
    control::{Waits, control, filled},
    surface::surfaced,
    tokens,
    unavailable::UNAVAILABLE,
};
use crate::{
    commands::Command,
    theme::{
        Animated, TextRole, Tokens,
        motion::WORD_RESTS,
        tokens::RADIUS_CONTROL,
        typography::{fixed, text},
    },
    view_model::{ShellModel, watched::lock},
};

const PADDING: f32 = 12.0;

/// Where the button stands, which gives it its size.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Place {
    /// In a row, as wide as its word.
    Row(f32),
    /// One of the two of the card, which share its width.
    Card(f32),
}

/// What a [`KeyButton`] is right now.
#[derive(Clone, PartialEq)]
pub(crate) struct KeyButtonProps {
    pub(crate) model: ShellModel,
    pub(crate) id: String,
    pub(crate) place: Place,
    /// It is what the card is for, and has the accent.
    pub(crate) recommended: bool,
    pub(crate) word: &'static str,
    /// What a press does; without it the button is off, and keeps the
    /// keyboard.
    pub(crate) command: Option<Command>,
    /// Another button was pressed for this one to get its word: it takes a
    /// press at once.
    pub(crate) at_once: bool,
}

/// What the button said last, and whether it rests since.
#[derive(Default)]
struct Said {
    word: Option<&'static str>,
    rests: bool,
}

pub(crate) struct KeyButton {
    said: Arc<Mutex<Said>>,
    /// Counts the rests that are over: a render follows it.
    over: Signal<u32>,
    rest: Timeout,
}

impl KeyButton {
    /// Whether the button takes no press, now that it says `word`.
    fn rests(&self, word: &'static str, at_once: bool) -> bool {
        let mut said = lock(&self.said);
        let before = said.word.replace(word);
        if before.is_some_and(|before| before != word) {
            said.rests = !at_once;
            if at_once {
                self.rest.cancel();
            } else {
                self.rest.restart();
            }
        }
        said.rests
    }
}

impl Component for KeyButton {
    type Props = KeyButtonProps;

    fn create(ctx: &mut Ctx) -> Self {
        let said = Arc::<Mutex<Said>>::default();
        let over = ctx.signal(0_u32);
        let rest = ctx.create_timeout(WORD_RESTS, {
            let (said, over) = (Arc::clone(&said), over.clone());
            move || {
                lock(&said).rests = false;
                over.set(over.get_untracked().wrapping_add(1));
            }
        });
        Self { said, over, rest }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let props = ctx.props::<KeyButtonProps>().clone();
        self.over.get();
        let rests = self.rests(props.word, props.at_once);
        let button = look(&tokens, &props).id(props.id);
        match props.command.filter(|_| !rests) {
            Some(command) => button.on_click(props.model.command_once(command)),
            None => button.opacity(UNAVAILABLE).waits(),
        }
    }
}

fn look(tokens: &Tokens, props: &KeyButtonProps) -> Button {
    let sized = |button: Button| {
        let button = button
            .padding_horizontal(PADDING)
            .align_items(Alignment::Center)
            .justify(lurq::layout::layout_kind::Justify::Center);
        match props.place {
            Place::Row(height) => button.height(height),
            Place::Card(height) => button.height(height).flex(1.0),
        }
    };
    if props.recommended {
        sized(filled(tokens)).rounded(RADIUS_CONTROL).child(text(
            TextRole::LabelStrong,
            tokens.on_accent,
            props.word,
        ))
    } else {
        let button = sized(control(tokens)).hover_tint(tokens.control_hover.fill);
        surfaced!(button, tokens.control).child(match props.place {
            Place::Row(_) => fixed(TextRole::Label, tokens.text, props.word),
            Place::Card(_) => text(TextRole::Label, tokens.text, props.word),
        })
    }
}
