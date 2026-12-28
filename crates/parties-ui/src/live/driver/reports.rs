//! The calls about reports.

use std::collections::BTreeSet;

use parties_core::{ChatError, Engine, Request, RequestError, SessionHandle, SessionState};
use parties_proto::limits::{MAX_MEMBER_LOOKUP, REPORT_PAGE};
use parties_proto::v2;

use super::super::effect::{
    LoadedReports, Outcome, ReportAnswer, ReportAsk, ReportCall, ReportDone, ReportRows, SettledBy,
    wire_outcome,
};
use super::super::limits::{MAX_PAGE_ROWS, MAX_REPORT_PEOPLE};
use super::super::source::SessionKey;
use super::super::view::bound_reports;
use super::{Shared, lock};

#[cfg(test)]
mod tests;
mod ways;

pub(super) use self::ways::Ways;

impl Shared {
    /// Runs a call about reports. One about a session that is gone has
    /// failed, and of one that nobody waits for nothing is said.
    pub(super) async fn reports(&self, engine: &Engine, ask: ReportAsk) -> Option<Outcome> {
        let handle = Self::handle(engine, ask.session);
        let there = || handle.as_ref().ok_or(RequestError::NoSuchSession);
        let done = match ask.call {
            ReportCall::Send(report) => ReportDone::Sent(request(there(), report).await),
            ReportCall::Load {
                open,
                settled,
                shown,
            } => ReportDone::Loaded {
                shown,
                result: match there() {
                    Ok(handle) => load(handle, (open, settled), shown).await,
                    Err(error) => Err(error),
                },
            },
            ReportCall::Older { settled, before } => ReportDone::Older {
                settled,
                before,
                result: match there() {
                    Ok(handle) => list(handle, settled, before, 1).await,
                    Err(error) => Err(error),
                },
            },
            ReportCall::Settle { report, outcome } => {
                let settle = v2::SettleReport {
                    report_id: report,
                    outcome: wire_outcome(outcome) as i32,
                };
                let result = request(there(), settle).await;
                let now = match (&result, there()) {
                    (Err(RequestError::Conflict { .. }), Ok(handle)) => {
                        settled_by(handle, report).await
                    }
                    _ => None,
                };
                ReportDone::Settled {
                    report,
                    outcome,
                    result,
                    now,
                }
            }
            ReportCall::GoTo { channel, message } => {
                let (opened, result) = match there() {
                    Ok(handle) => {
                        let chat = (ask.session, channel);
                        let was_open = handle.state().chats.get(channel).is_some();
                        let opened = lock(&self.ways).begin(chat, !was_open);
                        let went = go_to(handle, channel, message).await;
                        if lock(&self.ways).end(chat, went.is_ok()) {
                            self.leave_chat(handle, ask.session, channel).await;
                        }
                        (opened, went)
                    }
                    Err(error) => (false, Err(ChatError::Request(error))),
                };
                ReportDone::WentTo {
                    channel,
                    message,
                    opened,
                    result,
                }
            }
            ReportCall::LeaveChat { channel } => {
                let nobody_waits = lock(&self.ways).leave((ask.session, channel));
                if let Some(handle) = handle.as_ref().filter(|_| nobody_waits) {
                    self.leave_chat(handle, ask.session, channel).await;
                }
                return None;
            }
            ReportCall::DeleteMessage(message) => {
                let delete = v2::DeleteMessage {
                    message_id: message,
                };
                ReportDone::MessageDeleted {
                    message,
                    result: request(there(), delete).await,
                }
            }
        };
        Some(Outcome::Reports(Box::new(ReportAnswer {
            session: ask.session,
            party: ask.party,
            number: ask.number,
            done,
        })))
    }

    /// Closes a chat that was opened for a message: only the one the window
    /// shows stays open, and one with files on their way to a draft, which
    /// closing would cancel.
    async fn leave_chat(&self, handle: &SessionHandle, session: SessionKey, channel: u64) {
        let wanted = *self.chat_wanted.borrow();
        let on_show = wanted.is_some_and(|chat| (chat.session, chat.channel) == (session, channel));
        let sends_files =
            (handle.state().chats.get(channel)).is_some_and(|chat| !chat.uploads.is_empty());
        if !on_show && !sends_files {
            handle.close_chat(channel).await;
        }
    }
}

/// Moves the chat of a channel to a message. The chat is opened for it.
async fn go_to(handle: &SessionHandle, channel: u64, message: u64) -> Result<(), ChatError> {
    handle.open_chat(channel).await?;
    handle.jump_to_message(channel, message).await
}

async fn request<R: Request>(
    handle: Result<&SessionHandle, RequestError>,
    request: R,
) -> Result<(), RequestError> {
    handle?.request(request).await.map(|_| ())
}

