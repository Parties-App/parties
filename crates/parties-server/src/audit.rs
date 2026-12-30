//! The audit log (`docs/architecture/07-server-management.md` section 6).
//!
//! Every administrative request that is carried out writes one entry, in the
//! transaction that makes its change: there is no change without its entry
//! and no entry without its change. A request that is refused writes none.
//! Automatic actions, such as the end of a timeout, and actions of the host
//! have no actor.
//!
//! An action of a local session (`partiesctl --local`, [`crate::local`])
//! names the member the session signed in as, like any other, and is told
//! apart from that member's own actions by its first change: the field
//! [`LOCAL_ORIGIN_FIELD`] with the value [`LOCAL_ORIGIN`]
//! ([`AuditChanges::into_vec`], [`AuditEntry::is_local`]). The wire schema
//! has no field of its own for where an action came from, and the list of
//! changes is what every reader of the log is shown.
//!
//! What an entry records is the wire schema's: the action is a
//! `parties_proto::v2::AuditAction` and the target one of its
//! `AuditTargetKind`s, so that `FetchAuditLog` sends entries as they are
//! stored. This module adds what the server needs to write them: the target
//! as a typed value with the name it had, and a collector of changes that
//! applies the bounds of the schema (16 changes, 256 characters a value),
//! says how much they leave out, and never takes a secret by value.
//!
//! No request edits or deletes an entry. The retention setting of the
//! server removes entries by age, never one by one.

use parties_perm::{ChannelId, RoleId, UserId};
use parties_proto::ids::{AuditEntryId, JoinCodeId, MessageId};
use parties_proto::limits::{MAX_AUDIT_CHANGES, MAX_AUDIT_VALUE_CHARS};
use parties_proto::v2;

pub use parties_proto::v2::AuditAction;

use crate::ids::{BanId, PluginNumber, ReportId};

/// What an audit entry is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AuditTarget {
    /// The server itself: its settings, the order of its roles or channels.
    Server,
    /// A channel or a category.
    Channel(ChannelId),
    /// A role.
    Role(RoleId),
    /// A member.
    Member(UserId),
    /// A chat message.
    Message(MessageId),
    /// A join code. Its identifier, never the code.
    JoinCode(JoinCodeId),
    /// A ban.
    Ban(BanId),
    /// A report. Its identifier and nothing of what it says or names.
    Report(ReportId),
    /// A plugin.
    Plugin(PluginNumber),
}

impl AuditTarget {
    /// The kind as the wire names it, and the identifier; 0 for the server.
    #[must_use]
    pub const fn to_wire(self) -> (v2::AuditTargetKind, u64) {
        match self {
            Self::Server => (v2::AuditTargetKind::Server, 0),
            Self::Channel(id) => (v2::AuditTargetKind::Channel, id.0),
            Self::Role(id) => (v2::AuditTargetKind::Role, id.0),
            Self::Member(id) => (v2::AuditTargetKind::Member, id.0),
            Self::Message(id) => (v2::AuditTargetKind::Message, id.0),
            Self::JoinCode(id) => (v2::AuditTargetKind::JoinCode, id.0),
            Self::Ban(id) => (v2::AuditTargetKind::Ban, id.0),
            Self::Report(id) => (v2::AuditTargetKind::Report, id.0),
            Self::Plugin(id) => (v2::AuditTargetKind::Plugin, id.0),
        }
    }

    /// Reads a stored or transmitted target. `None` for the unspecified
    /// kind and for one this version does not know.
    #[must_use]
    pub fn from_wire(kind: i32, id: u64) -> Option<Self> {
        Some(match v2::AuditTargetKind::try_from(kind).ok()? {
            v2::AuditTargetKind::Server => Self::Server,
            v2::AuditTargetKind::Channel => Self::Channel(ChannelId(id)),
            v2::AuditTargetKind::Role => Self::Role(RoleId(id)),
            v2::AuditTargetKind::Member => Self::Member(UserId(id)),
            v2::AuditTargetKind::Message => Self::Message(MessageId(id)),
            v2::AuditTargetKind::JoinCode => Self::JoinCode(JoinCodeId(id)),
            v2::AuditTargetKind::Ban => Self::Ban(BanId(id)),
            v2::AuditTargetKind::Report => Self::Report(ReportId(id)),
            v2::AuditTargetKind::Plugin => Self::Plugin(PluginNumber(id)),
            v2::AuditTargetKind::Unspecified => return None,
        })
    }
}

