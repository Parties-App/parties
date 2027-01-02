//! Where everything lies in the scene of a page: the numbers of
//! docs/design/specs/plugins.md ("Structure, wide" and "As built: the places"),
//! written down a second time. The page is held against these, so nothing here
//! is taken from `page::place`.

use super::room::{BESIDE, SMALL, UPRIGHT, WIDE};

pub type Point = (f32, f32);

/// What belongs to one seat, each the middle of it.
#[derive(Clone, Copy, Debug)]
pub struct Seat {
    pub at: Point,
    /// The lower edge of the chips.
    pub bet: Point,
    /// The cards face down, and face up.
    pub backs: Point,
    pub faces: Point,
    /// The disc of the dealer.
    pub disc: Point,
}

#[derive(Debug)]
pub struct Scene {
    /// The picture of the table: its middle, and how large it is.
    pub cloth: Option<(Point, Point)>,
    /// From the lower side on, clockwise.
    pub seats: Vec<Seat>,
    /// How many seats are drawn at least when some are free.
    pub drawn: usize,
    pub board: [Point; 5],
    /// How large a card on the table is, and the place for one that is not there.
    pub card: Point,
    pub pot: Point,
    pub pot_words: Point,
    pub own_cards: [Point; 2],
    pub own_card: Point,
    pub own_plate: Point,
    /// By how much a seat that is taken is higher than its place: the ring of the
    /// time goes over its upper edge.
    pub ring: f32,
    /// How far two cards of one seat are from each other.
    pub back_gap: f32,
    pub face_gap: f32,
    pub back: Point,
    pub face: Point,
    /// How much room the number of a bet has on the smallest page.
    pub bet_room: f32,
}

/// A seat of the lying table: where it is, where its chips stand, and whether its
/// cards are at the right of it.
type Lying = (Point, Point, bool);

/// The spec has these in the page, and the scene begins 12 from its edges.
const WIDE_SIX: [Lying; 6] = [
    ((282.0, 498.0), (282.0, 411.0), true),
    ((92.0, 290.0), (200.0, 380.0), true),
    ((238.0, 104.0), (258.0, 200.0), true),
    ((434.0, 104.0), (434.0, 200.0), true),
    ((630.0, 104.0), (610.0, 200.0), false),
    ((776.0, 290.0), (668.0, 380.0), false),
];
const WIDE_NINE: [Lying; 9] = [
    ((282.0, 498.0), (282.0, 411.0), true),
    ((92.0, 346.0), (184.0, 400.0), true),
    ((92.0, 196.0), (184.0, 250.0), true),
    ((238.0, 104.0), (280.0, 202.0), true),
    ((434.0, 104.0), (434.0, 202.0), true),
    ((630.0, 104.0), (588.0, 202.0), false),
    ((776.0, 196.0), (684.0, 250.0), false),
    ((776.0, 346.0), (684.0, 400.0), false),
    ((796.0, 486.0), (664.0, 452.0), false),
];
/// Of the upright page, in its scene. The first is for somebody who watches.
const UPRIGHT_SIX: [Lying; 6] = [
    ((195.0, 412.0), (195.0, 340.0), true),
    ((48.0, 326.0), (72.0, 263.0), true),
    ((48.0, 90.0), (116.0, 148.0), true),
    ((195.0, 46.0), (195.0, 122.0), true),
    ((342.0, 90.0), (274.0, 148.0), false),
    ((342.0, 326.0), (318.0, 263.0), false),
];

fn wide(seats: &[Lying], own_plate: f32) -> Scene {
    let inside = |(x, y): Point| (x - 12.0, y - 12.0);
    let seats = seats.iter().map(|(at, bet, is_right)| {
        let (x, y) = inside(*at);
        let side = if *is_right { 1.0 } else { -1.0 };
        Seat {
            at: (x, y),
            bet: inside(*bet),
            backs: (x + side * 52.0, y - 22.0),
            faces: (x + side * 58.0, y - 22.0),
            // At the edge of the scene it is moved into it.
            disc: ((x - side * 60.0).clamp(12.0, 836.0), y + 7.0),
        }
    });
    let (left, top, wide, high) = (82.0, 78.0, 704.0, 440.0);
    let middle = inside((left + wide / 2.0, top + high / 2.0));
    Scene {
        cloth: Some((middle, (wide, high))),
        seats: seats.collect(),
        drawn: 6,
        board: [258.0, 346.0, 434.0, 522.0, 610.0].map(|x| inside((x, 280.5))),
        card: (78.0, 109.0),
        pot: inside((397.0, 394.0)),
        pot_words: inside((530.0, 370.0)),
        own_cards: [inside((400.0, 478.0)), inside((466.0, 478.0))],
        own_card: (87.0, 121.0),
        own_plate: inside((own_plate, 525.0)),
        ring: 3.5,
        back_gap: 19.0,
        face_gap: 24.0,
        back: (28.0, 39.0),
        face: (44.0, 62.0),
        bet_room: 90.0 * 0.67,
    }
}