/// Both lists, at least as many reports of each as were loaded, and the
/// opened report where neither has it.
async fn load(
    handle: &SessionHandle,
    (open, settled): (usize, usize),
    shown: Option<u64>,
) -> Result<LoadedReports, RequestError> {
    // In this order a report that is settled between the two is in both, and
    // never in neither.
    let mut open = list(handle, false, 0, open).await?;
    let settled = list(handle, true, 0, settled).await?;
    open.rows
        .retain(|report| settled.rows.iter().all(|other| other.id != report.id));
    let has = |id: u64| {
        let mut rows = open.rows.iter().chain(&settled.rows);
        rows.any(|report| report.id == id)
    };
    let alone = match shown.filter(|id| !has(*id)) {
        Some(id) => match one(handle, false, id).await? {
            Some(report) => Some(report),
            None => one(handle, true, id).await?,
        },
        None => None,
    };
    open.people.extend(people(handle, alone.as_slice()).await);
    Ok(LoadedReports {
        open,
        settled,
        shown: alone,
    })
}

/// The reports of a list before `before`, and who they name.
async fn list(
    handle: &SessionHandle,
    settled: bool,
    before: u64,
    wanted: usize,
) -> Result<ReportRows, RequestError> {
    let mut found = pages(settled, before, wanted, |page| handle.fetch(page)).await?;
    found.people = people(handle, &found.rows).await;
    Ok(found)
}

/// The reports of a list before `before` (0 for the newest): at least one
/// page of them, and pages until `wanted` are there or the list ends. No
/// list is longer than [`MAX_PAGE_ROWS`], whatever the party answers.
async fn pages<F>(
    settled: bool,
    before: u64,
    wanted: usize,
    fetch: impl Fn(v2::ListReports) -> F,
) -> Result<ReportRows, RequestError>
where
    F: Future<Output = Result<v2::ReportPage, RequestError>>,
{
    let wanted = wanted.min(MAX_PAGE_ROWS);
    let mut found = ReportRows::default();
    let mut before_id = before;
    loop {
        let left = u32::try_from(wanted.saturating_sub(found.rows.len())).unwrap_or(u32::MAX);
        let limit = left.clamp(REPORT_PAGE.default, REPORT_PAGE.max);
        let mut page = fetch(v2::ListReports {
            before_id,
            limit,
            settled,
        })
        .await?;
        // One that brings more than it was asked for has older ones.
        let most = usize::try_from(limit).unwrap_or(usize::MAX);
        let is_cut = page.reports.len() > most;
        page.reports.truncate(most);
        // A listing goes back in time: one that does not would never end.
        let oldest = page.reports.last().map(|report| report.id);
        let goes_on = oldest.filter(|id| before_id == 0 || *id < before_id);
        found.rows.extend(page.reports);
        found.has_older = (is_cut || !page.reached_end) && goes_on.is_some();
        match goes_on {
            Some(oldest) if found.has_older && found.rows.len() < wanted => before_id = oldest,
            _ => break,
        }
    }
    bound_reports(&mut found.rows, &mut found.has_older);
    Ok(found)
}

/// One report by its id, when it is in that list.
async fn one(
    handle: &SessionHandle,
    settled: bool,
    id: u64,
) -> Result<Option<v2::Report>, RequestError> {
    let page = v2::ListReports {
        before_id: id.saturating_add(1),
        limit: 1,
        settled,
    };
    let page = handle.fetch(page).await?;
    Ok(page.reports.into_iter().find(|report| report.id == id))
}

/// Who settled a report the user could not settle any more.
async fn settled_by(handle: &SessionHandle, id: u64) -> Option<SettledBy> {
    let report = one(handle, true, id).await.ok()??;
    let state = handle.state();
    let member = state.members.get(report.settled_by);
    let name = member
        .map(|member| SessionState::member_name(member))
        .or_else(|| state.former.get(report.settled_by))
        .unwrap_or_default()
        .to_owned();
    Some(SettledBy { report, name })
}

/// The members the reports name whom the session does not mirror: it holds
/// all of a small party. Without them their names are missing, which is no
/// reason to show no reports.
async fn people(handle: &SessionHandle, reports: &[v2::Report]) -> Vec<v2::Member> {
    let state = handle.state();
    if !state.members_partial {
        return Vec::new();
    }
    let unknown = unknown_people(reports, |id| {
        state.members.get(id).is_some() || state.former.get(id).is_some()
    });
    let mut found = Vec::new();
    for ids in unknown.chunks(MAX_MEMBER_LOOKUP) {
        let lookup = v2::ListMembers {
            user_ids: ids.to_vec(),
            ..v2::ListMembers::default()
        };
        match handle.fetch(lookup).await {
            Ok(page) => {
                let asked = |member: &v2::Member| ids.contains(&member.user_id);
                found.extend(page.members.into_iter().filter(asked).take(ids.len()));
            }
            Err(_) => break,
        }
    }
    found
}

/// Whom `reports` name that nobody knows yet, each once and at most
/// [`MAX_REPORT_PEOPLE`]: first those they are about, by and settled by,
/// then those the messages mention.
fn unknown_people(reports: &[v2::Report], is_known: impl Fn(u64) -> bool) -> Vec<u64> {
    let named = reports
        .iter()
        .flat_map(|report| [report.user_id, report.reporter_id, report.settled_by]);
    let mentioned = reports
        .iter()
        .filter_map(|report| report.message.as_ref()?.mentions.as_ref())
        .flat_map(|mentions| mentions.user_ids.iter().copied());
    let mut seen = BTreeSet::new();
    named
        .chain(mentioned)
        .filter(|id| *id != 0 && !is_known(*id) && seen.insert(*id))
        .take(MAX_REPORT_PEOPLE)
        .collect()
}
