//! Messages of plugins: who is told of them and how, who takes them away, and
//! where a plugin may write none.

use parties_perm::{ChannelId, Permissions};
use parties_plugin_api::manifest::PluginId;
use parties_plugin_host::world::PostError;
use parties_proto::v2::{self, StatusCode, client_frame::Body, event, response::Payload};
use parties_server::audit::{AuditAction, AuditTarget};
use parties_server::bounds::MAX_PLUGIN_AUTHORS;
use parties_server::world::AskingPlugin;
use parties_testkit::TestPlugin;

use super::common::temp::TempDatabase;
use super::common::{Client, Harness, Login, OWNER_SEED, config};
use super::{MUSIC, approve, channels, enable, last_entry, remove};

/// The name of the plugin in its English texts.
const NAME: &str = "A plugin of the tests";
const OTHER: &str = "org.example.other";

/// A server on which the plugin may write into its first channel.
fn writing() -> (Harness, Client, ChannelId) {
    let (mut h, owner) = Harness::open();
    let general = let_write(&mut h, owner);
    (h, owner, general)
}

fn let_write(h: &mut Harness, owner: Client) -> ChannelId {
    let general = h.channel("general");
    h.install(
        owner,
        &TestPlugin::new(MUSIC, "1.0.0").asking("chat-post = true"),
    );
    h.ok(owner, approve(h, "1.0.0", &["chat-post"]));
    h.ok(owner, channels(&[general]));
    h.ok(owner, enable(true));
    general
}

fn post(h: &mut Harness, channel: ChannelId, text: &str) -> Result<u64, PostError> {
    let run = h.plugin_run(MUSIC);
    let posted = h.plugin_asks(MUSIC, run, |world| world.post(channel.0, text));
    posted.expect("the plugin is wanted")
}

fn delete(h: &mut Harness, message: u64) -> Result<(), PostError> {
    let run = h.plugin_run(MUSIC);
    let deleted = h.plugin_asks(MUSIC, run, |world| world.delete_post(message));
    deleted.expect("the plugin is wanted")
}

/// A second plugin with the same rights, which writes something.
fn another_writes(h: &mut Harness, owner: Client, channel: ChannelId) -> u64 {
    let plugin = TestPlugin::new(OTHER, "1.0.0").asking("chat-post = true");
    h.install(owner, &plugin);
    let plugin_id = OTHER.to_owned();
    let approval = v2::ApprovePlugin {
        plugin_id: plugin_id.clone(),
        version: "1.0.0".to_owned(),
        capabilities: vec!["chat-post".to_owned()],
        sha512: super::facts(&plugin.pack()).sha512.to_vec().into(),
    };
    h.ok(owner, Body::ApprovePlugin(approval));
    let on = v2::SetPluginChannels {
        plugin_id: plugin_id.clone(),
        channel_ids: vec![channel.0],
    };
    h.ok(owner, Body::SetPluginChannels(on));
    let enabled = true;
    let enable = v2::EnablePlugin { plugin_id, enabled };
    h.ok(owner, Body::EnablePlugin(enable));
    let run = h.plugin_run(OTHER);
    let posted = h.plugin_asks(OTHER, run, |world| world.post(channel.0, "from another"));
    posted.expect("it is wanted").expect("written")
}

fn page(h: &mut Harness, client: Client, channel: ChannelId) -> v2::HistoryPage {
    let request = Body::FetchHistory(v2::FetchHistory {
        channel_id: channel.0,
        limit: 100,
        ..Default::default()
    });
    match h.page(client, request) {
        Payload::FetchHistory(mut page) => {
            // Without what the server wrote about who joined.
            page.messages.retain(|message| message.system.is_none());
            page
        }
        other => panic!("not a page of history: {other:?}"),
    }
}

fn written(h: &mut Harness, client: Client, channel: ChannelId) -> Vec<v2::Message> {
    page(h, client, channel).messages
}

fn delete_message(message_id: u64) -> Body {
    Body::DeleteMessage(v2::DeleteMessage { message_id })
}

/// The name that came with a message for its author.
fn author_name<'a>(message: &v2::Message, former: &'a [v2::FormerMember]) -> &'a str {
    let mut named = former.iter().filter(|one| one.user_id == message.author_id);
    let name = &named.next().expect("the author has a name").name;
    assert!(named.next().is_none(), "each once");
    name
}

