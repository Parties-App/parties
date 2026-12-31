//! Pages of a plugin against the real server
//! (`docs/architecture/21-plugins.md` section 6): what two members and the
//! plugin say to each other, and what becomes of a page whatever happens to the
//! plugin, the activity, the member or the server.

#[path = "support/playing.rs"]
mod playing;
mod support;

use core::time::Duration;
use std::time::Instant;

use parties_core::{
    Change, ConnectionState, NotSent, OpenPageError, Page, PageEvent, PageOver, PageState, Row,
    ServerRef, SessionHandle,
};
use parties_identity::{Host, JoinLink};
use parties_perm::Permissions;
use parties_proto::limits::MAX_OPEN_PAGES;
use parties_proto::v2::{self, ChannelKind, overwrite::Target};
use parties_testkit::{ImpairedRelay, LinkImpairment};
use playing::*;
use support::real::RealServer;
use support::voice::Voice;
use support::{Client, soon, wait_for};

/// Two members in a channel in which an activity of the plugin runs.
struct Party {
    server: RealServer,
    owner: SessionHandle,
    member: SessionHandle,
    channel: u64,
    activity: u64,
    clients: [Client; 2],
    relays: [ImpairedRelay; 2],
}

impl Party {
    /// Between each of the two and the server there is a relay.
    async fn new(seed: u8) -> Self {
        let server = RealServer::start(seed);
        let relays = [0, 1].map(|one| {
            let relay = ImpairedRelay::start(server.address, one + u64::from(seed));
            relay.expect("a relay on loopback")
        });
        let clients = [Client::new(seed + 1), Client::new(seed + 2)];
        let owner_link = through(&relays[0], &server);
        let owner_link = owner_link.with_join_code(server.owner_code());
        let owner = sign_in(&clients[0], owner_link).await;
        let member_link = through(&relays[1], &server).with_join_code(code_of(&owner).await);
        let member = sign_in(&clients[1], member_link).await;
        let channel = owner.state().channels_of(ChannelKind::Text)[0].id;
        plays_in(&owner, &mut owner.reader(), channel).await;
        let activity = starts(&owner, channel).await;
        for one in [&owner, &member] {
            wait_for(&mut one.reader(), |state| {
                state.plugins.activities.contains(activity)
            })
            .await;
        }
        Self {
            server,
            owner,
            member,
            channel,
            activity,
            clients,
            relays,
        }
    }

    async fn orders(&self, order: &str) -> String {
        let done = obeys(&self.owner, self.channel, order).await;
        done.expect("it answers")
    }

    /// Takes from the member what this permission is for.
    async fn denies(&self, denied: Permissions) {
        let state = self.owner.state();
        let channel = state.channels.get(self.channel).expect("the channel");
        let set = v2::SetOverwrite {
            channel_id: self.channel,
            base_revision: channel.revision,
            overwrite: Some(v2::Overwrite {
                allow: 0,
                deny: denied.bits(),
                target: Some(Target::UserId(self.member.state().user_id)),
            }),
        };
        soon(self.owner.request(set)).await.expect("set");
    }
}

fn through(relay: &ImpairedRelay, server: &RealServer) -> ServerRef {
    let front = relay.front_addr();
    let host = Host::from_ip(front.ip()).expect("an address of one host");
    let link = JoinLink::new(host, front.port(), None, server.key.public_key());
    ServerRef::link(&link.expect("a port above zero")).expect("a link")
}

async fn code_of(owner: &SessionHandle) -> parties_identity::JoinCode {
    let created = soon(owner.request(v2::CreateJoinCode::default())).await;
    support::real::secret(&created.expect("a join code").code)
}

/// The page is over for this reason, and says nothing more. What the plugin
/// said before may come first.
async fn is_over(page: &mut Page, reason: PageOver) {
    loop {
        match next(page).await {
            PageEvent::Over(over) => break assert_eq!(over, reason),
            PageEvent::Message(_) => {}
            other => panic!("it is over, and not {other:?}"),
        }
    }
    assert_eq!(soon(page.next()).await, None);
    assert_eq!(page.state(), PageState::Over(reason));
    assert_eq!(page.send(b"late"), Err(NotSent::NotOpen));
}

