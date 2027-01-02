//! The page of an activity on the canvas in the middle of the room
//! ([`super::room_canvas`]) or on the whole screen ([`page_on_screen`]): the frame of
//! the client around it.
//!
//! On the whole screen the bar lies along the edge of the monitor, without a line or a
//! corner around the two. Another frame draws the page there, and nothing of it is lost
//! by that: what the person wrote is kept by what draws the page, and the keyboard is
//! handed over ([`PageFrame::takes_over`]).
//!
//! The bar is the client's, and the page cannot draw over it. Under the bar
//! stands what the plugin draws ([`PluginPageView`]), or what there is to say
//! while nothing of it does. The frame says to whoever runs the page how large it
//! is ([`PageLook`]), and keeps from it what was pressed in the client
//! ([`PageShield`]).

use std::{
    mem::{Discriminant, discriminant},
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, Ordering},
    },
};

use lurq::{
    app::{
        component::Component,
        ctx::{Ctx, FocusHandle},
        events::MouseEvent,
    },
    components::{Column, Rect, Row, Stack},
    core::ElementRef,
    layout::{Alignment, layout_kind::Justify, text_style::TextAlign},
    node::{Element, padding::Padding},
};

use super::{
    control::{Grouped, Role, Said},
    party_settings::plain_button,
    picture_viewing::progress_line,
    plugin_page::{PageBoard, PluginPageView},
    press_shield::PageShield,
    surface::FILL,
    tokens,
};
use crate::{
    commands::{ActivityCommand, Command},
    model::{ActivityPage, PageNotice, PageNumber, PageOffer, PageStands},
    msg,
    theme::{Animated, Enter, TextRole, Tokens, tokens::RADIUS_MENU, typography::paragraph},
    view_model::{
        ShellModel,
        activities::{PageKeyboard, PageLook, PagePart},
        set_if_changed,
        watched::lock,
    },
};

mod bar;

use bar::{BAR, bar};

/// The line around the frame, and the one under its bar.
const LINE: f32 = 1.0;
/// What is said in the place of a page is no wider than this.
const WORDS: f32 = 440.0;
const WORDS_INSET: f32 = 24.0;
/// The bar that says how far a page is.
const PROGRESS: f32 = 200.0;
/// A page nobody hears of, until it is live again.
const LOST: f32 = 0.52;

#[derive(Clone, PartialEq)]
pub(super) struct PageFrameProps {
    pub(super) model: ShellModel,
    pub(super) page: Arc<ActivityPage>,
    pub(super) size: (f32, f32),
}

/// The page that has the whole screen, over all of the window.
pub(super) fn page_on_screen(ctx: &mut Ctx, model: &ShellModel) -> Element {
    let window = ctx.window();
    let Some(page) = model.page_on_screen() else {
        return Stack::new().into();
    };
    let key = format!("page-on-screen-{}", page.activity.id);
    let frame = PageFrameProps {
        model: model.clone(),
        page,
        size: (window.logical_width(), window.logical_height()),
    };
    ctx.mount_keyed::<PageFrame>(&key, frame)
}

/// What stands under the bar, as far as the keyboard can be in it: of which page,
/// how that stands, and what it offers.
type Under = (PageNumber, Discriminant<PageStands>, Option<PageOffer>);

pub(super) struct PageFrame {
    focus: FocusHandle,
    /// What the menu of a narrow bar hangs from.
    more: ElementRef,
    /// "Close" in the question after an unexpected end.
    leave: ElementRef,
    /// "Whole screen".
    fill: ElementRef,
    bar: ElementRef,
    /// The page that asked that last, by its number. None has 0.
    asked: AtomicU64,
    /// The frame itself. Tab does not stop at it: it has the keyboard while
    /// nothing else that had it is left, so that Tab goes on with its bar.
    frame: ElementRef,
    /// What stands under the bar.
    content: ElementRef,
    /// What that was when it was drawn last.
    drawn: Mutex<Option<Under>>,
    /// Where the keyboard goes once it is laid out, and whether it is shown there.
    goes: Mutex<Option<(ElementRef, bool)>>,
    /// The frame that drew the page until now left this, until it is drawn once.
    takes_over: Mutex<Option<PageKeyboard>>,
    /// It drew the page before, in another place.
    was_drawn: bool,
}

