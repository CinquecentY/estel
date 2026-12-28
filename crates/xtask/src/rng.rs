//! A small seeded random number generator (SplitMix64). It reads no clock
//! and nothing of the system, so a seed always gives the same numbers.

pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed)
    }

    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number in `0..n`. `n` must not be 0.
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    /// A number in `low..=high`.
    pub fn between(&mut self, low: usize, high: usize) -> usize {
        low + self.below(high - low + 1)
    }

    /// True `in_every` times out of `of`.
    pub fn chance(&mut self, in_every: usize, of: usize) -> bool {
        self.below(of) < in_every
    }
}

#[cfg(test)]
mod tests {
    use super::Rng;

    #[test]
    fn a_seed_always_gives_the_same_numbers() {
        let first: Vec<u64> = {
            let mut rng = Rng::new(7);
            (0..5).map(|_| rng.next()).collect()
        };
        let mut rng = Rng::new(7);
        assert_eq!(first, (0..5).map(|_| rng.next()).collect::<Vec<_>>());
        // The first number of SplitMix64 from seed 0.
        assert_eq!(Rng::new(0).next(), 0xE220_A839_7B1D_CDAF);
    }
}
