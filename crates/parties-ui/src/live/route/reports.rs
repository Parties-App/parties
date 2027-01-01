//! Reporting a message or a person, and the page of the reports.
//!
//! An answer of the party names the dialog or the page it is for
//! (`ReportsView`): once that is closed, or another is open in its place,
//! the answer changes nothing there and is only said.
//!
//! The page asks for its lists when it comes into view and when the number
//! of open reports is another than when it last asked, one load at a time:
//! once more when the number was another while they were on their way.
//! It asks again for as much as it holds, so that the place in the list
//! stays. While it is not in front, while the party cannot be reached, or
//! once the user may not read the reports, nothing is held of it but how much
//! that was: it asks for as much again when it is back.

use parties_core::ChatError;
use parties_perm::Permissions;
use parties_proto::text::report_note;
use parties_proto::v2::{self, ChannelKind, submit_report::Subject};

use super::super::effect::{Effect, ReportAsk, ReportCall};
use super::super::project::{author_name, chat_permissions, report_excerpt, shown_text};
use super::super::source::{PartyData, SessionSource, Sources};
use super::super::text;
use super::super::view::{ReportsPage, ViewState};
use super::{chat, front};
use crate::commands::ReportCommand;
use crate::model::{
    Confirm, ConfirmAction, MessageId, PartySettingsPage, Prompt, ReportDialog, ReportId,
    ReportOutcome, ReportReason, ReportSubject, ReportsState, UserId, View,
};

mod answers;
#[cfg(test)]
mod tests;

pub(super) use self::answers::settle;

/// A call of the open page.
fn call(page: &ReportsPage, call: ReportCall) -> Vec<Effect> {
    vec![Effect::Reports(Box::new(ReportAsk {
        session: page.session,
        party: page.party,
        number: page.number,
        call,
    }))]
}

pub(super) fn route(
    view: &mut ViewState,
    sources: &Sources,
    command: ReportCommand,
    now_ms: i64,
) -> Vec<Effect> {
    match command {
        ReportCommand::Ask(subject) => {
            ask(view, sources, subject);
            return Vec::new();
        }
        ReportCommand::SetReason(reason) => {
            if let Some(Prompt::Report(dialog)) = &mut view.prompt
                && !dialog.sending
            {
                dialog.reason = Some(reason);
            }
            return Vec::new();
        }
        _ => {}
    }
    let Some((_, session)) = front(view, sources) else {
        return Vec::new();
    };
    let data = &session.data;
    let Some(page) = &mut view.admin.reports.page else {
        return Vec::new();
    };
    match command {
        ReportCommand::Load if !page.loading => {
            // Lists that are there stay until the new ones come.
            if page.state != ReportsState::Ready {
                page.state = ReportsState::Loading;
            }
            load(page, data)
        }
        ReportCommand::LoadOlder { settled } => load_older(page, settled),
        ReportCommand::Show(report) => {
            page.shown = report.and_then(|ReportId(id)| page.report(id).cloned());
            Vec::new()
        }
        ReportCommand::GoToMessage(ReportId(report)) => match message_there(page, data, report) {
            Some((channel, message)) => call(page, ReportCall::GoTo { channel, message }),
            None => Vec::new(),
        },
        ReportCommand::AskDeleteMessage(report) => {
            if deletable(page, data, report.0, now_ms).is_some() {
                let question = Confirm::delete_message(ConfirmAction::DeleteReported(report));
                view.prompt = Some(Prompt::Confirm(question));
            }
            Vec::new()
        }
        ReportCommand::Settle { report, outcome } => settle_report(page, report.0, outcome),
        ReportCommand::Load | ReportCommand::Ask(_) | ReportCommand::SetReason(_) => Vec::new(),
    }
}

