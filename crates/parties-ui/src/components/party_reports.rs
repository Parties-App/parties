//! The Reports page of the party settings: what members reported, open and
//! settled, and the one that is opened ([`party_report`]).
//!
//! What a report quotes was written by others. It is drawn as plain text,
//! with no links in it.

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use lurq::{
    app::{component::Component, ctx::Ctx},
    components::{Button, Column, Row, Spacer, Stack},
    core::ElementRef,
    layout::{
        Alignment,
        layout_kind::{Justify, ScrollState},
    },
    node::{Element, color::Color, padding::Padding},
};

use super::{
    avatar::{AvatarLook, avatar},
    beside,
    control::{Grouped, INERT, Off, Role, Said, control},
    icon::{Icon, icon},
    kept_reports::{KeptReports, ReportsNow, aged},
    party_report,
    profile_card::action,
    surface::{FILL, glass, surfaced},
    tokens,
    waits::Wait,
};
use crate::{
    commands::{Command, ReportCommand},
    model::{ReportId, ReportRow, Reports, ReportsState},
    msg,
    theme::{
        Animated, Enter, Exit, Surface, TextRole, Tokens,
        metrics::PANEL_GAP,
        tokens::RADIUS_CONTROL,
        typography::{excerpt, fixed, paragraph, text},
    },
    view_model::ShellModel,
};

/// A card: the space at its sides and under its rows, and over its title.
const CARD: f32 = 16.0;
const CARD_TOP: f32 = 24.0;
/// The space at the sides of what is in a card.
const INSET: f32 = 12.0;
const ROW: f32 = 56.0;
const AVATAR: f32 = 32.0;
/// The widest who reported or settled gets before it ends in an ellipsis.
const BY: f32 = 200.0;
const LOAD_OLDER: f32 = 32.0;
/// Between the parts of the head of a card.
const HEAD: f32 = 10.0;
/// How long the lists may take before the page says that it waits.
const SAYS_IT_WAITS: Duration = Duration::from_millis(600);

/// What outlasts the page, for as long as the settings of the party are open.
#[derive(Clone, Default)]
pub(super) struct ReportsPlace {
    /// Where the page is scrolled: in a narrow window the opened report lies
    /// over the lists.
    pub(super) scroll: ScrollState,
    /// The lists it showed last.
    kept: Arc<KeptReports>,
}

impl ReportsPlace {
    /// Follows what the user may read, also while another page is in front.
    pub(super) fn follow(&self, model: &ShellModel) {
        self.kept.follow(model);
    }
}

/// The window, and the place of the page.
#[derive(Clone)]
pub(super) struct ReportsProps {
    model: ShellModel,
    place: ReportsPlace,
}

impl ReportsProps {
    pub(super) const fn new(model: ShellModel, place: ReportsPlace) -> Self {
        Self { model, place }
    }
}

/// The page keeps its place as long as it is there.
impl PartialEq for ReportsProps {
    fn eq(&self, other: &Self) -> bool {
        self.model == other.model
    }
}

pub(super) struct PartyReports {
    slow: Wait,
    /// The report that was opened in the last render.
    shown: Mutex<Option<ReportId>>,
    /// The row of the report that is opened, or was the last to be.
    row: ElementRef,
}

impl Component for PartyReports {
    type Props = ReportsProps;

    fn create(ctx: &mut Ctx) -> Self {
        Self {
            slow: Wait::new(ctx, SAYS_IT_WAITS),
            shown: Mutex::new(None),
            row: ElementRef::new(),
        }
    }

    fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
        let tokens = tokens(ctx);
        let ReportsProps { model, place } = ctx.props::<ReportsProps>().clone();
        let ReportsNow { reports, is_old } = place.kept.now(&model);
        // A report that was opened goes with the lists it was opened from.
        let shown = reports.shown.as_ref().filter(|_| !is_old);
        let now = shown.map(|shown| shown.id);
        let before = {
            let mut shown = self.shown.lock().unwrap_or_else(PoisonError::into_inner);
            std::mem::replace(&mut *shown, now)
        };
        if now.is_some() && now != before && tokens.fit.narrow {
            place.scroll.scroll_to_top_pending();
        }
        if now.is_none() && before.is_some() && model.pressed_by_key() {
            ctx.focus(&self.row);
        }

