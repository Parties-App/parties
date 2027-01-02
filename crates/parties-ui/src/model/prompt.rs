//! The small dialogs of a party: a few fields, a code shown once, or a
//! question before something that cannot be taken back.

use super::{
    ActivityRef, AdminChannel, KeyKind, MessageId, NewJoinCode, PartyId, Picker, PluginDialog,
    ReportDialog, ReportId, RoleId, Secret, UserId,
};
use crate::msg;

/// A small dialog over the window. One is open at a time.
#[derive(Clone, Debug, PartialEq)]
pub enum Prompt {
    /// "Create a voice room" or "Create a text channel".
    CreateChannel(CreateChannel),
    RenameChannel(RenameChannel),
    /// A join code from the party menu: what it is to be, then, once the
    /// party made it, the code in full this once.
    JoinCode(NewJoinCode),
    Confirm(Confirm),
    /// People or roles to pick from: who gets a role, which roles a member
    /// holds.
    Pick(Picker),
    /// The name someone goes by in a party.
    Nickname(Nickname),
    /// A join link as a QR code, for a phone to scan.
    JoinQr(JoinQr),
    /// "Report this message", or a person.
    Report(ReportDialog),
    /// Where a plugin works, or the question before it is removed.
    Plugin(PluginDialog),
}

impl Prompt {
    /// The text of the name field, for the dialogs that have one.
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::CreateChannel(create) => Some(&create.name),
            Self::RenameChannel(rename) => Some(&rename.name),
            Self::Nickname(nickname) => Some(&nickname.name),
            // The search field of a list of people.
            Self::Pick(picker) if picker.searchable() => Some(&picker.search),
            // The note of a join code that is not made yet.
            Self::JoinCode(code) if !code.is_made() => Some(&code.note),
            Self::Report(report) => Some(&report.note),
            Self::JoinCode(_)
            | Self::Confirm(_)
            | Self::Pick(_)
            | Self::JoinQr(_)
            | Self::Plugin(_) => None,
        }
    }

    /// Puts `name` into the name field, where there is one.
    pub fn set_name(&mut self, name: String) {
        match self {
            Self::CreateChannel(create) => create.name = name,
            Self::RenameChannel(rename) => rename.name = name,
            Self::Nickname(nickname) => nickname.name = name,
            Self::Pick(picker) if picker.searchable() => picker.search = name,
            Self::JoinCode(code) if !code.is_made() => code.note = name,
            Self::Report(report) => report.set_note(name),
            Self::JoinCode(_)
            | Self::Confirm(_)
            | Self::Pick(_)
            | Self::JoinQr(_)
            | Self::Plugin(_) => {}
        }
    }

    /// Whether the answer to the dialog needs no party in front: it is about
    /// this device, or about a party the dialog holds. Any other acts on the
    /// party in front, or was opened from what the window shows of it.
    pub const fn stands_alone(&self) -> bool {
        match self {
            Self::Confirm(confirm) => confirm.action.stands_alone(),
            Self::Nickname(nickname) => matches!(nickname.of, NicknameOf::Own { .. }),
            Self::CreateChannel(_)
            | Self::RenameChannel(_)
            | Self::JoinCode(_)
            | Self::Pick(_)
            | Self::JoinQr(_)
            | Self::Report(_)
            | Self::Plugin(_) => false,
        }
    }
}

/// What "Create a voice room" and "Create a text channel" hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateChannel {
    /// A voice room, or else a text channel.
    pub voice: bool,
    /// The text in the name field.
    pub name: String,
    /// How many people fit, ready to show: "No limit". Voice rooms only.
    pub user_limit: String,
    /// Only chosen roles can read it. Text channels only.
    pub private: bool,
}

impl CreateChannel {
    pub fn new(voice: bool) -> Self {
        Self {
            voice,
            name: String::new(),
            user_limit: msg::room_no_limit().to_owned(),
            private: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenameChannel {
    pub channel: AdminChannel,
    /// The text in the name field.
    pub name: String,
}

/// A join code shown as a QR code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoinQr {
    /// The link the picture holds: the join code in its other spelling,
    /// with the address, the party's key and the secret.
    pub link: Secret<String>,
    /// The party it lets into.
    pub party: String,
    /// How often the code works and until when, as the view of the code
    /// says it ([`NewJoinCode::validity`]).
    pub validity: String,
}

/// Whose name in a party a dialog changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NicknameOf {
    /// A member of the party in view, renamed by someone who may.
    Member { user: UserId, current: String },
    /// The user themself, in one of their parties.
    Own { party: PartyId, party_name: String },
}

/// The dialog that changes the name someone goes by in a party.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Nickname {
    pub of: NicknameOf,
    /// The text in the name field.
    pub name: String,
}

impl Nickname {
    pub fn title(&self) -> String {
        match &self.of {
            NicknameOf::Member { current, .. } => msg::nickname_title(current),
            NicknameOf::Own { party_name, .. } => msg::nickname_title_own(party_name),
        }
    }

    /// The line under the field: what an empty field means.
    pub fn hint(&self) -> &'static str {
        match self.of {
            NicknameOf::Member { .. } => msg::nickname_hint(),
            NicknameOf::Own { .. } => msg::nickname_hint_own(),
        }
    }
}

