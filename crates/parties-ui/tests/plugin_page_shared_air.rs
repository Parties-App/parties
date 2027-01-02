//! What moves and is faded in the scenes of all pages of the client together has a
//! bound (`docs/architecture/21-plugins.md`, section 5.2).

mod common;

use std::{sync::Arc, time::Duration};

use common::{
    page_turns::{Pages, Window, now},
    scene::Drawn,
};
use lurq::layout::quad::{Quad, QuadContent};
use parties_plugin_api::page::{Curve, Motion, Page, TextRole};
use parties_ui::fixtures::plugin_pages::Thing;

/// So many things on one side of a scene or on the other, `ms` apart, and so many
/// nodes beside it.
fn crowd(count: usize, beside: usize, ms: u16, is_there: bool) -> Arc<Page> {
    let things = (0..count).map(|at| {
        let card = Thing::stack(format!("card {at}")).sized(4.0, 4.0);
        let card = card.painted(CARD).goes(Motion {
            ms,
            delay_ms: 0,
            curve: Curve::Linear,
        });
        card.at(if is_there { 390.0 } else { 10.0 }, 100.0)
    });
    let scene = Thing::scene("scene", 400.0, 200.0).filling().reaching();
    let beside = (0..beside).map(|at| Thing::row(format!("row {at}")));
    let all = [
        scene.holding(things),
        Thing::column("beside").holding(beside),
    ];
    Thing::stack("root")
        .filling()
        .reaching()
        .holding(all)
        .page()
}

const CARD: [u8; 3] = [1, 2, 3];

impl Window {
    /// How many things are between the two sides, on the pages one below the other.
    fn on_their_way(&self) -> Vec<usize> {
        let layout = self.tree.last_layout().expect("a pass was made");
        let quads = self.tree.resolve_quads(layout);
        let mut all = vec![0; self.boards.get().len()];
        for quad in &quads {
            let QuadContent::Rect { color, .. } = quad.content else {
                continue;
            };
            let drawn = Drawn::of(quad);
            if [color.r(), color.g(), color.b()] == CARD && (20.0..380.0).contains(&drawn.x) {
                all[(drawn.y / 200.0) as usize] += 1;
            }
        }
        all
    }
}

#[test]
fn what_moves_in_all_pages_together_has_a_bound() {
    let all = Pages::new();
    let boards = [all.board(), all.board(), all.board()];
    let mut window = all.lively_window(&boards);
    let shows = |window: &mut Window, beside: usize, is_there: bool| {
        for board in &boards {
            board.show(&crowd(250, beside, 10_000, is_there));
        }
        window.goes_on(Duration::from_secs(3));
    };
    shows(&mut window, 0, false);
    shows(&mut window, 0, true);
    let mut moving = window.on_their_way();
    moving.sort_unstable();
    assert_eq!(moving, [12, 250, 250]);
    // With the page that is closed its room goes, and a page nobody sees has none.
    window.goes_on(Duration::from_secs(12));
    window.boards.set(boards[1..].to_vec());
    window.goes_on(Duration::from_secs(1));
    shows(&mut window, 0, false);
    assert_eq!(window.on_their_way(), [250, 250]);
}

#[test]
fn nothing_sets_off_beside_more_than_the_window_can_draw_in_every_picture() {
    let all = Pages::new();
    let boards = [all.board(), all.board()];
    let mut window = all.lively_window(&boards);
    let long = Duration::from_secs(3);
    for (board, beside) in boards.iter().zip([1_700, 1_500]) {
        board.show(&crowd(50, beside, 10_000, false));
    }
    window.goes_on(long);
    for (board, beside) in boards.iter().zip([1_700, 1_500]) {
        board.show(&crowd(50, beside, 10_000, true));
    }
    window.goes_on(long);
    assert_eq!(window.on_their_way(), [0, 0]);
    // What nobody sees is not drawn in every picture.
    boards[1].set_seen(false);
    boards[0].show(&crowd(50, 1_700, 10_000, false));
    window.goes_on(long);
    assert_eq!(window.on_their_way(), [50, 0]);
}

