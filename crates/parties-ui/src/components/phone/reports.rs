//! What members of the party reported: the open reports and under them the
//! settled ones, each a row that leads to its page.
//!
//! There may be thousands of them. Only the rows near the view are built, and
//! those in it stay where they are when others come and go. The state lets go
//! of them while the page is not in front: what it had stands there, dim and
//! deaf, until it has them anew.

use std::time::Duration;

use lurq::{
    app::{component::Component, ctx::Ctx},
    components::{Button, Column, Row, Stack, Text},
    core::{ElementRef, Signal},
    layout::{Alignment, layout_kind::Justify},
    node::{Element, color::Color, padding::Padding},
};

use super::{
    buttons::{WIDE, able, growing_button},
    connection_lost::lost_in_front,
    frame::{Frame, GAP, MARGIN},
    held_rows::HeldRows,
    long_list::{LongList, Placed, placed},
    navigation::Navigation,
    panel::{BETWEEN, FIRST_PANEL, GROUP_TITLE, middle, on_its_way, panel, panels, says},
    rows::row,
    sheet_parts::SPACE,
};
use crate::{
    commands::{Command, ReportCommand},
    components::{
        avatar::{AvatarLook, avatar},
        control::{Role, Said},
        icon::{Icon, icon},
        kept_reports::{KeptReports, ReportsNow, aged},
        surface::{FILL, surfaced},
        tokens,
        waits::Wait,
    },
    model::{ReportId, ReportRow, Reports, ReportsState},
    msg,
    theme::{
        Animated, Enter, Exit, Surface, TextRole, Tokens,
        typography::{excerpt, fixed, paragraph, text},
    },
    view_model::ShellModel,
};

/// Around what is in the panel, and at the sides of a row.
const PADDING: f32 = GAP;
/// Height of a report, and the side of the picture in it.
const REPORT: f32 = 80.0;
const PICTURE: f32 = 40.0;
/// Where the texts are large the time stands under the name: the height of the
/// four lines, which grows with them, and of what is around and between them.
const REPORT_LINES: f32 = 74.0;
const REPORT_AROUND: f32 = 24.0;
/// Between the lines of a report.
const LINES: f32 = 2.0;
/// Space over the title of the settled ones, and over "Load older".
const OVER: f32 = 8.0;
/// Where the texts are large that title takes a second line: the height of the
/// two, which grows with them, and of what is around them.
const TITLE_LINES: f32 = 40.0;
const TITLE_AROUND: f32 = 12.0;
/// The line of "Load older", and what is over and under it.
const OLDER_LINE: f32 = 22.0;
const OLDER_AROUND: f32 = 24.0;
/// Height of the line that says that nothing is open.
const NONE_OPEN: f32 = 48.0;
/// How long the lists may take before the page says that it waits.
const SAYS_IT_WAITS: Duration = Duration::from_millis(600);
/// What says over old lists that they load: its place under the upper edge of
/// their panel, its least height, and the space around its words.
const WORDS_TOP: f32 = 12.0;
const WORDS: f32 = 36.0;
const WORDS_PADDING: (f32, f32) = (8.0, 14.0);
/// Its corners are round, however high it is.
const WORDS_CORNERS: f32 = 999.0;

pub(super) struct ReportsPage {
    list: LongList,
    held: HeldRows<ReportId>,
    slow: Wait,
    /// What the page shows, also while the state has nothing of it.
    kept: KeptReports,
    /// What stands over lists that did not load again, and its height: the
    /// rows are where that ends.
    failed: ElementRef,
    failed_height: Signal<f32>,
}

/// What stands on a line of the list.
enum Line<'a> {
    Open,
    NoneOpen,
    Settled,
    /// One of them, and whether it is settled.
    Report(&'a ReportRow, bool),
    /// The way to older reports of a list: the settled one or the other, and
    /// whether they are on their way.
    Older(bool, bool),
}

/// Whether what the page shows are old lists that load anew, and whether that
/// took long enough to be said.
#[derive(Clone, Copy)]
struct Anew {
    is_old: bool,
    is_said: bool,
}

impl Component for ReportsPage {
    type Props = Navigation;