impl Component for PageFrame {
    type Props = PageFrameProps;

    fn create(ctx: &mut Ctx) -> Self {
        let PageFrameProps { model, page, .. } = ctx.props::<PageFrameProps>().clone();
        let came = model.page_came_from_a_frame(page.number);
        let this = Self {
            focus: ctx.focus_handle(),
            more: ElementRef::new(),
            leave: ElementRef::new(),
            fill: ElementRef::new(),
            bar: ElementRef::new(),
            asked: AtomicU64::new(0),
            frame: ElementRef::new(),
            content: ElementRef::new(),
            drawn: Mutex::default(),
            goes: Mutex::default(),
            takes_over: Mutex::new(came.flatten()),
            was_drawn: came.is_some(),
        };
        this.hands_over(ctx, &model, page.full_screen);
        this
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let PageFrameProps { model, page, size } = ctx.props::<PageFrameProps>().clone();
        let around = if page.full_screen { 0.0 } else { LINE };
        let place = (
            (size.0 - 2.0 * around).max(0.0),
            (size.1 - BAR - LINE - 2.0 * around).max(0.0),
        );
        let look = PageLook {
            place,
            still: tokens.motion.is_reduced(),
        };
        // A minimised window may have no size at all.
        if place.0 > 0.0 && place.1 > 0.0 {
            set_if_changed(&model.page_look_signal(), Some(look));
        }
        self.follow(&model, &page);
        self.takes_over(&page);
        let name = msg::activities_page_named(&page.name, &page.started_by);
        let bar = bar(
            ctx,
            &tokens,
            &model,
            (&page, size.0),
            (&self.more, &self.fill),
        );
        let content = match &page.stands {
            PageStands::Opening => Stack::new(),
            PageStands::GettingReady { done, waits } => {
                in_the_middle(getting_ready(&tokens, &page.name, (*done, *waits)))
            }
            PageStands::StartingAgain => {
                let title = msg::activities_page_ready_title(&page.name);
                let says = words(&tokens, &title, msg::activities_page_ready_again());
                pressed_as_page(&model, in_the_middle(says))
            }
            PageStands::Over(notice) => {
                in_the_middle(over(&tokens, &model, (&page, notice), &self.leave))
            }
            PageStands::Open | PageStands::Lost => {
                let board = model.page_board(page.number);
                let drawn = Stack::new()
                    .with_children(board.map(|board| ctx.mount::<PluginPageView>(board)))
                    .child(ctx.mount::<PageShield>(model.clone()));
                let drawn = if page.stands == PageStands::Lost {
                    drawn.opacity(LOST).inert(true)
                } else {
                    drawn
                };
                pressed_as_page(&model, drawn)
            }
        };
        let content = content
            .id("activity-page-content")
            .ref_element(self.content.clone())
            .width(FILL)
            .flex(1.0)
            .clip();
        let frame = Column::new()
            .id("activity-page")
            .ref_element(self.frame.clone())
            .focusable(true)
            .focus_on_press(false)
            .role(Role::Group)
            .called(&name)
            .width(FILL)
            .height(size.1)
            .background(tokens.ground())
            .clip()
            .child(bar.ref_element(self.bar.clone()))
            .child(Rect::new(FILL, LINE).background(tokens.hairline))
            .child(content);
        if page.full_screen {
            return frame;
        }
        let frame = frame
            .rounded(RADIUS_MENU)
            .border_inside(LINE, tokens.block.border)
            .padding(LINE);
        if self.was_drawn {
            frame
        } else {
            frame.entering(tokens.motion, Enter::Tile)
        }
    }

    fn after_layout(&self) {
        match lock(&self.goes).take() {
            Some((to, true)) => self.focus.focus_visible(&to),
            Some((to, false)) => self.focus.focus(&to),
            None => {}
        }
    }
}

