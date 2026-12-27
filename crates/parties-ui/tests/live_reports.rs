//! A report from a member to the owner of a party, behind two windows and
//! against the real server: the message it is about is in a channel the
//! owner has not open, and is gone to and deleted from the report.

#![cfg(feature = "live")]

mod live_support;

use live_support::{
    Live, POLL,
    real::RealServer,
    soon,
    video::{claim, client, invite, join},
};
use parties_ui::Command;
use parties_ui::commands::ReportCommand;
use parties_ui::model::{
    ChannelId, ChatItem, MessageId, MessageNow, PartySettingsPage, ReportOutcome, ReportReason,
    ReportSubject, ShellState,
};

/// The channel with this name.
fn channel(state: &ShellState, name: &str) -> Option<ChannelId> {
    let mut channels = state.text_channels.iter();
    channels
        .find(|channel| channel.name == name)
        .map(|channel| channel.id)
}

/// The message with this text in the chat on show.
fn message(state: &ShellState, text: &str) -> Option<MessageId> {
    state.chat.items.iter().find_map(|item| match item {
        ChatItem::Message(message) if message.text == text => Some(message.id),
        _ => None,
    })
}

async fn open_channel(live: &Live, name: &str) -> ChannelId {
    let state = live
        .until("the channel", |state| channel(state, name).is_some())
        .await;
    let id = channel(&state, name).expect("the channel");
    live.dispatch(Command::SelectChannel(id));
    live.until("its chat", |state| {
        state.chat.channel == id && !state.chat.loading
    })
    .await;
    id
}

/// Waits until the engine of `live` holds nothing of a chat.
async fn not_loaded(live: &Live, channel: ChannelId) {
    let held = || {
        let engine = live.reader.engine();
        let mut sessions = engine.sessions.iter();
        sessions.any(|session| {
            let session = live.reader.session(session.id);
            session.is_some_and(|session| session.snapshot().chats.contains(channel.0))
        })
    };
    soon(async {
        while held() {
            tokio::time::sleep(POLL).await;
        }
    })
    .await;
}

