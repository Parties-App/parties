use std::ops::Range;

use super::*;
use crate::components::plugin_page::board::PageBoard;

const SMALL: u32 = 48;
const LARGE: u32 = 192;
/// So many of the large ones have room.
const FIT: u64 = 455;

/// What the pages of a window keep, without threads that decode.
struct Window {
    kept: Kept,
    pages: [PageBoard; 3],
}

/// What is drawn for a node.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Drawn {
    Nothing,
    Picture,
    Letters,
}

/// A node, its picture and the side of that.
type Seat = (String, u64, u32);

/// Node `at` shows picture `at`, each in the large size.
fn large(pictures: Range<u64>) -> Vec<Seat> {
    pictures.map(|at| (at.to_string(), at, LARGE)).collect()
}

fn one(node: &str, picture: u64, side: u32) -> Seat {
    (node.to_owned(), picture, side)
}

impl Window {
    fn new() -> Self {
        Self {
            kept: Kept::default(),
            pages: [(); 3].map(|()| PageBoard::alone(|_| true)),
        }
    }

    /// The page is another one, and this is what is drawn on it then.
    fn shows(&mut self, page: usize, seats: &[Seat]) -> Vec<Drawn> {
        let all = seats.iter().map(|(node, picture, side)| Shows {
            node: node.as_str().into(),
            asked: Asked {
                picture: *picture,
                side: *side,
            },
            file: Arc::from([]),
        });
        self.kept.shows(self.pages[page].board(), all.collect());
        seats.iter().map(|seat| self.drawn(page, &seat.0)).collect()
    }

    fn drawn(&self, page: usize, node: &str) -> Drawn {
        match self.kept.face_of(self.pages[page].board().number, node) {
            Face::Later => Drawn::Nothing,
            Face::Here(_) => Drawn::Picture,
            Face::Letters => Drawn::Letters,
        }
    }

    /// The pictures that are decoded until none is left, in their order.
    fn decodes(&mut self) -> Vec<u64> {
        let decoded = std::iter::from_fn(|| {
            let asked = self.kept.next()?.asked;
            self.comes(asked, true);
            Some(asked.picture)
        });
        decoded.collect()
    }

    /// The nodes that are drawn for it, by the places of their pages.
    fn comes(&mut self, asked: Asked, is_picture: bool) -> Vec<(usize, String)> {
        let pixels = is_picture.then(|| ImageData::from_rgba(vec![0; 4], 1, 1));
        let drawn = self.kept.came(asked, pixels);
        let place = |board: &Arc<Board>| {
            let mut pages = self.pages.iter();
            pages.position(|page| Arc::ptr_eq(page.board(), board))
        };
        let drawn = drawn.iter().flat_map(|(board, nodes)| {
            let page = place(board).expect("a page of this window");
            nodes.iter().map(move |node| (page, node.to_string()))
        });
        let mut drawn: Vec<_> = drawn.collect();
        drawn.sort_unstable();
        drawn
    }
}

#[test]
fn what_finds_no_room_on_all_pages_together_is_letters_and_stays_so() {
    let mut window = Window::new();
    assert_eq!(window.shows(0, &large(0..300)), [Drawn::Nothing; 300]);
    let of_the_other = window.shows(1, &large(300..FIT + 5));
    let (first, last) = of_the_other.split_at(155);
    assert_eq!(first, [Drawn::Nothing; 155]);
    assert_eq!(last, [Drawn::Letters; 5]);
    assert_eq!(window.decodes(), (0..FIT).collect::<Vec<_>>());
    for _ in 0..3 {
        assert_eq!(window.shows(0, &large(0..300)), [Drawn::Picture; 300]);
        let of_the_other = window.shows(1, &large(300..FIT + 5));
        assert_eq!(of_the_other[..155], [Drawn::Picture; 155]);
        assert_eq!(of_the_other[155..], [Drawn::Letters; 5]);
        assert!(!window.kept.has_jobs());
    }
    assert!(window.kept.bytes() <= MAX_FACE_BYTES);
    assert_eq!(window.kept.decoded(), FIT);
}

