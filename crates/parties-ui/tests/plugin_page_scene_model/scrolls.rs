//! What scrolls in a scene is as the same anywhere else: with every padding, along both
//! axes, whatever lies in it, however far it was scrolled and with other sides than it
//! had, and so is its bar. And with other sides it is as if it had had them from the
//! beginning.

use lurq::{
    app::events::ScrollPhase,
    layout::quad::{Quad, QuadContent},
};
use parties_plugin_api::page::{Align, Axis, Element, Justify};
use parties_ui::fixtures::plugin_pages::Thing;

use crate::common::{
    dice::Dice,
    page::{Begins, PageHarness},
};

const SEEDS: u64 = 150;
const WINDOW: (f32, f32) = (400.0, 300.0);
const INK: [u8; 3] = [9, 8, 7];

struct Scrolled {
    axis: Axis,
    sides: (f32, f32),
    /// At the top, the right, the bottom and the left.
    padding: [f32; 4],
    gap: f32,
    align: Align,
    justify: Justify,
    within: Vec<(f32, f32)>,
}

fn side(dice: &mut Dice) -> f32 {
    20.0 * (3 + dice.next(8)) as f32
}

impl Scrolled {
    fn thrown(dice: &mut Dice) -> Self {
        let count = 1 + dice.next(4);
        Self {
            axis: dice.one_of(&[Axis::Horizontal, Axis::Vertical]),
            sides: (side(dice), side(dice)),
            padding: [(); 4].map(|()| dice.one_of(&[0.0, 0.0, 3.0, 20.0, 35.0])),
            gap: dice.one_of(&[0.0, 7.0]),
            align: dice.one_of(&[Align::Start, Align::Center, Align::End, Align::Stretch]),
            justify: dice.one_of(&[Justify::Start, Justify::End, Justify::Between]),
            within: (0..count)
                .map(|_| {
                    let long = 10.0 * (1 + dice.next(40)) as f32;
                    (long, 10.0 * (1 + dice.next(6)) as f32)
                })
                .collect(),
        }
    }

    fn thing(&self) -> Thing {
        let within = self.within.iter().enumerate().map(|(at, (long, thick))| {
            let (wide, high) = match self.axis {
                Axis::Horizontal => (*long, *thick),
                Axis::Vertical => (*thick, *long),
            };
            let one = Thing::row(format!("one {at}")).sized(wide, high);
            one.painted(INK)
        });
        let scroll = Thing::scroll("scroll").sized(self.sides.0, self.sides.1);
        let scroll = scroll.changed(|element| {
            if let Element::Scroll(scroll) = element {
                scroll.axis = self.axis;
            }
        });
        let scroll = scroll.holding(within).styled(|style| {
            [
                style.padding.top,
                style.padding.right,
                style.padding.bottom,
                style.padding.left,
            ] = self.padding;
            (style.gap, style.align, style.justify) = (self.gap, self.align, self.justify);
        });
        scroll.painted([1, 2, 3])
    }

    /// All there is in a place as large as the window, in its middle.
    fn in_a_scene(&self) -> Thing {
        let (x, y) = (WINDOW.0 / 2.0, WINDOW.1 / 2.0);
        let scene = Thing::scene("scene", WINDOW.0, WINDOW.1);
        scene.holding([self.thing().at(x, y)]).filling().reaching()
    }

    fn outside(&self) -> Thing {
        let root = Thing::stack("root").holding([self.thing()]);
        let root = root.styled(|style| {
            (style.align, style.justify) = (Align::Center, Justify::Center);
        });
        root.filling().reaching()
    }
}

fn shows(page: Thing) -> PageHarness {
    let begins = Begins {
        size: (WINDOW.0 as u32, WINDOW.1 as u32),
        ..Begins::default()
    };
    PageHarness::with(page, begins)
}

/// The colour of something that is painted, and its sides as far as nothing cuts them.
type Painted = ([u8; 4], [f32; 4]);