fn upright(seats: Vec<Seat>) -> Scene {
    Scene {
        cloth: Some(((195.0, 250.0), (334.0, 414.0))),
        seats,
        drawn: 6,
        board: [91.0, 143.0, 195.0, 247.0, 299.0].map(|x| (x, 200.0)),
        card: (47.0, 66.0),
        pot: (157.0, 278.0),
        pot_words: (235.0, 262.0),
        own_cards: [(168.0, 348.0), (221.0, 348.0)],
        own_card: (69.0, 97.0),
        own_plate: (195.0, 432.0),
        ring: 2.5,
        back_gap: 14.0,
        face_gap: 18.0,
        back: (21.0, 29.0),
        face: (32.0, 45.0),
        bet_room: 90.0 * 0.8,
    }
}

/// Of who plays: the bet beside the plate of the own hand, whose corner has the
/// disc. The own cards are no cards of a seat.
fn own(bet: Point, disc: Point) -> Seat {
    Seat {
        at: (f32::NAN, f32::NAN),
        bet,
        backs: (f32::NAN, f32::NAN),
        faces: (f32::NAN, f32::NAN),
        disc,
    }
}

fn upright_of_six(has_own: bool) -> Scene {
    let seats = UPRIGHT_SIX.iter().map(|((x, y), bet, is_right)| {
        let side = if *is_right { 1.0 } else { -1.0 };
        let disc = (x - side * 46.0).clamp(10.0, 380.0);
        Seat {
            at: (*x, *y),
            bet: *bet,
            backs: (x + side * 39.0, y - 18.0),
            faces: (x + side * 43.0, y - 18.0),
            disc: (disc, y + 3.0),
        }
    });
    let mut seats: Vec<_> = seats.collect();
    if has_own {
        seats[0] = own((343.0, 432.0), (93.0, 406.0));
    }
    upright(seats)
}

/// The others beside each other, each 64 wide or as much less as there is, with
/// how large the backs of their cards are.
fn in_a_row(others: usize, width: f32) -> (Vec<Seat>, Point, f32, f32) {
    let each = (width / others as f32).min(64.0);
    // Close together the cards are smaller too.
    let (back, gap) = if each < 52.0 {
        ((10.0, 14.0), 6.0)
    } else {
        ((14.0, 20.0), 8.0)
    };
    let beside = ((each - back.0 - gap) / 2.0).min(20.0);
    let left = width / 2.0 - each * others as f32 / 2.0;
    let seats = (0..others).map(|nth| {
        let x = left + each * (nth as f32 + 0.5);
        Seat {
            at: (x, 36.0),
            bet: (x, 92.0),
            backs: (x + beside, 21.0),
            faces: (x, 88.0),
            disc: ((x - 16.0).max(10.0), 24.0),
        }
    });
    (seats.collect(), back, gap, (each - 2.0) * 0.83)
}

fn row(scene: Scene, own: Option<Seat>, others: usize, width: f32) -> Scene {
    let (row, back, back_gap, bet_room) = in_a_row(others, width);
    Scene {
        seats: own.into_iter().chain(row).collect(),
        drawn: 0,
        back,
        back_gap,
        face: (21.0, 29.0),
        face_gap: 17.0,
        bet_room,
        ring: 2.0,
        ..scene
    }
}

/// The scene of a page of this size for so many who sit, with the user among
/// them or not. None on a page that has no room for one.
pub fn scene(size: Point, sitting: usize, has_own: bool) -> Option<Scene> {
    let others = (sitting - usize::from(has_own)).max(1);
    Some(match size {
        WIDE | BESIDE if sitting <= 6 => wide(&WIDE_SIX, 630.0),
        WIDE | BESIDE => wide(&WIDE_NINE, 626.0),
        UPRIGHT if sitting <= 6 => upright_of_six(has_own),
        UPRIGHT => {
            let own = has_own.then(|| own((343.0, 432.0), (93.0, 406.0)));
            let scene = Scene {
                // Lower, for the row stands above it.
                cloth: Some(((195.0, 265.0), (310.0, 384.0))),
                ..upright(Vec::new())
            };
            row(scene, own, others, 390.0)
        }
        SMALL => {
            let scene = Scene {
                cloth: None,
                board: [72.0, 121.0, 170.0, 219.0, 268.0].map(|x| (x, 144.0)),
                card: (43.0, 60.0),
                pot: (40.0, 212.0),
                pot_words: (40.0, 230.0),
                own_cards: [(105.0, 216.0), (145.0, 216.0)],
                own_card: (50.0, 70.0),
                own_plate: (260.0, 226.0),
                ..upright(Vec::new())
            };
            let own = has_own.then(|| own((315.0, 172.0), (179.0, 193.0)));
            row(scene, own, others, 340.0)
        }
        _ => return None,
    })
}