/// A question before something that cannot be taken back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Confirm {
    pub action: ConfirmAction,
    /// "Kick Maks?"
    pub title: String,
    /// What follows from it, in a sentence or two.
    pub body: String,
    /// The word on the button that goes through with it: "Kick".
    pub accept: String,
}

impl Confirm {
    /// "Leave party" while the party can be reached: the party ends the
    /// membership, then this device forgets the party.
    pub fn leave(party: &str) -> Self {
        Self {
            action: ConfirmAction::LeaveParty,
            title: msg::confirm_leave_title(party),
            body: msg::confirm_leave_body(party),
            accept: msg::confirm_leave().to_owned(),
        }
    }

    /// "Leave party" while the party cannot be reached: nothing can end the
    /// membership, so only this device forgets the party.
    pub fn leave_unreachable(id: PartyId, party: &str) -> Self {
        Self {
            action: ConfirmAction::ForgetParty(id),
            title: msg::confirm_leave_title(party),
            body: msg::confirm_leave_unreachable_body(party),
            accept: msg::confirm_leave_unreachable().to_owned(),
        }
    }

    /// "Remove from this device" of a card of Home.
    pub fn forget(id: PartyId, party: &str) -> Self {
        Self {
            action: ConfirmAction::ForgetParty(id),
            title: msg::confirm_forget_title(party),
            body: msg::confirm_forget_body(party),
            accept: msg::common_remove().to_owned(),
        }
    }
}

impl Confirm {
    /// "Remove" of a key of "Your keys": the parties stop taking the key,
    /// and this device forgets it.
    pub fn remove_key(key: u32, name: &str, kind: KeyKind) -> Self {
        let body = match kind {
            KeyKind::Passkey => msg::confirm_remove_passkey_body(),
            KeyKind::HardwareKey => msg::confirm_remove_hardware_key_body(),
        };
        Self {
            action: ConfirmAction::RemoveKey(key),
            title: msg::confirm_remove_key_title(name),
            body: body.to_owned(),
            accept: msg::common_remove().to_owned(),
        }
    }

    /// "Delete message": there is no way back for one.
    pub fn delete_message(action: ConfirmAction) -> Self {
        Self {
            action,
            title: msg::delete_message_title().to_owned(),
            body: msg::delete_message_body().to_owned(),
            accept: msg::common_delete().to_owned(),
        }
    }

    /// "Use another identity": the key leaves this device, and with it
    /// every membership unless its recovery phrase is kept.
    pub fn use_another_identity() -> Self {
        Self {
            action: ConfirmAction::RemoveIdentity,
            title: msg::confirm_identity_title().to_owned(),
            body: msg::confirm_identity_body().to_owned(),
            accept: msg::confirm_identity().to_owned(),
        }
    }

    /// The question before the first page of a plugin of `party`: who made it,
    /// as they call themselves, and what it will see.
    pub fn open_activity(activity: ActivityRef, (name, party): (&str, &str), maker: &str) -> Self {
        let about = msg::activities_trust_body(name, maker);
        Self {
            action: ConfirmAction::OpenActivity(activity),
            title: msg::activities_trust_title(name, party),
            body: format!("{about}\n{}", msg::activities_trust_once()),
            accept: msg::activities_open().to_owned(),
        }
    }

    /// "Restart to update" while the user is in a voice room: a restart
    /// ends the call, and only they decide that.
    pub fn restart_in_a_call(version: &str) -> Self {
        Self {
            action: ConfirmAction::RestartToUpdate,
            title: msg::confirm_update_title().to_owned(),
            body: msg::confirm_update_body(version),
            accept: msg::confirm_update().to_owned(),
        }
    }
}

/// What a [`Confirm`] goes through with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConfirmAction {
    /// Restart into the update that is ready, out of a call.
    RestartToUpdate,
    /// Remove the identity from this device: "Use another identity".
    RemoveIdentity,
    /// Take a passkey or a hardware key out of the identity's keys.
    RemoveKey(u32),
    /// Leave the party in view: the party ends the membership, and the
    /// party is taken off this device's list.
    LeaveParty,
    /// End an activity for everybody in its channel.
    EndActivity(ActivityRef),
    /// Open the page of an activity of a plugin the user said nothing of yet.
    OpenActivity(ActivityRef),
    /// Take a party off this device's list only. The membership stays.
    ForgetParty(PartyId),
    Kick(UserId),
    Ban(UserId),
    DeleteRole(RoleId),
    DeleteChannel(AdminChannel),
    /// Delete a message of the chat in view.
    DeleteMessage(MessageId),
    /// Delete the message an opened report is about, wherever it is.
    DeleteReported(ReportId),
}

impl ConfirmAction {
    /// See [`Prompt::stands_alone`].
    const fn stands_alone(self) -> bool {
        match self {
            Self::RestartToUpdate
            | Self::RemoveIdentity
            | Self::RemoveKey(_)
            | Self::OpenActivity(_)
            | Self::ForgetParty(_) => true,
            Self::LeaveParty
            | Self::EndActivity(_)
            | Self::Kick(_)
            | Self::Ban(_)
            | Self::DeleteRole(_)
            | Self::DeleteChannel(_)
            | Self::DeleteMessage(_)
            | Self::DeleteReported(_) => false,
        }
    }
}