/// Opens the dialog, for what can be reported: somebody else, or a message
/// of somebody else that the party has.
fn ask(view: &mut ViewState, sources: &Sources, subject: ReportSubject) {
    view.close_menus();
    let Some((_, session)) = front(view, sources) else {
        return;
    };
    let data = &session.data;
    if !data.reports.taken {
        return;
    }
    let (user, name, excerpt) = match subject {
        ReportSubject::Message(MessageId(message)) => {
            let Some((_, _, Some(window))) = chat::shown(view, sources) else {
                return;
            };
            let Some(row) = window.message(message).filter(|row| {
                row.system.is_none()
                    && row.plugin_id.is_empty()
                    && row.key.server_id().is_some()
                    && row.author_id != data.user_id
            }) else {
                return;
            };
            let files = row.attachments.iter().map(|file| file.name.as_str());
            let excerpt = report_excerpt(&shown_text(&row.text, data), files);
            (row.author_id, author_name(data, row.author_id), excerpt)
        }
        ReportSubject::Member(UserId(user)) => {
            let listed = view
                .front
                .and_then(|party| view.admin.listed_member(party, user));
            let Some(member) = data.member(user).or(listed) else {
                return;
            };
            if user == data.user_id {
                return;
            }
            (user, PartyData::name_of(member).to_owned(), String::new())
        }
    };
    view.profile_card = None;
    view.admin.member_menu = None;
    view.admin.reports.dialog = view.admin.reports.next_number();
    view.prompt = Some(Prompt::Report(ReportDialog {
        subject,
        party: data.settings.name.clone(),
        about_owner: data.owner_id == user,
        avatar: data.avatar(user, &name),
        name,
        excerpt,
        reason: None,
        note: String::new(),
        sending: false,
        refused: None,
        gone: false,
        connected: data.connection.is_connected(),
    }));
}

/// "Send report". The dialog stays until the party has answered, and what
/// is written in it with it.
pub(super) fn send(
    view: &mut ViewState,
    sources: &Sources,
    mut dialog: ReportDialog,
) -> Vec<Effect> {
    let effects = match (front(view, sources), dialog.reason) {
        (Some((party, session)), Some(reason))
            if dialog.can_send() && session.data.connection.is_connected() =>
        {
            let note = match report_note(&dialog.note) {
                Ok(note) => note.into_owned(),
                // Composing its characters can make a full note longer.
                Err(error) => {
                    dialog.refused = Some(text::chat_error_text(&ChatError::Text(error)));
                    view.prompt = Some(Prompt::Report(dialog));
                    return Vec::new();
                }
            };
            dialog.sending = true;
            dialog.refused = None;
            vec![Effect::Reports(Box::new(ReportAsk {
                session: session.key,
                party,
                number: view.admin.reports.dialog,
                call: ReportCall::Send(v2::SubmitReport {
                    subject: Some(match dialog.subject {
                        ReportSubject::Message(MessageId(id)) => Subject::MessageId(id),
                        ReportSubject::Member(UserId(id)) => Subject::UserId(id),
                    }),
                    reason: wire_reason(reason) as i32,
                    note,
                }),
            }))]
        }
        _ => Vec::new(),
    };
    view.prompt = Some(Prompt::Report(dialog));
    effects
}

const fn wire_reason(reason: ReportReason) -> v2::ReportReason {
    match reason {
        ReportReason::Spam => v2::ReportReason::Spam,
        ReportReason::Insults => v2::ReportReason::Insults,
        ReportReason::Explicit => v2::ReportReason::Explicit,
        ReportReason::Other => v2::ReportReason::Other,
    }
}

/// Closes the small dialog. A report that is on its way keeps its own: the
/// answer has to find it.
pub(super) fn cancel_prompt(view: &mut ViewState) -> Vec<Effect> {
    super::plugins::adding::cancel(view);
    if !matches!(&view.prompt, Some(Prompt::Report(dialog)) if dialog.sending) {
        view.prompt = None;
    }
    Vec::new()
}

/// Asks for both lists, as many reports as are or were loaded.
fn load(page: &mut ReportsPage, data: &PartyData) -> Vec<Effect> {
    page.loading = true;
    page.behind = false;
    page.asked_for = data.reports.open;
    let (open, settled) = page.held();
    let load = ReportCall::Load {
        open,
        settled,
        shown: page.shown.as_ref().map(|shown| shown.id),
    };
    call(page, load)
}

