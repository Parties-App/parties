//! Presses on what is drawn in the scenes of the model, and where nothing is.

use super::{
    HAND, HANDS, Play, THINGS,
    model::{Is, Said, Seat},
    seat,
};
use crate::common::page::pressed;

impl Play {
    /// What is seen in the middle of a button is that button, for a press as well.
    pub fn presses(&mut self) {
        let is_pressed = |said: &Said| matches!(said.is, Is::Button | Is::Sign);
        let buttons = self.model.said.iter().filter(|(_, said)| is_pressed(said));
        let buttons: Vec<_> = buttons.map(|(key, _)| *key).collect();
        if buttons.is_empty() {
            return;
        }
        let key = self.dice.one_of(&buttons);
        let drawn = self.harness.drawn_in(THINGS[key]);
        let point = (drawn.x, drawn.y);
        let is_outside = point.0 < 1.0
            || point.1 < 1.0
            || point.0 > self.window.0 as f32 - 1.0
            || point.1 > self.window.1 as f32 - 1.0;
        if is_outside || drawn.height < 6.0 || self.model.said[&key].at.opacity < 1.0 {
            return;
        }
        let others = (0..THINGS.len()).filter(|other| *other != key);
        let others: Vec<_> = others
            .flat_map(|other| self.harness.all_in(THINGS[other]))
            .collect();
        let own = self.model.said[&key].hand;
        let hands = HANDS
            .iter()
            .filter(|hand| Some(**hand) != own)
            .filter_map(|hand| {
                let at = self.on_screen(*hand, HAND.0)?;
                Some((at.x, at.y, HAND.0.hypot(HAND.1) * at.scale))
            });
        let others = others
            .iter()
            .map(|one| (one.x, one.y, one.width.hypot(one.height)));
        let is_covered = others
            .chain(hands)
            .any(|(x, y, across)| (x - point.0).hypot(y - point.1) < across / 2.0 + 1.0);
        if is_covered {
            return;
        }
        self.harness.acted();
        self.harness.press_at(point);
        let wanted = [pressed(&format!("thing {key}"))];
        assert_eq!(self.harness.acted(), wanted, "{}", self.told);
        self.harness.tree.mouse_move(-50.0, -50.0);
        self.harness.pass();
        self.has_hint = false;
        self.looked.presses += 1;
    }

    /// What is too small to be seen takes no press: not where it is laid out either, in
    /// the middle of its scene.
    pub fn presses_what_is_unseen(&mut self) {
        let Seat { scale, .. } = seat(self.window, self.model.around);
        let is_unseen = |(key, said): &(&usize, &Said)| {
            let at = self.model.at(**key);
            matches!(said.is, Is::Button | Is::Sign)
                && at.is_some_and(|at| at.scale * scale < 0.001_9)
        };
        let unseen: Vec<_> = self.model.said.iter().filter(is_unseen).collect();
        let keys: Vec<_> = unseen.iter().map(|(key, _)| **key).collect();
        if keys.is_empty() || self.model.is_hidden {
            return;
        }
        let scene = self.model.around.scene;
        let middle = (scene.0 / 2.0, scene.1 / 2.0);
        self.harness.acted();
        self.harness.press_at(middle);
        let acted = self.harness.acted();
        for key in keys {
            let is_heard = acted.contains(&pressed(&format!("thing {key}")));
            assert!(!is_heard, "{}: {key} is not seen", self.told);
            self.looked.unseen += 1;
        }
        self.harness.tree.mouse_move(-50.0, -50.0);
        self.harness.pass();
        self.has_hint = false;
    }
}
