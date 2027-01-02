//! What the tests of this module leave to chance.

/// Numbers that are the same in each run.
pub struct Dice(pub u64);

impl Dice {
    /// From 0 on, and less than `sides`.
    pub fn throw(&mut self, sides: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005);
        self.0 = self.0.wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % sides
    }

    /// Whether it happens that does so many times of a hundred.
    pub fn hits(&mut self, percent: u64) -> bool {
        self.throw(100) < percent
    }

    pub fn one_of<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.throw(of.len() as u64) as usize]
    }
}
