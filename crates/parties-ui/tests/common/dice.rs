//! Dice for tests that do things at random: the same seed throws the same.

pub struct Dice(u64);

impl Dice {
    pub const fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15))
    }

    pub fn next(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 >> 33).expect("31 bits") % below
    }

    pub fn part(&mut self) -> f32 {
        0.05 + self.next(90) as f32 / 100.0
    }

    pub fn one_of<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.next(of.len())]
    }
}
