//! The saves of the party settings that are under way.

use crate::live::effect::{ChatCall, Effect, SettingsSave, Then};
use crate::live::source::Sources;
use crate::live::view::ViewState;
use crate::model::Licences;

/// The saves under way: at most one of the profile and one of a role in
/// each party. A second one is not sent meanwhile, for it would name a
/// revision the party has left behind, and the button is at rest. The name
/// and the topic of a channel have no button: Enter sends what was typed
/// since, and nothing that is on its way already.
///
/// A save begins with `CommitPartyProfile`, `SaveRole` or `CommitChannel`,
/// when there is something to send: the button of the bar, Enter in a name or
/// a topic, and in the description Enter with the key of commands. Whichever
/// it was, it ends
///
/// - at once when its request finds no place in the queue of the driver
///   ([`ViewState::not_asked`]);
/// - when the request fails, be it refused, out of time or without a
///   connection ([`Saves::failed`]);
/// - when the party has taken it ([`Saves::taken`]) and the window has the
///   revision the answer names, or a later one ([`Saves::follow`]). The
///   answer and the change come apart, in either order; where the party
///   found nothing to change there is only the answer. A role or a channel
///   that is gone has nothing to wait for, and neither has a party without a session:
///   its next one begins with all there is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Saves {
    under_way: Vec<Saving>,
    /// What ended since the fields were last told of it.
    ended: Vec<SaveEnded>,
    /// How many saves of channels there were.
    of_channels: u64,
}

/// A save that is over, and whether the party took it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaveEnded {
    pub party: u64,
    pub save: SettingsSave,
    pub is_taken: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Saving {
    party: u64,
    save: SettingsSave,
    /// The revision at which the party has it, once it said so.
    taken: Option<u64>,
}

impl Saves {
    pub fn of_the_profile(&self, party: u64) -> bool {
        self.of(party)
            .any(|saving| saving.save == SettingsSave::Profile)
    }

    /// Whether a role of the party is being saved, whichever it is.
    pub fn of_a_role(&self, party: u64) -> bool {
        self.of(party)
            .any(|saving| matches!(saving.save, SettingsSave::Role(_)))
    }

    /// The next save of a channel. Several of one channel may be under way, and
    /// each ends by itself.
    pub fn next_of_a_channel(&mut self, channel: u64) -> SettingsSave {
        self.of_channels += 1;
        let number = self.of_channels;
        SettingsSave::Channel { channel, number }
    }

    fn of(&self, party: u64) -> impl Iterator<Item = &Saving> {
        self.under_way
            .iter()
            .filter(move |saving| saving.party == party)
    }

    pub fn begin(&mut self, party: u64, save: SettingsSave) {
        let taken = None;
        self.under_way.push(Saving { party, save, taken });
    }

    /// The party has what was saved, at `revision`.
    pub fn taken(&mut self, party: u64, save: SettingsSave, revision: u64) {
        for saving in &mut self.under_way {
            if (saving.party, saving.save) == (party, save) {
                saving.taken = Some(revision);
            }
        }
    }

    /// The party does not have it.
    pub fn failed(&mut self, party: u64, save: SettingsSave) {
        let is_it = |saving: &mut Saving| (saving.party, saving.save) == (party, save);
        let failed = self.under_way.extract_if(.., is_it);
        self.ended.extend(failed.map(|saving| saving.ended(false)));
    }

    /// Ends the saves whose change the window has, and tells of all that ended
    /// since it was last asked.
    pub fn follow(&mut self, sources: &Sources) -> Vec<SaveEnded> {
        let is_over = |saving: &mut Saving| !saving.is_awaited(sources);
        let taken = self.under_way.extract_if(.., is_over);
        self.ended.extend(taken.map(|saving| saving.ended(true)));
        core::mem::take(&mut self.ended)
    }
}

impl Saving {
    const fn ended(self, is_taken: bool) -> SaveEnded {
        SaveEnded {
            party: self.party,
            save: self.save,
            is_taken,
        }
    }

    /// Whether the answer or the change has still to come.
    fn is_awaited(&self, sources: &Sources) -> bool {
        let Some(taken) = self.taken else {
            return true;
        };
        let Some(session) = sources.session_of(self.party) else {
            return false;
        };
        let here = match self.save {
            SettingsSave::Profile => Some(session.data.settings.revision),
            SettingsSave::Role(role) => (session.data.roles.get(role.0)).map(|role| role.revision),
            SettingsSave::Channel { channel, .. } => {
                (session.data.channels.get(channel)).map(|channel| channel.revision)
            }
        };
        here.is_some_and(|here| here < taken)
    }
}

impl ViewState {
    /// Nobody runs `effects`, and nothing will be said of them: what the
    /// window counts as under way because of them is not.
    pub fn not_asked(&mut self, effects: &[Effect]) {
        self.attaching.not_asked(effects);
        for effect in effects {
            self.own_camera.not_asked(self.camera.as_mut(), effect);
            match effect {
                Effect::Request(ask) => match ask.then {
                    Then::Saved(save) => self.admin.saves.failed(ask.party, save),
                    Then::Moved { number, .. } => self.moving.failed(number),
                    _ => {}
                },
                // Nobody is on the way into a room for it.
                Effect::JoinVoice(join) => self.room_presses.ended(join.number),
                // Nor out of one.
                Effect::LeaveVoice { .. } => self.room_presses.stays(),
                // The page of them offers to try again.
                Effect::ReadLicences => self.licences = Some(Licences::Failed),
                Effect::AskKey { request, .. } if self.keys.request() == Some(*request) => {
                    self.end_key_request();
                }
                Effect::LinkKeys {
                    connected: Some(party),
                    ..
                } => self.keys.touches.linking_ended(*party),
                Effect::RemoveKey { key } => {
                    self.keys.removing.retain(|removing| removing != key);
                }
                Effect::Reports(ask) => self.report_not_asked(ask),
                Effect::Plugins(ask) => self.plugins_not_asked(ask),
                Effect::Chat(ask) => {
                    if let ChatCall::Send { draft, .. } = &ask.call {
                        self.going_out.came_back(ask.chat, &draft.uploads);
                    }
                }
                _ => {}
            }
        }
    }
}