/// One changed value of an audit entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditChange {
    /// The name of the field in the wire schema, for example `name` or
    /// `permissions`.
    pub field: String,
    /// The value before, as text; empty when there was none.
    pub before: String,
    /// The value after, as text; empty when there is none.
    pub after: String,
    /// The value is a secret: the entry records that it changed, and both
    /// values are empty.
    pub secret: bool,
}

/// The field of the change that says how many values an entry has no room
/// for.
pub const LEFT_OUT_FIELD: &str = "left_out";

/// How many characters of a cut value say how much was cut.
const CUT_NOTE_CHARS: usize = 40;

/// A value of an audit entry in the length the schema allows. One that is
/// longer says how much of it is not there.
fn cut(value: &str) -> String {
    let len = value.chars().count();
    if len <= MAX_AUDIT_VALUE_CHARS {
        return value.to_owned();
    }
    let kept = MAX_AUDIT_VALUE_CHARS - CUT_NOTE_CHARS;
    let start: String = value.chars().take(kept).collect();
    format!("{start}\u{2026} ({} more characters)", len - kept)
}

/// Lists `items` in as many values as they need, and says how many of them
/// each value has.
fn in_values<T: ToString>(items: impl IntoIterator<Item = T>) -> Vec<(String, usize)> {
    let mut values: Vec<(String, usize)> = Vec::new();
    for item in items {
        let item = item.to_string();
        match values.last_mut() {
            Some((value, count))
                if value.chars().count() + 2 + item.chars().count() <= MAX_AUDIT_VALUE_CHARS =>
            {
                value.push_str(", ");
                value.push_str(&item);
                *count += 1;
            }
            _ => values.push((item, 1)),
        }
    }
    values
}

/// The changes of one audit entry, collected while a request is checked.
/// An entry lists at most [`MAX_AUDIT_CHANGES`] of them; the last one says
/// how many values there were besides ([`LEFT_OUT_FIELD`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AuditChanges {
    /// Each with the number of values it names.
    kept: Vec<(AuditChange, usize)>,
    /// How many values came after those.
    left_out: usize,
}

impl AuditChanges {
    /// No change yet.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            kept: Vec::new(),
            left_out: 0,
        }
    }

    fn push(&mut self, change: AuditChange, values: usize) {
        if self.kept.len() < MAX_AUDIT_CHANGES {
            self.kept.push((change, values));
        } else {
            self.left_out += values;
        }
    }

    fn push_plain(&mut self, field: &str, before: &str, after: &str, values: usize) {
        let change = AuditChange {
            field: field.to_owned(),
            before: cut(before),
            after: cut(after),
            secret: false,
        };
        self.push(change, values);
    }

    /// Records a value that was set where there was none before.
    pub fn set(&mut self, field: &str, after: impl ToString) {
        self.push_plain(field, "", &after.to_string(), 1);
    }

    /// Records values that were added to a list.
    pub fn added<T: ToString>(&mut self, field: &str, items: impl IntoIterator<Item = T>) {
        for (value, count) in in_values(items) {
            self.push_plain(field, "", &value, count);
        }
    }

    /// Records a value that was removed.
    pub fn removed(&mut self, field: &str, before: impl ToString) {
        self.push_plain(field, &before.to_string(), "", 1);
    }

    /// Records values that were taken out of a list.
    pub fn taken_out<T: ToString>(&mut self, field: &str, items: impl IntoIterator<Item = T>) {
        for (value, count) in in_values(items) {
            self.push_plain(field, &value, "", count);
        }
    }

    /// Records a change, unless the two values are equal.
    pub fn change<T: ToString + PartialEq>(&mut self, field: &str, before: &T, after: &T) {
        if before != after {
            self.push_plain(field, &before.to_string(), &after.to_string(), 1);
        }
    }

    /// Records that a secret changed, without either value.
    pub fn secret(&mut self, field: &str) {
        let change = AuditChange {
            field: field.to_owned(),
            before: String::new(),
            after: String::new(),
            secret: true,
        };
        self.push(change, 1);
    }

    /// Whether nothing was recorded.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.kept.is_empty()
    }

    /// The recorded changes of an action. One of a local session gets its
    /// mark as the first change.
    #[must_use]
    pub fn into_vec(mut self, is_local: bool) -> Vec<AuditChange> {
        let room = MAX_AUDIT_CHANGES - usize::from(is_local);
        if self.left_out > 0 || self.kept.len() > room {
            let more = self.kept.drain(room - 1..).map(|(_, values)| values);
            let left_out = self.left_out + more.sum::<usize>();
            self.push_plain(LEFT_OUT_FIELD, "", &left_out.to_string(), 1);
        }
        let mark = is_local.then(|| AuditChange {
            field: LOCAL_ORIGIN_FIELD.to_owned(),
            before: String::new(),
            after: LOCAL_ORIGIN.to_owned(),
            secret: false,
        });
        let kept = self.kept.into_iter().map(|(change, _)| change);
        mark.into_iter().chain(kept).collect()
    }
}

