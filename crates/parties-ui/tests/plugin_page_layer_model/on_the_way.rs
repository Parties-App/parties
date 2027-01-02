//! What the toolkit keeps for things on their way: it has a texture for every size a
//! layer had, for 120 pictures more.

use lurq::app::events::ScrollPhase;
use parties_plugin_api::page::{
    Color, Curve, Entrance, Length, Motion, Placement, Shadow, TextRole, ThemeColor,
};
use parties_ui::fixtures::plugin_pages::Thing;
use winit::window::Window;

use crate::{
    MIB, MOST,
    common::{
        card::Screen,
        dice::Dice,
        page::{Begins, PageHarness},
    },
};

/// What a pale thing does between two pages.
#[derive(Clone, Copy, Debug)]
enum Does {
    Grows,
    Shrinks,
    Turns,
    /// It comes into the window from beside it.
    Comes,
}

/// So many pale things as wide as `side` in a scene of 1,000 by 700, before and after.
fn on_the_way(does: Does, count: usize, side: f32, is_there: bool) -> Thing {
    let things = (0..count).map(|at| {
        let thing = Thing::stack(format!("thing {at}")).sized(side, side * 0.7);
        let words = Thing::line(format!("says {at}"), TextRole::Label, "Somebody");
        let thing = thing.filled(ThemeColor::Raised).holding([words]);
        let (x, y) = (500.0 + at as f32 * 3.0, 350.0);
        let part = if is_there { 1.0 } else { 0.0 };
        let place = match does {
            Does::Grows => (x, 0.0, part),
            Does::Shrinks => (x, 0.0, 1.0 - part),
            Does::Turns => (x, part * 90.0, 1.0),
            Does::Comes => (x - (1.0 - part) * 1_000.0, 0.0, 1.0),
        };
        let place = Placement {
            x: place.0,
            y,
            degrees: place.1,
            scale: place.2,
            above: 0,
        };
        thing.styled(|style| {
            style.opacity = 0.5;
            style.place = Some(place);
            style.entrance = Some(Entrance {
                place: Some(place),
                opacity: 0.0,
            });
            style.motion = Some(Motion {
                ms: 1_500,
                delay_ms: 0,
                curve: Curve::Linear,
            });
        })
    });
    let scene = Thing::scene("scene", 1_000.0, 700.0).filling().reaching();
    scene.holding(things.collect::<Vec<_>>())
}

/// What is on its way may be of another size in every picture, and the toolkit keeps
/// a texture for each of them for a while.
pub fn what_is_on_its_way_leaves_nothing_behind(window: &Window) {
    for (does, count, side) in [
        (Does::Grows, 32, 200.0),
        (Does::Grows, 8, 700.0),
        (Does::Shrinks, 20, 400.0),
        (Does::Turns, 20, 300.0),
        (Does::Comes, 20, 300.0),
        (Does::Comes, 3, 900.0),
    ] {
        let begins = Begins {
            size: (3_840, 2_160),
            moving: true,
            ..Begins::default()
        };
        let mut harness = PageHarness::with(on_the_way(does, count, side, false), begins);
        harness.advance(20);
        let mut screen = Screen::of(harness, window);
        screen.draws();
        screen.harness.show(on_the_way(does, count, side, true));
        let mut most = 0;
        for _ in 0..100 {
            most = most.max(screen.draws().kept);
            screen.harness.advance(16);
        }
        let told = format!("{does:?} {count} of {side}: {} MiB", most / MIB);
        assert!(most <= MOST, "{told}");
        // At its place it is faded as a whole again.
        let layers = screen.draws().layers.len();
        assert_eq!(layers, count, "{told}");
    }
}

/// What cuts the scene of a page, from without.
#[derive(Clone, Copy, Debug)]
enum Cut {
    Nothing,
    Scroll,
    /// Higher than the window, which cuts it.
    HighScroll,
    Round,
    RoundInScroll,
    ScrollInRound,
}

/// What goes on while things are on their way.
#[derive(Clone, Copy, Debug)]
enum Meanwhile {
    Nothing,
    /// The person scrolls, by so much with every picture.
    Scrolls(f32),
    /// The window goes from one size to another.
    Resizes([(u32, u32); 2]),
}

