//! What the party answered about reports.

use parties_core::{ChatError, RequestError};
use parties_proto::v2;

use super::super::super::effect::{
    ChatKey, Effect, LoadedReports, ReportAnswer, ReportAsk, ReportCall, ReportDone, ReportRows,
    SettledBy, wire_outcome,
};
use super::super::super::source::{PartyData, SessionKey, Sources};
use super::super::super::text;
use super::super::super::view::{ChatSeen, ReportsPage, ViewState, bound_reports};
use super::super::chat;
use super::is_open;
use crate::l10n::sentences;
use crate::model::{
    CenterView, Prompt, ReportDialog, ReportOutcome, ReportSubject, ReportsState, ToastKind,
};
use crate::msg;

pub(in super::super) fn settle(
    view: &mut ViewState,
    sources: &Sources,
    answer: ReportAnswer,
    now_ms: i64,
) -> Vec<Effect> {
    let ReportAnswer {
        session,
        party,
        number,
        done,
    } = answer;
    let data = data_of(sources, session);
    match done {
        ReportDone::Sent(result) => sent(view, number, result, now_ms),
        ReportDone::Loaded { shown, result } => {
            loaded(view, data, number, (shown, result), now_ms);
        }
        ReportDone::Older {
            settled,
            before,
            result,
        } => older(view, number, (settled, before), result, now_ms),
        ReportDone::Settled {
            report,
            outcome,
            result,
            now,
        } => settled(view, data, (number, report, outcome), (result, now), now_ms),
        ReportDone::WentTo {
            channel,
            message,
            opened,
            result,
        } => {
            let chat = ChatKey {
                session,
                party,
                channel,
            };
            return went_to(
                view,
                sources,
                (number, chat, message),
                (opened, result),
                now_ms,
            );
        }
        ReportDone::MessageDeleted { message, result } => {
            let gone = matches!(result, Ok(()) | Err(RequestError::NotFound { .. }));
            if gone && let Some(page) = view.admin.reports.page_of(number) {
                page.message_deleted(message);
            }
            if let Err(error) = result {
                view.failed(text::refused(msg::failed_delete_message(), &error), now_ms);
            }
        }
    }
    Vec::new()
}

fn data_of(sources: &Sources, session: SessionKey) -> Option<&PartyData> {
    let mut sessions = sources.sessions.iter();
    sessions
        .find(|source| source.key == session)
        .map(|source| &source.data)
}

/// The dialog closes, or says why the party did not take the report. One
/// that is not the dialog of this answer is left alone.
fn sent(view: &mut ViewState, number: u32, result: Result<(), RequestError>, now_ms: i64) {
    let is_its_dialog = view.admin.reports.dialog == number;
    let dialog = match &mut view.prompt {
        Some(Prompt::Report(dialog)) if is_its_dialog && dialog.sending => Some(dialog),
        _ => None,
    };
    match (result, dialog) {
        (Ok(()), dialog) => {
            if dialog.is_some() {
                view.prompt = None;
            }
            view.done(msg::report_sent(), now_ms);
        }
        (Err(error), Some(dialog)) => {
            dialog.sending = false;
            dialog.gone = matches!(error, RequestError::NotFound { .. });
            dialog.refused = Some(why_refused(dialog, &error));
        }
        (Err(error), None) => {
            view.failed(text::refused(msg::failed_send_report(), &error), now_ms);
        }
    }
}

/// Why a report was not taken. The party answers its three bounds (so many
/// at once, so many open ones of a member, so many in all) alike.
fn why_refused(dialog: &ReportDialog, error: &RequestError) -> String {
    match (error, dialog.subject) {
        (RequestError::LimitExceeded { .. }, _) => msg::report_refused_many().to_owned(),
        (RequestError::NotFound { .. }, ReportSubject::Message(_)) => {
            msg::report_refused_gone().to_owned()
        }
        (RequestError::NotFound { .. }, ReportSubject::Member(_)) => {
            msg::report_refused_person_gone(&dialog.name)
        }
        (error, _) => text::request_error_text(error),
    }
}