impl PageFrame {
    /// Hands the keyboard on where what had it goes: a button that was pressed,
    /// or what the plugin drew. The frame gets it and not the cross in its bar,
    /// for who is typing would close the page with the next space.
    ///
    /// When the page takes keys again, and the frame still has them, they go back to
    /// what had them: who is typing types on.
    ///
    /// A question that came after a key was pressed takes the keyboard, and on
    /// the way out: Enter pressed twice is not what opens the page.
    fn follow(&self, model: &ShellModel, page: &ActivityPage) {
        let offers = match &page.stands {
            PageStands::Over(notice) => Some(notice.offers),
            _ => None,
        };
        let now = (page.number, discriminant(&page.stands), offers);
        let is_other = lock(&self.drawn).replace(now).is_some_and(|it| it != now);
        let had_it = self.content.focus_visible_within_signal().get_untracked();
        if is_other {
            let board = model.page_board(page.number);
            if had_it {
                *lock(&self.goes) = Some((self.frame.clone(), true));
                board.iter().for_each(PageBoard::leaves_the_keyboard);
            } else if page.stands == PageStands::Open {
                let back = |board: &PageBoard| board.has_the_keyboard_back(&self.frame);
                board.iter().for_each(back);
            }
        }
        let asks = offers == Some(PageOffer::OpenAnyway);
        let now = if asks { page.number.0 } else { 0 };
        let before = self.asked.swap(now, Ordering::Relaxed);
        if now != 0 && now != before && model.pressed_by_key() {
            *lock(&self.goes) = Some((self.leave.clone(), true));
        }
    }

    /// Before the page goes onto the whole screen or comes back: leaves to the frame
    /// there where the keyboard is. By the time that is drawn this one is gone.
    fn hands_over(&self, ctx: &mut Ctx, model: &ShellModel, is_on_screen: bool) {
        let refs = [&self.bar, &self.fill, &self.frame, &self.content];
        let [bar, fill, frame, content] = refs.map(ElementRef::clone);
        let (of, signal) = (model.clone(), model.activity_page_signal());
        ctx.watch(&signal, move |now: &Option<Arc<ActivityPage>>| {
            let fills = now.as_ref().is_some_and(|page| page.full_screen);
            if fills == is_on_screen {
                return;
            }
            if is_on_screen {
                of.page_leaves_the_screen();
            }
            let Some(page) = now else {
                return;
            };
            let is_shown_in =
                |part: &ElementRef| part.focus_visible_within_signal().get_untracked();
            let has_it = |part: &ElementRef| part.focus_signal().get_untracked();
            // What the plugin draws keeps the keyboard by itself, unless it goes.
            let board = of.page_board(page.number);
            let stays = matches!(page.stands, PageStands::Open | PageStands::Lost);
            let board = board.filter(|_| stays);
            board.iter().for_each(PageBoard::changes_views);
            let has_it_there = board.as_ref().is_some_and(PageBoard::has_the_keyboard);
            let keeps_it = has_it_there && page.stands == PageStands::Open;
            if let Some(board) = board.filter(|_| has_it_there && !keeps_it) {
                board.leaves_the_keyboard();
            }
            let on = if keeps_it {
                None
            } else if is_shown_in(&content) || has_it(&frame) {
                Some(PagePart::Content)
            } else {
                (has_it(&fill) || is_shown_in(&bar)).then_some(PagePart::Bar)
            };
            let is_visible = is_shown_in(&frame);
            let keyboard = on.map(|on| PageKeyboard { on, is_visible });
            of.page_changes_frames(page.number, keyboard);
        });
    }

