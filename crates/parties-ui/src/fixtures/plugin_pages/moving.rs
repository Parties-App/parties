//! Scenes in which much moves: what it costs is measured with them, and what a page
//! can do to the client is tried.

use std::sync::Arc;

use parties_plugin_api::{
    limits::{MAX_DEGREES, MAX_MEASURE, MAX_PAGE_NODES, MAX_SCALE},
    page::{
        Color, Curve, Fill, Motion, Page, Progress, ProgressValue, Shadow, Shape, TextRole, Timed,
        Weight,
    },
};

use super::{PARTY_MS, Thing, plain};

const ROLES: [TextRole; 8] = [
    TextRole::Title,
    TextRole::Heading,
    TextRole::Body,
    TextRole::Caption,
    TextRole::Number,
    TextRole::Label,
    TextRole::Detail,
    TextRole::Strong,
];

/// A number for `at` in `round` that looks like any other, from 0 to 1.
fn some(at: u32, round: u32, what: u32) -> f32 {
    let mixed = (at.wrapping_mul(0x9E37_79B1) ^ round.wrapping_mul(0x85EB_CA6B))
        .wrapping_add(what.wrapping_mul(0xC2B2_AE35));
    let mixed = (mixed ^ (mixed >> 15)).wrapping_mul(0x2C1B_3C6D);
    f32::from((mixed >> 16) as u16) / f32::from(u16::MAX)
}

fn motion(at: u32) -> Motion {
    let curves = [Curve::Linear, Curve::Smooth, Curve::Settle];
    Motion {
        ms: 220,
        delay_ms: (at % 8 * 20) as u16,
        curve: curves[at as usize % curves.len()],
    }
}

/// Nine seats, each with a picture, a name, what they have and a ring, and in each
/// round 52 cards that come from the middle or go to another place.
pub fn full_table(round: u32) -> Arc<Page> {
    const SEATS: u32 = 9;
    let seats = (0..SEATS).map(|at| {
        let key = |what: &str| format!("{what} {at}");
        let angle = at as f32 / SEATS as f32 * std::f32::consts::TAU;
        let around = Thing::stack(key("around")).sized(78.0, 78.0).holding([
            Thing::avatar(key("face"), u64::from(at) + 1, 64.0),
            ring(&key("ring"), at),
        ]);
        Thing::column(key("seat"))
            .at(424.0 + angle.cos() * 350.0, 288.0 + angle.sin() * 220.0)
            .holding([
                around,
                Thing::line(key("name"), TextRole::Label, "Somebody"),
                Thing::line(key("chips"), TextRole::Detail, "2,000"),
            ])
    });
    let cards = (0..52).map(|at| {
        let card = Thing::column(format!("card {at}")).sized(78.0, 109.0);
        let card = card.styled(|style| {
            style.fill = Some(Fill::Solid(Color::Rgba([0xF6, 0xF1, 0xE6, 0xFF])));
            style.radius = 8.0;
            style.shadow = Some(Shadow::Small);
        });
        let rank = Thing::line(format!("rank {at}"), TextRole::Title, "Q");
        let dark = Color::Rgba([0x1E, 0x23, 0x28, 0xFF]);
        let rank = rank.styled(|style| style.ink = Some(dark));
        card.holding([rank])
            .at(
                60.0 + some(at, round, 0) * 728.0,
                60.0 + some(at, round, 1) * 456.0,
            )
            .placed(|place| place.degrees = some(at, round, 2) * 40.0 - 20.0)
            .goes(motion(at))
            .from((424.0, 288.0), 0.0)
    });
    let scene = Thing::scene("scene", 848.0, 576.0).filling().reaching();
    let again = Thing::button("again", Weight::Normal, "Deal anew");
    let all = Thing::column("root").filling().reaching();
    all.holding([scene.holding(seats.chain(cards)), again])
        .page()
}