/// The field of the change that marks an action of a local session.
pub const LOCAL_ORIGIN_FIELD: &str = "origin";

/// The value of that change.
pub const LOCAL_ORIGIN: &str = "local";

/// One entry of the audit log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AuditEntry {
    /// The identifier. It is time-sortable, so it also says when the entry
    /// was written.
    pub id: AuditEntryId,
    /// Who acted; `None` for the server itself and for the host.
    pub actor: Option<UserId>,
    /// What was done.
    pub action: AuditAction,
    /// What it was done to.
    pub target: AuditTarget,
    /// The name the target had when the entry was written, so that the
    /// entry still reads after the target is gone. Empty for a message, a
    /// report and the server.
    pub target_name: String,
    /// The values that changed.
    pub changes: Vec<AuditChange>,
    /// The reason the actor gave; may be empty.
    pub reason: String,
}

impl AuditEntry {
    /// Whether the entry records an action of a local session.
    #[must_use]
    pub fn is_local(&self) -> bool {
        self.changes.first().is_some_and(|change| {
            change.field == LOCAL_ORIGIN_FIELD
                && change.after == LOCAL_ORIGIN
                && change.before.is_empty()
        })
    }

    /// The entry as `FetchAuditLog` sends it.
    #[must_use]
    pub fn to_wire(&self) -> v2::AuditEntry {
        let (kind, id) = self.target.to_wire();
        v2::AuditEntry {
            id: self.id.0,
            actor_id: self.actor.map_or(0, |actor| actor.0),
            action: self.action as i32,
            target: Some(v2::AuditTarget {
                kind: kind as i32,
                id,
                name: self.target_name.clone(),
            }),
            changes: self
                .changes
                .iter()
                .map(|change| v2::AuditChange {
                    field: change.field.clone(),
                    before: change.before.clone(),
                    after: change.after.clone(),
                    secret: change.secret,
                })
                .collect(),
            reason: self.reason.clone(),
        }
    }
}

/// The changes of an entry as the JSON text the database stores.
#[must_use]
pub fn changes_to_json(changes: &[AuditChange]) -> String {
    let list: Vec<serde_json::Value> = changes
        .iter()
        .map(|change| {
            let mut object = serde_json::Map::new();
            object.insert("field".to_owned(), change.field.as_str().into());
            object.insert("before".to_owned(), change.before.as_str().into());
            object.insert("after".to_owned(), change.after.as_str().into());
            if change.secret {
                object.insert("secret".to_owned(), true.into());
            }
            serde_json::Value::Object(object)
        })
        .collect();
    serde_json::Value::Array(list).to_string()
}

