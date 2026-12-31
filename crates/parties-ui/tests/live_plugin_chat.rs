//! What a plugin of the party wrote, from the scripted server to the mounted
//! chat: in the window, in the smallest one, and on a phone.

#![cfg(feature = "live")]

mod common;
mod live_support;

use common::{
    Harness,
    audit::{self, nodes},
    authors::{SQUARE, SYMBOL, within},
    phone::SIZE,
    phone_chat,
};
use live_support::{BulkStream, GENERAL, Live, POLL, TestServer, snapshot, soon};
use parties_perm::Permissions;
use parties_proto::bytes::BytesMut;
use parties_proto::frame::FrameCodec;
use parties_proto::stream::StreamType;
use parties_proto::v2::{self, event, response};
use parties_testkit::TestPlugin;
use parties_transport::{FrameReader, SendStream};
use parties_ui::{
    Command,
    commands::ReportCommand,
    model::{
        AuthorPicture, ChatItem, Message, MessageId, PluginPicture, ReportSubject, ShellState,
    },
    theme::metrics::{WINDOW_HEIGHT, WINDOW_MIN_HEIGHT, WINDOW_MIN_WIDTH, WINDOW_WIDTH},
};

/// The plugin, and the number the server gave the plugin as an author. No member has it.
const PLUGIN: u64 = 40;
const RADIO: &str = "org.example.radio";
/// The longest name an author can have.
const NAME: &str = "A radio that plays all the night";
const JONAS: u64 = 8;

fn said(id: u64, by: u64, text: &str) -> v2::Message {
    v2::Message {
        id,
        channel_id: GENERAL,
        author_id: by,
        plugin_id: if by == PLUGIN { RADIO } else { "" }.to_owned(),
        text: text.to_owned(),
        // No server of ours says so; the client does not go by it either.
        mentions: (by == PLUGIN).then(|| v2::Mentions {
            everyone: true,
            ..v2::Mentions::default()
        }),
        ..v2::Message::default()
    }
}

fn named() -> Vec<v2::FormerMember> {
    let name = NAME.to_owned();
    vec![v2::FormerMember {
        user_id: PLUGIN,
        name,
    }]
}

fn shown(state: &ShellState, id: u64) -> Option<&Message> {
    let mut items = state.chat.items.iter();
    items.find_map(|item| match item {
        ChatItem::Message(message) if message.id == MessageId(id) => Some(&**message),
        _ => None,
    })
}

/// The plugin as the server has it running, with the face the client asks for.
fn running() -> (v2::Plugin, Vec<u8>) {
    let (bytes, sha512) = TestPlugin::new(RADIO, "1.0.0").face();
    let face = v2::PluginPart {
        size: bytes.len() as u64,
        sha512: sha512.to_vec().into(),
    };
    let plugin = v2::Plugin {
        id: RADIO.to_owned(),
        version: "1.0.0".to_owned(),
        face: Some(face),
        ..v2::Plugin::default()
    };
    (plugin, bytes)
}

/// The client is asking for the face of the plugin, and nothing was sent yet.
struct AsksFace(SendStream, FrameReader<v2::DownloadHeader>);

impl AsksFace {
    async fn gives(mut self, face: &[u8]) {
        let header = self.1.next().await.expect("a header").expect("a header");
        let part = header.plugin_part.expect("a part of a plugin");
        assert_eq!(part.plugin_id, RADIO);
        let accepted = v2::DownloadAccepted {
            size: face.len() as u64,
            offset: 0,
            sha512: part.sha512,
        };
        let mut frame = BytesMut::new();
        let reply = v2::DownloadReply::from(accepted);
        let encoded = FrameCodec::TRANSFER.encode(&reply, &mut frame);
        encoded.expect("a reply fits");
        self.0.write_all(&frame).await.expect("sent");
        self.0.write_all(face).await.expect("sent");
        self.0.finish().expect("it ends once");
    }
}

/// The history and the face of the plugin, asked for in any order.
async fn asked(peer: &live_support::Peer) -> (BulkStream, AsksFace) {
    let (mut history, mut face) = (None, None);
    while history.is_none() || face.is_none() {
        let (kind, send, recv) = peer.any_stream().await;
        if kind == StreamType::Download {
            let reader = FrameReader::new(recv, FrameCodec::TRANSFER);
            face = Some(AsksFace(send, reader));
        } else {
            assert_eq!(kind, StreamType::Bulk);
            history = Some(BulkStream::read(send, recv).await);
        }
    }
    history.zip(face).expect("both were asked for")
}