    fn create(ctx: &mut Ctx) -> Self {
        let (failed, failed_height) = (ctx.element_ref(), ctx.signal(0.0));
        let height = failed_height.clone();
        failed.observe_rect_before_paint(move |rect| {
            if rect.height > 0.0 && height.get_untracked() != rect.height {
                height.set(rect.height);
            }
        });
        Self {
            list: LongList::new(ctx),
            held: HeldRows::default(),
            slow: Wait::new(ctx, SAYS_IT_WAITS),
            kept: KeptReports::default(),
            failed,
            failed_height,
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        self.list.begin();
        let tokens = tokens(ctx);
        let frame = Frame::of(ctx);
        let navigation = ctx.props::<Navigation>().clone();
        let model = navigation.model();
        let ReportsNow { reports, is_old } = self.kept.now(model);
        // Under the loss of the connection the whole page is dim, and nothing
        // is on its way.
        let is_old = is_old && lost_in_front(model).is_none();
        let says_it_waits = self
            .slow
            .follow(is_old || reports.state == ReportsState::Loading);
        let is_none = reports.is_empty() && !reports.stale;
        let page = panels().flex(1.0);
        let page = match reports.state {
            ReportsState::Failed => {
                let look = (TextRole::HeadingLarge, tokens.text);
                let failed = did_not_load(&tokens, model, look, false);
                page.child(panel(&tokens, failed).id("phone-reports-failed"))
            }
            ReportsState::Ready if is_none && !(is_old && says_it_waits) => {
                let (title, hint) = (msg::reports_none(), msg::reports_none_hint());
                let none = says(&tokens, title, hint);
                page.child(panel(&tokens, none).id("phone-reports-none"))
            }
            ReportsState::Ready if !is_none => {
                let anew = Anew {
                    is_old,
                    is_said: is_old && says_it_waits,
                };
                // Over lists that did not load again their panel says it.
                let words = (anew.is_said && !reports.stale).then(|| loads_anew(&tokens));
                let lists = self.lists(&tokens, &frame, &navigation, &reports, anew);
                let page = Stack::new().size(FILL, FILL).keeps_leaving();
                return Element::from(page.child(lists).with_children(words));
            }
            ReportsState::Ready | ReportsState::Loading => {
                let words = msg::reports_loading();
                let line = if says_it_waits {
                    on_its_way(&tokens, words, "phone-reports-loading")
                } else {
                    Column::new()
                };
                page.child(panel(&tokens, line).flex(1.0))
            }
        };
        Element::from(middle(&frame, page).height(FILL))
    }

    fn after_layout(&self) {
        self.list.after_layout();
    }
}

impl ReportsPage {
    /// Both lists in their panel, which has the place of the page and scrolls
    /// inside. Over lists that did not load again stands what says so, and one
    /// scroll goes around both.
    fn lists(
        &self,
        tokens: &Tokens,
        frame: &Frame,
        navigation: &Navigation,
        reports: &Reports,
        anew: Anew,
    ) -> Element {
        let model = navigation.model();
        let is_old = anew.is_old;
        let failed = (reports.stale).then(|| {
            let look = (TextRole::Body, tokens.text_secondary);
            let content = if anew.is_said {
                // As high as before, however many lines the sentence had: its
                // button stays where it is.
                let words = paragraph(look.0, look.1, msg::reports_loading());
                let words = words.id("phone-reports-loading");
                failed_content(words, try_again(tokens, model, false))
                    .role(Role::Status)
                    .min_height(self.failed_height.get())
                    .justify(Justify::SpaceBetween)
            } else {
                did_not_load(tokens, model, look, reports.loading || is_old)
            };
            let failed = panel(tokens, content).id("phone-reports-failed");
            failed.ref_element(self.failed.clone())
        });
        let over = if failed.is_some() {
            self.failed_height.get() + BETWEEN
        } else {
            0.0
        };
        let above = FIRST_PANEL + over + PADDING;
        let rows = lines(reports, frame);
        self.hold(&rows, above);
        let list = self.rows(tokens, frame, navigation, &rows, above);
        let content = Column::new().width(FILL).padding(PADDING).child(list);
        let content = aged(content, is_old).id("phone-reports-rows");
        let panel = |content: Element| panel(tokens, content).key("list").id("phone-reports-list");
        let Some(failed) = failed else {
            let scrolls = self.list.scrolls(tokens, content).height(FILL);
            let page = panels().flex(1.0).child(panel(scrolls.into()).flex(1.0));
            return middle(frame, page).height(FILL).into();
        };
        let page = panels().child(failed).child(panel(content.into()));
        let scrolls = self.list.scrolls(tokens, middle(frame, page));
        // What a component is made of last takes its name: by the one of the
        // scroll an audit knows that it scrolls.
        Column::new()
            .size(FILL, FILL)
            .child(scrolls.height(FILL))
            .into()
    }

