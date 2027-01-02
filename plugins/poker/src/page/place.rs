//! Which page there is for the place of the page, and where everything lies in
//! its scene (docs/design/specs/plugins.md, "Which page for which place").

/// A point of a scene, or how far something reaches there.
pub type Point = (f32, f32);

/// What fits into the place of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    /// The table lying, with the session beside it or behind a button.
    Wide {
        is_beside: bool,
    },
    Upright,
    /// Without a table.
    Small,
    /// There is too little room for any.
    Less,
}

/// From this width on the session lies beside the table.
const BESIDE: f32 = 1_040.0;

impl Which {
    pub fn of((width, height): Point) -> Self {
        let fits = |least_width, least_height| width >= least_width && height >= least_height;
        if fits(640.0, 520.0) && width > height {
            Self::Wide {
                is_beside: width >= BESIDE,
            }
        } else if fits(360.0, 630.0) {
            // With less the texts of a seat do not fit on its plate.
            Self::Upright
        } else if fits(340.0, 404.0) {
            Self::Small
        } else {
            Self::Less
        }
    }

    /// The places in the scene for so many who sit. `has_own` is for somebody
    /// who is one of them.
    pub fn spots(self, sitting: usize, has_own: bool) -> Spots {
        let others = sitting.saturating_sub(usize::from(has_own));
        match self {
            Self::Wide { .. } if sitting > 6 => wide_of_nine(),
            Self::Wide { .. } => wide_of_six(),
            Self::Upright | Self::Less if sitting > 6 => upright_of_nine(others, has_own),
            Self::Upright | Self::Less => upright_of_six(has_own),
            Self::Small => small(others, has_own),
        }
    }
}