/// Takes what a listing brought into one of the lists.
fn take_rows(page: &mut ReportsPage, settled: bool, rows: ReportRows) {
    let ReportRows {
        mut rows,
        mut has_older,
        people,
    } = rows;
    bound_reports(&mut rows, &mut has_older);
    page.take_people(people);
    let list = page.list(settled);
    list.rows = rows;
    list.has_older = has_older;
}

fn loaded(
    view: &mut ViewState,
    data: Option<&PartyData>,
    number: u32,
    (asked, result): (Option<u64>, Result<LoadedReports, RequestError>),
    now_ms: i64,
) {
    let Some(page) = view.admin.reports.page_of(number) else {
        return;
    };
    page.loading = false;
    let notice = match result {
        Ok(found) => {
            page.state = ReportsState::Ready;
            page.stale = false;
            page.refused = false;
            let alone = found.shown;
            page.people.clear();
            take_rows(page, false, found.open);
            take_rows(page, true, found.settled);
            follow_shown(page, data, asked, alone)
        }
        Err(RequestError::PermissionDenied { .. }) => {
            *page = ReportsPage {
                state: ReportsState::Ready,
                refused: true,
                asked_for: page.asked_for,
                ..ReportsPage::new(page.number, page.party, page.session)
            };
            None
        }
        Err(error) => {
            page.not_loaded();
            // The page says it in place of its lists. Beside old ones a
            // notice says why.
            page.stale
                .then(|| failure(text::refused(msg::failed_load_reports(), &error)))
        }
    };
    if let Some((kind, words)) = notice {
        view.toast(kind, words, now_ms);
    }
}

/// The opened report as the party has it now: `alone` when neither list has
/// it. Returns what there is to say about it, once: that somebody else has
/// settled it, or that it is gone.
fn follow_shown(
    page: &mut ReportsPage,
    data: Option<&PartyData>,
    asked: Option<u64>,
    alone: Option<v2::Report>,
) -> Option<Notice> {
    let before = page.shown.take()?;
    let lists = page.open.rows.iter().chain(&page.settled.rows);
    let now = lists
        .cloned()
        .chain(alone)
        .find(|report| report.id == before.id);
    let Some(now) = now else {
        if asked == Some(before.id) {
            page.settling.remove(&before.id);
            return Some(failure(msg::error_gone().to_owned()));
        }
        // It was opened since, and the answer does not speak of it.
        page.shown = Some(before);
        return None;
    };
    let by_another = is_open(&before)
        && !is_open(&now)
        // The answer about the user's own outcome says it.
        && !page.settling.contains(&now.id)
        && data.is_some_and(|data| data.user_id != now.settled_by);
    let settled_by = now.settled_by;
    page.shown = Some(now);
    by_another.then(|| already_settled(data, settled_by, ""))
}

/// What a notice says of a report somebody else settled. `known` is what the
/// party called them. Nothing failed: the report is settled.
fn already_settled(data: Option<&PartyData>, user: u64, known: &str) -> Notice {
    let mirrored = data.map_or("", |data| data.member_name(user));
    let words = match [mirrored, known].into_iter().find(|name| !name.is_empty()) {
        Some(name) => msg::report_already_settled(name),
        None => msg::report_already_settled_unnamed().to_owned(),
    };
    (ToastKind::Done, words)
}

/// What a notice says, and as what.
type Notice = (ToastKind, String);

const fn failure(words: String) -> Notice {
    (ToastKind::Failed, words)
}