/// A client that knows no plugins shows the author of a message by the name
/// beside it, as it does for somebody who left: so the name is there too.
#[test]
fn every_client_gets_the_text_with_the_name_live_and_in_the_history() {
    let (mut h, owner, general) = writing();
    let old = Login {
        without_features: true,
        ..Login::named("Old")
    };
    let old = h.login(2, &old).expect("admitted");
    let id = post(&mut h, general, "the *next* song").expect("written");
    for client in [owner, old] {
        let Some(event::Body::MessageCreated(created)) = h
            .mirror(client)
            .events
            .last()
            .expect("an event")
            .body
            .clone()
        else {
            panic!("the last thing it heard is the message");
        };
        let live = created.message.expect("a message");
        assert_eq!((live.id, live.channel_id), (id, general.0));
        assert_eq!(
            (&live.text[..], &live.plugin_id[..]),
            ("the *next* song", MUSIC)
        );
        assert_eq!(live.system, None);
        assert_eq!(author_name(&live, &created.former_members), NAME);
        assert_ne!(live.author_id, 0);
        assert!(
            !h.durable()
                .members
                .keys()
                .any(|user| user.0 == live.author_id)
        );

        let page = page(&mut h, client, general);
        assert_eq!(page.messages.last(), Some(&live));
        assert_eq!(author_name(&live, &page.former_members), NAME);
    }
    h.disconnect(old);
    h.check();
    h.check_chat();
}

#[test]
fn a_message_keeps_the_name_it_was_written_under_when_the_plugin_changes_and_goes() {
    let (mut h, owner, general) = writing();
    let first = post(&mut h, general, "first").expect("written");
    let second = post(&mut h, general, "second").expect("written");
    assert_eq!(h.durable().plugin_authors.len(), 1, "one name, one author");

    // The same plugin under another name.
    let texts = "name = Another name\nsummary = It does nothing\n";
    let renamed = TestPlugin::new(MUSIC, "2.0.0").asking("chat-post = true");
    h.install(owner, &renamed.with_texts(texts));
    let third = post(&mut h, general, "third").expect("written");
    h.ok(owner, remove(false));
    h.plugin_files_gone();
    assert!(h.durable().plugins.is_empty());

    let kept = h.durable().plugin_authors.clone();
    let mut h = h.restart();
    assert_eq!(h.durable().plugin_authors, kept);
    let owner = h.join(OWNER_SEED, "Owner");
    let page = page(&mut h, owner, general);
    let named = page.messages.iter().map(|message| {
        assert_eq!(message.plugin_id, MUSIC);
        (message.id, author_name(message, &page.former_members))
    });
    assert_eq!(
        named.collect::<Vec<_>>(),
        [(first, NAME), (second, NAME), (third, "Another name")]
    );

    // Whoever comes later is none of them.
    let ada = h.join(2, "Ada");
    assert!(!kept.contains_key(&ada.user));
    h.check();
}

/// The number of an author is given out like every other, also to a server
/// whose newest number it is.
#[test]
fn the_number_of_an_author_is_nobodys_after_a_restart() {
    let (mut h, _, general) = writing();
    let id = post(&mut h, general, "gone at once").expect("written");
    delete(&mut h, id).expect("its own");
    let author = *h.durable().plugin_authors.keys().next().expect("one");
    // The clock of the host went back meanwhile.
    let mut h = h.restart_at(parties_perm::Timestamp(1));
    let largest = h.world.storage().max_assigned_id().expect("ids");
    assert!(largest >= author.0);
    let ada = h.join(2, "Ada");
    assert!(ada.user.0 > author.0);
}

/// Where it may not write it is told one thing, whatever the reason.
#[test]
fn a_plugin_writes_only_where_it_is_on_and_learns_nothing_of_the_rest() {
    let (mut h, owner, general) = writing();
    let other = h.create_channel(owner, v2::ChannelKind::Text, "other", None);
    let before = h.durable().clone();
    let nowhere = Err(PostError::NoSuchChannel);
    for channel in [other, ChannelId(4242), ChannelId(0)] {
        assert_eq!(post(&mut h, channel, "hello"), nowhere);
        // Also when the text is one nobody may write.
        assert_eq!(post(&mut h, channel, ""), nowhere);
    }
    assert_eq!(h.durable(), &before);

    // From one moment to the next.
    let id = post(&mut h, general, "hello").expect("written");
    h.ok(owner, channels(&[other]));
    assert_eq!(post(&mut h, general, "hello"), nowhere);
    assert_eq!(delete(&mut h, id), Err(PostError::NoSuchChannel));
    post(&mut h, other, "hello").expect("written");
    h.ok(owner, channels(&[general]));
    delete(&mut h, id).expect("it is on again");

    let run = h.plugin_run(MUSIC);
    h.ok(owner, enable(false));
    let late = h.plugin_asks(MUSIC, run, |world| world.post(general.0, "too late"));
    assert_eq!(late, None, "nobody wants it any more");
    assert!(written(&mut h, owner, general).is_empty());
    h.check();
}

