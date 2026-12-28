//! Reporting and the page of the reports, on sources made by hand.

use std::{collections::BTreeMap, sync::Arc};

use parties_core::RequestError;
use parties_perm::Permissions;
use parties_proto::{ids::TimeSortableId, limits::MAX_REPORT_NOTE_CHARS};

use super::super::super::effect::{
    LoadedReports, Outcome, ReportAnswer, ReportDone, ReportRows, SettledBy,
};
use super::super::super::project::project;
use super::super::super::source::SessionKey;
use super::super::super::testing::{
    GENERAL, JONAS, ME, NOW, channel, chat as chat_of, data, member, message, one_party, role,
    table,
};
use super::super::super::view::ViewState;
use super::super::{chat_upkeep, pages_upkeep, route, settle};
use super::*;
use crate::commands::Command;
use crate::model::{MessageNow, OpenedReport, PartyId, Reports, ShellState, ToastKind};
use crate::msg;

mod dialog;
mod page;
mod under_way;

/// The message of Jonas that is reported.
const QUOTED: u64 = 900;
/// Somebody the session mirrors besides.
const ADA: u64 = 9;

/// A party that takes reports, in which the user reads and settles them.
fn reading() -> Sources {
    let mut sources = one_party();
    let party = data(&mut sources);
    party.reports.taken = true;
    party.reports.open = 2;
    party.server_permissions |= Permissions::MANAGE_REPORTS;
    party.members = table(
        vec![
            member(ME, "Mila"),
            member(JONAS, "Jonas"),
            member(ADA, "Ada"),
        ],
        |member| member.user_id,
    );
    let rows = vec![
        message(QUOTED, JONAS, "You idiot"),
        message(901, ME, "Stop"),
    ];
    party.chats.insert(GENERAL, chat_of(GENERAL, rows));
    let all_of_it = Permissions::VIEW_CHANNEL | Permissions::MANAGE_MESSAGES;
    moderates(&mut sources, all_of_it);
    sources
}

/// What the party lets the user do in the channel of the message.
fn moderates(sources: &mut Sources, permissions: Permissions) {
    let there = BTreeMap::from([(GENERAL, permissions)]);
    data(sources).channel_permissions = Arc::new(there);
}

fn on_party(sources: &Sources) -> ViewState {
    let mut view = ViewState::new(true, "Mila");
    view.front = Some(1);
    view.view = View::Party(PartyId(1));
    finish_turn(&mut view, sources);
    view
}

/// What every turn of the core ends with, and what it asks about reports.
fn finish_turn(view: &mut ViewState, sources: &Sources) -> Vec<ReportAsk> {
    let effects = pages_upkeep(view, sources);
    chat_upkeep(view, sources);
    asks(effects)
}

/// A turn of the core, and what it asks about reports.
fn go(view: &mut ViewState, sources: &Sources, command: Command) -> Vec<ReportAsk> {
    let mut asked = asks(route(view, sources, command, NOW));
    asked.extend(finish_turn(view, sources));
    asked
}

fn report(view: &mut ViewState, sources: &Sources, command: ReportCommand) -> Vec<ReportAsk> {
    go(view, sources, Command::Reports(command))
}

/// The calls about reports of an effect list.
fn asks(effects: Vec<Effect>) -> Vec<ReportAsk> {
    let calls = effects.into_iter().filter_map(|effect| match effect {
        Effect::Reports(ask) => Some(*ask),
        _ => None,
    });
    calls.collect()
}

/// The one call of a list, which there must be.
fn one(mut asks: Vec<ReportAsk>) -> ReportAsk {
    assert_eq!(asks.len(), 1, "{asks:?}");
    asks.remove(0)
}

/// The party answers `ask`. What the core asks about reports because of it.
fn answer(
    view: &mut ViewState,
    sources: &Sources,
    ask: &ReportAsk,
    done: ReportDone,
) -> Vec<ReportAsk> {
    let answer = ReportAnswer {
        session: ask.session,
        party: ask.party,
        number: ask.number,
        done,
    };
    let outcome = Outcome::Reports(Box::new(answer));
    asks(settle(view, sources, outcome, NOW))
}

fn wire(id: u64, about_message: bool) -> v2::Report {
    v2::Report {
        id,
        reporter_id: ADA,
        user_id: JONAS,
        reason: v2::ReportReason::Insults as i32,
        state: v2::ReportState::Open as i32,
        message: about_message.then(|| v2::ReportedMessage {
            message_id: QUOTED,
            channel_id: GENERAL,
            text: "You idiot".to_owned(),
            ..v2::ReportedMessage::default()
        }),
        ..v2::Report::default()
    }
}

fn settled_by(report: v2::Report, user: u64) -> v2::Report {
    v2::Report {
        state: v2::ReportState::DealtWith as i32,
        settled_by: user,
        settled_at_ms: NOW.unsigned_abs(),
        ..report
    }
}

fn rows(rows: Vec<v2::Report>, has_older: bool) -> ReportRows {
    ReportRows {
        rows,
        has_older,
        people: Vec::new(),
    }
}

fn loaded(open: Vec<v2::Report>, settled: Vec<v2::Report>) -> ReportDone {
    ReportDone::Loaded {
        shown: None,
        result: Ok(LoadedReports {
            open: rows(open, false),
            settled: rows(settled, false),
            shown: None,
        }),
    }
}

/// The page with a report of a message (21) and one of a person (20) open,
/// the first of them opened, and the call that loaded them.
fn page_with_reports(sources: &Sources) -> (ViewState, ReportAsk) {
    let mut view = on_party(sources);
    let open_page = Command::ShowPartySettings(PartySettingsPage::Reports);
    let ask = one(go(&mut view, sources, open_page));
    let open = vec![wire(21, true), wire(20, false)];
    answer(&mut view, sources, &ask, loaded(open, Vec::new()));
    report(&mut view, sources, ReportCommand::Show(Some(ReportId(21))));
    (view, ask)
}

fn page(view: &ViewState, sources: &Sources) -> Reports {
    shown(view, sources).party_admin.reports
}

fn shown(view: &ViewState, sources: &Sources) -> ShellState {
    project(sources, view, NOW)
}

fn opened_report(view: &ViewState, sources: &Sources) -> OpenedReport {
    page(view, sources).shown.expect("a report is opened")
}

fn ids(list: &crate::model::ReportList) -> Vec<u64> {
    list.rows.iter().map(|row| row.id.0).collect()
}

fn notices(view: &ViewState) -> Vec<(&str, ToastKind)> {
    let toasts = view.toasts.iter();
    toasts
        .map(|entry| (entry.toast.text.as_str(), entry.toast.kind.clone()))
        .collect()
}

fn dialog(view: &ViewState) -> &ReportDialog {
    match &view.prompt {
        Some(Prompt::Report(dialog)) => dialog,
        other => panic!("the dialog was expected, not {other:?}"),
    }
}

/// The dialog about the message of Jonas, with a reason.
fn ready_dialog(view: &mut ViewState, sources: &Sources) {
    let subject = ReportSubject::Message(MessageId(QUOTED));
    report(view, sources, ReportCommand::Ask(subject));
    report(
        view,
        sources,
        ReportCommand::SetReason(ReportReason::Insults),
    );
}

fn denied() -> RequestError {
    RequestError::PermissionDenied {
        missing: Permissions::MANAGE_REPORTS,
        rule: None,
        message: String::new(),
    }
}

fn not_found() -> RequestError {
    RequestError::NotFound {
        message: String::new(),
    }
}

fn conflict() -> RequestError {
    RequestError::Conflict {
        message: String::new(),
    }
}