#[test]
fn what_moves_for_long_holds_up_no_page() {
    let all = Pages::new();
    let boards = [all.board(), all.board()];
    let mut window = all.lively_window(&boards);
    boards[0].show(&crowd(200, 0, 60_000, false));
    window.goes_on(Duration::from_secs(1));
    boards[0].show(&crowd(200, 0, 60_000, true));
    window.goes_on(Duration::from_secs(5));
    let asked = now(&all.clock);
    let heard = Thing::line("it", TextRole::Body, "heard");
    boards[1].show(&Thing::stack("root").holding([heard]).page());
    while !window.reads().contains(&"heard".to_owned()) {
        window.frame();
        let waited = now(&all.clock).duration_since(asked);
        assert!(waited < Duration::from_millis(700), "{waited:?}");
    }
}

#[test]
fn a_page_that_is_shown_in_another_view_has_everything_in_its_place() {
    let all = Pages::new();
    let board = all.board();
    let mut window = all.lively_window(std::slice::from_ref(&board));
    let page = |is_there: bool| {
        let card = Thing::stack("card").sized(4.0, 4.0).painted(CARD);
        let way = Motion {
            ms: 10_000,
            delay_ms: 0,
            curve: Curve::Linear,
        };
        let card = card.at(390.0, 100.0).goes(way).from((10.0, 100.0), 1.0);
        let scene = Thing::scene("scene", 400.0, 200.0).filling().reaching();
        scene.holding(is_there.then_some(card)).page()
    };
    board.show(&page(false));
    window.goes_on(Duration::from_secs(1));
    board.show(&page(true));
    window.goes_on(Duration::from_secs(3));
    assert_eq!(window.on_their_way(), [1]);
    let anew = |window: &mut Window, page: Option<Arc<Page>>| {
        window.boards.set(Vec::new());
        window.goes_on(Duration::from_secs(1));
        if let Some(page) = page {
            board.show(&page);
        }
        window.boards.set(vec![board.clone()]);
        window.goes_on(Duration::from_secs(1));
        assert_eq!(window.on_their_way(), [0]);
    };
    anew(&mut window, None);
    // And what came while there was no view comes from nowhere.
    board.show(&page(false));
    window.goes_on(Duration::from_secs(1));
    anew(&mut window, Some(page(true)));
}

#[test]
fn what_is_on_its_way_goes_nowhere_else_beside_more_than_that_either() {
    let all = Pages::new();
    let boards = [all.board(), all.board()];
    let mut window = all.lively_window(&boards);
    let shows = |window: &mut Window, is_there: bool| {
        boards[0].show(&crowd(200, 1_300, 10_000, is_there));
        window.goes_on(Duration::from_secs(4));
    };
    shows(&mut window, false);
    shows(&mut window, true);
    assert_eq!(window.on_their_way(), [200, 0]);
    // What is under way then goes on, and comes to its place.
    boards[1].show(&crowd(0, 1_520, 0, false));
    window.goes_on(Duration::from_secs(1));
    assert_eq!(window.on_their_way(), [200, 0]);
    for is_there in [false, true, false] {
        shows(&mut window, is_there);
        assert_eq!(window.on_their_way(), [0, 0]);
    }
    // With the other page gone there is room again.
    boards[1].set_seen(false);
    window.goes_on(Duration::from_secs(1));
    shows(&mut window, true);
    assert_eq!(window.on_their_way(), [200, 0]);
}

#[test]
fn what_is_faded_in_all_pages_together_has_a_bound() {
    let all = Pages::new();
    let boards: Vec<_> = (0..5).map(|_| all.board()).collect();
    let mut window = all.lively_window(&boards);
    for board in &boards {
        let things = (0..70).map(|at| {
            let card = Thing::stack(format!("card {at}")).sized(4.0, 4.0);
            let card = card.painted(CARD).at(20.0 + at as f32 * 5.0, 100.0);
            card.styled(|style| style.opacity = 0.5)
        });
        let scene = Thing::scene("scene", 400.0, 200.0).filling().reaching();
        board.show(&scene.holding(things).page());
    }
    window.goes_on(Duration::from_secs(2));
    let as_a_whole = |window: &Window| {
        let layout = window.tree.last_layout().expect("a pass was made");
        let quads = window.tree.resolve_quads(layout);
        let is_faded = |quad: &&Quad| quad.opacity < 1.0;
        quads.iter().filter(is_faded).count()
    };
    // So many of one page, and of all.
    assert_eq!(as_a_whole(&window), 256);
    window.boards.set(boards[..2].to_vec());
    window.goes_on(Duration::from_secs(1));
    assert_eq!(as_a_whole(&window), 2 * 64);
}