/// Things that go from one place of a scene of 3,840 by 4,000 to another.
#[derive(Clone, Copy, Debug)]
struct Crowd {
    count: usize,
    side: f32,
    from: (f32, f32),
    to: (f32, f32),
    shadow: Option<Shadow>,
    cut: Cut,
    meanwhile: Meanwhile,
}

const WHOLE: (u32, u32) = (3_840, 2_160);
/// How much of the height of the window is seen of what is cut.
const SEEN: f32 = 0.625;

impl Crowd {
    fn page(&self, is_there: bool) -> Thing {
        let (x, y) = if is_there { self.to } else { self.from };
        let things = (0..self.count).map(|at| {
            let thing = Thing::stack(format!("thing {at}")).sized(self.side, self.side);
            let words = Thing::line(format!("says {at}"), TextRole::Label, "Somebody");
            let thing = thing.filled(ThemeColor::Raised).holding([words]);
            thing
                .at(x + at as f32, y)
                .goes(EVENLY)
                .styled(|style| (style.opacity, style.shadow) = (0.5, self.shadow))
        });
        let scene = Thing::scene("scene", 3_840.0, 4_000.0).holding(things.collect::<Vec<_>>());
        let scene = scene.styled(|style| style.width = Length::Share(1.0));
        let low = |thing: Thing| {
            thing.styled(|style| {
                (style.width, style.height) = (Length::Share(1.0), Length::Share(SEEN));
            })
        };
        let round = |key: &str| Thing::stack(key).styled(|style| style.radius = 30.0);
        let scroll = Thing::scroll("scroll");
        let all = match self.cut {
            Cut::Nothing => scene,
            Cut::Scroll => low(scroll).holding([scene]),
            Cut::HighScroll => {
                let high = scroll.styled(|style| style.width = Length::Share(1.0));
                let high = high.styled(|style| style.height = Length::Pixels(3_000.0));
                high.holding([scene])
            }
            Cut::Round => low(round("round")).holding([scene]),
            Cut::RoundInScroll => low(scroll).holding([round("round")
                .styled(|style| style.width = Length::Share(1.0))
                .holding([scene])]),
            Cut::ScrollInRound => {
                low(round("round")).holding([scroll.filling().reaching().holding([scene])])
            }
        };
        let rest = Thing::stack("rest").styled(|style| style.height = Length::Share(1.0 - SEEN));
        Thing::column("root")
            .filling()
            .reaching()
            .holding([all, rest])
    }

    /// How much the toolkit keeps at most, and how many are faded as a whole in the end.
    fn goes(&self, window: &Window) -> (usize, usize) {
        let begins = Begins {
            size: match self.meanwhile {
                Meanwhile::Resizes([from, _]) => from,
                _ => WHOLE,
            },
            moving: true,
            ..Begins::default()
        };
        let harness = PageHarness::with(self.page(false), begins);
        let mut screen = Screen::of(harness, window);
        let mut most = screen.draws().kept;
        screen.harness.show(self.page(true));
        for picture in 1..=100 {
            most = most.max(screen.draws().kept);
            self.does(&mut screen.harness, picture as f32 / 100.0);
            screen.harness.advance(16);
        }
        // What waited for a window that keeps its size has it then.
        for _ in 0..5 {
            screen.harness.advance(100);
            most = most.max(screen.draws().kept);
        }
        (most, screen.draws().layers.len())
    }

    fn does(&self, harness: &mut PageHarness, part: f32) {
        match self.meanwhile {
            Meanwhile::Nothing => {}
            Meanwhile::Scrolls(by) => {
                harness.tree.mouse_move(600.0, 600.0);
                let phase = ScrollPhase::Scroll;
                harness.tree.scroll(600.0, 600.0, 0.0, by, phase);
            }
            Meanwhile::Resizes([from, to]) => {
                let between = |from: u32, to: u32| {
                    (from as f32 + (to as f32 - from as f32) * part).round() as u32
                };
                let (width, height) = (between(from.0, to.0), between(from.1, to.1));
                harness.tree.resize(width, height);
            }
        }
    }
}

const EVENLY: Motion = Motion {
    ms: 1_500,
    delay_ms: 0,
    curve: Curve::Linear,
};