/// A client whose user may do everything in a chat with two messages of a
/// plugin, one from the history and one that came, and one of a member who
/// answers it. The face of the plugin is not there yet.
async fn reads() -> (TestServer, live_support::Peer, Live, AsksFace) {
    let mut ready = snapshot("Night Shift");
    ready.channel_permissions.push(v2::ChannelPermissions {
        channel_id: GENERAL,
        permissions: Permissions::ALL.bits(),
    });
    ready.plugins = vec![running().0];
    let mut server = TestServer::start(1, ready);
    let live = Live::start().await;
    live.join(&server).await;
    let mut peer = server.peer().await;
    let (mut asked, face) = asked(&peer).await;
    let mut answer = said(302, JONAS, "What is on?");
    answer.reply_to = Some(v2::ReplyReference {
        message_id: 301,
        author_id: PLUGIN,
        plugin_id: RADIO.to_owned(),
        excerpt: "Now playing".to_owned(),
        ..v2::ReplyReference::default()
    });
    let page = v2::Response {
        request_id: asked.request.request_id,
        status: None,
        payload: Some(response::Payload::FetchHistory(v2::HistoryPage {
            messages: vec![said(301, PLUGIN, "Now playing"), answer],
            reached_start: true,
            reached_end: true,
            former_members: named(),
        })),
    };
    asked.send(&[page]).await;
    asked.finish();
    live.until("the history", |state| shown(state, 302).is_some())
        .await;
    let created = v2::MessageCreated {
        message: Some(said(303, PLUGIN, "@everyone, the next song")),
        former_members: named(),
    };
    peer.event(event::Body::MessageCreated(created)).await;
    live.until("the new message", |state| shown(state, 303).is_some())
        .await;
    (server, peer, live, face)
}

/// The texts the window has inside of the element `id`.
fn words(window: &mut Harness, id: &str) -> Vec<String> {
    window.pass();
    let name = window.name(id);
    let drawn = nodes(&window.tree);
    let inside =
        (0..drawn.len()).filter(|at| drawn[*at].is_text() && audit::is_in(&drawn, *at, &name));
    inside.filter_map(|at| drawn[at].text.clone()).collect()
}