    /// The rows near the view, which begin `above` under the start of what
    /// scrolls.
    fn rows(
        &self,
        tokens: &Tokens,
        frame: &Frame,
        navigation: &Navigation,
        rows: &[Placed<Line<'_>>],
        above: f32,
    ) -> Column {
        let model = navigation.model();
        let around = (above, frame.height);
        let is_stop = |line: &Line<'_>| matches!(line, Line::Report(..) | Line::Older(..));
        self.list
            .list(rows, around, is_stop, |line, stop| match line {
                Line::Open => {
                    let count = model.party().access.open_reports_label();
                    let count = count.map(|count| {
                        let count = fixed(TextRole::Control, tokens.text_muted, &count);
                        count.id("phone-reports-open-count")
                    });
                    let title = title(tokens, msg::reports_open()).with_children(count);
                    ("open".to_owned(), title.into())
                }
                Line::NoneOpen => ("none-open".to_owned(), none_open(tokens).into()),
                Line::Settled => {
                    let title = title(tokens, msg::reports_settled_phone());
                    let title = title.id("phone-reports-settled").padding_top(OVER);
                    ("settled".to_owned(), title.into())
                }
                Line::Report(report, settled) => {
                    let id = format!("phone-report-row-{}", report.id.0);
                    let row = report_row(tokens, frame, navigation, report, *settled);
                    (id.clone(), row.focus_row(stop).id(id).into())
                }
                Line::Older(settled, loading) => {
                    let id = older_id(*settled);
                    let button = load_older(tokens, model, *settled, *loading).focus_row(stop);
                    let place = Column::new()
                        .width(FILL)
                        .padding_custom(Padding::new().top(OVER).right(PADDING).left(PADDING))
                        .child(button.id(id));
                    (id.to_owned(), place.into())
                }
            })
    }

    /// Keeps the reports in view where they are, unless the view is at the
    /// top: there the newest are seen. The rows begin `above` under the start
    /// of what scrolls.
    fn hold(&self, rows: &[Placed<Line<'_>>], above: f32) {
        let now = rows.iter().filter_map(|row| match row.item {
            Line::Report(report, _) => Some((report.id, above + row.top)),
            _ => None,
        });
        let view = self.list.view();
        let goes_to = self.held.follow(now.collect(), view);
        if let Some(goes_to) = goes_to.filter(|_| view > FIRST_PANEL + PADDING) {
            self.list.go_to(goes_to);
        }
    }
}

/// The page from its top down, whose rows grow with a larger text.
fn lines<'a>(reports: &'a Reports, frame: &Frame) -> Vec<Placed<Line<'a>>> {
    let grown = frame.grown;
    let (settled_title, report_height) = if frame.has_large_texts() {
        (
            TITLE_LINES * grown + TITLE_AROUND,
            REPORT_LINES * grown + REPORT_AROUND,
        )
    } else {
        (GROUP_TITLE * grown, REPORT * grown)
    };
    let older_height = (OLDER_LINE * grown + OLDER_AROUND).max(WIDE);
    let mut lines = vec![(Line::Open, GROUP_TITLE * grown)];
    if reports.open.rows.is_empty() {
        lines.push((Line::NoneOpen, NONE_OPEN * grown));
    }
    for settled in [false, true] {
        let list = reports.list(settled);
        if settled && !list.rows.is_empty() {
            lines.push((Line::Settled, settled_title + OVER));
        }
        let reports = list.rows.iter();
        lines.extend(reports.map(|report| (Line::Report(report, settled), report_height)));
        if list.has_older {
            let older = Line::Older(settled, list.loading_older);
            lines.push((older, OVER + older_height));
        }
    }
    placed(lines, 0.0)
}

fn title(tokens: &Tokens, words: &str) -> Row {
    Row::new()
        .size(FILL, FILL)
        .padding_horizontal(PADDING)
        .spacing(GAP)
        .align_items(Alignment::Center)
        .child(paragraph(TextRole::Control, tokens.text_muted, words).flex_shrink(1.0))
}

fn none_open(tokens: &Tokens) -> Row {
    let words = msg::reports_none_open();
    Row::new()
        .size(FILL, FILL)
        .padding_horizontal(PADDING)
        .align_items(Alignment::Center)
        .child(text(TextRole::Body, tokens.text_muted, words).id("phone-reports-none-open"))
}

/// Says over old lists that they load. A finger goes through it.
fn loads_anew(tokens: &Tokens) -> Row {
    let words = msg::reports_loading();
    let words = surfaced!(
        Row::new()
            .id("phone-reports-loading")
            .role(Role::Status)
            .min_height(WORDS)
            .padding_vertical(WORDS_PADDING.0)
            .padding_horizontal(WORDS_PADDING.1)
            .align_items(Alignment::Center),
        Surface {
            radius: WORDS_CORNERS,
            ..tokens.overlay_panel
        }
    )
    .child(text(TextRole::Control, tokens.text_secondary, words));
    Row::new()
        .key("loads-anew")
        .width(FILL)
        .padding_top(FIRST_PANEL + WORDS_TOP)
        .justify(Justify::Center)
        .pointer_events_none()
        .entering(tokens.motion, Enter::Fade)
        .leaving(tokens.motion, Exit::Fade)
        .child(words)
}

/// One report: who it is about, when and why, and what the message says, or
/// what became of it. The time stands under the name where the texts are
/// large: beside it it would take the place of the name. There it is only the
/// day of one of yesterday.
fn report_row(
    tokens: &Tokens,
    frame: &Frame,
    navigation: &Navigation,
    report: &ReportRow,
    settled: bool,
) -> Button {
    let name = text(TextRole::LabelStrong, tokens.text, &report.name);
    let (time, dim) = (TextRole::Caption, tokens.text_muted);
    let who: Element = if frame.has_large_texts() {
        let lines = Column::new().width(FILL).spacing(LINES);
        let when = text(time, dim, &report.when_short);
        lines.child(name.width(FILL)).child(when.width(FILL)).into()
    } else {
        Row::new()
            .width(FILL)
            .spacing(GAP)
            .align_items(Alignment::Center)
            .child(name.flex(1.0))
            .child(fixed(time, dim, &report.when))
            .into()
    };
    let reason = report.reason.label();
    let mut words = Column::new()
        .flex(1.0)
        .clip()
        .spacing(LINES)
        .child(who)
        .child(text(TextRole::Detail, tokens.text_secondary, reason));
    let last = if settled { &report.by } else { &report.excerpt };
    if !last.is_empty() {
        words = words.child(excerpt(TextRole::Caption, tokens.text_muted, last));
    }
    let id = report.id;
    row(tokens, REPORT)
        .height(FILL)
        .padding_horizontal(PADDING)
        .spacing(MARGIN)
        .on_click(navigation.on_press(move |navigation| navigation.open_report(id)))
        .child(avatar(tokens, &report.avatar, AvatarLook::plain(PICTURE)))
        .child(words)
        .child(icon(Icon::Next, SPACE, tokens.text_muted))
}

const fn older_id(settled: bool) -> &'static str {
    if settled {
        "phone-reports-settled-older"
    } else {
        "phone-reports-open-older"
    }
}

