//! How the microphone opens: the two cards of the Voice and audio page, and
//! the notice under them.
//!
//! Push to talk that never opens the microphone ([`Hotkeys::never_talks`])
//! says so in the notice. Without a key it leads to the choice of one. Where
//! nobody reads the keys ([`Hotkeys::unread`]) there is none to choose: push to
//! talk is drawn and cannot be taken, and the notice offers the other mode.
//! It does so too where a key is heard only while the window is in front, with
//! a key and without: in a game that key would leave the user unheard.
//! The client never changes the mode by itself: a microphone that begins to
//! open by voice without a word is worse than one that stays closed.
//!
//! [`Hotkeys::never_talks`]: crate::model::Hotkeys::never_talks
//! [`Hotkeys::unread`]: crate::model::Hotkeys::unread

use lurq::{
    app::{component::Component, ctx::Ctx, events::MouseEvent},
    components::{Button, Column, Row, Spacer},
    core::{ElementRef, Memo},
    node::Element,
};

use super::{
    control::{Grouped, Off, Said, control, still},
    settings_notice::{notice, notice_button},
    settings_voice::{LABEL_GAP, field_label, radio_mark},
    surface::{FILL, surfaced},
    tokens,
    unavailable::UNAVAILABLE,
};
use crate::{
    commands::Command,
    model::{HotkeyAction, InputMode, SettingsPage, Unread},
    msg,
    theme::{
        Surface, TextRole, Tokens,
        tokens::RADIUS_CONTROL,
        typography::{paragraph, text},
    },
    view_model::ShellModel,
};

/// Height of an input mode card.
const MODE_CARD: f32 = 70.0;
/// Space between the input modes and the notice under them.
const NOTICE_GAP: f32 = 8.0;

/// "Input mode": its label, the two cards and the notice.
pub(super) struct InputModes {
    /// The mode in use. A value of its own, because the settings it comes
    /// from hold the level of the microphone too.
    chosen: Memo<InputMode>,
    /// The card of voice activity, which has the keyboard once the button
    /// that chose it is gone.
    voice_activity: ElementRef,
}

impl Component for InputModes {
    type Props = ShellModel;

    fn create(ctx: &mut Ctx) -> Self {
        let model = ctx.props::<ShellModel>().clone();
        Self {
            chosen: ctx.memo(move || model.voice().input_mode),
            voice_activity: ElementRef::new(),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let model = ctx.props::<ShellModel>().clone();
        let (chosen, hotkeys) = (self.chosen.get(), model.hotkeys());

        let mut cards = Row::new().width(FILL).spacing(8.0).arrows();
        for mode in InputMode::ALL {
            let card = |unread| mode_card(&tokens, &model, mode, mode == chosen, unread);
            cards = cards.child(match mode {
                InputMode::VoiceActivity => card(None).ref_element(self.voice_activity.clone()),
                InputMode::PushToTalk => card(hotkeys.unread()),
            });
        }
        let mut column = Column::new()
            .width(FILL)
            .child(field_label(&tokens, msg::voice_input_mode()))
            .child(Spacer::new().height(LABEL_GAP))
            .child(cards);
        if let Some(said) = hotkeys.talk_notice(chosen) {
            let way_out = if hotkeys.wants_a_key() {
                choose_key(&tokens, &model)
            } else {
                self.use_voice_activity(ctx, &tokens, &model)
            };
            column = column.child(Spacer::new().height(NOTICE_GAP)).child(notice(
                &tokens,
                "voice-no-talk-key",
                said,
                way_out,
            ));
        }
        column
    }
}

impl InputModes {
    /// Takes the other mode. The button goes with its notice, so whoever
    /// pressed it by a key finds the keyboard on the card they chose.
    fn use_voice_activity(&self, ctx: &Ctx, tokens: &Tokens, model: &ShellModel) -> Button {
        let choose = model.command(Command::SetInputMode(InputMode::VoiceActivity));
        let (card, focus) = (self.voice_activity.clone(), ctx.focus_handle());
        notice_button(tokens, "voice-use-activity", msg::voice_use_activity()).on_click(
            move |event: MouseEvent| {
                let by_key = event.from_keyboard;
                choose(event);
                if by_key {
                    focus.focus_visible(&card);
                }
            },
        )
    }
}

/// Leads to the choice of the key of push to talk: the Hotkeys page, waiting
/// for the keys.
fn choose_key(tokens: &Tokens, model: &ShellModel) -> Button {
    let model = model.clone();
    let choose = move |event: MouseEvent| {
        event.stop_propagation();
        model.pressed(&event);
        model.let_go(&event);
        // In this order: a change of the page ends a capture.
        model.dispatch(Command::ShowSettingsPage(SettingsPage::Hotkeys));
        model.dispatch(Command::CaptureHotkey(HotkeyAction::PushToTalk));
    };
    notice_button(tokens, "voice-choose-key", msg::voice_choose_key()).on_click(choose)
}

/// One way of opening the microphone, as a card with a radio mark. One that
/// waits for a key that nobody reads takes no press, and its line says why:
/// that line has to be read, so only the mark is dimmed.
fn mode_card(
    tokens: &Tokens,
    model: &ShellModel,
    mode: InputMode,
    current: bool,
    unread: Option<Unread>,
) -> Button {
    let surface = if current {
        Surface {
            radius: RADIUS_CONTROL,
            ..tokens.block_lit
        }
    } else {
        tokens.card
    };
    let slug = match mode {
        InputMode::VoiceActivity => "voice-mode-activity",
        InputMode::PushToTalk => "voice-mode-push-to-talk",
    };
    let mark = radio_mark(tokens, current);
    let (card, mark, name, line) = match unread {
        None => (
            control(tokens).on_click(model.command(Command::SetInputMode(mode))),
            mark,
            tokens.text,
            mode.hint(),
        ),
        Some(why) => (
            still().off(),
            Row::new().opacity(UNAVAILABLE).child(mark).into(),
            tokens.text_muted,
            why.push_to_talk_hint(),
        ),
    };
    let card = surfaced!(
        card.radio(current)
            .id(slug)
            .flex(1.0)
            .min_height(MODE_CARD)
            .padding(16.0)
            .spacing(10.0),
        surface
    )
    .child(mark)
    .child(
        Column::new()
            .flex(1.0)
            .spacing(3.0)
            .child(text(TextRole::Label, name, mode.label()))
            .child(paragraph(TextRole::Caption, tokens.text_muted, line).width(FILL)),
    );
    if current { card.class("current") } else { card }
}
