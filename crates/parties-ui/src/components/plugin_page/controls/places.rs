//! Where a slider of a page stands (`docs/architecture/21-plugins.md`, section
//! 5.2, "Sliders"): at its beginning, at each whole number of steps from there,
//! and at its end always.

use parties_plugin_api::page::Slider;

/// How many places the slider of the client has here. It knows steps of one
/// length only, and the last of a page's can be shorter: so it is told where
/// along its length it stands, and not at which value. This many it tells from
/// each other.
pub(in super::super) const ALONG: i32 = 1 << 20;
/// A slider that stands between two places, and is moved by less of its length
/// than this, was pressed and not moved.
const STILL: i32 = ALONG / 512;
/// How far from a whole number the steps of a slider may be that is one, for
/// each of them: an `f32` says a tenth a little wrong.
const OFF: f64 = f32::EPSILON as f64;
/// Of a slider that stands anywhere: how many steps it is long for a key.
const STEPS_BY_KEY: f64 = 100.0;
/// The part of a slider that Page Up goes, as everywhere in the client.
const PAGE: f64 = 0.1;

/// See the module.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Places {
    least: f64,
    most: f64,
    /// 0 where it stands anywhere.
    step: f64,
    /// How many steps it is from the beginning to the last place, which a shorter
    /// one leads to.
    last: f64,
}

/// What a key does with a slider.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in super::super) enum Way {
    /// So many steps, back if it is less than none.
    Steps(i8),
    Pages(i8),
    Least,
    Most,
}

impl Places {
    pub fn of(slider: &Slider) -> Self {
        let (least, most) = (f64::from(slider.least), f64::from(slider.most));
        let length = most - least;
        let step = f64::from(slider.step);
        let steps = if step > 0.0 { length / step } else { 0.0 };
        let (step, last) = match whole(steps) {
            // By its length a tenth of 1 is a tenth, and no longer the `f32` of it.
            Some(last) if last > 0.0 => (length / last, last),
            _ => (step, steps.ceil()),
        };
        Self {
            least,
            most,
            step,
            last,
        }
    }

    /// Whether `value` is on the slider at all.
    pub fn holds(&self, value: f32) -> bool {
        (self.least..=self.most).contains(&f64::from(value))
    }

    /// Where `value` is along the slider.
    pub fn along(&self, value: f32) -> i32 {
        let share = (f64::from(value) - self.least) / (self.most - self.least);
        (share.clamp(0.0, 1.0) * f64::from(ALONG)).round() as i32
    }

    /// The place that is nearest to this one, for a slider that stands at `value`.
    pub fn nearest(&self, along: i32, value: f32) -> f32 {
        if self.along(value).abs_diff(along) < STILL.unsigned_abs() && !self.is_place(value) {
            return value;
        }
        let share = f64::from(along) / f64::from(ALONG);
        let there = self.least + share * (self.most - self.least);
        if self.step <= 0.0 {
            return self.within(there);
        }
        let count = ((there - self.least) / self.step).round();
        let near = self.place(count.min(self.last - 1.0).max(0.0));
        if (self.most - there).abs() < (f64::from(near) - there).abs() {
            self.most as f32
        } else {
            near
        }
    }

    /// Where `way` leads from `value`.
    pub fn from(&self, value: f32, way: Way) -> f32 {
        match way {
            Way::Least => return self.least as f32,
            Way::Most => return self.most as f32,
            Way::Steps(_) | Way::Pages(_) => {}
        }
        let length = self.most - self.least;
        let count = match way {
            Way::Steps(steps) => f64::from(steps),
            Way::Pages(pages) if self.step > 0.0 => {
                f64::from(pages) * (length * PAGE / self.step).round().max(1.0)
            }
            Way::Pages(pages) => f64::from(pages) * (STEPS_BY_KEY * PAGE),
            Way::Least | Way::Most => 0.0,
        };
        if self.step <= 0.0 {
            return self.within(f64::from(value) + count * length / STEPS_BY_KEY);
        }
        let at = self.count(value);
        // From between two places the next one in its way is a step.
        let from = whole(at).unwrap_or(if count > 0.0 { at.floor() } else { at.ceil() });
        self.place((from + count).clamp(0.0, self.last))
    }

    /// How many steps from the beginning `value` is.
    fn count(&self, value: f32) -> f64 {
        if value >= self.most as f32 {
            return self.last;
        }
        (f64::from(value) - self.least) / self.step
    }

    fn is_place(&self, value: f32) -> bool {
        self.step <= 0.0 || whole(self.count(value)).is_some()
    }

    fn place(&self, count: f64) -> f32 {
        if count >= self.last {
            return self.most as f32;
        }
        self.within(self.least + count * self.step)
    }

    fn within(&self, value: f64) -> f32 {
        value.clamp(self.least, self.most) as f32
    }
}

/// The number of steps this is, if it is a whole one.
fn whole(steps: f64) -> Option<f64> {
    let nearest = steps.round();
    ((steps - nearest).abs() <= OFF * nearest.abs().max(1_000.0)).then_some(nearest)
}

#[cfg(test)]
mod tests {
    use parties_plugin_api::limits::{MAX_SLIDER_END, MIN_SLIDER_STEP};