/// The host of the plugin asks too; the world does not rely on it.
#[test]
fn a_plugin_that_did_not_ask_to_write_writes_nothing() {
    let (mut h, owner) = Harness::open();
    let general = h.channel("general");
    h.install(owner, &TestPlugin::new(MUSIC, "1.0.0"));
    h.ok(owner, channels(&[general]));
    h.ok(owner, enable(true));
    let refused = post(&mut h, general, "hello");
    assert_eq!(refused, Err(PostError::NoSuchChannel));
    assert!(written(&mut h, owner, general).is_empty());
}

#[test]
fn the_text_is_held_to_the_rules_for_every_message() {
    let (mut h, owner, general) = writing();
    let update = v2::UpdateServerSettings {
        base_revision: h.durable().settings.revision,
        max_message_chars: Some(10),
        ..Default::default()
    };
    h.ok(owner, Body::UpdateServerSettings(update));
    for text in ["", " \n", "eleven char", "a\0b"] {
        assert_eq!(
            post(&mut h, general, text),
            Err(PostError::Invalid),
            "{text:?}"
        );
    }
    assert!(h.durable().plugin_authors.is_empty(), "nothing was written");
    // Ten characters, however many bytes.
    let text = "\u{1F600}".repeat(10);
    post(&mut h, general, &text).expect("written");
    let messages = written(&mut h, owner, general);
    assert_eq!(messages.last().expect("a message").text, text);
}

#[test]
fn whom_a_plugin_names_is_not_notified() {
    let (mut h, owner, general) = writing();
    let ada = h.join(2, "Ada");
    let everyone = h.everyone();
    let text = format!("@everyone @Ada <@{}> <@&{}>", ada.user.0, everyone.0);
    let id = post(&mut h, general, &text).expect("written");
    let message = written(&mut h, owner, general).pop().expect("a message");
    assert_eq!(message.text, text, "it is kept as it is");
    assert_eq!(message.mentions, Some(v2::Mentions::default()));
    let states = h
        .world
        .snapshot(ada.session)
        .expect("a snapshot")
        .read_states;
    let state = states.iter().find(|state| state.channel_id == general.0);
    let state = state.expect("the channel has a message");
    assert_eq!(
        (state.last_message_id, state.mention_count),
        (id, 0),
        "unread, and no more"
    );
}

/// Slow mode is for members.
#[test]
fn slow_mode_does_not_hold_a_plugin() {
    let (mut h, owner, general) = writing();
    let update = v2::UpdateChannel {
        channel_id: general.0,
        base_revision: h.revision(general),
        slow_mode_seconds: Some(3600),
        ..Default::default()
    };
    h.ok(owner, Body::UpdateChannel(update));
    post(&mut h, general, "one").expect("written");
    post(&mut h, general, "two").expect("written");
}

#[test]
fn a_plugin_deletes_what_it_wrote_and_nothing_else() {
    let (mut h, owner, general) = writing();
    let of_a_member = h.send(owner, general, "mine").id;
    let of_another = another_writes(&mut h, owner, general);
    let own = post(&mut h, general, "its own").expect("written");
    let entries = h.world.storage().audit_len().expect("the log");
    for message in [of_a_member, of_another, 4242, 0] {
        assert_eq!(delete(&mut h, message), Err(PostError::NoSuchChannel));
    }
    let mark = h.mark(owner);
    delete(&mut h, own).expect("its own");
    assert_eq!(h.mirror(owner).kinds_since(mark), ["MessageDeleted"]);
    assert_eq!(
        delete(&mut h, own),
        Err(PostError::NoSuchChannel),
        "it is gone"
    );
    let left: Vec<u64> = written(&mut h, owner, general)
        .iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(left, [of_a_member, of_another]);
    let after = h.world.storage().audit_len().expect("the log");
    assert_eq!(after, entries, "as for a member who deletes their own");
    h.check_chat();
}