    /// The keyboard is where it was in the frame before: on the frame itself, or from
    /// anything in the bar on the button that leads onto the whole screen and back. A
    /// page that came back because it is over has the frame for it, as when it ends on
    /// the canvas.
    fn takes_over(&self, page: &ActivityPage) {
        let Some(PageKeyboard { on, is_visible }) = lock(&self.takes_over).take() else {
            return;
        };
        let has_button = !matches!(page.stands, PageStands::Over(_));
        let to = if on == PagePart::Bar && has_button {
            &self.fill
        } else {
            &self.frame
        };
        lock(&self.goes).get_or_insert((to.clone(), is_visible));
    }
}

/// `drawn` in a place of which a press is one on the page, also while nobody hears it
/// there: it brought nothing under the pointer, and the next is meant for the plugin.
/// What is inert hears of no press itself.
fn pressed_as_page(model: &ShellModel, drawn: Stack) -> Stack {
    let model = model.clone();
    Stack::new()
        .on_mouse_down_passive(move |event: MouseEvent| model.pressed_on_page(&event))
        .child(drawn.width(FILL).height(FILL))
}

fn in_the_middle(words: Column) -> Stack {
    Stack::new().child(
        Column::new()
            .width(FILL)
            .height(FILL)
            .padding(WORDS_INSET)
            .align_items(Alignment::Center)
            .justify(Justify::Center)
            .child(words),
    )
}

/// A title, and the sentence under it, in the place of a page.
fn words(tokens: &Tokens, title: &str, sentence: &str) -> Column {
    let words = Column::new()
        .id("activity-page-words")
        .max_width(WORDS)
        .spacing(4.0)
        .align_items(Alignment::Center)
        .role(Role::Group)
        .called(title)
        .describe("a11y_live", "polite")
        .entering(tokens.motion, Enter::Fade)
        .child(
            paragraph(TextRole::Title, tokens.text, title)
                .id("activity-page-title")
                .text_align(TextAlign::Center),
        );
    if sentence.is_empty() {
        return words;
    }
    words.child(
        paragraph(TextRole::Body, tokens.text_secondary, sentence)
            .id("activity-page-text")
            .text_align(TextAlign::Center),
    )
}

fn getting_ready(tokens: &Tokens, name: &str, (done, waits): (u8, bool)) -> Column {
    let (sentence, line) = if waits {
        (msg::activities_page_ready_waits(), None)
    } else {
        let line = Row::new()
            .id("activity-page-progress")
            .width(PROGRESS)
            .padding_custom(Padding::new().top(12.0))
            .child(progress_line(tokens, done));
        (msg::activities_page_ready_text(), Some(line))
    };
    words(tokens, &msg::activities_page_ready_title(name), sentence).with_children(line)
}

fn over(
    tokens: &Tokens,
    model: &ShellModel,
    (page, notice): (&ActivityPage, &PageNotice),
    leave: &ElementRef,
) -> Column {
    let close = || {
        let close = ActivityCommand::Close(page.number);
        plain_button(tokens, "activity-page-leave", msg::common_close())
            .called(&msg::activities_page_close(&page.name))
            .on_click(model.command(Command::Activities(close)))
    };
    let again = |label: &str, anyway| {
        let again = ActivityCommand::OpenAgain {
            page: page.number,
            anyway,
        };
        plain_button(tokens, "activity-page-again", label)
            .on_click(model.command(Command::Activities(again)))
    };
    let buttons = match notice.offers {
        PageOffer::Nothing => Vec::new(),
        PageOffer::Close => vec![close()],
        PageOffer::TryAgain => vec![again(msg::activities_page_try_again(), false)],
        PageOffer::OpenAgain => vec![again(msg::activities_page_open_again(), false)],
        PageOffer::OpenIt => vec![again(msg::activities_page_open_it(), false)],
        PageOffer::OpenAnyway => vec![
            close().ref_element(leave.clone()),
            again(msg::activity_ended_anyway(), true)
                .called(&msg::activity_ended_anyway_named(&page.name)),
        ],
    };
    let words = words(tokens, &notice.title, &notice.text);
    if buttons.is_empty() {
        return words;
    }
    words.child(
        Row::new()
            .arrows()
            .spacing(8.0)
            .padding_custom(Padding::new().top(12.0))
            .with_children(buttons),
    )
}