/// The rows of the menu of a message.
fn menu(window: &mut Harness, id: u64) -> Vec<&'static str> {
    window
        .model
        .dispatch(Command::OpenMessageMenu(MessageId(id)));
    window.pass();
    let rows = [
        "reply",
        "thumbs-up",
        "copy",
        "edit",
        "pin",
        "report",
        "delete",
    ];
    let there = rows
        .into_iter()
        .filter(|row| window.exists(&format!("message-menu-{row}")));
    there.collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_message_of_a_plugin_has_its_name_and_a_menu_of_what_works() {
    let (server, mut peer, live, _face) = reads().await;
    let state = live.state();
    for id in [301, 303] {
        let message = shown(&state, id).expect("a message");
        assert_eq!(message.author, NAME);
        let not_yet = AuthorPicture::Plugin(PluginPicture::default());
        assert_eq!(message.avatar, not_yet, "no member's picture");
        assert!(message.by_plugin() && !message.mine && !message.mentions_me);
    }
    let answered = shown(&state, 302).and_then(|message| message.reply_to.clone());
    let answered = answered.expect("an answer");
    assert_eq!(answered.author, NAME);
    assert!(answered.avatar.is_plugin());
    assert!(!shown(&state, 302).expect("a message").by_plugin());

    for size in [
        (WINDOW_WIDTH, WINDOW_HEIGHT),
        (WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT),
    ] {
        let mut window = Harness::on_model_in(live.model.clone(), false, size);
        assert!(!window.has_class("message-303", "mentions-me"));
        for (id, text) in [(301, "Now playing"), (303, "@everyone, the next song")] {
            let words = words(&mut window, &format!("message-{id}"));
            assert!(words.iter().any(|word| word == NAME), "{words:?}");
            assert!(words.iter().any(|word| word == text), "{words:?}");
        }
        assert_eq!(audit::audit(&window.tree, false), [""; 0], "{size:?}");
        let of_the_plugin = menu(&mut window, 303);
        assert_eq!(
            of_the_plugin,
            ["reply", "thumbs-up", "copy", "pin", "delete"]
        );
        let of_a_member = menu(&mut window, 302);
        assert_eq!(
            of_a_member,
            ["reply", "thumbs-up", "copy", "pin", "report", "delete"]
        );
        window.model.dispatch(Command::CloseMenus);
    }

    // A report that is asked for in another way opens no dialog.
    let report = |id| Command::Reports(ReportCommand::Ask(ReportSubject::Message(MessageId(id))));
    live.dispatch(report(303));
    assert_eq!(live.state().prompt, None);
    live.dispatch(report(302));
    assert!(live.state().prompt.is_some());
    live.dispatch(Command::CancelPrompt);

    // Whoever may delete messages deletes it as any other.
    live.dispatch(Command::AskDeleteMessage(MessageId(303)));
    live.dispatch(Command::AcceptPrompt);
    let (request, deleted) = peer
        .expect(|body| match body {
            v2::client_frame::Body::DeleteMessage(delete) => Some(delete.message_id),
            _ => None,
        })
        .await;
    assert_eq!(deleted, 303);
    peer.ok(request, None).await;
    let gone = v2::MessageDeleted {
        channel_id: GENERAL,
        message_id: 303,
    };
    peer.event(event::Body::MessageDeleted(gone)).await;
    live.until("the message gone", |state| shown(state, 303).is_none())
        .await;
    live.core.stop().await;
    server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn on_a_phone_the_author_leads_nowhere_and_the_sheet_offers_what_works() {
    let (server, _peer, live, _face) = reads().await;
    for size in [SIZE, (320, 568)] {
        let mut phone = phone_chat::open_at(live.state(), size);
        for id in [301, 303] {
            for part in ["picture", "author"] {
                phone.press(&format!("message-{id}-{part}"));
                assert_eq!(phone.sent(), [], "{id} {part}");
            }
            let words = words(&mut phone.window, &format!("message-{id}"));
            assert!(words.iter().any(|word| word == NAME), "{words:?}");
        }
        phone.press("message-302-author");
        assert_eq!(phone.sent().len(), 1, "a member has a card");
        phone.window.model.dispatch(Command::CloseMenus);
        phone.settle();

        for (id, reports) in [(303, false), (302, true)] {
            phone.long_press(&format!("message-{id}"));
            assert!(phone.exists("phone-message-sheet"));
            for (row, there) in [
                ("reply", true),
                ("copy", true),
                ("edit", false),
                ("pin", true),
                ("report", reports),
                ("delete", true),
            ] {
                let id = format!("phone-message-menu-{row}");
                assert_eq!(phone.exists(&id), there, "{id}");
            }
            phone.back();
            phone.settle();
        }
    }
    live.core.stop().await;
    server.shutdown().await;
}

/// What stands beside the messages of the plugin, and beside the answer to one.
fn pictures(state: &ShellState) -> Vec<PluginPicture> {
    let of = |id| shown(state, id).expect("a message");
    let answered = of(302).reply_to.as_ref().expect("an answer");
    [&of(301).avatar, &of(303).avatar, &answered.avatar]
        .into_iter()
        .map(|picture| match picture {
            AuthorPicture::Plugin(plugin) => plugin.clone(),
            AuthorPicture::Member(_) => panic!("a picture of a member"),
        })
        .collect()
}

/// How many elements of this class the last message has.
fn signs(window: &mut Harness, class: &str) -> usize {
    window.pass();
    within(&mut window.tree, "message-303", class).len()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_icon_comes_to_the_messages_on_show_and_goes_with_the_plugin() {
    let (server, mut peer, live, asks_face) = reads().await;
    let mut window = Harness::on_model_in(
        live.model.clone(),
        false,
        (WINDOW_MIN_WIDTH, WINDOW_MIN_HEIGHT),
    );
    assert_eq!(signs(&mut window, SQUARE), 1);
    assert_eq!(signs(&mut window, SYMBOL), 1);

    let (plugin, face) = running();
    asks_face.gives(&face).await;
    let state = live
        .until("the icon", |state| pictures(state)[0].icon.is_some())
        .await;
    let icons = pictures(&state);
    let first = icons[0].icon.as_ref().expect("an icon");
    for picture in &icons {
        let icon = picture.icon.as_ref().expect("it is at every place at once");
        assert!(
            std::sync::Arc::ptr_eq(&icon.bytes, &first.bytes),
            "one copy"
        );
        assert!(!picture.is_gone);
    }
    // The icon of this plugin is the header of a picture and nothing more:
    // what cannot be read leaves the symbol where it is.
    assert_eq!(signs(&mut window, SYMBOL), 1);

    let removed = v2::PluginRemoved {
        plugin_id: RADIO.to_owned(),
    };
    peer.event(event::Body::PluginRemoved(removed)).await;
    let state = live
        .until("the plugin gone", |state| pictures(state)[0].is_gone)
        .await;
    let gone = PluginPicture {
        icon: None,
        is_gone: true,
    };
    assert_eq!(pictures(&state), [gone.clone(), gone.clone(), gone]);
    assert!(shown(&state, 303).expect("a message").by_plugin());

    // It is back before its face is.
    let changed = v2::PluginChanged {
        plugin: Some(plugin),
    };
    peer.event(event::Body::PluginChanged(changed)).await;
    live.until("the plugin back", |state| !pictures(state)[0].is_gone)
        .await;
    live.core.stop().await;
    server.shutdown().await;
}

/// Every session has its own icons; without an end to them the client would hold
/// those of each it ever had.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_icons_of_a_party_go_with_its_session() {
    let (server, mut peer, live, asks_face) = reads().await;
    asks_face.gives(&running().1).await;
    let state = live
        .until("the icon", |state| pictures(state)[0].icon.is_some())
        .await;
    let icon = pictures(&state).remove(0).icon.expect("an icon");
    drop(state);
    let held = std::sync::Arc::downgrade(&icon.bytes);
    drop(icon);
    assert!(held.strong_count() > 0, "the chat on show has it");

    live.dispatch(Command::AskLeaveParty);
    live.dispatch(Command::AcceptPrompt);
    let (request, ()) = peer
        .expect(|body| matches!(body, v2::client_frame::Body::LeaveServer(_)).then_some(()))
        .await;
    peer.ok(request, None).await;
    live.until("Home without the party", |state| {
        state.home.parties.is_empty()
    })
    .await;
    soon(async {
        while held.strong_count() > 0 {
            tokio::time::sleep(POLL).await;
        }
    })
    .await;
    live.core.stop().await;
    server.shutdown().await;
}
