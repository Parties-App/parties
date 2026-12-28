use super::*;
use crate::model::MAX_WATCHED;

const fn screen(owner: u64) -> StreamOf {
    (owner, VideoKind::Screen)
}

/// The canvas, as who is on it.
fn canvas(watched: &WatchedStreams) -> Vec<u64> {
    watched.on_canvas().map(|stream| stream.owner).collect()
}

fn all(watched: &WatchedStreams) -> Vec<u64> {
    watched.iter().map(|stream| stream.owner).collect()
}

/// The screens of the members 1 to `count`, on the canvas.
fn watching(count: u64) -> WatchedStreams {
    let mut watched = WatchedStreams::default();
    (1..=count).for_each(|owner| watched.add(screen(owner)));
    watched
}

#[test]
fn they_stand_in_the_order_they_were_added_each_once() {
    let mut watched = watching(3);
    assert_eq!(canvas(&watched), [1, 2, 3]);
    watched.add(screen(2));
    assert_eq!(canvas(&watched), [1, 2, 3]);
    // A member's camera is a stream of its own.
    watched.add((2, VideoKind::Camera));
    assert_eq!(canvas(&watched), [1, 2, 3, 2]);
    watched.leave(screen(2));
    assert_eq!(canvas(&watched), [1, 3, 2]);
    watched.leave(screen(99));
    assert_eq!(canvas(&watched), [1, 3, 2]);
}

#[test]
fn eight_is_the_most_with_those_in_their_own_windows() {
    let mut watched = watching(9);
    assert_eq!(all(&watched).len(), MAX_WATCHED);
    assert!(!watched.contains(screen(9)));
    watched.pop_out(screen(1));
    watched.add(screen(9));
    assert!(!watched.contains(screen(9)), "the one apart counts");
    // One that takes the place of the others is not one more.
    watched.watch_only(screen(9));
    assert_eq!(all(&watched), [1, 9]);
}

#[test]
fn watching_one_replaces_the_canvas_and_leaves_the_own_window_alone() {
    let mut watched = watching(3);
    watched.pop_out(screen(2));
    let before = watched.canvas();
    watched.watch_only(screen(5));
    assert_eq!((canvas(&watched), all(&watched)), (vec![5], vec![2, 5]));
    assert_ne!(watched.canvas(), before, "it is another canvas");

    // The one in its own window is not taken out of it.
    let before = watched.clone();
    watched.watch_only(screen(2));
    assert_eq!(watched, before);
    // The one that is alone there already stays as it is.
    watched.show_diagnostics(screen(5), true);
    let before = watched.clone();
    watched.watch_only(screen(5));
    assert_eq!(watched, before);
}

#[test]
fn only_watching_makes_another_canvas() {
    let mut watched = watching(1);
    let canvas = watched.canvas();
    watched.add(screen(2));
    watched.leave(screen(1));
    watched.pop_out(screen(2));
    watched.bring_back(screen(2));
    assert_eq!(watched.canvas(), canvas);
    // The first after an empty canvas begins one.
    watched.clear_canvas();
    watched.add(screen(3));
    assert_ne!(watched.canvas(), canvas);
}

#[test]
fn a_stream_has_its_place_back_when_it_comes_out_of_its_window() {
    let mut watched = watching(4);
    watched.pop_out(screen(2));
    assert_eq!(canvas(&watched), [1, 3, 4]);
    // The one that is out already stays there.
    watched.pop_out(screen(3));
    assert_eq!(canvas(&watched), [1, 4]);
    watched.pop_out(screen(3));
    assert_eq!(canvas(&watched), [1, 4]);
    watched.bring_back(screen(2));
    assert_eq!(canvas(&watched), [1, 2, 4], "the other stays out");
    watched.bring_back(screen(3));
    assert_eq!(canvas(&watched), [1, 2, 3, 4]);
    watched.pop_out(screen(99));
    assert_eq!(canvas(&watched), [1, 2, 3, 4]);
}