        // While the connection is lost nothing is on its way.
        let loads_anew = is_old && model.lost_in_front().is_none();
        let waits = loads_anew || reports.state == ReportsState::Loading;
        let says_it_waits = self.slow.follow(waits);
        let is_none = reports.is_empty() && !reports.stale;
        let lists = Column::new().spacing(PANEL_GAP);
        let lists = match reports.state {
            ReportsState::Loading | ReportsState::Ready if says_it_waits && is_none => {
                lists.child(says(&tokens, "reports-loading", msg::reports_loading()))
            }
            ReportsState::Loading => lists,
            ReportsState::Failed => lists.child(failed(&tokens, &model, tokens.text_muted, false)),
            ReportsState::Ready if is_none => lists.child(none(&tokens)),
            ReportsState::Ready => {
                // What did not load again stays under the way to try it.
                let old = (reports.stale).then(|| {
                    let is_loading = reports.loading || is_old;
                    failed(&tokens, &model, tokens.text_secondary, is_loading)
                });
                let lists = lists.with_children(old);
                let drawn = Lists {
                    reports: &reports,
                    now,
                    marked: now.or(before),
                    is_old,
                    says_it_waits,
                };
                self.cards(&tokens, &model, &drawn, lists)
            }
        };
        match shown {
            Some(report) => {
                let panel = party_report::panel(&tokens, &model, report);
                beside(&tokens, PANEL_GAP, panel, lists, tokens.fit.narrow)
            }
            None => lists.width(FILL).into(),
        }
    }
}

/// Both lists, as a render draws them.
struct Lists<'a> {
    reports: &'a Reports,
    /// The report that is opened, and the one whose row the keyboard comes
    /// back to.
    now: Option<ReportId>,
    marked: Option<ReportId>,
    /// They are what there was, and load anew, which is said after a while.
    is_old: bool,
    says_it_waits: bool,
}

impl PartyReports {
    /// Puts both lists under what stands on the `page`.
    fn cards(
        &self,
        tokens: &Tokens,
        model: &ShellModel,
        lists: &Lists<'_>,
        page: Column,
    ) -> Column {
        let mut page = page;
        for settled in [false, true] {
            let list = lists.reports.list(settled);
            if settled && list.rows.is_empty() {
                continue;
            }
            let mut rows = Column::new().width(FILL).spacing(2.0).arrows();
            for row in &list.rows {
                let opened = lists.now == Some(row.id);
                let line = report_row(tokens, model, row, opened);
                rows = rows.child(if lists.marked == Some(row.id) {
                    line.ref_element(self.row.clone())
                } else {
                    line
                });
            }
            page = page.child(card(tokens, model, lists, settled, rows));
        }
        page
    }
}

/// The open reports, or the settled ones.
fn card(
    tokens: &Tokens,
    model: &ShellModel,
    lists: &Lists<'_>,
    settled: bool,
    rows: Column,
) -> Stack {
    let (list, is_old) = (lists.reports.list(settled), lists.is_old);
    let (id, title) = if settled {
        ("reports-settled", msg::reports_settled())
    } else {
        ("reports-open", msg::reports_open())
    };
    let caption = |color: Color, words: &str| text(TextRole::Caption, color, words);
    let mut title = Row::new()
        .width(FILL)
        .spacing(HEAD)
        .align_items(Alignment::Center)
        .child(fixed(TextRole::HeadingPage, tokens.text, title));
    if settled {
        title = title
            .child(Spacer::new().flex(1.0))
            .child(caption(tokens.text_muted, msg::reports_kept()));
    } else if let Some(count) = model.party().access.open_reports_label() {
        title = title.child(caption(tokens.text_muted, &count).id("reports-open-count"));
    }
    let loads_anew = (!settled && is_old && lists.says_it_waits).then(|| {
        Row::new()
            .key("loads-anew")
            .role(Role::Status)
            .entering(tokens.motion, Enter::Fade)
            .leaving(tokens.motion, Exit::Fade)
            .child(caption(tokens.text_secondary, msg::reports_loading()).id("reports-loading"))
    });
    let head = Row::new()
        .width(FILL)
        .padding_custom(Padding::new().right(INSET).bottom(10.0).left(INSET))
        .spacing(HEAD)
        .align_items(Alignment::Center)
        .keeps_leaving()
        .child(aged(Column::new().flex(1.0).child(title), is_old).key("title"))
        .with_children(loads_anew);
    let mut content = Column::new().width(FILL);
    if list.rows.is_empty() {
        let words = text(
            TextRole::Detail,
            tokens.text_muted,
            msg::reports_none_open(),
        );
        content = content.child(
            Row::new()
                .id("reports-none-open")
                .height(ROW)
                .padding_horizontal(INSET)
                .align_items(Alignment::Center)
                .child(words),
        );
    } else {
        content = content.child(rows);
    }
    if list.has_older {
        content = content.child(Spacer::new().height(8.0)).child(load_older(
            tokens,
            model,
            settled,
            list.loading_older,
        ));
    }
    let column = Column::new()
        .width(FILL)
        .padding_custom(
            Padding::new()
                .top(CARD_TOP)
                .right(CARD)
                .bottom(CARD)
                .left(CARD),
        )
        .child(head)
        .child(aged(content, is_old));
    glass(&tokens.panel_reading, column).id(id).width(FILL)
}