/// As many things as a page can have, or fewer, each of which is elsewhere in each
/// round.
pub fn swarm(count: usize, round: u32) -> Arc<Page> {
    let count = count.min(MAX_PAGE_NODES - 1) as u32;
    let things = (0..count).map(|at| {
        let [r, g, b] = [0, 1, 2].map(|part| (some(at, 0, part) * 255.0) as u8);
        Thing::stack(format!("thing {at}"))
            .sized(16.0, 16.0)
            .painted([r, g, b])
            .at(some(at, round, 3) * 800.0, some(at, round, 4) * 600.0)
            .goes(motion(at))
    });
    let scene = Thing::scene("scene", 800.0, 600.0).filling().reaching();
    scene.holding(things).page()
}

/// So many rings that run out.
pub fn rings(count: u32) -> Arc<Page> {
    let rings = (0..count).map(|at| {
        ring(&format!("ring {at}"), at).sized(78.0, 78.0).at(
            50.0 + (at % 10) as f32 * 80.0,
            50.0 + (at / 10) as f32 * 80.0,
        )
    });
    let scene = Thing::scene("scene", 848.0, 576.0).filling().reaching();
    scene.holding(rings).page()
}

/// What of a scene is as bad as the types let it be.
#[derive(Clone, Copy, Debug)]
pub enum Wild {
    /// The places lie as far outside as they can, each round on another side.
    Far,
    /// The scales are nothing and as large as they can be, in turns.
    Scales,
    /// The turns are a hundred whole ones, one way and the other.
    Turns,
    /// Everything is in one spot, pale, and turns in it.
    OneSpot,
    /// Each round begins the longest motion there is anew.
    Longest,
    /// The scene is as wide or as high as it can be, and a point in the other
    /// direction.
    Flat,
}

impl Wild {
    pub const ALL: [Self; 6] = [
        Self::Far,
        Self::Scales,
        Self::Turns,
        Self::OneSpot,
        Self::Longest,
        Self::Flat,
    ];
}

/// A scene that is as bad as it can be, with something of each kind in it.
pub fn wild(what: Wild, round: u32) -> Arc<Page> {
    const THINGS: u32 = 120;
    let is_even = round.is_multiple_of(2);
    let side = if is_even { 1.0 } else { -1.0 };
    let (width, height) = match what {
        Wild::Flat if is_even => (1.0, MAX_MEASURE),
        Wild::Flat => (MAX_MEASURE, 1.0),
        _ => (800.0, 600.0),
    };
    let things = (0..THINGS).map(|at| {
        let thing = of_each_kind(at);
        let way = if at % 2 == 0 { side } else { -side };
        let (x, y) = match what {
            Wild::Far if at % 3 == 0 => (MAX_MEASURE * way, 300.0),
            Wild::Far => (-MAX_MEASURE * way, MAX_MEASURE * side),
            Wild::OneSpot => (400.0, 300.0),
            _ => (some(at, round, 0) * width, some(at, round, 1) * height),
        };
        let thing = thing.at(x, y).placed(|place| match what {
            Wild::Scales => place.scale = if way > 0.0 { MAX_SCALE } else { 0.0 },
            Wild::Turns => place.degrees = MAX_DEGREES * way,
            Wild::OneSpot => {
                place.degrees = at as f32 * 3.0 * side;
                place.scale = 0.1 + some(at, round, 2) * 8.0;
            }
            Wild::Far | Wild::Longest | Wild::Flat => {}
        });
        let long = if matches!(what, Wild::Longest) {
            u16::MAX
        } else {
            200
        };
        let motion = Motion {
            ms: long,
            delay_ms: if at % 2 == 0 { 0 } else { long },
            curve: motion(at).curve,
        };
        let thing = thing.goes(motion).from((-MAX_MEASURE, MAX_MEASURE), 0.0);
        thing.styled(|style| {
            style.opacity = if matches!(what, Wild::OneSpot) {
                0.4
            } else {
                1.0
            };
        })
    });
    let scene = Thing::scene("scene", width, height).filling().reaching();
    scene.holding(things).page()
}

