use super::*;
use crate::plugin_page::PluginPageEnd;

fn pages() -> Arc<PluginPages> {
    Arc::new(PluginPages::new(None))
}

/// Each session has so many, and all of them together no more than the host.
#[tokio::test]
async fn so_many_pages_and_one_more_is_refused() {
    let pages = pages();
    let place = |session: u32| pages.place(SessionId(session), |_| true);
    let mut places = Vec::new();
    for session in 0..4 {
        for _ in 0..MAX_OPEN_PAGES {
            places.push(place(session).expect("a place"));
        }
        assert!(place(session).is_none());
    }
    assert_eq!(places.len(), MAX_PLUGIN_PAGES);
    // The next session has none of its own, and no place either.
    assert!(place(4).is_none());
    places.pop();
    assert!(place(0).is_none());
    places.push(place(4).expect("a place again"));
    assert!(place(3).is_none());

    let runtime = Handle::current();
    let closed = pages.close(&runtime);
    let is_open = tokio::time::timeout(core::time::Duration::from_millis(20), closed);
    assert!(is_open.await.is_err());
    drop(places);
    pages.close(&runtime).await;
}

/// What a session was sent counts for as long as there is the session, and is
/// forgotten with it, not before its last page ended.
#[test]
fn a_session_that_is_gone_is_forgotten_with_its_last_page() {
    let pages = pages();
    let (one, two) = (SessionId(1), SessionId(2));
    let place = |session, there: SessionId| pages.place(session, move |is| is == there);
    let first = place(one, one).expect("a place");
    let second = place(two, two).expect("a place");
    assert_eq!(pages.parties().len(), 2);
    drop(first);
    assert_eq!(pages.parties().len(), 2);
    drop(place(two, two));
    assert_eq!(pages.parties().keys().collect::<Vec<_>>(), [&two]);
    drop(second);
}

/// Whoever has a code has the same, and with the last of them it goes.
#[tokio::test]
async fn a_code_that_cannot_be_compiled_is_kept_by_nobody() {
    let codes = Codes::new(None);
    let code = parties_proto::bytes::Bytes::from_static(b"no code");
    let loaded = codes.load([1; 64], code).await;
    assert!(matches!(loaded.err(), Some(PluginPageEnd::Code(_))));
    assert_eq!(codes.in_use(), 0);
}
