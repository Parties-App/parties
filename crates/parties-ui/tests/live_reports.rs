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
    ChannelId, ChatItem, MessageId, MessageNow, PartySettingsPage, ReportId, ReportOutcome,
    ReportReason, ReportSubject, ShellState,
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

/// Opens the page of the reports, which has `count` open ones.
async fn open_the_page(live: &Live, count: usize) -> ShellState {
    let page = Command::ShowPartySettings(PartySettingsPage::Reports);
    live.dispatch(page);
    live.until("the reports", |state| {
        state.party_admin.reports.open.rows.len() == count
    })
    .await
}

/// Opens the page of the reports and the one report in it.
async fn open_the_report(live: &Live) -> ShellState {
    let state = open_the_page(live, 1).await;
    let id = state.party_admin.reports.open.rows[0].id;
    live.dispatch(Command::Reports(ReportCommand::Show(Some(id))));
    live.until("the opened report", |state| {
        state.party_admin.reports.shows(id)
    })
    .await
}

/// A server with its owner, who is in "general", and two members in
/// "kitchen", a channel the owner made and is not in.
struct Party {
    server: RealServer,
    mila: Live,
    jonas: Live,
    ada: Live,
    general: String,
    kitchen: ChannelId,
}

impl Party {
    /// `seed` and the three after it are the keys of the server and of the
    /// three.
    async fn start(seed: u8) -> Self {
        let server = RealServer::start(seed);
        let mila = client(seed + 1, "Mila").await;
        let jonas = client(seed + 2, "Jonas").await;
        let ada = client(seed + 3, "Ada").await;
        claim(&mila, &server).await;
        for member in [&jonas, &ada] {
            let link = invite(&mila).await;
            join(member, &link).await;
        }
        let general = mila.state().text_channels[0].name.clone();
        mila.dispatch(Command::AskCreateChannel { voice: false });
        mila.model.prompt_name_signal().set("kitchen".to_owned());
        mila.dispatch(Command::AcceptPrompt);
        mila.until("the channel", |state| channel(state, "kitchen").is_some())
            .await;
        open_channel(&mila, &general).await;
        let kitchen = open_channel(&jonas, "kitchen").await;
        open_channel(&ada, "kitchen").await;
        Self {
            server,
            mila,
            jonas,
            ada,
            general,
            kitchen,
        }
    }

    /// Jonas writes `text`, and Ada sees it.
    async fn says(&self, text: &str) -> MessageId {
        self.jonas.model.draft_signal().set(text.to_owned());
        self.jonas.dispatch(Command::SendDraft);
        let state = self
            .ada
            .until("the message", |state| message(state, text).is_some())
            .await;
        message(&state, text).expect("the message")
    }

    /// Ada reports a message with a `note`.
    async fn reports(&self, message: MessageId, note: &str) {
        let ada = &self.ada;
        let ask = ReportCommand::Ask(ReportSubject::Message(message));
        ada.dispatch(Command::Reports(ask));
        let reason = ReportCommand::SetReason(ReportReason::Insults);
        ada.dispatch(Command::Reports(reason));
        ada.model.prompt_name_signal().set(note.to_owned());
        ada.dispatch(Command::AcceptPrompt);
        let state = ada
            .until("the end of the dialog", |state| state.prompt.is_none())
            .await;
        assert_eq!(state.toasts.last().expect("a notice").text, "Report sent.");
    }

    async fn stop(self) {
        for live in [self.mila, self.jonas, self.ada] {
            live.core.stop().await;
        }
        self.server.shutdown().await;
    }
}

/// Opens `report` and goes to its message, without waiting for either.
fn goes_to_the_message(live: &Live, report: ReportId) {
    let show = ReportCommand::Show(Some(report));
    live.dispatch(Command::Reports(show));
    live.dispatch(Command::Reports(ReportCommand::GoToMessage(report)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_reported_message_that_is_not_loaded_is_gone_to_and_deleted() {
    let party = Party::start(230).await;
    let (mila, ada, kitchen) = (&party.mila, &party.ada, party.kitchen);
    let quoted = party.says("You idiot").await;
    let access = ada.state().party.access;
    assert!(access.takes_reports);
    assert!(!access.opens(PartySettingsPage::Reports));
    party.reports(quoted, "Twice today").await;

    // The owner sees that there is one, and reads it.
    mila.until("one open report", |state| {
        state.party.access.open_reports == 1
    })
    .await;
    not_loaded(mila, kitchen).await;
    let state = open_the_report(mila).await;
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
    open_channel(mila, &party.general).await;
    not_loaded(mila, kitchen).await;
    open_the_report(mila).await;
    mila.dispatch(go.clone());
    mila.dispatch(Command::ClosePartySettings);
    mila.settled().await;
    not_loaded(mila, kitchen).await;
    assert_ne!(mila.state().chat.channel, kitchen);

    // Deleting it from the report needs no chat either, and does not settle
    // the report.
    open_the_report(mila).await;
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

    party.stop().await;
}

/// Two ways into the same chat, which is opened for both and closed once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_ways_into_one_chat_leave_it_open_only_for_who_arrives() {
    let party = Party::start(240).await;
    let (mila, kitchen) = (&party.mila, party.kitchen);
    let (stays, goes) = (
        party.says("You idiot").await,
        party.says("Both of you").await,
    );
    party.reports(stays, "").await;
    party.reports(goes, "").await;
    let rows = open_the_page(mila, 2).await.party_admin.reports.open.rows;
    let about = |text: &str| {
        let row = rows.iter().find(|row| row.excerpt == text);
        row.expect("the report").id
    };
    let (there, gone) = (about("You idiot"), about("Both of you"));
    // The page does not hear that a message has gone.
    party.jonas.dispatch(Command::AskDeleteMessage(goes));
    party.jonas.dispatch(Command::AcceptPrompt);
    let is_gone = |state: &ShellState| message(state, "Both of you").is_none();
    party.ada.until("the message gone", is_gone).await;

    // The only way ends nowhere: what was opened for it is closed.
    not_loaded(mila, kitchen).await;
    goes_to_the_message(mila, gone);
    let failed = |state: &ShellState| !state.toasts.is_empty();
    mila.until("why it does not go there", failed).await;
    not_loaded(mila, kitchen).await;
    let page = Some(PartySettingsPage::Reports);
    assert_eq!(mila.state().party_settings, page);

    // The page is left with both on the way.
    goes_to_the_message(mila, there);
    goes_to_the_message(mila, gone);
    mila.dispatch(Command::ClosePartySettings);
    mila.settled().await;
    not_loaded(mila, kitchen).await;
    assert_ne!(mila.state().chat.channel, kitchen);

    // One of two arrives, and the other does not take the chat from it.
    open_the_page(mila, 2).await;
    goes_to_the_message(mila, gone);
    goes_to_the_message(mila, there);
    let shows_it =
        |state: &ShellState| state.chat.channel == kitchen && state.chat.highlighted == Some(stays);
    mila.until("the message in its channel", shows_it).await;
    mila.settled().await;
    let state = mila.state();
    assert!(shows_it(&state) && !state.chat.loading);
    assert_eq!(message(&state, "You idiot"), Some(stays));

    party.stop().await;
}
