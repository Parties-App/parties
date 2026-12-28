//! The listing of reports page by page, and whom to look up for them.

use std::cell::RefCell;

use super::*;

/// The newest report of the party; the oldest is 1.
const NEWEST: u64 = 130;

fn report(id: u64) -> v2::Report {
    v2::Report {
        id,
        ..v2::Report::default()
    }
}

/// A party that answers a listing as the protocol says.
fn honest(page: &v2::ListReports) -> v2::ReportPage {
    let before = if page.before_id == 0 {
        NEWEST + 1
    } else {
        page.before_id
    };
    let most = usize::try_from(page.limit).expect("a small number");
    v2::ReportPage {
        reports: (1..before).rev().take(most).map(report).collect(),
        reached_end: before <= u64::from(page.limit) + 1,
        former_members: Vec::new(),
    }
}

/// What the listing finds, and before which report it asked for how many.
async fn listed(
    before: u64,
    wanted: usize,
    party: impl Fn(&v2::ListReports) -> v2::ReportPage,
) -> (ReportRows, Vec<(u64, u32)>) {
    let asked = RefCell::new(Vec::new());
    let found = pages(true, before, wanted, |page| {
        assert!(page.settled);
        asked.borrow_mut().push((page.before_id, page.limit));
        core::future::ready(Ok(party(&page)))
    });
    let found = found.await.expect("the party answers");
    (found, asked.into_inner())
}

fn ids(found: &ReportRows) -> Vec<u64> {
    found.rows.iter().map(|report| report.id).collect()
}

#[tokio::test]
async fn a_list_is_loaded_again_page_by_page_as_far_as_it_was() {
    let (found, asked) = listed(0, 120, honest).await;
    // Whole pages, and of the last at least the least there is.
    assert_eq!(asked, [(0, 50), (81, 50), (31, 25)]);
    assert_eq!(ids(&found), (6..=NEWEST).rev().collect::<Vec<u64>>());
    assert!(found.has_older);

    let (found, asked) = listed(0, 500, honest).await;
    assert_eq!(asked.len(), 3);
    assert_eq!(ids(&found), (1..=NEWEST).rev().collect::<Vec<u64>>());
    assert!(!found.has_older, "there are no more");

    let (found, asked) = listed(40, 1, honest).await;
    assert_eq!(asked, [(40, 25)]);
    assert_eq!(ids(&found), (15..40).rev().collect::<Vec<u64>>());
}

#[tokio::test]
async fn a_party_that_answers_too_much_or_in_circles_is_held_to_the_bounds() {
    // A page has no more than was asked for, and the rest is older.
    let too_much = |_: &v2::ListReports| v2::ReportPage {
        reports: (1..=NEWEST).rev().map(report).collect(),
        reached_end: true,
        former_members: Vec::new(),
    };
    let (found, _) = listed(0, 1, too_much).await;
    assert_eq!((found.rows.len(), found.has_older), (25, true));

    // The same page again and again.
    let circles = |_: &v2::ListReports| v2::ReportPage {
        reports: vec![report(9)],
        reached_end: false,
        former_members: Vec::new(),
    };
    let (found, asked) = listed(0, 100, circles).await;
    assert_eq!(asked.len(), 2);
    assert!(!found.has_older);

    // A list without an end.
    let endless = |page: &v2::ListReports| {
        let before = if page.before_id == 0 {
            1_000_000
        } else {
            page.before_id
        };
        v2::ReportPage {
            reports: (before - u64::from(page.limit)..before)
                .rev()
                .map(report)
                .collect(),
            reached_end: false,
            former_members: Vec::new(),
        }
    };
    let (found, _) = listed(0, usize::MAX, endless).await;
    assert_eq!(found.rows.len(), MAX_PAGE_ROWS);
    assert!(!found.has_older, "a full list offers no older ones");
}

#[test]
fn whoever_a_report_names_or_its_message_mentions_is_looked_up() {
    let quoting = |mentioned: Vec<u64>| v2::Report {
        id: 1,
        reporter_id: 11,
        user_id: 12,
        message: Some(v2::ReportedMessage {
            mentions: Some(v2::Mentions {
                user_ids: mentioned,
                ..v2::Mentions::default()
            }),
            ..v2::ReportedMessage::default()
        }),
        ..v2::Report::default()
    };
    let settled = v2::Report {
        settled_by: 13,
        ..quoting(vec![12, 15])
    };
    let reports = [quoting(vec![14, 20]), settled];
    // Those of the reports first, each once, and nobody who is known.
    let unknown = unknown_people(&reports, |id| id == 20);
    assert_eq!(unknown, [12, 11, 13, 14, 15]);

    let many = quoting((100..).take(MAX_REPORT_PEOPLE).collect());
    let unknown = unknown_people(&[many], |_| false);
    assert_eq!(unknown.len(), MAX_REPORT_PEOPLE);
    assert_eq!(unknown[..2], [12, 11]);
}
