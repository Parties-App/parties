use super::*;

fn pages(runtime: &Handle) -> Arc<PluginPages> {
    Arc::new(PluginPages::new(None, runtime))
}

/// Each session has so many, and all of them together no more than the host.
#[tokio::test]
async fn so_many_pages_and_one_more_is_refused() {
    let runtime = Handle::current();
    let pages = pages(&runtime);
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
    let runtime = tokio::runtime::Runtime::new().expect("a runtime");
    let pages = pages(runtime.handle());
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

/// The pages of a session have the room for their pictures together.
#[tokio::test]
async fn the_pages_of_a_session_share_the_room_for_pictures() {
    let pages = pages(&Handle::current());
    let place = |session| pages.place(SessionId(session), |_| true).expect("a place");
    let most = MAX_GIVEN_PICTURES_LEN_OF_SESSION;
    let first = place(1).given.keep(&vec![1; most]).expect("its half");
    assert!(place(1).given.keep(&[1]).is_none());
    assert!(place(2).given.has_room(most));
    drop(first);
    assert!(place(1).given.has_room(most));
}
