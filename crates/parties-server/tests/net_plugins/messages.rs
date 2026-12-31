//! What a plugin that runs writes into the chat, as two clients get it: one of
//! today and one that knows no feature of the protocol.

#[path = "../../../parties-transport/tests/common/mod.rs"]
pub mod transport;

use parties_plugin_host::limits::{MAX_LOG_LINES, POSTS_IN};
use parties_proto::v2::server_frame::Kind as Frame;
use parties_proto::v2::{client_frame, event};
use parties_server::bounds::MAX_PLUGIN_AUTHORS;
use transport::raw;

use super::runs::{enable, log, obedient, orders, turned_on, until, until_logged};
use super::*;

const NAME: &str = "A plugin of the tests";

/// A client that names no feature when it signs in.
pub struct Old {
    pub client: raw::Client,
    control: raw::Control,
}

impl Old {
    pub async fn sign_in(server: &TestServer, seed: u8) -> Self {
        let client = raw::connect(server.address).await;
        let control = raw::sign_in(&client.connection, &wire::key(seed)).await;
        Self { client, control }
    }

    async fn event(&mut self, wanted: impl Fn(&v2::Event) -> bool) -> v2::Event {
        let begin = Instant::now();
        loop {
            assert!(begin.elapsed() < LONG, "it never came");
            let frame: Option<v2::ServerFrame> = self.control.receive().await;
            if let Some(Frame::Event(event)) = frame.expect("the stream is open").kind
                && wanted(&event)
            {
                return event;
            }
        }
    }

    async fn history(&self, channel: u64) -> v2::HistoryPage {
        let connection = &self.client.connection;
        let mut stream = raw::Control::open_with_type(connection, 0x01).await;
        stream.send(&asks_for(channel)).await;
        stream.send.finish().expect("finished");
        let mut frames = Vec::new();
        while let Some(frame) = stream.receive().await {
            frames.push(frame);
        }
        page(frames)
    }
}

fn asks_for(channel_id: u64) -> v2::ClientFrame {
    let request = v2::FetchHistory {
        channel_id,
        limit: 100,
        anchor: None,
    };
    v2::ClientFrame {
        request_id: 1,
        reason: String::new(),
        body: Some(client_frame::Body::FetchHistory(request)),
    }
}

/// The page that came in these frames, without what the server wrote itself.
fn page(frames: Vec<v2::Response>) -> v2::HistoryPage {
    let mut whole = v2::HistoryPage::default();
    for frame in frames {
        let Some(Payload::FetchHistory(page)) = frame.payload else {
            panic!("not a page of history: {frame:?}");
        };
        whole.messages.extend(page.messages);
        whole.former_members.extend(page.former_members);
    }
    whole.messages.retain(|message| message.system.is_none());
    whole
}

async fn history(by: &mut Raw, channel: u64) -> v2::HistoryPage {
    page(by.bulk_frame(asks_for(channel)).await)
}

fn of_a_plugin(event: &v2::Event) -> Option<&v2::MessageCreated> {
    match &event.body {
        Some(event::Body::MessageCreated(created)) => {
            let message = created.message.as_ref()?;
            (message.plugin_id == MUSIC).then_some(created)
        }
        _ => None,
    }
}

/// The texts of a page, each with the name that stands above it.
fn named(page: &v2::HistoryPage) -> Vec<(&str, &str)> {
    let lines = page.messages.iter().map(|message| {
        let mut names = page.former_members.iter();
        let name = names.find(|named| named.user_id == message.author_id);
        (&message.text[..], &name.expect("a name").name[..])
    });
    lines.collect()
}

fn channels(ids: &[u64]) -> Body {
    Body::SetPluginChannels(v2::SetPluginChannels {
        plugin_id: MUSIC.to_owned(),
        channel_ids: ids.to_vec(),
    })
}

fn deleted(id: u64) -> impl Fn(&v2::Event) -> bool {
    move |event| matches!(&event.body, Some(event::Body::MessageDeleted(gone)) if gone.message_id == id)
}