/// What is seen of each thing that is painted.
fn seen(harness: &mut PageHarness) -> Vec<Painted> {
    let sides = |quad: Quad| {
        let QuadContent::Rect { color, .. } = quad.content else {
            return None;
        };
        let (to, clip) = (quad.transform, quad.clip);
        let (left, top) = (quad.x, quad.y);
        let (right, bottom) = (left + quad.width * to.a, top + quad.height * to.d);
        let all = [
            left.max(clip.x),
            top.max(clip.y),
            right.min(clip.x + clip.width),
            bottom.min(clip.y + clip.height),
        ];
        let is_seen = color.a() > 0 && all[2] > all[0] && all[3] > all[1];
        let color = [color.r(), color.g(), color.b(), color.a()];
        is_seen.then_some((color, all))
    };
    let mut all: Vec<_> = harness.quads().into_iter().filter_map(sides).collect();
    all.sort_by(|one, other| one.partial_cmp(other).expect("numbers"));
    all
}

/// The person turns the wheel over the middle.
fn turns(harness: &mut PageHarness, by: (f32, f32)) {
    let (x, y) = (WINDOW.0 / 2.0, WINDOW.1 / 2.0);
    harness.tree.mouse_move(x, y);
    harness.tree.scroll(x, y, by.0, by.1, ScrollPhase::Scroll);
    harness.pass();
}

/// The same that had nothing before, scrolled as far as `scene` is.
fn fresh(scrolled: &Scrolled, scene: &mut PageHarness) -> PageHarness {
    let mut fresh = shows(scrolled.in_a_scene());
    let (had, has) = (scene.bounds("one 0"), fresh.bounds("one 0"));
    turns(&mut fresh, (had[0] - has[0], had[1] - has[1]));
    fresh
}

/// Whether there is a bar.
fn is_alike(told: &str, scene: &mut PageHarness, other: &mut PageHarness) -> bool {
    let (one, other) = (seen(scene), seen(other));
    let is_near = |(one, other): (&Painted, &Painted)| {
        let sides = one.1.iter().zip(other.1);
        one.0 == other.0
            && sides
                .into_iter()
                .all(|(one, other)| (one - other).abs() < 0.1)
    };
    let is_same = one.len() == other.len() && one.iter().zip(&other).all(is_near);
    assert!(is_same, "{told}:\n{one:?} in a scene, and\n{other:?}");
    let paints = |(color, _): &&Painted| color[..3] == INK || color[..3] == [1, 2, 3];
    one.iter().any(|one| !paints(&one))
}

#[test]
fn what_scrolls_in_a_scene_is_as_it_is_anywhere_else() {
    let mut bars = 0;
    for seed in 1..=SEEDS {
        let mut dice = Dice::new(seed);
        let mut scrolled = Scrolled::thrown(&mut dice);
        let mut scene = shows(scrolled.in_a_scene());
        let mut outside = shows(scrolled.outside());
        let told = format!("seed {seed}, {:?} {:?}", scrolled.axis, scrolled.padding);
        bars += u32::from(is_alike(&told, &mut scene, &mut outside));
        for turn in 0..3 {
            let by = -20.0 * (1 + dice.next(8)) as f32;
            let by = match scrolled.axis {
                Axis::Horizontal => (by, 0.0),
                Axis::Vertical => (0.0, by),
            };
            for harness in [&mut scene, &mut outside] {
                turns(harness, by);
            }
            is_alike(&format!("{told}, turned {turn}"), &mut scene, &mut outside);
            // One of them alone, or both.
            let (wide, high) = (side(&mut dice), side(&mut dice));
            scrolled.sides = match dice.next(3) {
                0 => (wide, scrolled.sides.1),
                1 => (scrolled.sides.0, high),
                _ => (wide, high),
            };
            scene.show(scrolled.in_a_scene());
            outside.show(scrolled.outside());
            let told = format!("{told}, {turn}: {:?} now", scrolled.sides);
            is_alike(&format!("{told}, outside"), &mut scene, &mut outside);
            let mut fresh = fresh(&scrolled, &mut scene);
            is_alike(&format!("{told}, fresh"), &mut scene, &mut fresh);
        }
    }
    assert!(bars > 50, "{bars} had a bar");
}
