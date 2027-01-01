//! Reports as a view uses them: against the real server, in process, and
//! what the mirror makes of the events of a scripted one
//! (`docs/architecture/07-server-management.md` section 12).

mod support;

use parties_core::{
    Change, Connect, NewMessage, RequestError, ServerRef, SessionHandle, SessionReader,
};
use parties_perm::Permissions;
use parties_proto::v2::submit_report::Subject;
use parties_proto::v2::{
    self, ChannelKind, ReportReason, ReportState, ReportsChanged, StatusCode, event,
};
use support::real::{RealServer, secret};
use support::{Client, TestServer, next_changes, snapshot, soon, wait_for};

struct Seat {
    /// The engine goes with it.
    _client: Client,
    handle: SessionHandle,
    reader: SessionReader,
    user_id: u64,
}

async fn seat(seed: u8, reference: ServerRef) -> Seat {
    let client = Client::new(seed);
    let connected = soon(client.engine.connect(reference))
        .await
        .expect("the server admits the session");
    let Connect::Connected(session) = connected else {
        panic!("a link vouches for the key");
    };
    let handle = client.engine.session(session).expect("the session");
    Seat {
        user_id: handle.state().user_id,
        reader: client.reader(session),
        _client: client,
        handle,
    }
}

fn report(subject: Subject, note: &str) -> v2::SubmitReport {
    v2::SubmitReport {
        subject: Some(subject),
        reason: ReportReason::Insults.into(),
        note: note.to_owned(),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_report_goes_from_a_member_to_a_reader_and_is_settled() {
    let server = RealServer::start(210);
    let link = ServerRef::link(&server.link(None)).expect("a link");
    let owner = link
        .clone()
        .with_display_name("Mila")
        .with_join_code(server.owner_code());
    let mut mila = seat(9, owner).await;
    let kitchen = v2::CreateChannel {
        kind: ChannelKind::Text as i32,
        name: "kitchen".to_owned(),
        ..v2::CreateChannel::default()
    };
    let room = soon(mila.handle.request(kitchen))
        .await
        .expect("a channel")
        .expect("seen");
    let for_two = v2::CreateJoinCode {
        max_uses: 2,
        ..v2::CreateJoinCode::default()
    };
    let code = soon(mila.handle.request(for_two))
        .await
        .expect("a join code")
        .code;
    let member = |name| {
        link.clone()
            .with_display_name(name)
            .with_join_code(secret(&code))
    };
    let mut jonas = seat(10, member("Jonas")).await;
    let ada = seat(11, member("Ada")).await;
    assert!(jonas.handle.state().reports.taken);

    soon(jonas.handle.open_chat(room.id)).await.expect("opens");
    soon(
        jonas
            .handle
            .send_message(room.id, NewMessage::text("You idiot")),
    )
    .await
    .expect("queued");
    let state = wait_for(&mut jonas.reader, |state| {
        let chat = state.chats.get(room.id);
        chat.is_some_and(|chat| chat.newest_id().is_some())
    })
    .await;
    let message = state.chats.get(room.id).and_then(|chat| chat.newest_id());
    let message = message.expect("the message");

    // The owner is told the number the moment there is a report.
    soon(
        ada.handle
            .request(report(Subject::MessageId(message), "Twice today")),
    )
    .await
    .expect("a report");
    soon(
        ada.handle
            .request(report(Subject::UserId(jonas.user_id), "")),
    )
    .await
    .expect("a report");
    wait_for(&mut mila.reader, |state| state.reports.open == 2).await;
    assert_eq!(ada.handle.state().reports.open, 0);

    // Who made one leaves, and the page brings the name.
    let ada_id = ada.user_id;
    soon(ada.handle.request(v2::LeaveServer {}))
        .await
        .expect("leaves");
    let list = v2::ListReports {
        limit: 1,
        ..v2::ListReports::default()
    };
    let first = soon(mila.handle.fetch(list)).await.expect("a page");
    assert!(!first.reached_end);
    let list = v2::ListReports {
        before_id: first.reports[0].id,
        ..v2::ListReports::default()
    };
    let second = soon(mila.handle.fetch(list)).await.expect("a page");
    assert!(second.reached_end);
    let quoted = &second.reports[0];
    assert_eq!(
        (quoted.reporter_id, quoted.user_id),
        (ada_id, jonas.user_id)
    );
    assert_eq!(quoted.note, "Twice today");
    let kept = quoted.message.as_ref().expect("a message");
    assert_eq!(
        (kept.message_id, kept.text.as_str()),
        (message, "You idiot")
    );
    wait_for(&mut mila.reader, |state| {
        state.former.get(ada_id) == Some("Ada")
    })
    .await;

    let settle = v2::SettleReport {
        report_id: quoted.id,
        outcome: ReportState::DealtWith.into(),
    };
    // Whoever may not is refused, with what they lack.
    let refused = soon(jonas.handle.request(settle)).await;
    let Err(RequestError::PermissionDenied { missing, .. }) = refused else {
        panic!("not a refusal: {refused:?}");
    };
    assert_eq!(missing, Permissions::MANAGE_REPORTS);
    soon(mila.handle.request(settle)).await.expect("settled");
    wait_for(&mut mila.reader, |state| state.reports.open == 1).await;
    let settled = v2::ListReports {
        settled: true,
        ..v2::ListReports::default()
    };
    let page = soon(mila.handle.fetch(settled)).await.expect("a page");
    assert_eq!(page.reports.len(), 1);
    assert_eq!(page.reports[0].settled_by, mila.user_id);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_number_of_open_reports_comes_with_the_snapshot_and_with_events() {
    let mut ready = snapshot("Night Shift");
    ready.open_reports = 3;
    let mut server = TestServer::start(1, ready);
    let client = Client::new(9);
    let session = client.join(&server).await;
    let mut peer = server.peer().await;
    let mut changes = client.reader(session).changes();
    let reports = client.state(session).reports;
    assert!(reports.taken);
    assert_eq!(reports.open, 3);

    peer.event(event::Body::ReportsChanged(ReportsChanged { open: 4 }))
        .await;
    assert_eq!(next_changes(&mut changes).await, [Change::Reports]);
    assert_eq!(client.state(session).reports.open, 4);

    // A bound the server keeps is an answer to the one who asked, and holds
    // nothing else back.
    let (answer, ()) = tokio::join!(
        client
            .engine
            .request(session, report(Subject::UserId(8), "")),
        async {
            let frame = peer.request().await;
            peer.refuse(frame.request_id, StatusCode::LimitExceeded)
                .await;
        }
    );
    assert!(
        matches!(answer, Err(RequestError::LimitExceeded { .. })),
        "{answer:?}"
    );
}