#[test]
fn what_gets_free_is_taken_by_the_first_of_the_line_that_fits() {
    let mut window = Window::new();
    let mut seats = large(0..FIT + 3);
    window.shows(0, &seats);
    window.decodes();
    // There is still room for this one, though it asked last.
    let small = one("small", 900, SMALL);
    assert_eq!(window.shows(1, &[small]), [Drawn::Nothing]);
    assert_eq!(window.decodes(), [900]);

    seats.remove(7);
    window.shows(0, &seats);
    assert_eq!(window.decodes(), [FIT]);
    // The other page lets go of its own, and shows one that is on both.
    window.shows(1, &[one("of both", 8, LARGE)]);
    seats.remove(7);
    window.shows(0, &seats);
    assert_eq!(window.decodes(), [0; 0], "the other page shows it");
    window.shows(1, &[]);
    assert_eq!(window.decodes(), [FIT + 1]);
    // One that is new is behind those that wait.
    seats[0].1 = 901;
    assert_eq!(window.shows(0, &seats)[0], Drawn::Letters);
    assert_eq!(window.decodes(), [FIT + 2]);

    window.shows(0, &[]);
    assert_eq!(window.kept.bytes(), 0);
    assert!(window.kept.pictures.is_empty() && window.kept.boards.is_empty());
}

#[test]
fn of_two_that_fit_the_one_that_waited_longer_has_the_room() {
    for sides in [[LARGE, SMALL], [SMALL, LARGE]] {
        let mut window = Window::new();
        window.shows(0, &large(0..FIT));
        // No other one fits after this.
        let mut seats = vec![one("small", 900, SMALL)];
        window.shows(1, &seats);
        window.decodes();
        for (picture, side) in (901..).zip(sides) {
            seats.push((picture.to_string(), picture, side));
            let drawn = window.shows(1, &seats);
            assert_eq!(drawn.last(), Some(&Drawn::Letters));
        }
        // Either has room now, but not both.
        window.shows(0, &large(1..FIT));
        assert_eq!(window.decodes(), [901], "{sides:?}");
    }
}

#[test]
fn what_waited_and_is_gone_gets_no_room() {
    let mut window = Window::new();
    window.shows(0, &large(0..FIT + 1));
    window.decodes();
    window.shows(0, &large(0..FIT));
    window.shows(0, &large(0..FIT - 1));
    assert!(!window.kept.has_jobs());
    assert_eq!(window.kept.bytes(), (FIT as usize - 1) * bytes_of(LARGE));
}

#[test]
fn who_changes_places_keeps_what_they_have_in_a_full_store() {
    let count = FIT + 20;
    let mut window = Window::new();
    let pictures = 0..count;
    window.shows(0, &large(pictures.clone()));
    window.decodes();
    let drawn_of = |picture: u64| match picture {
        picture if picture < FIT => Drawn::Picture,
        _ => Drawn::Letters,
    };
    let moved: [&dyn Fn(u64) -> Seat; 4] = [
        // Two swap, all go one on, the first goes to the end, other keys.
        &|at| {
            one(
                &at.to_string(),
                [1, 0].get(at as usize).map_or(at, |at| *at),
                LARGE,
            )
        },
        &|at| one(&at.to_string(), (at + 1) % count, LARGE),
        &|at| one(&at.to_string(), (at + count - 1) % count, LARGE),
        &|at| one(&format!("another {at}"), at, LARGE),
    ];
    for seat in moved {
        let seats: Vec<_> = pictures.clone().map(seat).collect();
        let drawn = window.shows(0, &seats);
        let expected = seats.iter().map(|(_, picture, _)| drawn_of(*picture));
        assert_eq!(drawn, expected.collect::<Vec<_>>());
        assert!(!window.kept.has_jobs());
    }
    assert_eq!(window.kept.decoded(), FIT);
}

