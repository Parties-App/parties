//! What runs in the voice channels of a party, and what of it the user may
//! start, open and end.
//!
//! The rules are `parties-perm`'s, over what the session mirrors; the party
//! checks again. The menu, the lines and the commands all ask here.

use std::collections::BTreeMap;

use parties_core::PluginFace;
use parties_perm::Permissions;
use parties_perm::activities::{
    StartRefusal, Starter, Starting, check_end_activity, check_start_activity, takes_part,
};
use parties_proto::limits::MAX_ACTIVITIES_STARTED;
use parties_proto::v2::{self, ChannelKind};

use super::activity_page::{open_page, page_of};
use super::chat::chat_permissions;
use super::party::{PartyView, people_in};
use crate::l10n::tag;
use crate::live::source::{PartyData, SessionSource, Sources};
use crate::live::text::moment;
use crate::live::view::{StartPlace, ViewState};
use crate::model::{
    Activities, ActivityLine, ActivityMenu, ActivityRef, ActivityRow, ActivityStanding, CenterView,
    PartyId, RoomActivities, RoomId, View,
};
use crate::msg;

/// The voice channel whose head shows the button "Activities", with its party:
/// the one the user is in, while the window is on it.
pub(in crate::live) fn room_on_show<'a>(
    view: &ViewState,
    sources: &'a Sources,
) -> Option<(u64, &'a SessionSource, u64)> {
    let party = view.front?;
    let session = sources.session_of(party)?;
    let room = session.data.own_room()?;
    let is_shown = view.onboarding.is_none()
        && view.view == View::Party(PartyId(party))
        && view.party_settings.is_none()
        && view.middle(true) == CenterView::Room;
    is_shown.then_some((party, session, room))
}

/// Whether the head of a voice channel offers its activities: something can be
/// started there, or runs there.
pub(in crate::live) fn offers_activities(data: &PartyData, room: u64) -> bool {
    data.plugins.offered
        && (runs_in(data, room).next().is_some() || works_in(data, room).next().is_some())
}

/// What runs in a channel, oldest first.
pub(in crate::live) fn runs_in(data: &PartyData, room: u64) -> impl Iterator<Item = &v2::Activity> {
    let activities = data.plugins.activities.values();
    activities
        .map(|activity| &**activity)
        .filter(move |activity| activity.channel_id == room)
}

/// The plugins that run, have an activity for voice channels and are turned on
/// in this one. One whose face is not here yet is none of them: only that says
/// what it has.
fn works_in(
    data: &PartyData,
    room: u64,
) -> impl Iterator<Item = (&v2::Plugin, &PluginFace, usize)> {
    data.plugins.running.values().filter_map(move |plugin| {
        let face = data.plugins.faces.get(&plugin.id)?;
        let most = face.activities_in_voice();
        let works = most > 0 && plugin.channel_ids.contains(&room);
        works.then_some((&**plugin, &**face, most))
    })
}

fn language() -> &'static str {
    tag(parties_l10n::language())
}

/// What the activity of a plugin is called.
pub(in crate::live) fn activity_name(data: &PartyData, plugin: &str) -> String {
    let face = data.plugins.faces.get(plugin);
    let name = face.map(|face| face.name(language()));
    name.filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| msg::activities_unnamed().to_owned())
}

/// What an activity says of itself, in the language of the window.
fn status(data: &PartyData, activity: &v2::Activity) -> Option<String> {
    let text = activity.status.as_ref()?.text.as_ref()?;
    let face = data.plugins.faces.get(&activity.plugin_id)?;
    let member = |user| data.member_name(user).to_owned();
    let line = face.line(language(), text, member, moment)?;
    (!line.trim().is_empty()).then_some(line)
}

/// Whether the plugin of an activity may play sound. Nobody knows of one that
/// does not run now.
fn plays_sound(data: &PartyData, plugin: &str) -> bool {
    let plugin = data.plugins.running.get(plugin);
    plugin.is_some_and(|plugin| plugin.plays_sound)
}

/// Whether the user may end an activity for everybody, by the rule of the
/// server.
pub(in crate::live) fn may_end(data: &PartyData, activity: &v2::Activity, now_ms: i64) -> bool {
    let held = chat_permissions(data, activity.channel_id, now_ms);
    may_end_with(data, activity, held)
}