/// What goes along under the edge of something that cuts its scene has another size in
/// every picture, though it does not grow.
pub fn what_comes_into_view_leaves_nothing_behind(window: &Window) {
    let cuts = [
        Cut::Scroll,
        Cut::Round,
        Cut::RoundInScroll,
        Cut::ScrollInRound,
    ];
    let meanwhile = [
        Meanwhile::Nothing,
        Meanwhile::Scrolls(-9.3),
        Meanwhile::Resizes([WHOLE, (1_500, 900)]),
        Meanwhile::Resizes([(1_500, 900), WHOLE]),
    ];
    let mut wrong = Vec::new();
    let mut looks = |crowd: Crowd, wants: Option<usize>| {
        let (kept, layers) = crowd.goes(window);
        if kept > MOST || wants.is_some_and(|wants| wants != layers) {
            wrong.push(format!("{} MiB, {layers}: {crowd:?}", kept / MIB));
        }
    };
    for (from, count) in [(2_000.0, 50), (2_300.0, 50), (2_500.0, 40)] {
        let crowd = Crowd {
            count,
            side: 1_000.0,
            from: (1_900.0, from),
            to: (1_900.0, 800.0),
            shadow: None,
            cut: Cut::Nothing,
            meanwhile: Meanwhile::Nothing,
        };
        looks(crowd, Some(count));
    }
    for (count, side) in [(50, 1_000.0), (64, 600.0), (20, 1_500.0)] {
        for (cut, meanwhile) in cuts
            .into_iter()
            .flat_map(|cut| meanwhile.map(|one| (cut, one)))
        {
            let crowd = Crowd {
                count,
                side,
                from: (1_900.0, 1_500.0),
                to: (1_900.0, 800.0),
                shadow: None,
                cut,
                meanwhile,
            };
            // The largest is higher than what is seen of its scene.
            let wants = match meanwhile {
                Meanwhile::Nothing => Some(if side > 1_350.0 { 0 } else { count }),
                _ => None,
            };
            looks(crowd, wants);
        }
    }
    // Nothing goes anywhere, but the person scrolls it into view: out from under the edge of
    // the scroll, or of the window.
    let still = |count, side, y, cut| Crowd {
        count,
        side,
        from: (1_900.0, y),
        to: (1_900.0, y),
        shadow: None,
        cut,
        meanwhile: Meanwhile::Scrolls(-9.3),
    };
    for (count, side) in [(50, 1_000.0), (64, 600.0)] {
        looks(still(count, side, 1_750.0, Cut::Scroll), Some(count));
        looks(still(count, side, 1_750.0, Cut::ScrollInRound), Some(count));
        looks(still(count, side, 2_400.0, Cut::HighScroll), Some(count));
    }
    // What is cut has no picture for as long as it is, or that stayed when it goes on.
    looks(still(50, 1_000.0, 1_200.0, Cut::Round), Some(0));
    // What stays in view all its way is in a window that grows.
    for (to, cut) in [
        (1_000.0, Cut::Nothing),
        (700.0, Cut::Nothing),
        (700.0, Cut::Round),
    ] {
        looks(
            Crowd {
                count: 16,
                side: 1_000.0,
                from: (1_000.0, 700.0),
                to: (to, 700.0),
                shadow: None,
                cut,
                meanwhile: Meanwhile::Resizes([(1_500, 900), WHOLE]),
            },
            Some(16),
        );
    }
    // Along the upper edge of the scene, which cuts the smooth edge of them: a pixel further
    // down they need the next larger texture.
    let along_an_edge = Crowd {
        count: 56,
        side: 1_021.0,
        from: (1_900.0, 510.5),
        to: (1_900.0, 1_000.0),
        shadow: None,
        cut: Cut::Nothing,
        meanwhile: Meanwhile::Nothing,
    };
    looks(along_an_edge, Some(56));
    // As large as a texture with the smooth edge around it: where it is between two pixels
    // it needs the next larger one, and all of them are there at the same time.
    for under in [3.0, 3.5, 4.0, 4.5, 5.0] {
        let goes = Crowd {
            count: 56,
            side: 1_024.0 - under,
            from: (1_900.0, 700.0),
            to: (1_700.0, 1_320.0),
            shadow: None,
            cut: Cut::Nothing,
            meanwhile: Meanwhile::Nothing,
        };
        let scrolled = Crowd {
            from: (1_900.0, 900.0),
            to: (1_900.0, 900.0),
            cut: Cut::Scroll,
            meanwhile: Meanwhile::Scrolls(-3.7),
            ..goes
        };
        // Its large shadow is 76 wide at each side.
        let with_shadow = Crowd {
            side: goes.side - 152.0,
            shadow: Some(Shadow::Large),
            ..goes
        };
        looks(goes, None);
        looks(scrolled, None);
        looks(with_shadow, None);
    }
    for seed in 1..=60 {
        let mut dice = Dice::new(seed);
        let side = 64.0 * (2 + dice.next(16)) as f32 - dice.next(24) as f32 / 2.0;
        let place = |dice: &mut Dice| {
            (
                900.0 + dice.next(2_000) as f32,
                600.0 + dice.next(1_500) as f32,
            )
        };
        let crowd = Crowd {
            count: 1 + dice.next(64),
            side,
            from: place(&mut dice),
            to: place(&mut dice),
            shadow: None,
            cut: dice.one_of(&[
                Cut::Nothing,
                Cut::Nothing,
                Cut::Scroll,
                Cut::Round,
                Cut::ScrollInRound,
            ]),
            meanwhile: dice.one_of(&[
                Meanwhile::Nothing,
                Meanwhile::Nothing,
                Meanwhile::Scrolls(-3.7),
            ]),
        };
        looks(crowd, None);
    }
    assert!(
        wrong.is_empty(),
        "{} are wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// Nothing in the scene is another or lies elsewhere, but what the scene lies in is lower,
/// round, or has a line around it.
pub fn what_cuts_a_scene_can_change(window: &Window) {
    let page = |(high, radius, has_line): (f32, f32, bool)| {
        let thing = Thing::stack("thing").sized(300.0, 300.0);
        let thing = thing.filled(ThemeColor::Raised).at(400.0, 300.0);
        let words = Thing::line("says", TextRole::Label, "Somebody");
        let thing = thing.holding([words]).styled(|style| style.opacity = 0.5);
        let scene = Thing::scene("scene", 800.0, 600.0).sized(800.0, 600.0);
        let holder = Thing::stack("holder").sized(800.0, high);
        let holder = holder.styled(|style| {
            style.radius = radius;
            style.border = has_line.then_some(Color::Theme(ThemeColor::Line));
        });
        let root = Thing::column("root").filling().reaching();
        root.holding([holder.holding([scene.holding([thing])])])
    };
    let begins = Begins {
        size: (800, 700),
        ..Begins::default()
    };
    let (low, high) = ((300.0, 9.0, false), (600.0, 9.0, false));
    let mut screen = Screen::of(PageHarness::with(page(high), begins), window);
    assert_eq!(screen.draws().layers.len(), 1);
    for (holder, wanted) in [
        (low, 0),
        (high, 1),
        (low, 0),
        // What is not round cuts nothing.
        ((300.0, 0.0, false), 1),
        (low, 0),
        // The thing ends where the holder does, with its smooth edge: so the line of that
        // cuts it.
        ((452.0, 9.0, false), 1),
        ((452.0, 9.0, true), 0),
        ((452.0, 9.0, false), 1),
    ] {
        screen.harness.show(page(holder));
        let layers = screen.draws().layers.len();
        assert_eq!(layers, wanted, "{holder:?}");
        assert_eq!(screen.harness.board.layer_bytes().len(), wanted);
    }
    // A window that gets another size once has all of it at once; one that does so again is
    // waited for.
    screen.harness.advance(1_000);
    for (size, later, wanted) in [
        ((1_600, 1_400), 0, 1),
        ((1_500, 1_300), 50, 0),
        ((1_500, 1_300), 100, 0),
        ((1_500, 1_300), 150, 1),
    ] {
        screen.harness.advance(later);
        screen.harness.tree.resize(size.0, size.1);
        screen.harness.pass();
        let layers = screen.draws().layers.len();
        assert_eq!(layers, wanted, "{size:?} after {later}");
    }
}