fn load_older(page: &mut ReportsPage, settled: bool) -> Vec<Effect> {
    let list = page.list(settled);
    let before = match list.rows.last() {
        Some(last) if list.has_older && !list.loading_older => last.id,
        _ => return Vec::new(),
    };
    list.loading_older = true;
    call(page, ReportCall::Older { settled, before })
}

/// The opened report with this id. Nothing is done about one that is not
/// opened: nobody has read it.
fn opened(page: &ReportsPage, report: u64) -> Option<&v2::Report> {
    page.shown.as_ref().filter(|shown| shown.id == report)
}

/// Whether nobody has settled a report yet.
fn is_open(report: &v2::Report) -> bool {
    !matches!(
        v2::ReportState::try_from(report.state),
        Ok(v2::ReportState::DealtWith | v2::ReportState::Dismissed)
    )
}

/// The channel and the id of the message a report is about, while it is
/// there and the user sees the channel.
fn message_there(page: &ReportsPage, data: &PartyData, report: u64) -> Option<(u64, u64)> {
    let kept = opened(page, report)?.message.as_ref()?;
    let there = kept.message_id != 0
        && !kept.deleted
        && data.channel(kept.channel_id, ChannelKind::Text).is_some();
    there.then_some((kept.channel_id, kept.message_id))
}

/// The message of a report, when the user may delete it from there.
fn deletable(page: &ReportsPage, data: &PartyData, report: u64, now_ms: i64) -> Option<u64> {
    let (channel, message) = message_there(page, data, report)?;
    let may = chat_permissions(data, channel, now_ms).contains(Permissions::MANAGE_MESSAGES);
    (may && is_open(opened(page, report)?)).then_some(message)
}

/// Deletes the message of a report, once the user has said so.
pub(super) fn delete_message(
    view: &ViewState,
    session: &SessionSource,
    report: ReportId,
    now_ms: i64,
) -> Vec<Effect> {
    let page = view.admin.reports.page.as_ref();
    page.and_then(|page| {
        let message = deletable(page, &session.data, report.0, now_ms)?;
        Some(call(page, ReportCall::DeleteMessage(message)))
    })
    .unwrap_or_default()
}

fn settle_report(page: &mut ReportsPage, report: u64, outcome: ReportOutcome) -> Vec<Effect> {
    if !opened(page, report).is_some_and(is_open) || !page.settling.insert(report) {
        return Vec::new();
    }
    call(page, ReportCall::Settle { report, outcome })
}

/// The party whose reports the window shows, with its session: the page is
/// open, the party can be reached and the user may read them.
fn in_front<'a>(view: &ViewState, sources: &'a Sources) -> Option<(u64, &'a SessionSource)> {
    let shown = view.onboarding.is_none()
        && matches!(view.view, View::Party(_))
        && view.party_settings == Some(PartySettingsPage::Reports);
    let (party, session) = front(view, sources).filter(|_| shown)?;
    let data = &session.data;
    (data.connection.is_connected() && data.reads_reports()).then_some((party, session))
}

/// What the dialog and the page need after every turn: the dialog knows
/// whether the party can be reached; the page is filled when it comes into
/// view, follows the number of open reports, and holds nothing once it is
/// not the user's to read.
pub(super) fn upkeep(view: &mut ViewState, sources: &Sources) -> Vec<Effect> {
    let connected =
        front(view, sources).is_some_and(|(_, session)| session.data.connection.is_connected());
    if let Some(Prompt::Report(dialog)) = &mut view.prompt {
        dialog.connected = connected;
    }
    let Some((party, session)) = in_front(view, sources) else {
        view.admin.reports.leave_page();
        return Vec::new();
    };
    let reports = &mut view.admin.reports;
    let is_there = |page: &ReportsPage| page.party == party && page.session == session.key;
    if !reports.page.as_ref().is_some_and(is_there) {
        reports.leave_page();
        return load(reports.open_page(party, session.key), &session.data);
    }
    let Some(page) = &mut reports.page else {
        return Vec::new();
    };
    let changed = page.asked_for != session.data.reports.open;
    if page.loading {
        page.behind |= changed;
        return Vec::new();
    }
    if changed || page.behind {
        return load(page, &session.data);
    }
    Vec::new()
}
