//! Which channel the editor is about while the channels move, go and come.

use parties_proto::v2::{self, ChannelKind};

use super::super::super::{pages_upkeep, route};
use super::*;
use crate::commands::{AdminCommand, Command};
use crate::live::effect::{Effect, PartyRequest};
use crate::live::testing::{GENERAL, LOBBY, NOW, channel, data, one_party, role, table};
use crate::model::{OverrideState, PartyId, RoomId, View};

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
        data(&mut sources).server_permissions = parties_perm::Permissions::ALL;
        let mut view = ViewState::new(true, "Mila");
        view.front = Some(1);
        view.view = View::Party(PartyId(1));
        let mut page = Self { view, sources };
        page.has(&[LOBBY, LOUNGE, QUIET]);
        page.does(Command::ShowPartySettings(PartySettingsPage::Channels));
        assert_eq!(page.on_show(), (Some(room(LOBBY)), "Lobby"));
        page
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

    /// The channel in the editor, and the name in its field.
    fn on_show(&self) -> (Option<AdminChannel>, &str) {
        let data = &self.sources.sessions[0].data;
        let channel = admin_channel(data, &self.view);
        (channel, &self.view.admin.channel_name)
    }

    /// The name of the channel field is saved: which room gets which name.
    fn commits(&mut self) -> Vec<(u64, Option<String>)> {
        let effects = self.does(Command::Admin(AdminCommand::CommitChannel));
        let updates = effects.iter().map(|effect| match effect {
            Effect::Request(ask) => match &ask.request {
                PartyRequest::UpdateChannel(update) => (update.channel_id, update.name.clone()),
                other => panic!("not a channel: {other:?}"),
            },
            other => panic!("not a request: {other:?}"),
        });
        updates.collect()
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
    assert_eq!(page.on_show(), (Some(room(LOBBY)), "Lobby"));
    assert_eq!(page.commits(), []);
    page.view.admin.channel_name = "Foyer".to_owned();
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
    assert_eq!(page.on_show(), (Some(room(LOUNGE)), "Lounge"));
}

#[test]
fn what_was_typed_goes_with_its_channel() {
    let mut page = Page::open();
    page.view.admin.channel_name = "Foyer".to_owned();
    page.has(&[LOUNGE, QUIET]);
    // The press was on its way when the room went.
    assert_eq!(page.commits(), []);
    assert_eq!(page.on_show(), (Some(room(LOUNGE)), "Lounge"));
    assert_eq!(page.commits(), []);

    // Nor is anything allowed in another channel.
    page.has(&[QUIET]);
    let permission = parties_perm::Permissions::CONNECT;
    let allow = AdminCommand::SetOverride(permission, OverrideState::Allow);
    assert_eq!(page.does(Command::Admin(allow)), []);
    assert_eq!(page.on_show(), (Some(room(QUIET)), "Quiet"));
}

/// The party has these roles and `everyone`.
fn has_roles(page: &mut Page, roles: &[u64]) {
    let everyone = data(&mut page.sources).everyone_role_id;
    let rows = roles.iter().chain([&everyone]).map(|id| {
        let permissions = parties_perm::Permissions::EMPTY;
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
    let permission = parties_perm::Permissions::CONNECT;
    let allow = || Command::Admin(AdminCommand::SetOverride(permission, OverrideState::Allow));
    assert_eq!(page.does(allow()), []);
    // `everyone` is on show by now, and it is what the next press is for.
    assert_eq!(page.view.admin.override_target, None);
    assert_eq!(page.does(allow()).len(), 1);
}

/// A session that just began has no channels yet: none of them is gone.
#[test]
fn what_was_typed_stays_while_the_channels_are_not_here() {
    let mut page = Page::open();
    page.does(Command::Admin(AdminCommand::SelectAdminChannel(room(
        LOUNGE,
    ))));
    page.view.admin.channel_name = "Foyer".to_owned();
    let here = data(&mut page.sources).clone();
    page.has(&[]);
    data(&mut page.sources).roles = table(Vec::new(), |role: &v2::Role| role.id);
    page.turn();
    *data(&mut page.sources) = here;
    page.turn();
    assert_eq!(page.on_show(), (Some(room(LOUNGE)), "Foyer"));
}

/// The party may answer before it tells everybody of the new channel.
#[test]
fn a_channel_that_was_just_made_is_waited_for() {
    let mut page = Page::open();
    page.has(&[LOBBY]);
    page.turn();
    page.view.admin.channel = Some(room(QUIET));
    page.turn();
    assert_eq!(page.commits(), []);
    page.has(&[LOBBY, QUIET]);
    page.turn();
    assert_eq!(page.on_show().0, Some(room(QUIET)));
}
