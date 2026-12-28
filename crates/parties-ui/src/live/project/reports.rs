//! The page of the reports, and the one report that is opened.
//!
//! What a report quotes is text of other members, as in the chat: it is
//! shown as it is, with the places of its mentions as names.

use parties_perm::Permissions;
use parties_proto::ids::TimeSortableId;
use parties_proto::v2::{self, ChannelKind};

use super::super::source::PartyData;
use super::super::text;
use super::super::view::{ListedReports, ReportsPage};
use super::chat::{author_name, chat_permissions, shown_text_by};
use super::party::{PartyView, joined};
use crate::model::{
    KeptMessage, MessageNow, OpenedReport, ReportActions, ReportId, ReportList, ReportOutcome,
    ReportReason, ReportRow, Reports, SettledReport, UserId,
};
use crate::msg;

/// The longest excerpt of a text a list or a dialog is given, in
/// characters: more than the widest line of either holds.
const EXCERPT_MAX: usize = 300;

/// What one line says of a text: its start, without its line breaks.
fn one_line(text: &str) -> String {
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
        if line.chars().count() >= EXCERPT_MAX {
            break;
        }
    }
    line.chars().take(EXCERPT_MAX).collect()
}

/// What a message says in one line: its text, with names in the places of
/// its mentions, or its file or files where it has none.
pub(in crate::live) fn report_excerpt<'a>(
    text: &str,
    mut files: impl ExactSizeIterator<Item = &'a str>,
) -> String {
    let shown = one_line(text);
    if !shown.is_empty() {
        return shown;
    }
    match files.len() {
        0 => String::new(),
        1 => files.next().map(one_line).unwrap_or_default(),
        many => msg::report_files(many),
    }
}

/// When a report was made, in milliseconds since the Unix epoch: its id
/// says it.
fn made_at(id: u64) -> i64 {
    TimeSortableId::from_raw(id).map_or(0, |id| i64::try_from(id.unix_ms()).unwrap_or(i64::MAX))
}

/// "18:52", "Yesterday 22:14", or the date of an older day; and the same where
/// there is little room, which has no clock beside a day.
fn in_a_row(now_ms: i64, then_ms: i64) -> (String, String) {
    let clock = text::clock(then_ms);
    let day = match text::day_of(now_ms) - text::day_of(then_ms) {
        0 => clock,
        1 => {
            let day = msg::day_yesterday();
            return (msg::date_time(day, &clock), day.to_owned());
        }
        _ => text::date(then_ms),
    };
    (day.clone(), day)
}

/// "Today 18:52", "24 Dec 2026 18:52".
fn in_full(now_ms: i64, then_ms: i64) -> String {
    msg::date_time(&text::day_label(now_ms, then_ms), &text::clock(then_ms))
}

fn reason_of(report: &v2::Report) -> ReportReason {
    match v2::ReportReason::try_from(report.reason) {
        Ok(v2::ReportReason::Spam) => ReportReason::Spam,
        Ok(v2::ReportReason::Insults) => ReportReason::Insults,
        Ok(v2::ReportReason::Explicit) => ReportReason::Explicit,
        // One of a newer party is something else as well.
        Ok(v2::ReportReason::Other | v2::ReportReason::Unspecified) | Err(_) => ReportReason::Other,
    }
}

fn outcome_of(report: &v2::Report) -> Option<ReportOutcome> {
    match v2::ReportState::try_from(report.state) {
        Ok(v2::ReportState::DealtWith) => Some(ReportOutcome::DealtWith),
        Ok(v2::ReportState::Dismissed) => Some(ReportOutcome::Dismissed),
        Ok(v2::ReportState::Open | v2::ReportState::Unspecified) | Err(_) => None,
    }
}

/// The reports of the party in front, as far as its page holds them.
pub(super) fn reports(party: &PartyView<'_>) -> Reports {
    let held = party.view.admin.reports.page.as_ref();
    let Some(page) = held.filter(|page| page.party == party.party) else {
        return Reports::default();
    };
    let shown = Shown { party, page };
    Reports {
        state: page.state,
        stale: page.stale,
        loading: page.loading,
        open: shown.list(&page.open),
        settled: shown.list(&page.settled),
        shown: page.shown.as_ref().map(|report| shown.opened(report)),
    }
}

/// The page of a party, about to be shown.
struct Shown<'a> {
    party: &'a PartyView<'a>,
    page: &'a ReportsPage,
}