#[test]
fn who_may_delete_messages_deletes_those_of_plugins_and_nobody_edits_or_reports_them() {
    let (mut h, owner, general) = writing();
    let ada = h.join(2, "Ada");
    let id = post(&mut h, general, "hello").expect("written");
    let author = written(&mut h, owner, general)[0].author_id;
    for client in [owner, ada] {
        let edit = v2::EditMessage {
            message_id: id,
            text: "changed".to_owned(),
            mentions: None,
        };
        h.refused(
            client,
            Body::EditMessage(edit),
            StatusCode::PermissionDenied,
        );
    }
    let report = v2::SubmitReport {
        subject: Some(v2::submit_report::Subject::MessageId(id)),
        reason: v2::ReportReason::Spam.into(),
        ..Default::default()
    };
    let refusal = h.refused(ada, Body::SubmitReport(report), StatusCode::Invalid);
    assert!(refusal.message.contains("a plugin"), "{}", refusal.message);
    h.refused(ada, delete_message(id), StatusCode::PermissionDenied);

    let moderator = h.create_role(owner, "Moderator", Permissions::MANAGE_MESSAGES);
    h.assign(owner, ada, moderator);
    h.ok(ada, delete_message(id));
    assert!(written(&mut h, owner, general).is_empty());
    let entry = last_entry(&h);
    assert_eq!(entry.action, AuditAction::MessageDeleted);
    assert_eq!(
        entry.target,
        AuditTarget::Message(parties_proto::ids::MessageId(id))
    );
    let after = |field: &str| {
        let mut changes = entry.changes.iter();
        let change = changes.find(|change| change.field == field);
        change.expect("the field").after.clone()
    };
    assert_eq!(after("author_id"), author.to_string());
    assert_eq!(after("plugin_id"), MUSIC);
}

/// It is a message like any other for everything else.
#[test]
fn members_react_to_it_answer_it_pin_it_and_find_it() {
    let (mut h, owner, general) = writing();
    let id = post(&mut h, general, "a gooseberry").expect("written");
    let react = v2::AddReaction {
        message_id: id,
        emoji: "\u{1F44D}".to_owned(),
    };
    h.ok(owner, Body::AddReaction(react));
    h.ok(owner, Body::PinMessage(v2::PinMessage { message_id: id }));
    let answer = v2::SendMessage {
        channel_id: general.0,
        text: "thanks".to_owned(),
        reply_to_id: id,
        ..Default::default()
    };
    let answer = h.send_with(owner, answer);
    let quoted = answer.reply_to.as_ref().expect("an answer");

    let search = |author_id| {
        Body::SearchMessages(v2::SearchMessages {
            query: "gooseberry".to_owned(),
            author_id,
            ..Default::default()
        })
    };
    for author in [0, quoted.author_id] {
        let Payload::SearchMessages(found) = h.page(owner, search(author)) else {
            panic!("a page of results");
        };
        assert_eq!(found.messages.len(), 1);
        let message = &found.messages[0];
        assert_eq!((message.id, &message.plugin_id[..]), (id, MUSIC));
        assert_eq!((message.pinned, message.reactions[0].count), (true, 1));
        assert_eq!(quoted.author_id, message.author_id);
        assert_eq!(author_name(message, &found.former_members), NAME);
    }
    let pins = Body::FetchPins(v2::FetchPins {
        channel_id: general.0,
    });
    let Payload::FetchPins(pins) = h.page(owner, pins) else {
        panic!("a page of pins");
    };
    assert_eq!(author_name(&pins.messages[0], &pins.former_members), NAME);

    // Its age is that of a message.
    let update = v2::UpdateServerSettings {
        base_revision: h.durable().settings.revision,
        message_retention_days: Some(1),
        ..Default::default()
    };
    h.ok(owner, Body::UpdateServerSettings(update));
    h.advance(2 * 24 * 60 * 60 * 1000);
    assert!(written(&mut h, owner, general).is_empty());
}

/// Whoever reads an answer to a plugin sees that it was one, also after the
/// plugin was removed. An answer to a member with its name says nothing of
/// the kind, and neither does one whose original is gone.
#[test]
fn an_answer_says_that_a_plugin_wrote_the_original() {
    let (mut h, owner, general) = writing();
    let ada = h.join(2, NAME);
    let by_plugin = post(&mut h, general, "the next song").expect("written");
    let by_member = h.send(ada, general, "the next song").id;
    let answer = |h: &mut Harness, reply_to_id| {
        let said = v2::SendMessage {
            channel_id: general.0,
            text: "thanks".to_owned(),
            reply_to_id,
            ..Default::default()
        };
        h.send_with(owner, said).id
    };
    let to_plugin = answer(&mut h, by_plugin);
    let to_member = answer(&mut h, by_member);
    h.check();

    let quoted = |h: &mut Harness, client, answer: u64| {
        let page = written(h, client, general);
        let found = page.into_iter().find(|message| message.id == answer);
        found.expect("the answer").reply_to.expect("it answers")
    };
    for client in [owner, ada] {
        let reply = quoted(&mut h, client, to_plugin);
        assert_eq!((reply.message_id, &reply.plugin_id[..]), (by_plugin, MUSIC));
        assert_eq!(quoted(&mut h, client, to_member).plugin_id, "");
    }

    h.ok(owner, remove(false));
    h.plugin_files_gone();
    assert_eq!(quoted(&mut h, owner, to_plugin).plugin_id, MUSIC);
    let mut h = h.restart();
    let owner = h.join(OWNER_SEED, "Owner");
    assert_eq!(quoted(&mut h, owner, to_plugin).plugin_id, MUSIC);

    h.ok(owner, delete_message(by_plugin));
    let gone = v2::ReplyReference {
        message_id: by_plugin,
        deleted: true,
        ..Default::default()
    };
    assert_eq!(quoted(&mut h, owner, to_plugin), gone);
}