/// Opens the page of the reports and the one report in it.
async fn open_the_report(live: &Live) -> ShellState {
    let page = Command::ShowPartySettings(PartySettingsPage::Reports);
    live.dispatch(page);
    let state = live
        .until("the report", |state| {
            state.party_admin.reports.open.rows.len() == 1
        })
        .await;
    let id = state.party_admin.reports.open.rows[0].id;
    live.dispatch(Command::Reports(ReportCommand::Show(Some(id))));
    live.until("the opened report", |state| {
        state.party_admin.reports.shows(id)
    })
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_reported_message_that_is_not_loaded_is_gone_to_and_deleted() {
    let server = RealServer::start(230);
    let mila = client(231, "Mila").await;
    let jonas = client(232, "Jonas").await;
    let ada = client(233, "Ada").await;
    claim(&mila, &server).await;
    for member in [&jonas, &ada] {
        let link = invite(&mila).await;
        join(member, &link).await;
    }

    // The owner makes a channel and does not stay in it.
    let general = mila.state().text_channels[0].name.clone();
    mila.dispatch(Command::AskCreateChannel { voice: false });
    mila.model.prompt_name_signal().set("kitchen".to_owned());
    mila.dispatch(Command::AcceptPrompt);
    mila.until("the channel", |state| channel(state, "kitchen").is_some())
        .await;
    open_channel(&mila, &general).await;

    let kitchen = open_channel(&jonas, "kitchen").await;
    jonas.model.draft_signal().set("You idiot".to_owned());
    jonas.dispatch(Command::SendDraft);
    open_channel(&ada, "kitchen").await;
    let state = ada
        .until("the message", |state| message(state, "You idiot").is_some())
        .await;
    let quoted = message(&state, "You idiot").expect("the message");
    assert!(state.party.access.takes_reports);
    assert!(!state.party.access.opens(PartySettingsPage::Reports));

    // A member reports it.
    let ask = ReportCommand::Ask(ReportSubject::Message(quoted));
    ada.dispatch(Command::Reports(ask));
    let reason = ReportCommand::SetReason(ReportReason::Insults);
    ada.dispatch(Command::Reports(reason));
    ada.model.prompt_name_signal().set("Twice today".to_owned());
    ada.dispatch(Command::AcceptPrompt);
    let state = ada
        .until("the end of the dialog", |state| state.prompt.is_none())
        .await;
    assert_eq!(state.toasts.last().expect("a notice").text, "Report sent.");

    // The owner sees that there is one, and reads it.
    mila.until("one open report", |state| {
        state.party.access.open_reports == 1
    })
    .await;
    not_loaded(&mila, kitchen).await;
    let state = open_the_report(&mila).await;
    let report = state.party_admin.reports.shown.expect("the report");
    assert_eq!(
        (report.name.as_str(), report.reporter.as_str()),
        ("Jonas", "Ada")
    );
    assert_eq!(report.note, "Twice today");
    assert_eq!(report.channel.as_deref(), Some("#kitchen"));
    assert_eq!(report.message.expect("the message").text, "You idiot");

    // "Go to message" shows it where it stands, marked.
    let go = Command::Reports(ReportCommand::GoToMessage(report.id));
    mila.dispatch(go.clone());
    let state = mila
        .until("the message in its channel", |state| {
            state.chat.channel == kitchen && state.chat.highlighted == Some(quoted)
        })
        .await;
    assert_eq!(state.party_settings, None);
    assert_eq!(message(&state, "You idiot"), Some(quoted));

    // Left before it is there, the page takes nobody away, and the chat that
    // was opened for it does not stay.
    open_channel(&mila, &general).await;
    not_loaded(&mila, kitchen).await;
    open_the_report(&mila).await;
    mila.dispatch(go.clone());
    mila.dispatch(Command::ClosePartySettings);
    mila.settled().await;
    not_loaded(&mila, kitchen).await;
    assert_ne!(mila.state().chat.channel, kitchen);

    // Deleting it from the report needs no chat either, and does not settle
    // the report.
    open_the_report(&mila).await;
    let delete = ReportCommand::AskDeleteMessage(report.id);
    mila.dispatch(Command::Reports(delete));
    mila.dispatch(Command::AcceptPrompt);
    let deleted = |state: &ShellState| {
        let shown = state.party_admin.reports.shown.as_ref();
        shown
            .and_then(|shown| shown.message.as_ref())
            .is_some_and(|kept| kept.now == MessageNow::Deleted)
    };
    let state = mila.until("the message deleted", deleted).await;
    let after = state.party_admin.reports.shown.expect("the report");
    assert_eq!(after.settled, None);
    assert_eq!(after.message.expect("the copy").text, "You idiot");
    ada.until("the message gone", |state| {
        message(state, "You idiot").is_none()
    })
    .await;
    // There is nothing to go to any more: the page stays.
    mila.dispatch(go);
    mila.settled().await;
    let page = Some(PartySettingsPage::Reports);
    assert_eq!(mila.state().party_settings, page);

    mila.dispatch(Command::Reports(ReportCommand::Settle {
        report: report.id,
        outcome: ReportOutcome::DealtWith,
    }));
    let state = mila
        .until("the settled report", |state| {
            state.party_admin.reports.settled.rows.len() == 1
                && state.party.access.open_reports == 0
        })
        .await;
    let reports = state.party_admin.reports;
    assert!(reports.open.rows.is_empty());
    assert_eq!(reports.settled.rows[0].by, "Dealt with by Mila");
    assert!(reports.shown.expect("it stays").settled.is_some());

    for live in [mila, jonas, ada] {
        live.core.stop().await;
    }
    server.shutdown().await;
}
