//! The bounds of reports (03 section 9; 07 section 12).

use core::time::Duration;

use super::PageLimit;

/// The longest note of a report, in characters (03 section 9, "Text").
pub const MAX_REPORT_NOTE_CHARS: usize = 500;

/// `ListReports`: 25 reports, at most 50 (03 section 9). A report may hold a
/// whole message, which is why a page is shorter than one of the audit log.
pub const REPORT_PAGE: PageLimit = PageLimit {
    default: 25,
    max: 50,
};

/// How many reports one member may make within [`REPORT_WINDOW`], over all
/// their connections (07 section 12).
pub const MAX_REPORTS_PER_WINDOW: usize = 10;

/// The time [`MAX_REPORTS_PER_WINDOW`] is counted over (07 section 12).
pub const REPORT_WINDOW: Duration = Duration::from_secs(10 * 60);

/// How many reports of one member may be open at once (07 section 12).
pub const MAX_OPEN_REPORTS_PER_MEMBER: usize = 20;

/// How many open reports a server keeps of people who are no longer members,
/// of all of them together (07 section 12). When a membership ends and there
/// would be more, the oldest go. Whoever leaves and joins again is another
/// member, with bounds of their own: without this one a single person could
/// fill the server's [`MAX_REPORTS`].
pub const MAX_OPEN_REPORTS_OF_FORMER_MEMBERS: usize = 200;

/// How many reports a server keeps, open and settled (07 section 12). When
/// there are as many, a new one takes the place of the one settled the
/// longest ago; when all are open, it is refused.
pub const MAX_REPORTS: usize = 2000;

/// How long a report is kept after it was settled (07 section 12).
pub const REPORT_RETENTION: Duration = Duration::from_secs(30 * 24 * 60 * 60);