fn may_end_with(data: &PartyData, activity: &v2::Activity, held: Permissions) -> bool {
    let is_own = activity.started_by == data.user_id;
    let plays = plays_sound(data, &activity.plugin_id);
    check_end_activity(held, is_own, plays).is_ok()
}

/// How many people are in a voice channel.
pub(in crate::live) fn people_there(data: &PartyData, room: u64) -> usize {
    people_in(data, room).len()
}

/// Whether the user is asked before they end an activity: others are in its
/// channel, and it is none that may play sound, which is ended at once.
pub(in crate::live) fn asks_before_end(data: &PartyData, activity: &v2::Activity) -> bool {
    let people = people_in(data, activity.channel_id);
    let others = people.iter().any(|user| *user != data.user_id);
    others && !plays_sound(data, &activity.plugin_id)
}

/// Why the user does not start an activity of `plugin` in a channel, in the
/// words of its row; `None` when they may.
fn why_not_start(data: &PartyData, room: u64, plugin: &v2::Plugin, now_ms: i64) -> Option<String> {
    let who = Starter {
        held: chat_permissions(data, room, now_ms),
        is_in_room: people_in(data, room).contains(&data.user_id),
        is_muted: data.own().server_muted,
    };
    let what = Starting {
        in_voice_channel: true,
        plays_sound: plugin.plays_sound,
    };
    if let Err(refusal) = check_start_activity(who, what) {
        let words = match refusal {
            StartRefusal::Muted => msg::activities_muted(),
            StartRefusal::NotInRoom => msg::activities_not_in_room(),
            StartRefusal::Denied(_) if who.held.contains(takes_part(true)) => {
                msg::activities_may_join()
            }
            StartRefusal::Denied(_) => msg::activities_may_not(),
        };
        return Some(words.to_owned());
    }
    let activities = data.plugins.activities.values();
    let own = activities.filter(|activity| activity.started_by == data.user_id);
    let count = own.count();
    (count >= MAX_ACTIVITIES_STARTED).then(|| msg::activities_started_most(count))
}

/// Whether the user can start an activity of a plugin in a channel now, as its
/// row would say.
pub(in crate::live) fn can_start(data: &PartyData, room: u64, plugin: &str, now_ms: i64) -> bool {
    let is_room = data.channel(room, ChannelKind::Voice).is_some();
    let mut works = works_in(data, room).filter(|(works, ..)| works.id == plugin);
    works.next().is_some_and(|(plugin, _, most)| {
        let here = runs_in(data, room).filter(|activity| activity.plugin_id == plugin.id);
        is_room
            && data.plugins.offered
            && here.count() < most
            && why_not_start(data, room, plugin, now_ms).is_none()
    })
}

/// What runs in the party in front, and the page that is open, whichever party it
/// is of.
pub(super) fn shown(
    party: Option<&PartyView<'_>>,
    view: &ViewState,
    sources: &Sources,
    now_ms: i64,
) -> Activities {
    let page = open_page(view, sources, now_ms);
    let menu_of = page
        .as_ref()
        .filter(|page| page.on_canvas)
        .map(|page| page.number);
    Activities {
        page_menu: menu_of.is_some() && view.activities.page_menu == menu_of,
        page,
        ..party.map(PartyView::activities).unwrap_or_default()
    }
}

