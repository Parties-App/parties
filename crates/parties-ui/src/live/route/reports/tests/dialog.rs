//! Reporting: who can be reported, the dialog, and its answers.

use super::*;

#[test]
fn only_what_somebody_else_wrote_can_be_reported() {
    let sources = reading();
    let mut view = on_party(&sources);
    let ask = |view: &mut ViewState, sources: &Sources, subject| {
        view.prompt = None;
        report(view, sources, ReportCommand::Ask(subject));
        view.prompt.is_some()
    };
    let quoted = ReportSubject::Message(MessageId(QUOTED));
    assert!(ask(&mut view, &sources, quoted));
    let about = dialog(&view);
    assert_eq!(
        (about.name.as_str(), about.excerpt.as_str()),
        ("Jonas", "You idiot")
    );
    assert!(ask(
        &mut view,
        &sources,
        ReportSubject::Member(UserId(JONAS))
    ));
    assert_eq!(dialog(&view).excerpt, "");

    let own = ReportSubject::Message(MessageId(901));
    assert!(!ask(&mut view, &sources, own), "one's own message");
    assert!(!ask(&mut view, &sources, ReportSubject::Member(UserId(ME))));
    assert!(!ask(&mut view, &sources, ReportSubject::Member(UserId(77))));

    let mut without = reading();
    data(&mut without).reports.taken = false;
    assert!(!ask(&mut view, &without, quoted), "no such feature");
}

#[test]
fn the_dialog_says_when_the_owner_of_the_party_is_reported() {
    let mut sources = reading();
    data(&mut sources).owner_id = JONAS;
    let mut view = on_party(&sources);
    let subject = ReportSubject::Member(UserId(JONAS));
    report(&mut view, &sources, ReportCommand::Ask(subject));
    assert!(dialog(&view).about_owner);
}

#[test]
fn a_report_is_sent_once_and_closes_its_dialog() {
    let sources = reading();
    let mut view = on_party(&sources);
    ready_dialog(&mut view, &sources);
    if let Some(prompt) = &mut view.prompt {
        prompt.set_name("Twice today".to_owned());
    }
    let ask = one(go(&mut view, &sources, Command::AcceptPrompt));
    let ReportCall::Send(sent) = &ask.call else {
        panic!("not a report: {ask:?}");
    };
    assert_eq!(sent.subject, Some(Subject::MessageId(QUOTED)));
    assert_eq!(sent.reason, v2::ReportReason::Insults as i32);
    assert_eq!(sent.note, "Twice today");

    // It is on its way: nothing is sent again, nothing is changed, and the
    // dialog stays.
    assert_eq!(go(&mut view, &sources, Command::AcceptPrompt), []);
    report(
        &mut view,
        &sources,
        ReportCommand::SetReason(ReportReason::Spam),
    );
    go(&mut view, &sources, Command::CancelPrompt);
    assert!(dialog(&view).sending);
    assert_eq!(dialog(&view).reason, Some(ReportReason::Insults));

    answer(&mut view, &sources, &ask, ReportDone::Sent(Ok(())));
    assert_eq!(view.prompt, None);
    assert_eq!(notices(&view), [("Report sent.", ToastKind::Done)]);
}

#[test]
fn a_report_without_a_reason_or_without_a_connection_is_not_sent() {
    let mut sources = reading();
    let mut view = on_party(&sources);
    let subject = ReportSubject::Message(MessageId(QUOTED));
    report(&mut view, &sources, ReportCommand::Ask(subject));
    assert_eq!(go(&mut view, &sources, Command::AcceptPrompt), []);

    report(
        &mut view,
        &sources,
        ReportCommand::SetReason(ReportReason::Spam),
    );
    data(&mut sources).connection = parties_core::ConnectionState::Reconnecting {
        attempt: 1,
        retry_in: std::time::Duration::ZERO,
    };
    let effects = go(&mut view, &sources, Command::AcceptPrompt);
    assert_eq!(effects, []);
    // The turn that follows the loss says it in the dialog.
    assert!(!dialog(&view).connected && !dialog(&view).can_send());
    data(&mut sources).connection = parties_core::ConnectionState::Connected;
    finish_turn(&mut view, &sources);
    one(go(&mut view, &sources, Command::AcceptPrompt));
}

#[test]
fn a_refusal_stays_in_the_dialog_with_what_was_written() {
    let sources = reading();
    let refusals = [
        (
            RequestError::LimitExceeded {
                message: String::new(),
            },
            "There are too many reports right now. Try again later.",
            true,
        ),
        (not_found(), "This message is not there any more.", false),
    ];
    for (error, words, again) in refusals {
        let mut view = on_party(&sources);
        ready_dialog(&mut view, &sources);
        if let Some(prompt) = &mut view.prompt {
            prompt.set_name("Twice today".to_owned());
        }
        let ask = one(go(&mut view, &sources, Command::AcceptPrompt));
        answer(&mut view, &sources, &ask, ReportDone::Sent(Err(error)));
        let refused = dialog(&view);
        assert_eq!(refused.refused.as_deref(), Some(words));
        assert_eq!(refused.note, "Twice today");
        assert_eq!(refused.reason, Some(ReportReason::Insults));
        assert_eq!(refused.can_send(), again);
        assert_eq!(notices(&view), []);
    }
}

#[test]
fn an_answer_for_a_dialog_that_was_closed_changes_nothing_in_the_next() {
    let sources = reading();
    let mut view = on_party(&sources);
    ready_dialog(&mut view, &sources);
    let first = one(go(&mut view, &sources, Command::AcceptPrompt));

    // The party was left and entered, and another dialog is on its way.
    view.prompt = None;
    ready_dialog(&mut view, &sources);
    let second = one(go(&mut view, &sources, Command::AcceptPrompt));
    assert_ne!(first.number, second.number);

    let refused = ReportDone::Sent(Err(not_found()));
    answer(&mut view, &sources, &first, refused);
    let open = dialog(&view);
    assert!(open.sending && !open.gone && open.refused.is_none());
    answer(&mut view, &sources, &first, ReportDone::Sent(Ok(())));
    assert!(dialog(&view).sending, "the second is still on its way");
    answer(&mut view, &sources, &second, ReportDone::Sent(Ok(())));
    assert_eq!(view.prompt, None);
}

#[test]
fn a_note_takes_what_the_shared_rule_allows() {
    let sources = reading();
    let mut view = on_party(&sources);
    ready_dialog(&mut view, &sources);
    if let Some(prompt) = &mut view.prompt {
        prompt.set_name("\u{e9}".repeat(MAX_REPORT_NOTE_CHARS + 40));
    }
    assert_eq!(dialog(&view).note_count(), "500 of 500");
    let ask = one(go(&mut view, &sources, Command::AcceptPrompt));
    let ReportCall::Send(sent) = ask.call else {
        panic!("not a report");
    };
    assert_eq!(sent.note.chars().count(), MAX_REPORT_NOTE_CHARS);
}