#[test]
fn the_letters_stand_until_the_pixels_are_there() {
    let mut window = Window::new();
    window.shows(0, &large(0..FIT + 1));
    window.decodes();
    let last = FIT.to_string();
    window.shows(0, &large(1..FIT + 1));
    assert_eq!(window.drawn(0, &last), Drawn::Letters);
    let asked = window.kept.next().expect("it has room").asked;
    assert_eq!(window.drawn(0, &last), Drawn::Letters);
    assert_eq!(window.comes(asked, true), [(0, last.clone())]);
    assert_eq!(window.drawn(0, &last), Drawn::Picture);
}

#[test]
fn what_shows_the_same_in_the_same_size_shares_it_and_hears_of_it_alone() {
    let mut window = Window::new();
    window.shows(
        0,
        &[
            one("one", 1, LARGE),
            one("two", 1, LARGE),
            one("another", 2, LARGE),
        ],
    );
    window.shows(1, &[one("three", 1, LARGE), one("small", 1, SMALL)]);
    assert_eq!(window.kept.bytes(), 2 * bytes_of(LARGE) + bytes_of(SMALL));
    let asked = window.kept.next().expect("the first").asked;
    let nodes = [(0, "one"), (0, "two"), (1, "three")];
    let nodes = nodes.map(|(page, node)| (page, node.to_owned()));
    assert_eq!(window.comes(asked, true), nodes);
    assert_eq!(window.decodes(), [2, 1]);
}

#[test]
fn what_cannot_be_read_gives_its_room_back_and_is_not_tried_again() {
    let mut window = Window::new();
    window.shows(0, &large(0..FIT + 1));
    let asked = window.kept.next().expect("the first").asked;
    assert_eq!(window.comes(asked, false), [(0, "0".to_owned())]);
    assert_eq!(window.decodes(), (1..=FIT).collect::<Vec<_>>());
    assert_eq!(window.shows(0, &large(0..FIT + 1))[0], Drawn::Letters);
    assert!(!window.kept.has_jobs());
    let bytes = window.kept.bytes();
    window.shows(0, &large(1..FIT + 1));
    assert_eq!(window.kept.bytes(), bytes);
}

#[test]
fn what_nothing_shows_any_more_is_not_decoded_and_not_kept() {
    let mut window = Window::new();
    window.shows(0, &large(0..2));
    let asked = window.kept.next().expect("the first").asked;
    window.shows(0, &[]);
    assert!(!window.kept.has_jobs());
    assert!(window.comes(asked, true).is_empty());
    assert_eq!(window.kept.bytes(), 0);
}

#[test]
fn what_is_shown_again_before_it_is_decoded_is_not_decoded_twice() {
    // By the same page, or by another one.
    for page in [0, 1] {
        let mut window = Window::new();
        window.shows(0, &large(0..1));
        let asked = window.kept.next().expect("the first").asked;
        window.shows(0, &[]);
        window.shows(page, &large(0..1));
        assert!(!window.kept.has_jobs());
        assert_eq!(window.comes(asked, true), [(page, "0".to_owned())]);
        assert_eq!(window.kept.bytes(), bytes_of(LARGE));
        // After that it is another time.
        window.shows(page, &[]);
        window.shows(page, &large(0..1));
        assert_eq!(window.decodes(), [0]);
    }
}

/// Numbers that are the same in each run.
struct Dice(u64);

impl Dice {
    /// From 0 on, and less than `sides`.
    fn throw(&mut self, sides: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005);
        self.0 = self.0.wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % sides
    }
}

