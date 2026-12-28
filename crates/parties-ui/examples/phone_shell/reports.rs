//! What members reported, for the views that show it: the sheet that reports,
//! the list, and one report.

use lurq::app::{Tree, events::ScrollPhase};
use parties_ui::{
    Command, ShellModel,
    commands::AdminCommand,
    fixtures::{self, Pictures, REPORT_SETTLED},
    model::{
        MessageNow, OpenedReport, Prompt, ReportActions, ReportDialog, ReportReason, Reports,
        ReportsState, ShellState, Toast, ToastKind, UserId,
    },
};

use super::held::Pose;

/// Whom the report is about that the views open.
const MAKS: UserId = UserId(5);
/// What is written into the sheet.
const NOTE: &str = "It is the third time this week, always late in the evening.";
/// As long as a name may be, in words.
const LONG_NAME: &str = "Maximilian Alexander von Hohenzollern-Sigmaringen zu Rechberg";
/// Further than any page is long.
const TO_THE_END: f32 = 5000.0;

/// One of the views.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reported {
    /// The sheet about a message, just opened.
    Sheet,
    /// About a person, written, and refused.
    SheetRefused,
    /// While it is written into, with the caret at the end of the text.
    SheetWriting,
    /// While it is on its way.
    SheetSending,
    /// Scrolled to its end.
    SheetEnd,
    /// About a person with a long name.
    SheetLongName,
    List,
    /// Scrolled to the reports of yesterday and the settled ones.
    ListFurther,
    ListNone,
    /// None is open, and there are older settled ones.
    ListNoneOpen,
    ListLoading,
    /// Old lists while they load anew.
    ListAnew,
    /// Nothing loaded.
    ListFailed,
    /// Old lists that did not load again.
    ListOld,
    Message,
    Person,
    /// The message was deleted and somebody settled the report.
    Settled,
    /// While the outcome is on its way.
    Settling,
    /// A long name, a channel the reader cannot see, and nobody of the party.
    LongName,
    LongNameEnd,
    /// The question over a report.
    Ban,
    /// "Report sent."
    NoticeSent,
    /// Somebody else was faster.
    NoticeSettled,
}