fn load_older(tokens: &Tokens, model: &ShellModel, settled: bool, loading: bool) -> Button {
    let plain = (tokens.control, tokens.text);
    let button = growing_button(tokens, plain, None, msg::common_load_older());
    let load = Command::Reports(ReportCommand::LoadOlder { settled });
    able(button, !loading, model.command(load))
}

/// The lists did not load, said in the `look` of its place, and can be asked
/// for again unless they are on their way already.
fn did_not_load(
    tokens: &Tokens,
    model: &ShellModel,
    look: (TextRole, Color),
    loading: bool,
) -> Column {
    let words = paragraph(look.0, look.1, msg::reports_failed());
    failed_content(words, try_again(tokens, model, !loading)).role(Role::Alert)
}

fn failed_content(words: Text, again: Button) -> Column {
    Column::new()
        .width(FILL)
        .padding(SPACE)
        .spacing(MARGIN)
        .child(words.width(FILL))
        .child(again)
}

fn try_again(tokens: &Tokens, model: &ShellModel, can: bool) -> Button {
    let plain = (tokens.control, tokens.text);
    let label = msg::common_try_again();
    let again = growing_button(tokens, plain, Some(Icon::Retry), label).id("phone-reports-retry");
    able(
        again,
        can,
        model.command(Command::Reports(ReportCommand::Load)),
    )
}