/// The number the plugin was told for what it wrote with this order.
fn written(log: &[v2::PluginLogLine], order: &str) -> u64 {
    let start = format!("{order}: ok ");
    let mut lines = log.iter().filter_map(|line| line.text.strip_prefix(&start));
    let id = lines
        .next()
        .unwrap_or_else(|| panic!("no {order} in {log:?}"));
    id.parse().expect("a number")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_writes_and_every_client_reads_it_with_its_name_for_good() {
    let dir = TempDir::new("plugin-writes");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let code = wire::code(&owner.create_code().await);
    drop(sign_in(&server, 2, Some(code)).await.expect("a member"));
    let mut old = Old::sign_in(&server, 2).await;
    let general = owner.channel("general");
    turned_on(&mut owner, MUSIC, "hush", "").await;
    owner.ok(channels(&[general])).await;
    until(&mut owner, MUSIC, PluginState::Running).await;

    let posts = ["hello", "@everyone", "stays"].map(|text| format!("party post {general} {text}"));
    owner.ok(orders(&posts.join(";"))).await;
    let mut ids = Vec::new();
    for text in ["hello", "@everyone", "stays"] {
        let wanted = |event: &v2::Event| of_a_plugin(event).is_some();
        let new = owner.event(wanted).await;
        assert_eq!(
            old.event(wanted).await.body,
            new.body,
            "both are told the same"
        );
        let created = of_a_plugin(&new).expect("a message");
        let message = created.message.as_ref().expect("a message");
        assert_eq!((&message.text[..], message.channel_id), (text, general));
        assert_eq!(message.mentions, Some(v2::Mentions::default()));
        let name = v2::FormerMember {
            user_id: message.author_id,
            name: NAME.to_owned(),
        };
        assert_eq!(created.former_members, [name]);
        ids.push(message.id);
    }
    let all = [("hello", NAME), ("@everyone", NAME), ("stays", NAME)];
    let pages = [
        history(&mut owner, general).await,
        old.history(general).await,
    ];
    assert_eq!(pages[0], pages[1]);
    assert_eq!(named(&pages[0]), all);

    // The plugin was told which is which. One goes by its own hand, one by that
    // of somebody who may delete messages.
    let log = until_logged(&mut owner, MUSIC, &posts[2]).await;
    let told: Vec<u64> = posts.iter().map(|order| written(&log, order)).collect();
    assert_eq!(told, ids);
    owner.ok(orders(&format!("party delete {}", ids[0]))).await;
    owner.event(deleted(ids[0])).await;
    old.event(deleted(ids[0])).await;
    let message_id = ids[1];
    let delete = v2::DeleteMessage { message_id };
    owner.ok(Body::DeleteMessage(delete)).await;
    old.event(deleted(ids[1])).await;

    // The plugin goes, and what it wrote stays as it was.
    owner.ok(remove(false)).await;
    assert!(list(&mut owner).await.is_empty());
    assert_eq!(named(&old.history(general).await), [("stays", NAME)]);
    drop(old);
    let (server, mut owner) = restarted(server, &dir).await;
    let old = Old::sign_in(&server, 2).await;
    for page in [
        history(&mut owner, general).await,
        old.history(general).await,
    ] {
        assert_eq!(named(&page), [("stays", NAME)]);
        assert_eq!(page.messages[0].plugin_id, MUSIC);
    }
    drop((owner, old));
    soon(server.server.shutdown()).await.expect("stopped");
}

/// The ten are those of the plugin, and not of the time it is on.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_plugin_turned_off_and_on_again_has_no_ten_messages_more() {
    let dir = TempDir::new("plugin-again");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let general = owner.channel("general");
    turned_on(&mut owner, MUSIC, "hush", "").await;
    owner.ok(channels(&[general])).await;
    for round in 0..5 {
        until(&mut owner, MUSIC, PluginState::Running).await;
        let begin = Instant::now();
        let ten: Vec<String> = (0..10)
            .map(|n| format!("party post {general} r{round}n{n}"))
            .collect();
        owner.ok(orders(&ten.join(";"))).await;
        until_logged(&mut owner, MUSIC, &ten[9]).await;
        owner.ok(enable(MUSIC, false)).await;
        let next = format!("party post {general} r{round}again");
        owner.ok(orders(&next)).await;
        owner.ok(enable(MUSIC, true)).await;
        let log = until_logged(&mut owner, MUSIC, &next).await;
        // The ten seconds are those of the document: on a slow machine they may
        // be over, and then it says nothing.
        if begin.elapsed() < POSTS_IN {
            let refused = format!("{next}: refused too-many");
            assert!(log.iter().any(|line| line.text == refused), "{log:?}");
            soon(server.server.shutdown()).await.expect("stopped");
            return;
        }
        // Nothing of this round is to count in the next.
        tokio::time::sleep(POSTS_IN).await;
    }
    panic!("the plugin never began anew in ten seconds");
}

/// A plugin that was removed is another when it comes again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_removed_plugin_leaves_neither_its_log_nor_its_count() {
    let dir = TempDir::new("plugin-anew");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let general = owner.channel("general");
    let ten: Vec<String> = (0..10)
        .map(|n| format!("party post {general} n{n}"))
        .collect();
    let writes_ten = async |owner: &mut Raw| {
        turned_on(owner, MUSIC, "hush", "").await;
        owner.ok(channels(&[general])).await;
        until(owner, MUSIC, PluginState::Running).await;
        owner.ok(orders(&ten.join(";"))).await;
        let log = until_logged(owner, MUSIC, &ten[9]).await;
        for order in &ten {
            written(&log, order);
        }
    };
    writes_ten(&mut owner).await;

    owner.ok(remove(false)).await;
    let begin = Instant::now();
    // Its id is free once its files are gone.
    while let Err(status) = install(&mut owner, &obedient("1.0.0")).await {
        assert!(begin.elapsed() < LONG, "it is not free: {status:?}");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(log(&mut owner, MUSIC).await, []);
    writes_ten(&mut owner).await;
    soon(server.server.shutdown()).await.expect("stopped");
}

