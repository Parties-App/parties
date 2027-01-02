//! The page of an activity in the middle of the room: the frame of the client
//! around it, and under it the strip of the room's streams, while it has any.
//!
//! The bar is the client's, and the page cannot draw over it. Under the bar
//! stands what the plugin draws ([`PluginPageView`]), or what there is to say
//! while nothing of it does. The frame says to whoever runs the page how large it
//! is ([`PageLook`]).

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
    stream_strip::{GAP, STRIP, StreamStrip, StreamStripProps, TILES_UNDER_A_PAGE},
    surface::FILL,
    tokens,
};
use crate::{
    commands::{ActivityCommand, Command},
    model::{
        ActivityPage, PageNotice, PageNumber, PageOffer, PageStands, StreamSource, UserId,
        VoiceRoom,
    },
    msg,
    theme::{Animated, Enter, TextRole, Tokens, tokens::RADIUS_MENU, typography::paragraph},
    view_model::{ShellModel, activities::PageLook, set_if_changed, watched::lock},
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

/// The middle panel while a page is in it, in a stage of `size`.
pub(super) fn page_and_strip(
    model: &ShellModel,
    room: &VoiceRoom,
    page: Arc<ActivityPage>,
    (me, size): (UserId, (f32, f32)),
) -> Column {
    let mut streams = room.streams.iter();
    let has_strip = streams.any(|stream| stream.source != StreamSource::Music);
    let under = if has_strip { STRIP + GAP } else { 0.0 };
    let frame = PageFrameProps {
        model: model.clone(),
        size: (size.0, (size.1 - under).max(0.0)),
        page,
    };
    let strip = has_strip.then(|| {
        let strip = StreamStripProps {
            model: model.clone(),
            me,
            room: room.clone(),
            on_canvas: Vec::new(),
            apart: model.popped_out(),
            tiles_from: TILES_UNDER_A_PAGE,
            width: size.0,
        };
        Element::component_keyed::<StreamStrip>("stream-strip", strip)
    });
    // By its activity: a page that is opened again stays in its frame.
    let key = format!("activity-page-{}", frame.page.activity.id);
    Column::new()
        .width(FILL)
        .flex(1.0)
        .spacing(GAP)
        .child(Element::component_keyed::<PageFrame>(key, frame))
        .with_children(strip)
}

#[derive(Clone, PartialEq)]
struct PageFrameProps {
    model: ShellModel,
    page: Arc<ActivityPage>,
    size: (f32, f32),
}

/// What stands under the bar, as far as the keyboard can be in it: of which page,
/// how that stands, and what it offers.
type Under = (PageNumber, Discriminant<PageStands>, Option<PageOffer>);

struct PageFrame {
    focus: FocusHandle,
    /// What the menu of a narrow bar hangs from.
    more: ElementRef,
    /// "Close" in the question after an unexpected end.
    leave: ElementRef,
    /// The page that asked that last, by its number. None has 0.
    asked: AtomicU64,
    /// The frame itself. Tab does not stop at it: it has the keyboard while
    /// nothing else that had it is left, so that Tab goes on with its bar.
    frame: ElementRef,
    /// What stands under the bar.
    content: ElementRef,
    /// What that was when it was drawn last.
    drawn: Mutex<Option<Under>>,
    /// Where the keyboard goes once it is laid out.
    goes: Mutex<Option<ElementRef>>,
}

impl Component for PageFrame {
    type Props = PageFrameProps;

    fn create(ctx: &mut Ctx) -> Self {
        Self {
            focus: ctx.focus_handle(),
            more: ElementRef::new(),
            leave: ElementRef::new(),
            asked: AtomicU64::new(0),
            frame: ElementRef::new(),
            content: ElementRef::new(),
            drawn: Mutex::default(),
            goes: Mutex::default(),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let PageFrameProps { model, page, size } = ctx.props::<PageFrameProps>().clone();
        let place = (
            (size.0 - 2.0 * LINE).max(0.0),
            (size.1 - BAR - 3.0 * LINE).max(0.0),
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
        let name = msg::activities_page_named(&page.name, &page.started_by);
        let bar = bar(ctx, &tokens, &model, (&page, size.0), &self.more);
        let content = match &page.stands {
            PageStands::Opening => Stack::new(),
            PageStands::GettingReady { done, waits } => {
                in_the_middle(getting_ready(&tokens, &page.name, (*done, *waits)))
            }
            PageStands::StartingAgain => {
                let title = msg::activities_page_ready_title(&page.name);
                in_the_middle(words(&tokens, &title, msg::activities_page_ready_again()))
            }
            PageStands::Over(notice) => {
                in_the_middle(over(&tokens, &model, (&page, notice), &self.leave))
            }
            PageStands::Open | PageStands::Lost => {
                let board = model.page_board(page.number);
                let drawn = Stack::new()
                    .width(FILL)
                    .height(FILL)
                    .with_children(board.map(|board| ctx.mount::<PluginPageView>(board)));
                if page.stands == PageStands::Lost {
                    drawn.opacity(LOST).inert(true)
                } else {
                    drawn
                }
            }
        };
        let content = content
            .id("activity-page-content")
            .ref_element(self.content.clone())
            .width(FILL)
            .flex(1.0)
            .clip();
        Column::new()
            .id("activity-page")
            .ref_element(self.frame.clone())
            .focusable(true)
            .focus_on_press(false)
            .role(Role::Group)
            .called(&name)
            .width(FILL)
            .height(size.1)
            .rounded(RADIUS_MENU)
            .background(tokens.ground())
            .border_inside(LINE, tokens.block.border)
            .padding(LINE)
            .clip()
            .entering(tokens.motion, Enter::Tile)
            .child(bar)
            .child(Rect::new(FILL, LINE).background(tokens.hairline))
            .child(content)
    }

    fn after_layout(&self) {
        if let Some(to) = lock(&self.goes).take() {
            self.focus.focus_visible(&to);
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
                *lock(&self.goes) = Some(self.frame.clone());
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
            *lock(&self.goes) = Some(self.leave.clone());
        }
    }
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
