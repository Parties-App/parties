//! Which channel the editor is about while the channels move, go and come.

use parties_core::RequestError;
use parties_perm::Permissions;
use parties_proto::v2::{self, ChannelKind};

use super::super::super::{pages_upkeep, route, settle};
use super::*;
use crate::commands::{AdminCommand, Command};
use crate::live::effect::{Answer, Ask, Effect, Outcome, PartyRequest, Then};
use crate::live::project::project;
use crate::live::testing::{GENERAL, LOBBY, NOW, channel, data, one_party, role, table};
use crate::live::view::Owned;
use crate::model::{OverrideState, PartyId, RoomId, View};

mod awaited;
mod texts;

const LOUNGE: u64 = LOBBY + 1000;
const QUIET: u64 = LOBBY + 2000;

struct Page {
    view: ViewState,
    sources: Sources,
}

impl Page {
    /// The page with the Lobby, which is the first and which nobody chose.
    fn open() -> Self {
        let mut sources = one_party();
        data(&mut sources).server_permissions = Permissions::ALL;
        let mut view = ViewState::new(true, "Mila");
        view.front = Some(1);
        view.view = View::Party(PartyId(1));
        let mut page = Self { view, sources };
        page.has(&[LOBBY, LOUNGE, QUIET]);
        page.does(Command::ShowPartySettings(PartySettingsPage::Channels));
        page.shows(LOBBY, "Lobby");
        page
    }

    fn types(&mut self, name: &str) {
        self.writes(|held| held.admin_channel_name = name.to_owned());
        self.turn();
    }

    /// What the toolkit holds of the fields is another text by now.
    fn writes(&mut self, change: impl FnOnce(&mut Owned)) {
        let mut seen = Owned::of(&project(&self.sources, &self.view, NOW));
        let mut now = seen.clone();
        change(&mut now);
        self.view.absorb(&mut seen, now);
    }

    fn does(&mut self, command: Command) -> Vec<Effect> {
        let effects = route(&mut self.view, &self.sources, command, NOW);
        pages_upkeep(&mut self.view, &self.sources);
        effects
    }

    /// The party has these rooms by now, in this order.
    fn has(&mut self, rooms: &[u64]) {
        let rows = rooms.iter().zip(1..).map(|(id, position)| v2::Channel {
            position,
            ..channel(*id, ChannelKind::Voice, name_of(*id))
        });
        let general = channel(GENERAL, ChannelKind::Text, "general");
        let rows = rows.chain([general]).collect();
        data(&mut self.sources).channels = table(rows, |row| row.id);
    }

    fn turn(&mut self) {
        pages_upkeep(&mut self.view, &self.sources);
    }

    /// The room in the editor, and the name in its field.
    #[track_caller]
    fn shows(&self, id: u64, name: &str) {
        let channels = project(&self.sources, &self.view, NOW).party_admin.channels;
        assert_eq!(
            (channels.selected, channels.name.as_str()),
            (room(id), name)
        );
    }

    fn allows(&mut self, id: u64, role: RoleId, permission: Permissions) -> Vec<Effect> {
        self.does(Command::Admin(AdminCommand::SetOverride {
            channel: room(id),
            role,
            permission,
            to: OverrideState::Allow,
        }))
    }

    fn select(&mut self, id: u64) {
        let select = AdminCommand::SelectAdminChannel(room(id));
        self.does(Command::Admin(select));
    }

    /// Enter in one of the fields: what is asked, when something is.
    fn commit(&mut self) -> Option<(Ask, v2::UpdateChannel)> {
        let effects = self.does(Command::Admin(AdminCommand::CommitChannel));
        let [Effect::Request(ask)] = effects.as_slice() else {
            assert_eq!(effects, []);
            return None;
        };
        let PartyRequest::UpdateChannel(update) = &ask.request else {
            panic!("not a channel: {:?}", ask.request);
        };
        Some(((**ask).clone(), update.clone()))
    }

    /// The same: which room gets which name.
    fn commits(&mut self) -> Vec<(u64, Option<String>)> {
        let update = self.commit().map(|(_, update)| update);
        let named = update.map(|update| (update.channel_id, update.name));
        named.into_iter().collect()
    }

    fn answers(&mut self, then: Then, result: Result<Answer, RequestError>) {
        let outcome = Outcome::Request {
            party: 1,
            failed: "Could not do it.".to_owned(),
            then,
            result,
        };
        settle(&mut self.view, &self.sources, outcome, NOW);
        self.turn();
    }

    /// "Create" in the dialog that names a new room.
    fn asks_for_a_room(&mut self) {
        self.does(Command::AskCreateChannel { voice: true });
        let prompt = self.view.prompt.as_mut().expect("the dialog");
        prompt.set_name("A new room".to_owned());
        assert_eq!(self.does(Command::AcceptPrompt).len(), 1);
    }