/// Says a hundred things as fast as it may, and hears each of them again.
async fn talks(mut page: Page, who: &str) {
    let texts: Vec<String> = (0..100).map(|turn| format!("say {who} {turn}")).collect();
    let mut heard = Vec::new();
    let mut said = texts.iter().peekable();
    while heard.len() < texts.len() {
        while let Some(text) = said.peek() {
            match page.send(text.as_bytes()) {
                Ok(()) => said.next(),
                Err(NotSent::NoRoom | NotSent::TooOften) => break,
                Err(other) => panic!("it is open: {other}"),
            };
        }
        match next(&mut page).await {
            PageEvent::Message(text) => heard.push(String::from_utf8(text.to_vec()).unwrap()),
            PageEvent::Room => {}
            other => panic!("an answer, and not {other:?}"),
        }
    }
    assert_eq!(heard, texts);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_members_and_the_plugin_talk_over_a_path_that_loses_packets() {
    let party = Party::new(60).await;
    let bad = LinkImpairment::impair(0.05, 10, 5, 0.0);
    for relay in &party.relays {
        relay.set_both(bad);
    }
    let mut pages = Vec::new();
    for one in [&party.owner, &party.member] {
        let mut page = opens(one, party.activity).await;
        stands(one, page.id(), Some(PageState::Open)).await;
        // The plugin knows who it is, whatever the page says.
        let whose = asks(&mut page, "whose").await;
        let user = format!("by {}", one.state().user_id);
        assert!(whose.ends_with(&user), "{whose}");
        pages.push(page);
    }
    // One word of the plugin for both of them.
    let all = format!("party send-all {} together", party.activity);
    assert_eq!(party.orders(&all).await, "ok");
    for page in &mut pages {
        assert_eq!(hears(page).await, "together");
    }
    let [second, first] = [pages.pop(), pages.pop()].map(|page| page.expect("a page"));
    let both = async { tokio::join!(talks(first, "one"), talks(second, "two")) };
    let done = tokio::time::timeout(Duration::from_secs(60), both).await;
    done.expect("all of it is said in time");
    party.server.shutdown().await;
}

/// The time of the plugin and that of both members are one.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn everybody_has_the_time_of_the_party() {
    let party = Party::new(63).await;
    let clocks = [&party.owner, &party.member].map(|one| one.state().plugins.time.clone());
    let shown = || {
        clocks
            .each_ref()
            .map(|clock| clock.now_ms().expect("a time"))
    };
    let before = shown();
    let now = party.orders("party now").await;
    let now: u64 = now.parse().expect("a number");
    let after = shown();
    let step = u64::try_from(support::STEP.as_millis()).expect("short");
    for (before, after) in before.into_iter().zip(after) {
        // No more than a step takes, however busy the machine is.
        assert!(before <= now + step, "{before} is after {now}");
        assert!(now <= after + step, "{after} is before {now}");
    }

    // Nothing is heard of the server now, and it goes on all the same.
    let before = shown();
    let begin = Instant::now();
    tokio::time::sleep(Duration::from_millis(50)).await;
    let passed = u64::try_from(begin.elapsed().as_millis()).expect("short");
    for (before, after) in before.into_iter().zip(shown()) {
        assert!(
            after - before >= passed,
            "{after} is {passed} after {before}"
        );
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_begins_anew_when_the_plugin_does() {
    let party = Party::new(66).await;
    let mut page = opens(&party.member, party.activity).await;
    let mut other = opens(&party.owner, party.activity).await;
    let ids = [page.id(), other.id()];
    assert_eq!(asks(&mut page, "say hello").await, "say hello");

    // A fault of the plugin ends its run, and so every page of it.
    page.send(b"trap").expect("sent");
    for page in [&mut page, &mut other] {
        begins_anew(page).await;
        // It knows nothing of what was before.
        assert_eq!(asks(page, "say again").await, "say again");
    }

    // So does an update.
    installs(&party.owner, "1.1.0").await;
    for page in [&mut page, &mut other] {
        begins_anew(page).await;
        assert_eq!(asks(page, "say new").await, "say new");
    }
    let running = &party.member.state().plugins.running;
    assert_eq!(running[MUSIC].version, "1.1.0");
    assert_eq!([page.id(), other.id()], ids);
    party.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_comes_back_with_its_server() {
    let party = Party::new(69).await;
    let mut page = opens(&party.member, party.activity).await;
    let id = page.id();
    let clock = party.member.state().plugins.time.clone();
    let before = clock.now_ms();
    let mut reader = party.member.reader();
    // The activity outlives the server, and the plugin runs again after a while.
    let server = party.server.restarted(true).await;
    // It may have begun anew once more, between the end of the plugin and that
    // of the server.
    let answered = async {
        loop {
            match page.next().await.expect("the page is not over") {
                // It may be gone again already, and then begins once more.
                PageEvent::Began => drop(page.send(b"say again")),
                PageEvent::Message(text) => break text,
                other => panic!("an answer, and not {other:?}"),
            }
        }
    };
    let answered = tokio::time::timeout(RUNS_WITHIN, answered).await;
    let answered = answered.expect("the plugin runs again in time");
    assert_eq!(answered.as_ref(), b"say again");
    assert_eq!(page.id(), id);
    // It is one clock, and it never went back.
    assert_eq!(party.member.state().plugins.time, clock);
    assert!(clock.now_ms() >= before);

    // Its host turns the plugins off.
    let server = server.restarted(false).await;
    loop {
        match next(&mut page).await {
            PageEvent::Over(over) => break assert_eq!(over, PageOver::Ended),
            PageEvent::Began => {}
            other => panic!("it is over, and not {other:?}"),
        }
    }
    wait_for(&mut reader, |state| {
        state.connection.is_connected() && !state.plugins.offered
    })
    .await;
    let none = party.member.open_page(party.activity, "en").await;
    assert_eq!(none.unwrap_err(), OpenPageError::NotOffered);
    server.shutdown().await;
}

/// Every way it is over for good. Each is told once, to the page and in the
/// changes of the state.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_is_over_with_its_activity_or_the_right_to_it() {
    let party = Party::new(72).await;
    let mut changes = party.member.reader().changes();
    let unknown = soon(party.member.open_page(party.activity + 1000, "en")).await;
    is_over(&mut unknown.expect("a page"), PageOver::NotFound).await;

    let mut page = opens(&party.member, party.activity).await;
    let id = page.id();
    party.orders(&format!("party end {}", party.activity)).await;
    is_over(&mut page, PageOver::Ended).await;
    stands(&party.member, id, None).await;
    drop(page);

    let activity = starts(&party.owner, party.channel).await;
    let mut page = opens(&party.member, activity).await;
    party.denies(Permissions::USE_ACTIVITIES).await;
    is_over(&mut page, PageOver::NotAllowed).await;
    // And there is no other.
    let refused = soon(party.member.open_page(activity, "en")).await;
    is_over(&mut refused.expect("a page"), PageOver::NotAllowed).await;
    party.denies(Permissions::EMPTY).await;

    let mut page = opens(&party.member, activity).await;
    party.denies(Permissions::VIEW_CHANNEL).await;
    is_over(&mut page, PageOver::Ended).await;
    party.denies(Permissions::EMPTY).await;

    let mut page = opens(&party.member, activity).await;
    enable(&party.owner, false).await;
    is_over(&mut page, PageOver::Ended).await;

    let mut told = Vec::new();
    while told.len() < 6 {
        let batch = support::next_changes(&mut changes).await;
        told.extend(batch.iter().filter_map(|change| match change {
            Change::PageOver { page, reason, .. } => Some((*page, *reason)),
            _ => None,
        }));
    }
    let reasons: Vec<PageOver> = told.iter().map(|(_, reason)| *reason).collect();
    let first = [PageOver::NotFound, PageOver::Ended];
    let refused = [PageOver::NotAllowed; 2];
    assert_eq!(reasons, [first, refused, [PageOver::Ended; 2]].concat());
    party.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_is_over_when_the_member_is_no_longer_in_the_party() {
    let party = Party::new(75).await;
    let mut kicked = opens(&party.member, party.activity).await;
    let user_id = party.member.state().user_id;
    let kick = v2::KickMember { user_id };
    soon(party.owner.request(kick)).await.expect("kicked");
    // Whichever is heard first: the server ends the page, and the connection.
    let why = loop {
        if let PageEvent::Over(why) = next(&mut kicked).await {
            break why;
        }
    };
    assert!(matches!(why, PageOver::Ended | PageOver::Left), "{why:?}");
    wait_for(&mut party.member.reader(), |state| {
        matches!(state.connection, ConnectionState::Disconnected(_))
    })
    .await;
    let none = party.member.open_page(party.activity, "en").await;
    assert_eq!(none.unwrap_err(), OpenPageError::NotConnected);

    let mut left = opens(&party.owner, party.activity).await;
    assert!(soon(party.clients[0].engine.disconnect(party.owner.id())).await);
    is_over(&mut left, PageOver::Left).await;
    let none = party.owner.open_page(party.activity, "en").await;
    assert_eq!(none.unwrap_err(), OpenPageError::NoSuchSession);
    party.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn so_many_pages_are_open_and_one_that_is_closed_makes_room() {
    let party = Party::new(78).await;
    let member = &party.member;
    let bad = member.open_page(party.activity, "no language").await;
    assert_eq!(bad.unwrap_err(), OpenPageError::Language);
    let mut pages = Vec::new();
    for _ in 0..MAX_OPEN_PAGES {
        pages.push(opens(member, party.activity).await);
    }
    let more = member.open_page(party.activity, "en").await;
    assert_eq!(more.unwrap_err(), OpenPageError::TooMany);

    // Whoever drops one, or closes it by its number, has room for another.
    // What was said before still arrives.
    let heard = format!("party send-all {} dropped", party.activity);
    let last = pages.pop().expect("a page");
    last.send(heard.as_bytes()).expect("sent");
    drop(last);
    for page in &mut pages {
        assert_eq!(hears(page).await, "dropped");
    }
    let next = opens(member, party.activity).await;
    let mut closed = pages.remove(0);
    let mut changes = member.reader().changes();
    member.close_page(closed.id()).await;
    is_over(&mut closed, PageOver::Closed).await;
    let gone = Change::Page(Row::Removed(closed.id()));
    while !support::next_changes(&mut changes).await.contains(&gone) {}
    opens(member, party.activity).await;
    // The others were not touched.
    assert_eq!(asks(&mut pages[0], "say here").await, "say here");
    drop(next);
    party.server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_picture_comes_whole_and_again_when_it_changes() {
    let party = Party::new(81).await;
    let mut page = opens(&party.member, party.activity).await;
    let picture = |event: PageEvent| match event {
        PageEvent::Picture(picture) => {
            assert_eq!(picture.name, "card");
            picture.file.map(|file| file.len())
        }
        other => panic!("a picture, and not {other:?}"),
    };
    page.ask_picture("card").expect("asked");
    assert_eq!(picture(next(&mut page).await), None);
    for len in [100_000, 500_000] {
        let set = format!("party picture {} card 64 {len}", party.activity);
        assert_eq!(party.orders(&set).await, "ok");
        assert_eq!(picture(next(&mut page).await), Some(len));
    }
    let gone = format!("party no-picture {} card", party.activity);
    assert_eq!(party.orders(&gone).await, "ok");
    assert_eq!(picture(next(&mut page).await), None);
    party.server.shutdown().await;
}

/// Two members talk to each other in a voice room, and one of them has a page
/// nobody reads, on which the plugin pours, and one that is read all the time.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_page_nobody_reads_holds_up_neither_voice_nor_chat_nor_another_page() {
    let party = Party::new(84).await;
    let link = ServerRef::link(&party.server.link(None)).expect("a link");
    let link = link.with_join_code(code_of(&party.owner).await);
    let listener = Voice::signed_in(87, link).await;
    let listens = listener.client.engine.session(listener.session);
    let listens = listens.expect("the session");
    let code = code_of(&party.owner).await;
    let link = ServerRef::link(&party.server.link(None)).expect("a link");
    let speaker = Voice::signed_in(88, link.with_join_code(code)).await;
    let room = listener.state().channels_of(ChannelKind::Voice)[0].id;
    for voice in [&listener, &speaker] {
        voice.join(room).await;
    }

    let mut unread = opens(&listens, party.activity).await;
    let mut read = opens(&listens, party.activity).await;
    let reading = tokio::spawn(async move {
        let mut poured = 0;
        while poured < 30 {
            poured += usize::from(hears(&mut read).await.len() == 16_000);
        }
        read
    });
    // Twice as much as goes to a page that is not read.
    let pour = format!("party pour {} 30 16000", party.activity);
    assert_eq!(party.orders(&pour).await, "poured");
    let mut read = soon(reading).await.expect("all of it was read");
    assert_eq!(asks(&mut read, "say here").await, "say here");

    speaker.talk(700.0);
    listener.hears(700.0).await;
    let mut reader = listener.client.reader(listener.session);
    soon(listens.open_chat(party.channel)).await.expect("open");
    let new = parties_core::NewMessage::text("hello");
    let chat = soon(party.owner.open_chat(party.channel)).await;
    chat.expect("open");
    let sent = soon(party.owner.send_message(party.channel, new)).await;
    sent.expect("sent");
    wait_for(&mut reader, |state| {
        let chat = state.chats.get(party.channel);
        chat.is_some_and(|chat| !chat.messages.is_empty())
    })
    .await;
    // It lost nothing so far, and what it was sent is there, in order.
    stands(&listens, unread.id(), Some(PageState::Open)).await;
    for turn in 0..30 {
        let text = hears(&mut unread).await;
        assert_eq!(text.trim_end(), turn.to_string());
    }
    party.server.shutdown().await;
}