/// Without a bound a plugin that is installed again and again under new names
/// would leave its traces for ever.
#[test]
fn a_plugin_whose_name_would_be_one_too_many_writes_nothing() {
    let file = TempDatabase::new("plugin-names");
    drop(Harness::over(file.open(), config()));
    let connection = rusqlite::Connection::open(&file.0).expect("the file");
    let others = i64::try_from(MAX_PLUGIN_AUTHORS).expect("a number") - 1;
    for number in 1..=others {
        let insert = "INSERT INTO plugin_authors (id, plugin_id, name) VALUES (?1, ?2, ?1)";
        connection.execute(insert, (number, OTHER)).expect("a row");
    }
    drop(connection);
    let mut h = Harness::over(file.open(), config());
    let owner = h.join(OWNER_SEED, "Owner");
    let general = let_write(&mut h, owner);
    post(&mut h, general, "the last name").expect("written");
    let new = TestPlugin::new(MUSIC, "2.0.0").asking("chat-post = true");
    h.install(owner, &new.with_texts("name = New\nsummary = None\n"));
    for _ in 0..3 {
        assert_eq!(post(&mut h, general, "one more"), Err(PostError::TooMany));
    }
    let of_the_run = |h: &Harness| -> Vec<String> {
        let mut wanted = h.plugins.runs.wanted.values();
        let lines = wanted.next().expect("it is wanted").log.lines();
        lines.into_iter().map(|line| line.text).collect()
    };
    let lines = of_the_run(&h);
    assert_eq!(lines.len(), 1, "once for all tries: {lines:?}");
    assert!(lines[0].contains("the names of all plugins"), "{lines:?}");
    assert_eq!(h.durable().plugin_authors.len(), MAX_PLUGIN_AUTHORS);
    // What is known stays as it is.
    h.install(
        owner,
        &TestPlugin::new(MUSIC, "3.0.0").asking("chat-post = true"),
    );
    post(&mut h, general, "an old name").expect("written");
    assert_eq!(of_the_run(&h).len(), 1);
}

/// The name is written with the first message, and goes back with it.
#[test]
fn a_message_the_database_refuses_leaves_nothing() {
    let file = TempDatabase::new("plugin-refused");
    let mut h = Harness::over(file.open(), config());
    let owner = h.join(OWNER_SEED, "Owner");
    let general = let_write(&mut h, owner);
    let database = rusqlite::Connection::open(&file.0).expect("the file");
    database
        .execute_batch(
            "CREATE TRIGGER refuses BEFORE INSERT ON messages \
             BEGIN SELECT RAISE(ABORT, 'refused'); END",
        )
        .expect("a trigger");
    let plugin = PluginId::parse(MUSIC).expect("an id");
    let (run, now) = (h.plugin_run(MUSIC), h.now);
    let ask = |world: &mut AskingPlugin<'_>| world.post(general.0, "lost");
    let (posted, outcome) = h.world.plugin_asks(&plugin, run, now, ask);
    assert_eq!(posted, Some(Err(PostError::TooMany)));
    assert!(outcome.storage_error.is_some());
    assert!(outcome.events.is_empty(), "{:?}", outcome.events);
    assert!(h.durable().plugin_authors.is_empty());

    database
        .execute_batch("DROP TRIGGER refuses")
        .expect("dropped");
    let id = post(&mut h, general, "kept").expect("written");
    assert_eq!(h.durable().plugin_authors.len(), 1);
    let page = page(&mut h, owner, general);
    let of_plugins = page.messages.iter().filter(|m| !m.plugin_id.is_empty());
    let of_plugins: Vec<_> = of_plugins.map(|m| (m.id, &m.text[..])).collect();
    assert_eq!(of_plugins, [(id, "kept")]);
    h.check();
}