    /// The party says that it made this room.
    fn made(&mut self, id: u64) {
        let row = channel(id, ChannelKind::Voice, name_of(id));
        let made = Then::NewChannel { voice: true };
        self.answers(made, Ok(Answer::Channel(Some(row))));
    }

    /// Somebody changes the Lobby.
    fn lobby(&mut self, change: impl FnOnce(&mut v2::Channel)) {
        let party = data(&mut self.sources);
        let rows = party.channels.values().map(|row| v2::Channel::clone(row));
        let mut rows: Vec<_> = rows.collect();
        let lobby = rows.iter_mut().find(|row| row.id == LOBBY);
        let lobby = lobby.expect("the Lobby");
        change(lobby);
        lobby.revision += 1;
        party.channels = table(rows, |row| row.id);
        self.turn();
    }
}

const fn room(id: u64) -> AdminChannel {
    AdminChannel::Voice(RoomId(id))
}

fn name_of(room: u64) -> &'static str {
    match room {
        LOBBY => "Lobby",
        LOUNGE => "Lounge",
        _ => "Quiet",
    }
}

#[test]
fn the_channel_on_show_stays_when_another_comes_before_it() {
    let mut page = Page::open();
    page.has(&[LOUNGE, LOBBY]);
    page.turn();
    page.shows(LOBBY, "Lobby");
    assert_eq!(page.commits(), []);
    page.types("Foyer");
    assert_eq!(page.commits(), [(LOBBY, Some("Foyer".to_owned()))]);
}

/// The fields were filled when the settings opened, on another page.
#[test]
fn the_page_opens_with_the_texts_of_the_channel_it_shows() {
    let mut page = Page::open();
    page.does(Command::ClosePartySettings);
    page.view.admin.channel = None;
    page.does(Command::ShowPartySettings(PartySettingsPage::Overview));
    page.has(&[LOUNGE, LOBBY]);
    page.does(Command::ShowPartySettings(PartySettingsPage::Channels));
    page.shows(LOUNGE, "Lounge");
}

#[test]
fn what_was_typed_goes_with_its_channel() {
    let mut page = Page::open();
    page.types("Foyer");
    page.has(&[LOUNGE, QUIET]);
    // The press was on its way when the room went.
    assert_eq!(page.commits(), []);
    page.shows(LOUNGE, "Lounge");
    assert_eq!(page.commits(), []);

    // Nor is anything allowed in another channel.
    page.has(&[QUIET]);
    let permission = Permissions::CONNECT;
    let everyone = RoleId(data(&mut page.sources).everyone_role_id);
    assert_eq!(page.allows(LOUNGE, everyone, permission), []);
    page.shows(QUIET, "Quiet");
}

/// The party has these roles and `everyone`.
fn has_roles(page: &mut Page, roles: &[u64]) {
    let everyone = data(&mut page.sources).everyone_role_id;
    let rows = roles.iter().chain([&everyone]).map(|id| {
        let permissions = Permissions::EMPTY;
        role(*id, "a role", 1, permissions)
    });
    data(&mut page.sources).roles = table(rows.collect(), |role| role.id);
}

#[test]
fn what_is_open_for_a_channel_closes_with_it() {
    let mut page = Page::open();
    has_roles(&mut page, &[10, 11]);
    page.does(Command::Admin(AdminCommand::AddOverrideRole));
    page.view.open_list = Some(ListField::ChannelUserLimit);
    page.turn();
    assert!(page.view.prompt.as_ref().is_some_and(adds_an_override));
    assert_eq!(page.view.open_list, Some(ListField::ChannelUserLimit));
    page.has(&[LOUNGE]);
    page.turn();
    assert_eq!(page.view.prompt, None);
    assert_eq!(page.view.open_list, None);
}

#[test]
fn what_was_set_for_a_role_that_went_is_not_set_for_everyone() {
    let mut page = Page::open();
    has_roles(&mut page, &[10]);
    page.view.admin.extra_overrides = vec![RoleId(10)];
    page.view.admin.override_target = Some(RoleId(10));
    page.turn();
    assert_eq!(page.view.admin.override_target, Some(RoleId(10)));
    has_roles(&mut page, &[]);
    let permission = Permissions::CONNECT;
    assert_eq!(page.allows(LOBBY, RoleId(10), permission), []);
    // `everyone` is on show by now, and it is what the next press is for.
    assert_eq!(page.view.admin.override_target, None);
    let everyone = RoleId(data(&mut page.sources).everyone_role_id);
    assert_eq!(page.allows(LOBBY, everyone, permission).len(), 1);
}

/// A session that just began has no channels yet: none of them is gone.
#[test]
fn what_was_typed_stays_while_the_channels_are_not_here() {
    let mut page = Page::open();
    page.select(LOUNGE);
    page.types("Foyer");
    let here = data(&mut page.sources).clone();
    page.has(&[]);
    data(&mut page.sources).roles = table(Vec::new(), |role: &v2::Role| role.id);
    page.turn();
    *data(&mut page.sources) = here;
    page.turn();
    page.shows(LOUNGE, "Foyer");
}
