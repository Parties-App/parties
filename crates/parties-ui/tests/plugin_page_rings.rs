//! How far something is, as a ring (`docs/architecture/21-plugins.md`, section
//! 5.2): it goes round by the clock of the party.

mod common;

use std::f32::consts::PI;

use common::{
    page::{Begins, PageHarness, pressed},
    scene::Drawn,
};
use lurq::layout::quad::Quad;
use parties_plugin_api::page::{Progress, ProgressValue, Shape, ThemeColor, Timed, Weight};
use parties_ui::{
    fixtures::plugin_pages::{PARTY_MS, Thing, plain},
    theme::{LightId, Tokens},
};

fn ring(value: ProgressValue) -> Thing {
    let progress = Progress {
        label: plain("Time to act"),
        shape: Shape::Ring,
        value,
    };
    Thing::progress("ring", progress).ink(ThemeColor::Warning)
}

fn at(share: f32) -> Thing {
    ring(ProgressValue::Fixed(share))
}

/// It runs out in so many seconds of 20.
fn left(seconds: u64) -> Thing {
    let end_ms = PARTY_MS + seconds * 1_000;
    ring(ProgressValue::Left(Timed {
        start_ms: end_ms - 20_000,
        end_ms,
        paused_at_ms: None,
    }))
}

/// What is drawn of a ring: the line of all of it, and how much of that is lit.
#[derive(Debug)]
struct Ring {
    drawn: Drawn,
    line: f32,
    /// From 0 to 1, and nothing where nothing is.
    lit: f32,
}

fn rings(harness: &mut PageHarness) -> Vec<Ring> {
    let tokens = Tokens::for_light(LightId::default());
    let quads = harness.quads();
    let circle = |quad: &Quad| {
        let border = quad.border.as_ref()?;
        let radius = quad.border_radius.as_ref()?;
        let is_round = (radius.top_left - quad.width / 2.0).abs() < 0.01;
        is_round.then_some((Drawn::of(quad), border.top?))
    };
    let circles: Vec<_> = quads.iter().filter_map(circle).collect();
    let tracks = circles
        .iter()
        .filter(|(_, line)| line.color == tokens.switch_track);
    let tracks = tracks.map(|(drawn, line)| {
        let lit = circles.iter().find(|(other, its)| {
            its.color != tokens.switch_track && (other.x, other.y) == (drawn.x, drawn.y)
        });
        let around = PI * (drawn.width / drawn.scale - line.width);
        let lit = lit.map_or(0.0, |(_, line)| match line.dash {
            [0.0, 0.0] => 1.0,
            [dash, gap] => {
                assert!(
                    (dash + gap - around).abs() < 0.01,
                    "one dash goes round once"
                );
                dash / around
            }
        });
        Ring {
            drawn: *drawn,
            line: line.width * drawn.scale,
            lit,
        }
    });
    tracks.collect()
}

#[track_caller]
fn one(harness: &mut PageHarness) -> Ring {
    let mut all = rings(harness);
    assert_eq!(all.len(), 1, "{all:?}");
    all.remove(0)
}

fn beside(thing: Thing) -> Thing {
    Thing::column("root").holding([thing])
}

#[test]
fn a_ring_is_as_far_as_its_share() {
    for (share, lit) in [(0.0, 0.0), (0.25, 0.25), (0.999, 0.999), (1.0, 1.0)] {
        let mut harness = PageHarness::new(beside(at(share).sized(78.0, 78.0)));
        let ring = one(&mut harness);
        assert!((ring.lit - lit).abs() < 0.01, "{share}: {ring:?}");
        assert_eq!((ring.drawn.width, ring.line), (78.0, 3.0));
    }
}

#[test]
fn a_ring_has_the_colour_of_its_node_or_that_of_the_client() {
    let tokens = Tokens::for_light(LightId::default());
    let lit = |harness: &mut PageHarness| {
        let quads = harness.quads();
        let lines = quads.iter().filter_map(|quad| quad.border.as_ref()?.top);
        let lines: Vec<_> = lines.map(|line| line.color).collect();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0], tokens.switch_track);
        lines[1]
    };
    let own = || at(0.5).styled(|style| style.ink = None);
    let mut harness = PageHarness::new(beside(own()));
    assert_eq!(lit(&mut harness), tokens.accent);
    harness.show(beside(at(0.5).ink(ThemeColor::Danger)));
    assert_ne!(lit(&mut harness), tokens.accent);
}

#[test]
fn a_ring_goes_round_what_lies_in_its_stack_and_lets_presses_through() {
    let seat = Thing::stack("seat").sized(78.0, 78.0).holding([
        Thing::button("face", Weight::Quiet, "").sized(78.0, 78.0),
        at(0.5),
    ]);
    let mut harness = PageHarness::new(beside(seat));
    let ring = one(&mut harness);
    ring.drawn.is_at(39.0, 39.0);
    assert_eq!(ring.drawn.width, 78.0);
    harness.press_at((39.0, 39.0));
    harness.press_at((39.0, 1.0));
    assert_eq!(harness.acted(), [pressed("face"), pressed("face")]);
}

#[test]
fn a_ring_alone_is_as_large_as_the_client_makes_it_and_round_in_any_place() {
    let mut harness = PageHarness::new(beside(at(0.5)));
    assert_eq!(one(&mut harness).drawn.width, 40.0);
    harness.show(beside(at(0.5).sized(200.0, 60.0)));
    let ring = one(&mut harness);
    assert_eq!((ring.drawn.width, ring.drawn.height), (60.0, 60.0));
    ring.drawn.is_at(100.0, 30.0);
}

#[test]
fn a_ring_runs_out_by_itself() {
    let mut harness = PageHarness::new(beside(left(15).sized(78.0, 78.0)));
    assert!((one(&mut harness).lit - 0.75).abs() < 0.01);
    // It is the ring that is drawn anew, and nothing of the page beside it.
    let drawn = harness.drawn(|harness| harness.play(1_000));
    assert!((1..=30).contains(&drawn), "{drawn}");
    assert!((one(&mut harness).lit - 0.70).abs() < 0.01);
    harness.play(13_900);
    let ring = one(&mut harness);
    assert!(ring.lit > 0.0 && ring.lit < 0.02, "{ring:?}");
    harness.play(200);
    assert_eq!(one(&mut harness).lit, 0.0);
    let drawn = harness.drawn(|harness| harness.play(2_000));
    assert_eq!(drawn, 0);
}

#[test]
fn a_ring_is_right_as_soon_as_its_page_is_seen_again() {
    let mut harness = PageHarness::new(beside(left(20).sized(78.0, 78.0)));
    harness.board.set_seen(false);
    harness.pass();
    let drawn = harness.drawn(|harness| harness.play(10_000));
    assert_eq!(drawn, 0);
    harness.board.set_seen(true);
    harness.pass();
    assert!((one(&mut harness).lit - 0.5).abs() < 0.01);
}

#[test]
fn a_ring_in_a_scene_grows_with_it() {
    let scene = Thing::scene("scene", 400.0, 300.0).filling().reaching();
    let scene = scene.holding([left(10).sized(78.0, 78.0).at(100.0, 100.0)]);
    let begins = Begins {
        size: (800, 600),
        ..Begins::default()
    };
    let mut harness = PageHarness::with(scene, begins);
    let ring = one(&mut harness);
    ring.drawn.is_at(200.0, 200.0);
    assert_eq!((ring.drawn.width, ring.line), (156.0, 6.0));
    assert!((ring.lit - 0.5).abs() < 0.01);
    harness.play(5_000);
    assert!((one(&mut harness).lit - 0.25).abs() < 0.01);
}
