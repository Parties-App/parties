//! What the chat panel is told besides its messages: whether they are on
//! their way, whether there are more, and whether the user may write.

use parties_perm::Permissions;
use parties_proto::v2::{self, overwrite::Target};

use super::super::project;
use crate::{
    live::{
        source::{ChatData, PartyData, PluginIcons, Sources},
        testing::{EVERYONE, GENERAL, JONAS, ME, NOW, chat, data, message, one_party, role, table},
        view::ViewState,
    },
    model::{AuthorPicture, Chat, ChatItem, MessageId, PartyId, UserId, View},
};

/// The chat of the window on the party with the id 1.
fn shown(sources: &Sources) -> Chat {
    let mut view = ViewState::new(true, "Mila");
    view.front = Some(1);
    view.view = View::Party(PartyId(1));
    project(sources, &view, NOW).chat
}

/// The party, whose roles are changed by `change`.
fn party(change: impl FnOnce(&mut PartyData)) -> Sources {
    let mut sources = one_party();
    change(data(&mut sources));
    sources
}

fn with_chat(window: ChatData) -> Sources {
    party(|party| {
        party.chats.insert(GENERAL, window);
    })
}

#[test]
fn a_chat_is_loading_until_its_first_page_is_there() {
    let sources = party(|party| party.chats.clear());
    assert!(shown(&sources).loading, "the engine has not opened it");
    let asked = ChatData {
        loaded: false,
        loading: true,
        ..ChatData::empty(GENERAL)
    };
    assert!(shown(&with_chat(asked)).loading, "the page is on its way");
    let refused = ChatData {
        loaded: false,
        ..ChatData::empty(GENERAL)
    };
    assert!(shown(&with_chat(refused)).loading, "it did not come");
    let empty = shown(&with_chat(ChatData::empty(GENERAL)));
    assert!(!empty.loading && empty.items.is_empty());
    let older = ChatData {
        loading: true,
        ..chat(GENERAL, vec![message(7, JONAS, "hi")])
    };
    assert!(!shown(&with_chat(older)).loading, "older ones are fetched");
}

#[test]
fn a_chat_says_on_which_side_there_are_more_messages() {
    for (has_older, has_newer) in [(false, false), (true, false), (false, true), (true, true)] {
        let window = ChatData {
            has_older,
            has_newer,
            ..chat(GENERAL, vec![message(7, JONAS, "hi")])
        };
        let chat = shown(&with_chat(window));
        assert_eq!((chat.has_older, chat.has_newer), (has_older, has_newer));
    }
}

#[test]
fn a_party_without_a_text_channel_has_nothing_to_load() {
    let sources =
        party(|party| party.channels = table(Vec::new(), |channel: &v2::Channel| channel.id));
    assert!(!shown(&sources).loading);
}

#[test]
fn the_right_to_write_is_the_one_the_party_gives_in_the_channel() {
    let everyone = |permissions| {
        party(|party| {
            party.roles = table(vec![role(EVERYONE, "everyone", 0, permissions)], |role| {
                role.id
            });
        })
    };
    let reads = Permissions::VIEW_CHANNEL;
    assert!(!shown(&everyone(reads)).may_write);
    let writes = reads | Permissions::SEND_MESSAGES;
    let mut sources = everyone(writes);
    assert!(shown(&sources).may_write);
    // The channel takes it from everyone.
    let party = data(&mut sources);
    let mut general = v2::Channel::clone(party.channels.get(GENERAL).unwrap());
    general.overwrites = vec![v2::Overwrite {
        target: Some(Target::RoleId(EVERYONE)),
        deny: Permissions::SEND_MESSAGES.bits(),
        ..Default::default()
    }];
    party.channels = table(vec![general], |channel| channel.id);
    assert!(!shown(&sources).may_write);
    assert!(!shown(&sources).can_moderate);
}