/// A plugin that wrote as many lines as it may has not written away why it
/// cannot write into the chat.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_full_minute_of_the_log_has_room_for_why_a_plugin_has_no_name() {
    let dir = TempDir::new("plugin-unnamed");
    let server = start(dir.path(), test_limits());
    drop(claim(&server, OWNER).await);
    soon(server.server.shutdown()).await.expect("stopped");
    let database = rusqlite::Connection::open(dir.path().join("parties.db"));
    let mut database = database.expect("the database");
    let names = database.transaction().expect("a transaction");
    for number in 1..=MAX_PLUGIN_AUTHORS {
        let insert = "INSERT INTO plugin_authors (id, plugin_id, name) VALUES (?1, ?2, ?1)";
        let id = 1_000_000 + i64::try_from(number).expect("a number");
        names.execute(insert, (id, MUSIC)).expect("a row");
    }
    names.commit().expect("written");
    drop(database);

    let (server, mut owner) = started(&dir).await;
    let general = owner.channel("general");
    turned_on(&mut owner, MUSIC, "hush", "").await;
    owner.ok(channels(&[general])).await;
    until(&mut owner, MUSIC, PluginState::Running).await;
    let post = format!("party post {general} hello");
    let all = format!("strain print {MAX_LOG_LINES} 5;{post};{post}");
    owner.ok(orders(&all)).await;
    let log = until_logged(&mut owner, MUSIC, "the names of all plugins").await;
    let printed = log.iter().filter(|line| line.text == "xxxxx").count();
    let bound = usize::try_from(MAX_LOG_LINES).expect("a number");
    assert_eq!(printed, bound);
    let of_the_post = log.iter().filter(|line| line.text.starts_with(&post));
    assert_eq!(of_the_post.count(), 0, "the minute was full");
    soon(server.server.shutdown()).await.expect("stopped");
}

/// Every refusal is an answer: the plugin goes on, and is told the same of a
/// channel it is not on for as of one that is not there.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_a_plugin_may_not_write_it_is_refused() {
    let dir = TempDir::new("plugin-refused");
    let server = start(dir.path(), test_limits());
    let mut owner = claim(&server, OWNER).await;
    let (on, off) = (owner.channel("general"), owner.channel("General"));
    let update = v2::UpdateServerSettings {
        base_revision: owner
            .session
            .ready
            .settings
            .as_ref()
            .expect("them")
            .revision,
        max_message_chars: Some(8),
        ..Default::default()
    };
    owner.ok(Body::UpdateServerSettings(update)).await;
    turned_on(&mut owner, MUSIC, "hush", "").await;
    owner.ok(channels(&[on])).await;
    until(&mut owner, MUSIC, PluginState::Running).await;

    let mut wanted = vec![
        (format!("party post {off} a"), "refused no-such-channel"),
        ("party post 4242 a".to_owned(), "refused no-such-channel"),
        (format!("party post {on} ninechars"), "refused invalid"),
        ("party delete 4242".to_owned(), "refused no-such-channel"),
    ];
    // Ten in ten seconds, those that were refused with them.
    wanted.extend((0..6).map(|n| (format!("party post {on} n{n}"), "ok ")));
    wanted.push((format!("party post {on} n6"), "refused too-many"));
    let all: Vec<&str> = wanted.iter().map(|(order, _)| &order[..]).collect();
    owner.ok(orders(&all.join(";"))).await;
    let log = until_logged(&mut owner, MUSIC, all.last().expect("one")).await;
    for (order, answer) in &wanted {
        let line = format!("{order}: {answer}");
        let is_there = log.iter().any(|logged| logged.text.starts_with(&line));
        assert!(is_there, "{line} is not in {log:?}");
    }
    assert_eq!(history(&mut owner, on).await.messages.len(), 6);
    let info = until(&mut owner, MUSIC, PluginState::Running).await;
    assert!(info.enabled);

    // Off for a moment, it writes nothing of what it still wanted to.
    owner.ok(enable(MUSIC, false)).await;
    until(&mut owner, MUSIC, PluginState::Off).await;
    assert_eq!(history(&mut owner, on).await.messages.len(), 6);
    soon(server.server.shutdown()).await.expect("stopped");
}