fn of_each_kind(at: u32) -> Thing {
    let key = format!("thing {at}");
    match at % 6 {
        0 => Thing::line(
            key,
            ROLES[(at / 6) as usize % ROLES.len()],
            "A text of a scene",
        ),
        1 => Thing::button(key, Weight::Primary, "Press"),
        2 => Thing::avatar(key, u64::from(at % 9) + 1, 64.0),
        3 => ring(&key, at),
        4 => Thing::stack(key)
            .sized(MAX_MEASURE, 40.0)
            .painted([200, 30, 30])
            .styled(|style| {
                style.radius = MAX_MEASURE;
                style.shadow = Some(Shadow::Large);
            }),
        _ => Thing::line(key, TextRole::Body, "Another text"),
    }
}

/// A line of each role in a scene of this size.
pub fn all_roles(width: f32, height: f32) -> Arc<Page> {
    let lines = ROLES.into_iter().enumerate().map(|(at, role)| {
        let high = (at as f32 + 0.5) * height / ROLES.len() as f32;
        Thing::line(format!("role {at}"), role, "Some words").at(width / 2.0, high)
    });
    let scene = Thing::scene("scene", width, height).filling().reaching();
    scene.holding(lines).page()
}

/// So many members, clocks, bars and rings of each: all that goes on without a page.
pub fn busy(count: u32) -> Arc<Page> {
    let of_all = (0..count).flat_map(|at| {
        let bar = Thing::progress(format!("bar {at}"), left(at, Shape::Bar));
        [
            Thing::avatar(format!("face {at}"), u64::from(at) + 1, 30.0),
            Thing::clock(format!("clock {at}"), TextRole::Number, PARTY_MS, true),
            bar.sized(30.0, 4.0),
            ring(&format!("ring {at}"), at).sized(30.0, 30.0),
        ]
    });
    let things = of_all.enumerate().map(|(at, thing)| {
        let (x, y) = (at % 20, at / 20);
        thing.at(30.0 + x as f32 * 40.0, 30.0 + y as f32 * 40.0)
    });
    let scene = Thing::scene("scene", 848.0, 576.0).filling().reaching();
    scene.holding(things).page()
}

/// Rings at several shares: in a row, and in a scene larger, smaller and turned.
pub fn shares() -> Arc<Page> {
    let share = |key: &str, share: f32| {
        let progress = Progress {
            label: plain("How much of it there is"),
            shape: Shape::Ring,
            value: ProgressValue::Fixed(share),
        };
        Thing::progress(format!("{key} {share}"), progress)
    };
    const SHARES: [f32; 7] = [0.0, 0.01, 0.25, 0.5, 0.75, 0.99, 1.0];
    let row = Thing::row("row").gap(24.0);
    let row = row.holding(SHARES.map(|part| share("row", part).sized(78.0, 78.0)));
    let things = SHARES.into_iter().enumerate().map(|(at, part)| {
        let ring = share("scene", part).sized(78.0, 78.0);
        let ring = ring.at(60.0 + at as f32 * 100.0, 150.0);
        ring.placed(|place| {
            place.degrees = at as f32 * 30.0;
            place.scale = 0.25 + at as f32 * 0.25;
        })
    });
    let scene = Thing::scene("scene", 720.0, 300.0).filling().reaching();
    let all = Thing::column("root").filling().reaching().gap(24.0);
    all.holding([row, scene.holding(things)]).page()
}

/// It runs out in 20 to 30 seconds.
fn ring(key: &str, at: u32) -> Thing {
    Thing::progress(key, left(at, Shape::Ring))
}

fn left(at: u32, shape: Shape) -> Progress {
    let end_ms = PARTY_MS + 20_000 + u64::from(at % 10) * 1_000;
    Progress {
        label: plain("The time there is"),
        shape,
        value: ProgressValue::Left(Timed {
            start_ms: end_ms - 30_000,
            end_ms,
            paused_at_ms: None,
        }),
    }
}