impl Reported {
    pub const ALL: [Self; 23] = [
        Self::Sheet,
        Self::SheetRefused,
        Self::SheetWriting,
        Self::SheetSending,
        Self::SheetEnd,
        Self::SheetLongName,
        Self::List,
        Self::ListFurther,
        Self::ListNone,
        Self::ListNoneOpen,
        Self::ListLoading,
        Self::ListAnew,
        Self::ListFailed,
        Self::ListOld,
        Self::Message,
        Self::Person,
        Self::Settled,
        Self::Settling,
        Self::LongName,
        Self::LongNameEnd,
        Self::Ban,
        Self::NoticeSent,
        Self::NoticeSettled,
    ];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Sheet => "report-sheet",
            Self::SheetRefused => "report-sheet-refused",
            Self::SheetWriting => "report-sheet-writing",
            Self::SheetSending => "report-sheet-sending",
            Self::SheetEnd => "report-sheet-end",
            Self::SheetLongName => "report-sheet-long-name",
            Self::List => "reports",
            Self::ListFurther => "reports-further",
            Self::ListNone => "reports-none",
            Self::ListNoneOpen => "reports-none-open",
            Self::ListLoading => "reports-loading",
            Self::ListAnew => "reports-anew",
            Self::ListFailed => "reports-failed",
            Self::ListOld => "reports-old",
            Self::Message => "report",
            Self::Person => "report-person",
            Self::Settled => "report-settled",
            Self::Settling => "report-settling",
            Self::LongName => "report-long-name",
            Self::LongNameEnd => "report-long-name-end",
            Self::Ban => "report-ban",
            Self::NoticeSent => "report-notice-sent",
            Self::NoticeSettled => "report-notice-settled",
        }
    }

    pub fn state(self, pictures: &Pictures) -> ShellState {
        let mut state = if self.is_report_sheet() {
            let about_message = !matches!(self, Self::SheetRefused | Self::SheetLongName);
            let mut state = fixtures::glass_report_dialog(pictures, about_message);
            if let Some(Prompt::Report(dialog)) = &mut state.prompt {
                self.write(dialog);
            }
            state
        } else {
            fixtures::glass_shell(pictures)
        };
        state.party.owned = false;
        let reports = &mut state.party_admin.reports;
        match self {
            Self::ListNone => {
                reports.open.rows.clear();
                reports.settled.rows.clear();
                state.party.access.open_reports = 0;
            }
            Self::ListNoneOpen => {
                reports.open.rows.clear();
                state.party.access.open_reports = 0;
            }
            Self::ListLoading => *reports = Reports::default(),
            Self::ListFailed => {
                *reports = Reports::default();
                reports.state = ReportsState::Failed;
            }
            Self::ListOld => reports.stale = true,
            _ => {}
        }
        state
    }

    fn write(self, dialog: &mut ReportDialog) {
        match self {
            Self::Sheet | Self::SheetEnd => return,
            Self::SheetLongName => return LONG_NAME.clone_into(&mut dialog.name),
            _ => dialog.reason = Some(ReportReason::Insults),
        }
        // It is typed where the picture shows that.
        if self == Self::SheetWriting {
            return;
        }
        NOTE.clone_into(&mut dialog.note);
        dialog.sending = self == Self::SheetSending;
        if self == Self::SheetRefused {
            let words = "There are too many reports right now. Try again later.";
            dialog.refused = Some(words.to_owned());
        }
    }

    /// What is pressed to get there from the page of the party.
    pub const fn presses(self) -> &'static [&'static str] {
        match self {
            Self::SheetWriting => &["phone-report-note-input"],
            Self::List
            | Self::ListFurther
            | Self::ListNone
            | Self::ListNoneOpen
            | Self::ListLoading
            | Self::ListAnew
            | Self::ListFailed
            | Self::ListOld
            | Self::NoticeSettled => &["phone-party-more", "phone-party-menu-reports"],
            Self::Message
            | Self::Settled
            | Self::Settling
            | Self::LongName
            | Self::LongNameEnd
            | Self::Ban => &[
                "phone-party-more",
                "phone-party-menu-reports",
                "phone-report-row-9",
            ],
            Self::Person => &[
                "phone-party-more",
                "phone-party-menu-reports",
                "phone-report-row-7",
            ],
            _ => &[],
        }
    }

    /// What is sent there: the page may have to be scrolled for its button.
    pub fn sends(self) -> Option<Command> {
        (self == Self::Ban).then_some(Command::Admin(AdminCommand::BanMember(MAKS)))
    }

    /// Puts what is opened by now where the view has it.
    pub fn open(self, model: &ShellModel, tree: &mut Tree) {
        match self {
            Self::SheetWriting => tree.text_input_replace(0..0, NOTE),
            Self::SheetEnd | Self::LongNameEnd => scroll(tree, TO_THE_END),
            Self::ListFurther => scroll(tree, 200.0),
            _ => {}
        }
        let mut state = model.snapshot();
        let notice = |kind, text: &str| Toast {
            id: 1,
            kind,
            text: text.to_owned(),
        };
        match self {
            Self::ListAnew => state.party_admin.reports = Reports::default(),
            Self::NoticeSent => state.toasts = vec![notice(ToastKind::Done, "Report sent.")],
            Self::NoticeSettled => {
                let words = "IceTroll has already settled this report.";
                state.toasts = vec![notice(ToastKind::Failed, words)];
            }
            _ => match &mut state.party_admin.reports.shown {
                Some(shown) => self.change(shown),
                None => return,
            },
        }
        model.apply(state);
    }

    fn change(self, shown: &mut OpenedReport) {
        match self {
            Self::Settling => shown.settling = true,
            Self::LongName | Self::LongNameEnd => {
                LONG_NAME.clone_into(&mut shown.name);
                LONG_NAME.clone_into(&mut shown.reporter);
                shown.channel = Some("One you cannot see".to_owned());
                shown.standing = "Not in this party any more".to_owned();
                shown.actions.go_to_message = false;
                shown.actions.kick = false;
            }
            Self::Settled => Self::settle(shown),
            _ => {}
        }
    }

    fn settle(shown: &mut OpenedReport) {
        let settled = fixtures::glass_reports(&Pictures::none(), Some(REPORT_SETTLED));
        let settled = settled.party_admin.reports.shown;
        shown.settled = settled.and_then(|report| report.settled);
        shown.actions = ReportActions::default();
        if let Some(message) = &mut shown.message {
            message.now = MessageNow::Deleted;
        }
    }

    pub const fn shows(self) -> &'static str {
        match self {
            Self::Sheet
            | Self::SheetRefused
            | Self::SheetWriting
            | Self::SheetSending
            | Self::SheetEnd
            | Self::SheetLongName => "phone-report-sheet",
            Self::List | Self::ListFurther | Self::ListNoneOpen => "phone-reports-list",
            Self::ListNone => "phone-reports-none",
            Self::ListLoading | Self::ListAnew => "phone-reports-loading",
            Self::ListOld | Self::ListFailed => "phone-reports-failed",
            Self::Message | Self::Person | Self::Settling | Self::LongName | Self::LongNameEnd => {
                "phone-report-settle-hint"
            }
            Self::Settled => "phone-report-settled",
            Self::Ban => "phone-question",
            Self::NoticeSent | Self::NoticeSettled => "phone-notice-1",
        }
    }

    pub const fn is_sheet(self) -> bool {
        self.is_report_sheet() || matches!(self, Self::Ban)
    }

    const fn is_report_sheet(self) -> bool {
        matches!(
            self,
            Self::Sheet
                | Self::SheetRefused
                | Self::SheetWriting
                | Self::SheetSending
                | Self::SheetEnd
                | Self::SheetLongName
        )
    }

    pub const fn pose(self) -> Pose {
        match self {
            Self::SheetWriting => Pose::Writing,
            _ => Pose::Upright,
        }
    }
}

/// Moves what is in the middle of the window up by `by`.
fn scroll(tree: &mut Tree, by: f32) {
    let page = tree.get_element_by_id_mut("phone-front");
    if let Some(page) = page.and_then(|page| page.bounds()) {
        let (x, y) = (page.width / 2.0, page.height / 2.0);
        tree.scroll(x, y, 0.0, -by, ScrollPhase::Scroll);
        tree.mouse_leave_window();
    }
}