#[test]
fn a_message_says_who_wrote_it_and_what_it_answers() {
    let mut answer = message(8, ME, "yes");
    answer.reply_to = Some(v2::ReplyReference {
        message_id: 7,
        author_id: JONAS,
        excerpt: "hi".to_owned(),
        ..Default::default()
    });
    let mut lost = message(9, JONAS, "no");
    lost.reply_to = Some(v2::ReplyReference {
        message_id: 5,
        deleted: true,
        ..Default::default()
    });
    let rows = vec![message(7, JONAS, "hi"), answer, lost];
    let items = shown(&with_chat(chat(GENERAL, rows))).items;
    let found: Vec<_> = items
        .iter()
        .filter_map(|item| match item {
            ChatItem::Message(entry) => Some((
                entry.author_id,
                entry.reply_to.as_ref().map(|reply| reply.message),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        found,
        [
            (UserId(JONAS), None),
            (UserId(ME), Some(Some(MessageId(7)))),
            (UserId(JONAS), Some(None)),
        ]
    );
}

const RADIO: &str = "org.example.radio";
/// The number the party gave the plugin as an author.
const PLUGIN: u64 = 40;

/// A message of Jonas that answers message 7, which the author `by` wrote.
fn answers(by: u64, plugin_id: &str) -> v2::ReplyReference {
    v2::ReplyReference {
        message_id: 7,
        author_id: by,
        plugin_id: plugin_id.to_owned(),
        excerpt: "now playing".to_owned(),
        ..v2::ReplyReference::default()
    }
}

#[test]
fn a_plugin_is_told_by_its_id_wherever_a_message_is_named() {
    let of_plugin = || {
        let mut said = message(7, PLUGIN, "now playing");
        RADIO.clone_into(&mut said.plugin_id);
        said
    };
    let mut answer = message(8, JONAS, "what is on?");
    answer.reply_to = Some(answers(PLUGIN, RADIO));
    let mut sources = with_chat(chat(GENERAL, vec![of_plugin(), answer]));
    let signs = |sources: &Sources| {
        let party = &sources.sessions[0].data;
        let draft = super::reply_draft(party, &of_plugin());
        assert!(draft.by_plugin, "over the composer");
        let listed = super::summary(party, &of_plugin(), NOW).avatar;
        let chat = shown(sources);
        let said = chat.message(MessageId(7)).expect("a message");
        let answer = chat.message(MessageId(8)).expect("an answer");
        assert!(said.by_plugin() && !answer.by_plugin());
        let answered = answer.reply_to.as_ref().expect("a line").avatar.clone();
        let signs = [said.avatar.clone(), answered, listed];
        signs.map(|sign| match sign {
            AuthorPicture::Plugin(plugin) => (plugin.icon.is_some(), plugin.is_gone),
            AuthorPicture::Member(_) => panic!("a picture of a member"),
        })
    };
    // The party does not have it, runs it, and its icon is here.
    assert_eq!(signs(&sources), [(false, true); 3]);
    data(&mut sources).plugin_icons = PluginIcons::with(&[(RADIO, None)]);
    assert_eq!(signs(&sources), [(false, false); 3]);
    data(&mut sources).plugin_icons = PluginIcons::with(&[(RADIO, Some(b"icon"))]);
    assert_eq!(signs(&sources), [(true, false); 3]);
}

/// A server from before the answer said it leaves the id out, and a message
/// that is gone has nobody. A name says nothing.
#[test]
fn an_answered_line_without_the_id_of_a_plugin_has_no_sign_of_one() {
    let sources = party(|party| {
        party.plugin_icons = PluginIcons::with(&[(RADIO, Some(b"icon"))]);
    });
    let party = &sources.sessions[0].data;
    let older = super::reply_reference(party, &answers(PLUGIN, ""));
    assert!(!older.avatar.is_plugin());
    assert_eq!(older.excerpt, "now playing");
    let deleted = v2::ReplyReference {
        deleted: true,
        ..answers(PLUGIN, RADIO)
    };
    let deleted = super::reply_reference(party, &deleted);
    assert!(!deleted.avatar.is_plugin() && deleted.author.is_empty());
    let member = super::summary(party, &message(9, JONAS, "Plugin"), NOW);
    assert!(!member.avatar.is_plugin());
    assert!(!super::reply_draft(party, &message(9, JONAS, "Plugin")).by_plugin);
}