/// What holds after each step, whatever that was.
fn check(window: &Window) {
    let kept = &window.kept;
    let has_room = |one: &One| matches!(one.is, Is::Coming { .. } | Is::Here(_));
    let bytes = |all: &mut dyn Iterator<Item = (&Asked, &One)>| -> usize {
        all.map(|(asked, _)| asked.bytes()).sum()
    };
    let held = bytes(&mut kept.pictures.iter().filter(|(_, one)| has_room(one)));
    assert_eq!(kept.bytes(), held);
    assert!(held <= MAX_FACE_BYTES);
    for (asked, one) in &kept.pictures {
        assert!(!one.shown_by.is_empty(), "nobody shows {asked:?}");
        let fits = held + asked.bytes() <= MAX_FACE_BYTES;
        assert!(!matches!(one.is, Is::Waiting) || !fits, "{asked:?} waits");
        let is_looked_after = kept.jobs.contains_key(&one.number) != kept.decoding.contains(asked);
        assert!(!matches!(one.is, Is::Coming { .. }) || is_looked_after);
    }
    let shown: usize = kept.boards.values().map(|board| board.nodes.len()).sum();
    let shown_by: usize = kept.pictures.values().map(|one| one.shown_by.len()).sum();
    assert_eq!(shown, shown_by);
}

/// One of the changes a page can make to what it shows. There are more pictures
/// than have room.
fn another(seats: &[Seat], step: u64, dice: &mut Dice) -> Vec<Seat> {
    const SIDES: [u32; 6] = [48, 72, 128, 192, 192, 192];
    let mut after = seats.to_vec();
    match dice.throw(6) {
        0 => after.clear(),
        1 | 2 => {
            let count = 150 + dice.throw(350);
            let seat = |at: u64| {
                let side = SIDES[dice.throw(6) as usize];
                one(&at.to_string(), dice.throw(900), side)
            };
            after = (0..count).map(seat).collect();
        }
        // The same members on other nodes, or on those of others.
        3 => {
            for seat in &mut after {
                seat.0 = format!("{step} {}", seat.0);
            }
        }
        4 => after.truncate(dice.throw(300) as usize),
        _ => {
            let by = dice.throw(seats.len().max(1) as u64) as usize;
            after.rotate_left(by);
            for (seat, had) in after.iter_mut().zip(seats) {
                seat.0.clone_from(&had.0);
            }
        }
    }
    after
}

#[test]
fn whatever_pages_do_what_stays_on_them_stays_as_it_is() {
    for seed in 0..8 {
        let mut dice = Dice(seed);
        let mut window = Window::new();
        let mut pages: [Vec<Seat>; 3] = Default::default();
        let mut decoding = Vec::new();
        for step in 0..300 {
            let page = dice.throw(3) as usize;
            match dice.throw(4) {
                0 | 1 => {
                    let of = |seat: &Seat| (seat.1, seat.2);
                    let had = pages[page].iter();
                    let had = had.map(|seat| (of(seat), window.drawn(page, &seat.0)));
                    let had: HashMap<_, _> = had.collect();
                    pages[page] = another(&pages[page], step, &mut dice);
                    let drawn = window.shows(page, &pages[page]);
                    for (seat, drawn) in pages[page].iter().zip(drawn) {
                        let had = had.get(&of(seat));
                        assert!(had.is_none_or(|had| *had == drawn), "{seat:?}");
                    }
                }
                2 if decoding.len() < 2 => {
                    decoding.extend(window.kept.next().map(|job| job.asked));
                    assert!(decoding.len() < 2 || decoding[0] != decoding[1]);
                }
                _ if !decoding.is_empty() => {
                    let asked = decoding.swap_remove(dice.throw(decoding.len() as u64) as usize);
                    window.comes(asked, asked.picture % 9 != 0);
                }
                _ => {}
            }
            check(&window);
        }
        for asked in decoding {
            window.comes(asked, true);
        }
        window.decodes();
        check(&window);
        for (page, seats) in pages.iter().enumerate() {
            let mut drawn = seats.iter().map(|seat| window.drawn(page, &seat.0));
            assert!(drawn.all(|drawn| drawn != Drawn::Nothing));
            window.shows(page, &[]);
        }
        assert_eq!(window.kept.bytes(), 0);
    }
}
