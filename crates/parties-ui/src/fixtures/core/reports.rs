//! Reports in the fixture core: one is taken at once and thrown away, and
//! those of the page are settled in memory.

use super::toast;
use crate::{
    commands::ReportCommand,
    fixtures::reports::show,
    model::{
        AuthorPicture, CenterView, Confirm, ConfirmAction, Delivery, MessageId, MessageNow,
        PartySettingsPage, Prompt, ReportActions, ReportDialog, ReportId, ReportOutcome,
        ReportSubject, ReportsState, SettledReport, ShellState, ToastKind, UserId,
    },
    msg,
};

pub(super) fn handle(state: &mut ShellState, command: ReportCommand) {
    match command {
        ReportCommand::Ask(subject) => ask(state, subject),
        ReportCommand::SetReason(reason) => {
            if let Some(Prompt::Report(dialog)) = &mut state.prompt
                && !dialog.sending
            {
                dialog.reason = Some(reason);
            }
        }
        // The lists of a fixture are there, and there is nothing older.
        ReportCommand::Load => {
            let page = &mut state.party_admin.reports;
            page.state = ReportsState::Ready;
            page.stale = false;
        }
        ReportCommand::LoadOlder { settled } => {
            let page = &mut state.party_admin.reports;
            if settled {
                page.settled.has_older = false;
            } else {
                page.open.has_older = false;
            }
        }
        ReportCommand::Show(report) => show(state, report),
        ReportCommand::GoToMessage(report) => {
            if state.party_admin.reports.shows(report) {
                state.party_settings = None;
                state.center = CenterView::Chat;
            }
        }
        ReportCommand::AskDeleteMessage(report) => {
            if state.party_admin.reports.shows(report) {
                let question = Confirm::delete_message(ConfirmAction::DeleteReported(report));
                state.prompt = Some(Prompt::Confirm(question));
            }
        }
        ReportCommand::Settle { report, outcome } => settle(state, report, outcome),
    }
}

fn ask(state: &mut ShellState, subject: ReportSubject) {
    state.chat.menu = None;
    state.party_admin.members.menu = None;
    let about = match subject {
        ReportSubject::Message(id) => reported_message(state, id),
        ReportSubject::Member(user) => {
            let mut rows = state.party_admin.members.rows.iter();
            rows.find(|row| row.user == user && !row.is_self)
                .map(|row| (user, row.name.clone(), row.avatar.clone(), String::new()))
        }
    };
    let Some((_, name, avatar, excerpt)) = about.filter(|_| state.party.access.takes_reports)
    else {
        return;
    };
    state.profile_card = None;
    state.prompt = Some(Prompt::Report(ReportDialog {
        subject,
        party: state.party.name.clone(),
        name,
        avatar,
        excerpt,
        about_owner: false,
        reason: None,
        note: String::new(),
        sending: false,
        refused: None,
        gone: false,
        connected: true,
    }));
}

type About = (UserId, String, crate::model::Avatar, String);

/// Who wrote a message that can be reported, and what it says.
fn reported_message(state: &ShellState, id: MessageId) -> Option<About> {
    let message = state.chat.message(id)?;
    let AuthorPicture::Member(avatar) = &message.avatar else {
        return None;
    };
    let theirs = !message.mine && message.delivery == Delivery::Sent;
    theirs.then(|| {
        (
            message.author_id,
            message.author.clone(),
            avatar.clone(),
            message.text.clone(),
        )
    })
}

/// "Send report": the fixture's party takes it at once.
pub(super) fn send(state: &mut ShellState, dialog: ReportDialog) {
    if dialog.can_send() {
        toast(state, ToastKind::Done, msg::report_sent());
    } else {
        state.prompt = Some(Prompt::Report(dialog));
    }
}

/// The message of the opened report is gone.
pub(super) fn delete_message(state: &mut ShellState, report: ReportId) {
    if let Some(shown) = &mut state.party_admin.reports.shown
        && shown.id == report
        && let Some(message) = &mut shown.message
    {
        message.now = MessageNow::Deleted;
        shown.actions.go_to_message = false;
        shown.actions.delete_message = false;
    }
}

fn settle(state: &mut ShellState, report: ReportId, outcome: ReportOutcome) {
    let me = state.me.name.clone();
    let page = &mut state.party_admin.reports;
    let Some(shown) = page.shown.as_mut().filter(|shown| shown.id == report) else {
        return;
    };
    let Some(at) = page.open.rows.iter().position(|row| row.id == report) else {
        return;
    };
    shown.actions = ReportActions {
        go_to_message: shown.actions.go_to_message,
        ..ReportActions::default()
    };
    let now = msg::date_time(msg::day_today(), "19:04");
    shown.settled = Some(SettledReport {
        outcome,
        by: msg::report_settled_by(&me, &now),
    });
    let mut row = page.open.rows.remove(at);
    row.by = outcome.by(&me);
    let place = page.settled.rows.partition_point(|other| other.id > row.id);
    page.settled.rows.insert(place, row);
    let access = &mut state.party.access;
    access.open_reports = access.open_reports.saturating_sub(1);
}

/// The opened report after something changed around it: the page may be left,
/// and the person gone.
pub(super) fn follow(state: &mut ShellState) {
    if state.party_settings != Some(PartySettingsPage::Reports) {
        state.party_admin.reports.shown = None;
    }
    let members = &state.party_admin.members.rows;
    if let Some(shown) = &mut state.party_admin.reports.shown
        && !members.iter().any(|row| row.user == shown.user)
    {
        shown.standing = msg::report_not_member().to_owned();
        shown.actions.kick = false;
        shown.actions.ban = false;
    }
}