impl Shown<'_> {
    /// The record of somebody who is a member now. One the session does not
    /// mirror came with the reports, unless they have left since.
    fn member(&self, user: u64) -> Option<&v2::Member> {
        let data = self.party.data;
        data.member(user).or_else(|| {
            let listed = self.page.people.get(&user);
            listed.filter(|_| data.former.get(user).is_none())
        })
    }

    fn name(&self, user: u64) -> String {
        match self.member(user) {
            Some(member) => PartyData::name_of(member).to_owned(),
            None if self.has_left(user) => match self.party.data.former.get(user) {
                Some(name) => name.to_owned(),
                None => msg::member_former().to_owned(),
            },
            None => author_name(self.party.data, user),
        }
    }

    /// Whether somebody is known to be no member: of a party the session
    /// mirrors in part, one it has not heard of may be one.
    fn has_left(&self, user: u64) -> bool {
        let data = self.party.data;
        self.member(user).is_none() && (!data.members_partial || data.former.get(user).is_some())
    }

    /// What a message said, with names in the places of its mentions. A
    /// member it does mention and of whom nothing is known is said to be
    /// somebody; what only looks like a mention stays as it was written.
    fn text(&self, message: &v2::ReportedMessage) -> String {
        let data = self.party.data;
        let mentions = |id: u64| {
            let mentions = message.mentions.as_ref();
            mentions.is_some_and(|mentions| mentions.user_ids.contains(&id))
        };
        shown_text_by(&message.text, data, |id| {
            match (data.member_name(id), self.page.people.get(&id)) {
                ("", Some(member)) => PartyData::name_of(member).to_owned(),
                ("", None) if mentions(id) => author_name(data, id),
                (name, _) => name.to_owned(),
            }
        })
    }

    fn excerpt(&self, report: &v2::Report) -> String {
        match &report.message {
            Some(message) => {
                let files = message.attachment_names.iter().map(String::as_str);
                report_excerpt(&self.text(message), files)
            }
            None => one_line(&report.note),
        }
    }

    fn list(&self, list: &ListedReports) -> ReportList {
        ReportList {
            rows: list.rows.iter().map(|report| self.row(report)).collect(),
            has_older: list.has_older,
            loading_older: list.loading_older,
        }
    }

    fn row(&self, report: &v2::Report) -> ReportRow {
        let name = self.name(report.user_id);
        let (when, when_short) = in_a_row(self.party.now_ms, made_at(report.id));
        ReportRow {
            id: ReportId(report.id),
            avatar: self.party.data.avatar(report.user_id, &name),
            name,
            reason: reason_of(report),
            about_message: report.message.is_some(),
            excerpt: self.excerpt(report),
            when,
            when_short,
            by: match outcome_of(report) {
                Some(outcome) => outcome.by(&self.name(report.settled_by)),
                None => msg::reports_reported_by(&self.name(report.reporter_id)),
            },
        }
    }

    fn standing(&self, user: u64) -> String {
        match self.member(user).map(joined) {
            Some(since) if !since.is_empty() => msg::report_member_since(&since),
            None if self.has_left(user) => msg::report_not_member().to_owned(),
            _ => String::new(),
        }
    }

    fn opened(&self, report: &v2::Report) -> OpenedReport {
        let data = self.party.data;
        let now_ms = self.party.now_ms;
        let name = self.name(report.user_id);
        OpenedReport {
            id: ReportId(report.id),
            user: UserId(report.user_id),
            avatar: data.avatar(report.user_id, &name),
            name,
            standing: self.standing(report.user_id),
            reason: reason_of(report),
            reporter: self.name(report.reporter_id),
            when: in_full(now_ms, made_at(report.id)),
            channel: report.message.as_ref().map(|message| self.channel(message)),
            note: report.note.clone(),
            message: report.message.as_ref().map(|message| self.kept(message)),
            actions: self.actions(report),
            settled: outcome_of(report).map(|outcome| SettledReport {
                outcome,
                by: msg::report_settled_by(
                    &self.name(report.settled_by),
                    &in_full(
                        now_ms,
                        i64::try_from(report.settled_at_ms).unwrap_or(i64::MAX),
                    ),
                ),
            }),
            settling: self.page.settling.contains(&report.id),
            about_reader: report.user_id == data.user_id,
        }
    }

    fn kept(&self, message: &v2::ReportedMessage) -> KeptMessage {
        KeptMessage {
            text: self.text(message),
            files: message.attachment_names.clone(),
            now: self.message_now(message),
        }
    }

    /// The channel of a message, while the user sees it.
    fn channel_row(&self, message: &v2::ReportedMessage) -> Option<&v2::Channel> {
        let id = message.channel_id;
        self.party.data.channel(id, ChannelKind::Text)
    }

    fn channel(&self, message: &v2::ReportedMessage) -> String {
        match self.channel_row(message) {
            Some(channel) => format!("#{}", channel.name),
            None => msg::report_channel_hidden().to_owned(),
        }
    }

    fn message_now(&self, message: &v2::ReportedMessage) -> MessageNow {
        if self.channel_row(message).is_none() {
            MessageNow::Hidden
        } else if message.deleted || message.message_id == 0 {
            MessageNow::Deleted
        } else {
            MessageNow::There
        }
    }

    /// What the user may do. Of a settled report only the message is left
    /// to go to; nobody removes themself.
    fn actions(&self, report: &v2::Report) -> ReportActions {
        let data = self.party.data;
        let there = report
            .message
            .as_ref()
            .filter(|message| self.message_now(message) == MessageNow::There);
        let go_to_message = there.is_some();
        if outcome_of(report).is_some() {
            return ReportActions {
                go_to_message,
                ..ReportActions::default()
            };
        }
        let on_them = self
            .member(report.user_id)
            .filter(|member| member.user_id != data.user_id)
            .map(|member| data.actions_on(member))
            .unwrap_or_default();
        ReportActions {
            go_to_message,
            delete_message: there.is_some_and(|message| {
                chat_permissions(data, message.channel_id, self.party.now_ms)
                    .contains(Permissions::MANAGE_MESSAGES)
            }),
            kick: on_them.kick,
            ban: on_them.ban,
        }
    }
}