#[test]
fn a_stream_that_goes_out_takes_only_its_own_from_the_canvas() {
    let mut watched = watching(3);
    for owner in [1, 2] {
        watched.show_diagnostics(screen(owner), true);
    }
    watched.fill_screen(screen(3));
    watched.pop_out(screen(1));
    let open = |watched: &WatchedStreams| -> Vec<u64> {
        let open = watched.iter().filter(|stream| stream.diagnostics);
        open.map(|stream| stream.owner).collect()
    };
    assert_eq!(open(&watched), [2]);
    assert_eq!(watched.full_screen(), Some(screen(3)));
}

#[test]
fn every_stream_in_a_window_of_its_own_comes_back_at_once() {
    let mut watched = watching(MAX_WATCHED as u64);
    for stream in &mut watched.streams {
        stream.popped_out = stream.owner != 3;
    }
    assert_eq!(canvas(&watched), [3]);
    watched.streams[2].popped_out = true;
    // Nothing is on the canvas, and still there is no room for a ninth.
    watched.watch_only(screen(9));
    watched.add(screen(9));
    assert_eq!(canvas(&watched), [0; 0]);
    watched.bring_all_back();
    assert_eq!(canvas(&watched), [1, 2, 3, 4, 5, 6, 7, 8]);
}

#[test]
fn the_whole_screen_is_of_one_stream_of_the_canvas() {
    let mut watched = watching(3);
    watched.fill_screen(screen(99));
    assert_eq!(watched.full_screen(), None);
    watched.fill_screen(screen(2));
    assert_eq!(watched.full_screen(), Some(screen(2)));
    watched.fill_screen(screen(99));
    assert_eq!(watched.full_screen(), Some(screen(2)), "it keeps it");
    // Another that leaves changes nothing, itself gives the screen back.
    watched.leave(screen(1));
    assert_eq!(watched.full_screen(), Some(screen(2)));
    watched.leave(screen(2));
    assert_eq!(watched.full_screen(), None);

    watched.fill_screen(screen(3));
    watched.pop_out(screen(3));
    assert_eq!(watched.full_screen(), None);
    watched.fill_screen(screen(3));
    assert_eq!(watched.full_screen(), None, "it is not on the canvas");
}

#[test]
fn what_is_of_one_stream_is_of_no_other() {
    let mut watched = watching(2);
    watched.show_diagnostics(screen(1), true);
    watched.show_camera(screen(2), false);
    watched.move_camera(screen(1), Corner::TopLeft);
    let [first, second] = [1, 2].map(|owner| *watched.get(screen(owner)).expect("watched"));
    assert_eq!((first.diagnostics, second.diagnostics), (true, false));
    assert_eq!((first.camera_hidden, second.camera_hidden), (false, true));
    assert_eq!(first.camera_corner, Corner::TopLeft);
    assert_eq!(second.camera_corner, Corner::default());
    // The next stream begins where the last picture was let go.
    watched.add(screen(3));
    let third = watched.get(screen(3)).expect("watched");
    assert_eq!(third.camera_corner, Corner::TopLeft);
    // For a stream nobody watches nothing is kept.
    watched.move_camera(screen(99), Corner::TopRight);
    watched.add(screen(4));
    let fourth = watched.get(screen(4)).expect("watched");
    assert_eq!(fourth.camera_corner, Corner::TopLeft);
}

#[test]
fn a_camera_has_room_alone_and_beside_others_where_the_window_says_so() {
    let mut watched = watching(1);
    assert!(watched.has_camera_room(screen(1)));
    watched.add(screen(2));
    assert!(!watched.has_camera_room(screen(1)), "nothing said so yet");
    watched.take_camera_cells(vec![screen(2)]);
    assert!(!watched.has_camera_room(screen(1)));
    assert!(watched.has_camera_room(screen(2)));
    // On the whole screen only the stream that fills it has.
    watched.fill_screen(screen(1));
    assert!(watched.has_camera_room(screen(1)));
    assert!(!watched.has_camera_room(screen(2)));
}