impl PartyView<'_> {
    /// What runs in the channels of the party, and its menus.
    pub fn activities(&self) -> Activities {
        let rooms = self.room_activities();
        let shown = room_on_show(self.view, self.sources);
        let shown = shown.filter(|(party, ..)| *party == self.party);
        let room = shown.map(|(_, _, room)| room);
        let offered = room.is_some_and(|room| offers_activities(self.data, room));
        let menu_of = |room| self.view.activities.menu == Some((self.party, room));
        let menu = room.filter(|room| offered && menu_of(*room));
        let mut activities = Activities {
            rooms,
            offered,
            menu: menu.and_then(|room| self.activity_menu(room)),
            line_menu: None,
            page_menu: false,
            page: None,
        };
        let open = self.view.activities.line_menu;
        activities.line_menu = open.filter(|open| {
            let line = activities.line(*open);
            line.is_some_and(|(_, line)| line.can_end)
        });
        activities
    }

    fn room_activities(&self) -> Vec<RoomActivities> {
        let mut by_room: BTreeMap<u64, Vec<&v2::Activity>> = BTreeMap::new();
        for activity in self.data.plugins.activities.values() {
            let there = by_room.entry(activity.channel_id).or_default();
            there.push(activity);
        }
        let rooms = by_room.into_iter().filter_map(|(room, activities)| {
            let channel = self.data.channel(room, ChannelKind::Voice)?;
            let held = chat_permissions(self.data, room, self.now_ms);
            let lines = activities.into_iter();
            Some(RoomActivities {
                room: RoomId(room),
                name: channel.name.clone(),
                lines: lines.map(|one| self.activity_line(one, held)).collect(),
            })
        });
        rooms.collect()
    }

    fn activity_line(&self, activity: &v2::Activity, held: Permissions) -> ActivityLine {
        let plugin = &activity.plugin_id;
        let of = self.named(activity);
        ActivityLine {
            activity: of,
            picture: self.data.plugin_icons.picture_of(plugin).icon,
            text: status(self.data, activity).unwrap_or_else(|| activity_name(self.data, plugin)),
            can_end: may_end_with(self.data, activity, held),
            can_open: self.can_open(of),
            is_open: self.is_open(of),
        }
    }

    fn named(&self, activity: &v2::Activity) -> ActivityRef {
        ActivityRef {
            party: PartyId(self.party),
            id: activity.id,
        }
    }

    fn is_open(&self, activity: ActivityRef) -> bool {
        let page = self.view.activities.pages.open().map(|page| &page.of);
        page.is_some_and(|of| of.activity == activity && of.session == self.session)
    }

    /// Whether a press leads to its page: it is open, or can be opened.
    fn can_open(&self, activity: ActivityRef) -> bool {
        self.is_open(activity) || page_of(self.sources, activity, self.now_ms).is_some()
    }

    fn activity_menu(&self, room: u64) -> Option<ActivityMenu> {
        let channel = self.data.channel(room, ChannelKind::Voice)?;
        let mut runs: Vec<ActivityRow> = runs_in(self.data, room)
            .map(|activity| self.running_row(activity))
            .collect();
        let mut starts: Vec<ActivityRow> = works_in(self.data, room)
            .filter(|(plugin, _, most)| {
                let here = runs_in(self.data, room).filter(|one| one.plugin_id == plugin.id);
                here.count() < *most
            })
            .map(|(plugin, face, _)| self.start_row(room, plugin, face))
            .collect();
        for rows in [&mut runs, &mut starts] {
            rows.sort_by_cached_key(|row| (row.name.to_lowercase(), row.plugin.clone()));
        }
        runs.append(&mut starts);
        Some(ActivityMenu {
            party: PartyId(self.party),
            room: RoomId(room),
            name: channel.name.clone(),
            rows: runs,
        })
    }

    fn running_row(&self, activity: &v2::Activity) -> ActivityRow {
        let who = self.data.member_name(activity.started_by);
        ActivityRow {
            plugin: activity.plugin_id.clone(),
            activity: Some(activity.id),
            name: activity_name(self.data, &activity.plugin_id),
            picture: self.picture_of_plugin(&activity.plugin_id),
            line: match status(self.data, activity) {
                Some(status) => msg::activities_started_by_status(who, &status),
                None => msg::activities_started_by(who),
            },
            standing: ActivityStanding::Runs,
            can_open: self.can_open(self.named(activity)),
        }
    }

    fn start_row(&self, room: u64, plugin: &v2::Plugin, face: &PluginFace) -> ActivityRow {
        let place = StartPlace {
            session: self.session,
            room,
            plugin: &plugin.id,
        };
        let start = self.view.activities.start_of(place);
        let refused = why_not_start(self.data, room, plugin, self.now_ms);
        let (line, standing) = match (start.map(|start| start.failed()), refused) {
            (Some(None), _) => (
                msg::activities_starting().to_owned(),
                ActivityStanding::Starting,
            ),
            (_, Some(why)) => (why, ActivityStanding::CannotStart),
            (Some(Some(failed)), None) => (failed.words.clone(), ActivityStanding::Failed),
            (None, None) => (face.summary(language()), ActivityStanding::CanStart),
        };
        ActivityRow {
            plugin: plugin.id.clone(),
            activity: None,
            name: activity_name(self.data, &plugin.id),
            picture: self.picture_of_plugin(&plugin.id),
            line,
            standing,
            can_open: false,
        }
    }

    fn picture_of_plugin(&self, plugin: &str) -> Option<crate::model::Picture> {
        self.data.plugin_icons.picture_of(plugin).icon
    }
}