    use super::*;
    use crate::fixtures::plugin_pages::plain;

    fn places(least: f32, most: f32, step: f32) -> Places {
        Places::of(&Slider {
            label: plain("How much"),
            value: least,
            least,
            most,
            step,
            enabled: true,
        })
    }

    /// All the places the pointer finds.
    fn found(places: &Places) -> Vec<f32> {
        let least = places.least as f32;
        let mut found: Vec<f32> = (0..=ALONG)
            .step_by(97)
            .chain([ALONG])
            .map(|along| places.nearest(along, least))
            .collect();
        found.dedup();
        found
    }

    /// All the places the keys lead to, up and down again.
    fn walked(places: &Places) -> Vec<f32> {
        let walk = |from: f32, steps: i8| {
            let next = |value: &f32| {
                let next = places.from(*value, Way::Steps(steps));
                (next != *value).then_some(next)
            };
            std::iter::successors(Some(from), next).collect::<Vec<_>>()
        };
        let up = walk(places.least as f32, 1);
        let mut down = walk(places.most as f32, -1);
        down.reverse();
        assert_eq!(up, down);
        up
    }

    #[test]
    fn it_stands_at_each_whole_step_and_always_at_the_end() {
        for (slider, all) in [
            ((0.0, 10.0, 4.0), vec![0.0, 4.0, 8.0, 10.0]),
            ((20.0, 100.0, 20.0), vec![20.0, 40.0, 60.0, 80.0, 100.0]),
            ((-1.0, 1.0, 0.75), vec![-1.0, -0.25, 0.5, 1.0]),
            // A step that is longer than the slider leaves the two ends.
            ((30.0, 45.0, 20.0), vec![30.0, 45.0]),
            ((30.0, 45.0, 15.0), vec![30.0, 45.0]),
            (
                (0.0, 1.0, 0.1),
                vec![0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0],
            ),
        ] {
            let places = places(slider.0, slider.1, slider.2);
            assert_eq!(walked(&places), all, "{slider:?} by the keys");
            assert_eq!(found(&places), all, "{slider:?} by the pointer");
        }
    }

    #[test]
    fn a_million_steps_that_are_said_a_little_wrong_end_in_no_step_of_nothing() {
        // A tenth is no number an f32 has: a million of them miss the end by a
        // part of a step that is none.
        let slider = places(0.0, 100_000.0, 0.1);
        assert_eq!(slider.last, 1_000_000.0);
        assert_eq!(slider.from(100_000.0, Way::Steps(-1)), 99_999.9);
        assert_eq!(slider.from(99_999.9, Way::Steps(1)), 100_000.0);
        let longest = places(-MAX_SLIDER_END, MAX_SLIDER_END, 1_000.0);
        assert_eq!(longest.from(-MAX_SLIDER_END, Way::Steps(1)), -999_999_000.0);
        let shortest = places(0.0, MIN_SLIDER_STEP, 0.0);
        assert_eq!(shortest.nearest(ALONG, 0.0), MIN_SLIDER_STEP);
    }

    #[test]
    fn without_a_step_it_stands_anywhere() {
        let slider = places(0.0, 1.0, 0.0);
        let quarter = slider.nearest(ALONG / 4, 0.0);
        assert_eq!(quarter, 0.25);
        assert_eq!(slider.from(0.25, Way::Steps(1)), 0.26);
        assert_eq!(slider.from(0.25, Way::Pages(-1)), 0.15);
        assert_eq!(slider.from(0.25, Way::Pages(-3)), 0.0);
        assert!(found(&slider).len() > 10_000);
    }

    #[test]
    fn a_value_between_two_places_stays_until_it_is_moved() {
        let slider = places(0.0, 100.0, 10.0);
        let along = slider.along(33.0);
        assert_eq!(slider.nearest(along, 33.0), 33.0);
        assert_eq!(slider.nearest(along + 1, 33.0), 33.0);
        assert_eq!(slider.nearest(along + ALONG / 40, 33.0), 40.0);
        assert_eq!(slider.from(33.0, Way::Steps(1)), 40.0);
        assert_eq!(slider.from(33.0, Way::Steps(-1)), 30.0);
        // Also right before the end, and past the last whole step.
        let slider = places(0.0, 10.0, 4.0);
        assert_eq!(slider.from(9.0, Way::Steps(1)), 10.0);
        assert_eq!(slider.from(9.0, Way::Steps(-1)), 8.0);
        assert_eq!(slider.from(10.0, Way::Steps(-1)), 8.0);
    }

    #[test]
    fn a_page_is_a_tenth_in_whole_steps_and_at_least_one() {
        let slider = places(0.0, 1_000.0, 20.0);
        assert_eq!(slider.from(400.0, Way::Pages(1)), 500.0);
        assert_eq!(slider.from(400.0, Way::Pages(-1)), 300.0);
        let few = places(0.0, 10.0, 4.0);
        assert_eq!(few.from(4.0, Way::Pages(1)), 8.0);
        assert_eq!(few.from(8.0, Way::Pages(1)), 10.0);
        assert_eq!(few.from(4.0, Way::Most), 10.0);
        assert_eq!(few.from(4.0, Way::Least), 0.0);
    }
}