/// Reads [`changes_to_json`] back. `None` when the text is not a list of
/// such objects.
#[must_use]
pub fn changes_from_json(text: &str) -> Option<Vec<AuditChange>> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    value
        .as_array()?
        .iter()
        .map(|entry| {
            let text = |name: &str| Some(entry.get(name)?.as_str()?.to_owned());
            Some(AuditChange {
                field: text("field")?,
                before: text("before")?,
                after: text("after")?,
                secret: entry
                    .get("secret")
                    .and_then(serde_json::Value::as_bool)
                    .unwrap_or(false),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_round_trip_through_their_wire_form() {
        for target in [
            AuditTarget::Server,
            AuditTarget::Channel(ChannelId(3)),
            AuditTarget::Role(RoleId(4)),
            AuditTarget::Member(UserId(5)),
            AuditTarget::Message(MessageId(8)),
            AuditTarget::JoinCode(JoinCodeId(6)),
            AuditTarget::Ban(BanId(7)),
            AuditTarget::Report(ReportId(9)),
            AuditTarget::Plugin(PluginNumber(10)),
        ] {
            let (kind, id) = target.to_wire();
            assert_eq!(AuditTarget::from_wire(kind as i32, id), Some(target));
        }
        assert_eq!(AuditTarget::from_wire(0, 1), None);
        assert_eq!(AuditTarget::from_wire(99, 1), None);
    }

    #[test]
    fn changes_round_trip_and_equal_values_are_not_recorded() {
        let mut changes = AuditChanges::new();
        changes.change("name", &"a \"quoted\" name", &"b");
        changes.change("color", &7, &7);
        changes.set("role", 12);
        changes.removed("topic", "old");
        changes.secret("join_password");
        let changes = changes.into_vec(false);
        assert_eq!(changes.len(), 4);
        assert!(changes[3].secret);
        assert!(changes[3].before.is_empty() && changes[3].after.is_empty());
        let text = changes_to_json(&changes);
        assert_eq!(changes_from_json(&text), Some(changes));
        assert_eq!(changes_from_json("{}"), None);
        assert_eq!(changes_from_json(r#"[{"field":1}]"#), None);
    }

    fn numbered(count: usize) -> AuditChanges {
        let mut changes = AuditChanges::new();
        for index in 0..count {
            changes.set(&format!("field{index}"), index);
        }
        changes
    }

    #[test]
    fn the_mark_of_a_local_action_comes_first_and_survives_the_bound() {
        let entry = |changes| AuditEntry {
            id: AuditEntryId(1),
            actor: Some(UserId(5)),
            action: AuditAction::ServerUpdated,
            target: AuditTarget::Server,
            target_name: String::new(),
            changes,
            reason: String::new(),
        };
        assert!(!entry(numbered(40).into_vec(false)).is_local());
        let entry = entry(numbered(40).into_vec(true));
        assert!(entry.is_local());
        assert_eq!(entry.changes.len(), MAX_AUDIT_CHANGES);
        assert_eq!(entry.changes[0].field, LOCAL_ORIGIN_FIELD);
        assert_eq!(entry.changes[0].after, LOCAL_ORIGIN);
        assert_eq!(entry.changes[1].field, "field0");
        // It is in what a client is sent, and it comes back from the form
        // the database keeps.
        let wire = entry.to_wire();
        assert_eq!(wire.changes[0].field, "origin");
        assert_eq!(wire.changes[0].after, "local");
        let stored = changes_from_json(&changes_to_json(&entry.changes)).expect("readable");
        assert_eq!(stored, entry.changes);
    }

    #[test]
    fn an_entry_says_how_many_changes_it_has_no_room_for() {
        for (count, is_local, listed, left_out) in [
            (16, false, 16, None),
            (15, true, 15, None),
            (16, true, 14, Some("2")),
            (17, false, 15, Some("2")),
            (40, false, 15, Some("25")),
            (40, true, 14, Some("26")),
        ] {
            let mut changes = numbered(count).into_vec(is_local);
            assert!(changes.len() <= MAX_AUDIT_CHANGES);
            let last = changes.last().cloned().expect("a change");
            let said = (last.field == LEFT_OUT_FIELD).then_some(&last.after[..]);
            assert_eq!(said, left_out, "{count} {is_local}");
            changes.retain(|change| change.field.starts_with("field"));
            assert_eq!(changes.len(), listed, "{count} {is_local}");
        }
    }

    #[test]
    fn a_value_that_is_too_long_says_how_much_is_missing() {
        let value = |len: usize| {
            let mut changes = AuditChanges::new();
            changes.set("topic", "\u{e9}".repeat(len));
            changes.into_vec(false).remove(0).after
        };
        assert_eq!(value(256), "\u{e9}".repeat(256));
        let cut = value(1000);
        assert!(cut.chars().count() <= MAX_AUDIT_VALUE_CHARS);
        assert!(
            cut.ends_with("\u{e9}\u{2026} (784 more characters)"),
            "{cut}"
        );
        assert_eq!(cut.matches('\u{e9}').count() + 784, 1000);
    }

    #[test]
    fn a_list_takes_the_changes_it_needs_and_counts_what_is_left() {
        let ids = |count: u64| (0..count).map(|index| 100_000_000_000_000_000 + index);
        let mut changes = AuditChanges::new();
        changes.added("added", ids(100));
        changes.taken_out("removed", [7]);
        let changes = changes.into_vec(false);
        let listed: Vec<u64> = changes
            .iter()
            .filter(|change| change.field == "added")
            .flat_map(|change| change.after.split(", "))
            .map(|id| id.parse().expect("whole ids"))
            .collect();
        assert!(ids(100).eq(listed));
        let last = changes.last().expect("a change");
        assert_eq!((&last.field[..], &last.before[..]), ("removed", "7"));

        let mut changes = AuditChanges::new();
        changes.added("added", ids(1000));
        let mut changes = changes.into_vec(true);
        let last = changes.pop().expect("a change");
        assert_eq!(last.field, LEFT_OUT_FIELD);
        let said = changes.iter().skip(1);
        let said: usize = said.map(|change| change.after.split(", ").count()).sum();
        assert_eq!(said + last.after.parse::<usize>().expect("a number"), 1000);
    }
}
