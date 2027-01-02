//! A party with plugins that have activities, made by hand.

use std::{collections::BTreeMap, sync::Arc};

use parties_core::PluginFace;
use parties_perm::Permissions;
use parties_plugin_api::{Face, Package};
use parties_proto::v2::{self, ChannelKind, PluginText, overwrite::Target, plugin_text::Kind};
use parties_testkit::TestPlugin;

use crate::live::source::{PartyData, PluginsHere, Sources};
use crate::live::testing::plugins::{MUSIC, POKER};
use crate::live::testing::{
    EVERYONE, JONAS, LOBBY, ME, MY_SESSION, channel, data, one_party, table, voice_state,
};

/// A second voice channel, which the user is not in.
pub const STUDIO: u64 = 52;

/// The face of a plugin with this many activities at a time in a voice channel.
pub fn face((id, name, summary): (&str, &str, &str), most: u32) -> PluginFace {
    let rules = "[activity]\nchannels = [\"voice\"]\nopens = \"nothing\"\nper-channel =";
    let package = TestPlugin::new(id, "1.0.0")
        .with_settings(&format!("{rules} {most}\n"))
        .with_texts(&format!("name = {name}\nsummary = {summary}\n"))
        .pack();
    let package = Package::read(&package).expect("a package");
    let part = &package.parts().face;
    PluginFace::new(Face::read(part.bytes()).expect("a face"), *part.sha512())
}

/// A plugin that runs and is turned on in both voice channels, with one
/// activity at a time in each.
pub fn add(plugins: &mut PluginsHere, words: (&str, &str, &str), plays_sound: bool) {
    let id = words.0;
    let plugin = v2::Plugin {
        id: id.to_owned(),
        channel_ids: vec![LOBBY, STUDIO],
        plays_sound,
        ..v2::Plugin::default()
    };
    let running = Arc::make_mut(&mut plugins.running);
    running.insert(id.to_owned(), Arc::new(plugin));
    let faces = Arc::make_mut(&mut plugins.faces);
    faces.insert(id.to_owned(), Arc::new(face(words, 1)));
}

/// The page of a plugin that is here, of the code `code`, and the face of `maker`.
pub fn give_page(party: &mut PartyData, id: &str, code: u8, maker: &str) {
    let of_maker = TestPlugin::new(id, "1.0.0").made_by(maker);
    let (bytes, sha512) = of_maker
        .with_settings("[activity]\nchannels = [\"voice\"]\nopens = \"nothing\"\nper-channel = 1\n")
        .with_texts("name = Poker\nsummary = Cards\n")
        .face();
    let part = |sha512: Vec<u8>| v2::PluginPart {
        sha512: sha512.into(),
        ..v2::PluginPart::default()
    };
    let faces = Arc::make_mut(&mut party.plugins.faces);
    let face = PluginFace::new(Face::read(&bytes).expect("a face"), sha512);
    faces.insert(id.to_owned(), Arc::new(face));
    let running = Arc::make_mut(&mut party.plugins.running);
    let plugin = v2::Plugin::clone(running.get(id).expect("it runs"));
    let plugin = v2::Plugin {
        face: Some(part(sha512.to_vec())),
        code: Some(part(vec![code; 64])),
        ..plugin
    };
    running.insert(id.to_owned(), Arc::new(plugin));
}

/// The party with two voice channels, the user and Jonas in "Lobby", the right
/// to use activities, and two plugins: Poker, and Music, which plays sound.
pub fn with_activities() -> Sources {
    let mut sources = one_party();
    let party = data(&mut sources);
    party.channels = table(
        vec![
            channel(LOBBY, ChannelKind::Voice, "Lobby"),
            channel(STUDIO, ChannelKind::Voice, "Studio"),
        ],
        |channel| channel.id,
    );
    people(party, &[(MY_SESSION, ME, LOBBY), (71, JONAS, LOBBY)]);
    allow(
        party,
        Permissions::USE_ACTIVITIES | Permissions::USE_AUX_AUDIO,
    );
    party.plugins = PluginsHere {
        offered: true,
        running: Arc::new(BTreeMap::new()),
        ..PluginsHere::default()
    };
    add(&mut party.plugins, (POKER, "Poker", "Cards"), false);
    add(&mut party.plugins, (MUSIC, "Music", "Songs for all"), true);
    sources
}

/// Who is in which voice channel: their session, they, and the channel.
pub fn people(party: &mut PartyData, people: &[(u64, u64, u64)]) {
    let states = people.iter();
    let states = states.map(|(session, user, room)| voice_state(*session, *user, *room));
    party.voice_states = table(states.collect(), |state| state.session_id);
}

/// Everybody holds these permissions as well, in every channel.
pub fn allow(party: &mut PartyData, more: Permissions) {
    everyone(party, |held| held | more);
}

/// Nobody holds these any more.
pub fn forbid(party: &mut PartyData, gone: Permissions) {
    everyone(party, |held| held & !gone);
}

fn everyone(party: &mut PartyData, change: impl FnOnce(Permissions) -> Permissions) {
    let mut role = v2::Role::clone(party.roles.get(EVERYONE).expect("the role of everybody"));
    role.permissions = change(Permissions::from_bits_truncate(role.permissions)).bits();
    party.roles = table(vec![role], |role| role.id);
}

/// The user is not to use activities in this channel.
pub fn forbid_in(party: &mut PartyData, room: u64) {
    let mut row = v2::Channel::clone(party.channels.get(room).expect("the channel"));
    row.overwrites = vec![v2::Overwrite {
        deny: Permissions::USE_ACTIVITIES.bits(),
        target: Some(Target::RoleId(EVERYONE)),
        ..v2::Overwrite::default()
    }];
    let others = party.channels.values().filter(|one| one.id != room);
    let mut rows: Vec<v2::Channel> = others.map(|one| v2::Channel::clone(one)).collect();
    rows.push(row);
    party.channels = table(rows, |row| row.id);
}

/// An activity somebody started, which says nothing of itself.
pub fn activity(id: u64, plugin: &str, room: u64, by: u64) -> v2::Activity {
    v2::Activity {
        id,
        plugin_id: plugin.to_owned(),
        channel_id: room,
        started_by: by,
        ..v2::Activity::default()
    }
}

/// The same with what it says.
pub fn saying(activity: v2::Activity, words: &str) -> v2::Activity {
    v2::Activity {
        status: Some(v2::ActivityStatus {
            text: Some(PluginText {
                kind: Some(Kind::Plain(words.to_owned())),
            }),
            ..v2::ActivityStatus::default()
        }),
        ..activity
    }
}

/// These run now, and no others.
pub fn run(party: &mut PartyData, activities: Vec<v2::Activity>) {
    party.plugins.activities = table(activities, |activity| activity.id);
}