fn load_older(tokens: &Tokens, model: &ShellModel, settled: bool, loading: bool) -> Row {
    let hover = tokens.control_hover.fill;
    let id = if settled {
        "reports-settled-older"
    } else {
        "reports-open-older"
    };
    let button = surfaced!(
        control(tokens)
            .id(id)
            .height(LOAD_OLDER)
            .padding_horizontal(10.0)
            .align_items(Alignment::Center),
        Surface {
            radius: 10.0,
            ..tokens.control
        }
    )
    .child(text(
        TextRole::Control,
        tokens.text,
        msg::common_load_older(),
    ));
    let button = if loading {
        button.opacity(INERT).off()
    } else {
        button
            .hover_tint(hover)
            .on_click(model.command(Command::Reports(ReportCommand::LoadOlder { settled })))
    };
    Row::new()
        .width(FILL)
        .height(LOAD_OLDER)
        .justify(Justify::Center)
        .child(button)
}

/// One report. A press opens it, and closes the one that is opened.
fn report_row(tokens: &Tokens, model: &ShellModel, row: &ReportRow, opened: bool) -> Button {
    let show = ReportCommand::Show((!opened).then_some(row.id));
    let about = if row.about_message {
        Icon::Chat
    } else {
        Icon::Profile
    };
    let mut words = Column::new().flex(1.0).clip().spacing(2.0).child(
        Row::new()
            .width(FILL)
            .spacing(8.0)
            .align_items(Alignment::Center)
            .child(text(TextRole::LabelStrong, tokens.text, &row.name))
            .child(fixed(
                TextRole::Detail,
                tokens.text_secondary,
                row.reason.label(),
            )),
    );
    if !row.excerpt.is_empty() {
        words = words.child(
            Row::new()
                .width(FILL)
                .spacing(6.0)
                .align_items(Alignment::Center)
                .child(Row::new().role(Role::Image).called(row.about()).child(icon(
                    about,
                    14.0,
                    tokens.text_muted,
                )))
                .child(excerpt(TextRole::Caption, tokens.text_muted, &row.excerpt)),
        );
    }
    let end = Column::new()
        .spacing(2.0)
        .align_items(Alignment::End)
        .child(fixed(TextRole::Caption, tokens.text_secondary, &row.when))
        .child(text(TextRole::Caption, tokens.text_muted, &row.by).max_width(BY));
    let line = control(tokens)
        .id(format!("report-{}", row.id.0))
        .expanded(opened)
        .focus_entry(opened)
        .width(FILL)
        .height(ROW)
        .padding_horizontal(INSET)
        .spacing(12.0)
        .align_items(Alignment::Center)
        .on_click(model.command(Command::Reports(show)))
        .child(avatar(tokens, &row.avatar, AvatarLook::plain(AVATAR)))
        .child(words)
        .child(end);
    let lit = Surface {
        radius: RADIUS_CONTROL,
        ..tokens.block_lit
    };
    let line = line.selectable(opened, lit, tokens.row_hover.fill);
    if opened {
        let lighter = tokens.row_selected.fill;
        line.hover_tint(lighter).class("current")
    } else {
        line
    }
}

/// A card that says one thing in place of the lists.
fn words_card(tokens: &Tokens, id: &'static str, content: Row) -> Stack {
    let content = content
        .width(FILL)
        .padding(CARD_TOP)
        .spacing(INSET)
        .align_items(Alignment::Center);
    glass(&tokens.panel_reading, content).id(id).width(FILL)
}

fn says(tokens: &Tokens, id: &'static str, words: &str) -> Stack {
    let words = text(TextRole::Body, tokens.text_muted, words);
    words_card(tokens, id, Row::new().role(Role::Status).child(words))
}

/// Nobody has reported anything.
fn none(tokens: &Tokens) -> Stack {
    let words = Column::new()
        .flex(1.0)
        .spacing(4.0)
        .child(text(
            TextRole::HeadingPage,
            tokens.text,
            msg::reports_none(),
        ))
        .child(paragraph(
            TextRole::Detail,
            tokens.text_muted,
            msg::reports_none_hint(),
        ));
    words_card(tokens, "reports-none", Row::new().child(words))
}

/// The lists did not load, and can be asked for again unless they are on
/// their way already.
fn failed(tokens: &Tokens, model: &ShellModel, color: Color, loading: bool) -> Stack {
    let words = paragraph(TextRole::Body, color, msg::reports_failed());
    let label = msg::common_try_again();
    let again = action(tokens, "reports-retry", Icon::Retry, label, false);
    let again = if loading {
        again.opacity(INERT).off()
    } else {
        again.on_click(model.command(Command::Reports(ReportCommand::Load)))
    };
    let content = Row::new().role(Role::Alert).child(
        Column::new()
            .flex(1.0)
            .spacing(INSET)
            .child(words.id("reports-failed-text").width(FILL))
            .child(again),
    );
    words_card(tokens, "reports-failed", content)
}