fn older(
    view: &mut ViewState,
    number: u32,
    (settled, before): (bool, u64),
    result: Result<ReportRows, RequestError>,
    now_ms: i64,
) {
    let Some(page) = view.admin.reports.page_of(number) else {
        return;
    };
    page.list(settled).loading_older = false;
    match result {
        Ok(found) => {
            // The list may have been loaded again meanwhile: the page goes
            // under the report it was asked for, or nowhere.
            if page.list(settled).rows.last().map(|last| last.id) == Some(before) {
                let mut rows = core::mem::take(&mut page.list(settled).rows);
                rows.extend(found.rows.into_iter().filter(|report| report.id < before));
                take_rows(page, settled, ReportRows { rows, ..found });
            }
        }
        Err(error) => view.failed(text::refused(msg::failed_load_reports(), &error), now_ms),
    }
}

fn settled(
    view: &mut ViewState,
    data: Option<&PartyData>,
    (number, report, outcome): (u32, u64, ReportOutcome),
    (result, now): (Result<(), RequestError>, Option<SettledBy>),
    now_ms: i64,
) {
    // Of a page that is closed only an outcome that did not count is spoken
    // of.
    let mut page = view.admin.reports.page_of(number);
    if let Some(page) = &mut page {
        page.settling.remove(&report);
    }
    let (kind, words) = match (result, now) {
        (Ok(()), _) => {
            if let Some(page) = page
                && let Some(open) = page.report(report)
            {
                let mine = v2::Report {
                    state: wire_outcome(outcome) as i32,
                    settled_by: data.map_or(0, |data| data.user_id),
                    settled_at_ms: u64::try_from(now_ms).unwrap_or(0),
                    ..open.clone()
                };
                page.take_settled(&mine);
            }
            return;
        }
        (Err(RequestError::Conflict { .. }), Some(SettledBy { report, name })) => {
            if let Some(page) = page {
                page.take_settled(&report);
            }
            already_settled(data, report.settled_by, &name)
        }
        (Err(RequestError::Conflict { .. }), None) => {
            let words = msg::report_already_settled_unnamed();
            (ToastKind::Done, words.to_owned())
        }
        (Err(RequestError::NotFound { .. }), _) => {
            if let Some(page) = page {
                page.forget(report);
            }
            failure(sentences(msg::failed_settle_report(), msg::error_gone()))
        }
        (Err(error), _) => failure(text::refused(msg::failed_settle_report(), &error)),
    };
    view.toast(kind, words, now_ms);
}

/// The engine has the message of a report in the window of its chat: the
/// chat comes on show in place of the page. For a user who has left the page
/// meanwhile nothing happens, and a chat that was opened for it is closed.
fn went_to(
    view: &mut ViewState,
    sources: &Sources,
    (number, chat, message): (u32, ChatKey, u64),
    (opened, result): (bool, Result<(), ChatError>),
    now_ms: i64,
) -> Vec<Effect> {
    if view.admin.reports.page_of(number).is_none() {
        // The one on show is the window's own to close, and one without the
        // message is closed already.
        if !opened || result.is_err() || chat::wanted_chat(view, sources) == Some(chat) {
            return Vec::new();
        }
        return vec![Effect::Reports(Box::new(ReportAsk {
            session: chat.session,
            party: chat.party,
            number,
            call: ReportCall::LeaveChat {
                channel: chat.channel,
            },
        }))];
    }
    if let Err(error) = result {
        view.failed(
            text::chat_refused(msg::failed_go_to_message(), &error),
            now_ms,
        );
        return Vec::new();
    }
    // Not `chat::select`: that takes a chat on show to its end.
    let effects = if chat::wanted_chat(view, sources) == Some(chat) {
        view.selected_channel.insert(chat.party, chat.channel);
        Vec::new()
    } else {
        chat::select(view, sources, chat.channel)
    };
    view.party_settings = None;
    view.center = CenterView::Chat;
    if view.chat_seen.is_none_or(|seen| seen.chat != chat) {
        // What the chat holds begins here, or the turn would take it for one
        // that comes on show and put the mark away again.
        view.chat_seen = Some(ChatSeen::new(chat));
        view.enter_chat(chat);
    }
    view.highlighted = Some(message);
    effects
}