/// The places of a scene, each that of the middle.
#[derive(Clone, Debug)]
pub struct Spots {
    pub size: Point,
    /// The picture of the table, where it lies and how large it is.
    pub cloth: Option<(&'static str, Point, Point)>,
    /// Where the cards come from.
    pub deck: Point,
    /// The own seat, or for who watches the first, at the lower side, and then
    /// those to the left of it as they act.
    pub seats: Vec<SeatSpots>,
    pub seat: SeatSize,
    /// Seats that are free are drawn, if there is room.
    pub has_free_seats: bool,
    pub board: [Point; 5],
    pub card: Point,
    /// The lower edge of the chips.
    pub pot: Point,
    /// The word "Pot" and the amount.
    pub pot_words: (Point, Point),
    /// The lower one and the one above it.
    pub own_cards: [Point; 2],
    pub own_card: Point,
    /// What one has in the hand, and how long one has.
    pub own_plate: (Point, Point),
    /// How many lines the hand may take on it above something else.
    pub own_lines: u8,
    /// How large chips are, against what the spec says.
    pub chips: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct SeatSpots {
    pub at: Point,
    /// The lower edge of the chips that are bet. What they are stands below.
    pub bet: Point,
    /// The cards face down, and face up at the showdown.
    pub cards: Point,
    pub shown: Point,
}

/// How a seat is drawn.
#[derive(Clone, Copy, Debug)]
pub struct SeatSize {
    pub all: Point,
    pub picture: f32,
    /// The ring of the time. None where the bar shows it.
    pub ring: f32,
    /// None for a seat without one: then name and chips are below the picture.
    pub plate: Option<f32>,
    pub back: Point,
    /// How far the two backs are from each other.
    pub back_gap: f32,
    pub face: Point,
    pub face_gap: f32,
    pub dealer: f32,
    /// How large a pile of chips in front of it is at most.
    pub bet: Point,
    /// The own seat is no seat as the others: there is the plate of the hand.
    pub has_own: bool,
    /// How much of the width is there for a text on the smallest page: the scene
    /// gets smaller, and the client makes no text smaller than it can be read.
    pub least_scale: f32,
}

/// The spec has the places of the wide page with its padding.
const fn at(x: f32, y: f32) -> Point {
    (x - 12.0, y - 12.0)
}

/// Which side of a seat its cards lie at: that of the middle of the table.
#[derive(Clone, Copy)]
enum Side {
    Left,
    Right,
}

const WIDE_SEAT: SeatSize = SeatSize {
    all: (116.0, 108.0),
    picture: 64.0,
    ring: 78.0,
    plate: Some(44.0),
    back: (28.0, 39.0),
    back_gap: 19.0,
    face: (44.0, 62.0),
    face_gap: 24.0,
    dealer: 22.0,
    bet: (60.0, 40.0),
    has_own: true,
    least_scale: 0.67,
};

const fn wide_seat(at: Point, side: Side, bet: Point) -> SeatSpots {
    let side = match side {
        Side::Left => -1.0,
        Side::Right => 1.0,
    };
    let (x, y) = at;
    SeatSpots {
        at,
        bet,
        cards: (x + side * 52.0, y - 22.0),
        shown: (x + side * 58.0, y - 22.0),
    }
}

fn wide(seats: Vec<SeatSpots>, chips: f32, own_plate: Point) -> Spots {
    Spots {
        size: (848.0, 576.0),
        cloth: Some(("table-wide.png", at(434.0, 298.0), (704.0, 440.0))),
        deck: at(434.0, 40.0),
        seats,
        seat: WIDE_SEAT,
        has_free_seats: true,
        board: [258.0, 346.0, 434.0, 522.0, 610.0].map(|x| at(x, 280.5)),
        card: (78.0, 109.0),
        pot: at(397.0, 394.0),
        pot_words: (at(530.0, 370.0), (160.0, 40.0)),
        own_cards: [at(400.0, 478.0), at(466.0, 478.0)],
        own_card: (87.0, 121.0),
        own_plate: (own_plate, (200.0, 46.0)),
        own_lines: 1,
        chips,
    }
}

fn wide_of_six() -> Spots {
    use Side::{Left, Right};
    let seats = vec![
        wide_seat(at(282.0, 498.0), Right, at(282.0, 411.0)),
        wide_seat(at(92.0, 290.0), Right, at(200.0, 380.0)),
        wide_seat(at(238.0, 104.0), Right, at(258.0, 200.0)),
        wide_seat(at(434.0, 104.0), Right, at(434.0, 200.0)),
        wide_seat(at(630.0, 104.0), Left, at(610.0, 200.0)),
        wide_seat(at(776.0, 290.0), Left, at(668.0, 380.0)),
    ];
    wide(seats, 1.0, at(630.0, 525.0))
}

fn wide_of_nine() -> Spots {
    use Side::{Left, Right};
    let seats = vec![
        wide_seat(at(282.0, 498.0), Right, at(282.0, 411.0)),
        wide_seat(at(92.0, 346.0), Right, at(184.0, 400.0)),
        wide_seat(at(92.0, 196.0), Right, at(184.0, 250.0)),
        wide_seat(at(238.0, 104.0), Right, at(280.0, 202.0)),
        wide_seat(at(434.0, 104.0), Right, at(434.0, 202.0)),
        wide_seat(at(630.0, 104.0), Left, at(588.0, 202.0)),
        wide_seat(at(776.0, 196.0), Left, at(684.0, 250.0)),
        wide_seat(at(776.0, 346.0), Left, at(684.0, 400.0)),
        wide_seat(at(796.0, 486.0), Left, at(664.0, 452.0)),
    ];
    let mut spots = wide(seats, 0.75, at(626.0, 525.0));
    spots.seat.bet = (45.0, 30.0);
    spots
}

const UPRIGHT_SEAT: SeatSize = SeatSize {
    all: (88.0, 84.0),
    picture: 48.0,
    ring: 58.0,
    plate: Some(36.0),
    back: (21.0, 29.0),
    back_gap: 14.0,
    face: (32.0, 45.0),
    face_gap: 18.0,
    dealer: 18.0,
    bet: (45.0, 30.0),
    has_own: false,
    least_scale: 0.8,
};

const fn upright_seat(at: Point, side: Side, bet: Point) -> SeatSpots {
    let side = match side {
        Side::Left => -1.0,
        Side::Right => 1.0,
    };
    let (x, y) = at;
    SeatSpots {
        at,
        bet,
        cards: (x + side * 39.0, y - 18.0),
        shown: (x + side * 43.0, y - 18.0),
    }
}

fn upright(seats: Vec<SeatSpots>, seat: SeatSize) -> Spots {
    Spots {
        size: (390.0, 464.0),
        cloth: Some(("table-upright.png", (195.0, 250.0), (334.0, 414.0))),
        deck: (195.0, 24.0),
        seats,
        seat,
        has_free_seats: true,
        board: [91.0, 143.0, 195.0, 247.0, 299.0].map(|x| (x, 200.0)),
        card: (47.0, 66.0),
        pot: (157.0, 278.0),
        pot_words: ((235.0, 262.0), (86.0, 34.0)),
        own_cards: [(168.0, 348.0), (221.0, 348.0)],
        own_card: (69.0, 97.0),
        own_plate: ((195.0, 432.0), (200.0, 44.0)),
        own_lines: 1,
        chips: 0.75,
    }
}

/// Beside the own plate, and so not at the seat above it.
const OWN_BET: Point = (343.0, 432.0);
/// Above the lower seat, where the own cards of somebody who plays would lie.
const LOWER_BET: Point = (195.0, 340.0);

fn upright_of_six(has_own: bool) -> Spots {
    use Side::{Left, Right};
    let lower = if has_own { OWN_BET } else { LOWER_BET };
    let seats = vec![
        upright_seat((195.0, 412.0), Right, lower),
        upright_seat((48.0, 326.0), Right, (72.0, 263.0)),
        upright_seat((48.0, 90.0), Right, (116.0, 148.0)),
        upright_seat((195.0, 46.0), Right, (195.0, 122.0)),
        upright_seat((342.0, 90.0), Left, (274.0, 148.0)),
        upright_seat((342.0, 326.0), Left, (318.0, 263.0)),
    ];
    upright(seats, UPRIGHT_SEAT)
}

/// One of a row: how wide it is goes by how many there are.
const SMALL_SEAT: SeatSize = SeatSize {
    all: (62.0, 68.0),
    picture: 32.0,
    ring: 40.0,
    plate: None,
    back: (14.0, 20.0),
    back_gap: 8.0,
    face: (21.0, 29.0),
    face_gap: 17.0,
    dealer: 18.0,
    bet: (30.0, 20.0),
    has_own: false,
    least_scale: 0.83,
};

/// Seats of a row that are less wide than this stand close together.
const CLOSE: f32 = 52.0;

/// The bet of the own seat in a page where the others are in a row.
const fn own_bet(bet: Point) -> SeatSpots {
    SeatSpots {
        at: bet,
        bet,
        cards: bet,
        shown: bet,
    }
}

/// The own seat, if there is one, and the others beside each other in the
/// middle, from the left as they act.
fn in_a_row(own: Option<SeatSpots>, others: usize, width: f32) -> (Vec<SeatSpots>, SeatSize) {
    let others = u8::try_from(others).unwrap_or(u8::MAX).max(1);
    let each = (width / f32::from(others)).min(64.0);
    let left = (width - each * f32::from(others)) / 2.0;
    // At the right of the picture, not over the next seat and not over the name.
    // With many they are smaller, or they would cover the letter in it.
    let (back, back_gap) = if each < CLOSE {
        ((10.0, 14.0), 6.0)
    } else {
        (SMALL_SEAT.back, SMALL_SEAT.back_gap)
    };
    let backs = back.0 + back_gap;
    let beside = ((each - backs) / 2.0).min(20.0);
    let row = (0..others).map(|place| {
        let x = left + each * (f32::from(place) + 0.5);
        SeatSpots {
            at: (x, 36.0),
            bet: (x, 92.0),
            cards: (x + beside, 21.0),
            shown: (x, 88.0),
        }
    });
    let size = SeatSize {
        all: (each - 2.0, SMALL_SEAT.all.1),
        back,
        back_gap,
        ..SMALL_SEAT
    };
    (own.into_iter().chain(row).collect(), size)
}

fn upright_of_nine(others: usize, has_own: bool) -> Spots {
    let own = has_own.then(|| own_bet(OWN_BET));
    let (seats, size) = in_a_row(own, others, 390.0);
    Spots {
        has_free_seats: false,
        cloth: Some(("table-upright.png", (195.0, 265.0), (310.0, 384.0))),
        ..upright(seats, size)
    }
}

fn small(others: usize, has_own: bool) -> Spots {
    let own = has_own.then(|| own_bet((315.0, 172.0)));
    let (seats, seat) = in_a_row(own, others, 340.0);
    Spots {
        size: (340.0, 256.0),
        cloth: None,
        deck: (170.0, 10.0),
        seats,
        seat,
        has_free_seats: false,
        board: [72.0, 121.0, 170.0, 219.0, 268.0].map(|x| (x, 144.0)),
        card: (43.0, 60.0),
        pot: (40.0, 212.0),
        pot_words: ((40.0, 230.0), (78.0, 34.0)),
        own_cards: [(105.0, 216.0), (145.0, 216.0)],
        own_card: (50.0, 70.0),
        // The longest names of a hand take two lines here.
        own_plate: ((260.0, 226.0), (158.0, 58.0)),
        own_lines: 2,
        chips: 0.75,
    }
}
