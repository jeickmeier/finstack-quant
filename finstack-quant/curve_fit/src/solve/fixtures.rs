//! What the tests of the solves share.

/// A fixed sequence, the same on every target: integer steps and one exact
/// division.
pub(super) struct Sequence(pub(super) u64);

impl Sequence {
    /// The next number in `[-1, 1)`.
    pub(super) fn next(&mut self) -> f64 {
        2.0 * self.unit() - 1.0
    }

    /// The next number in `[0, 1)`.
    pub(super) fn unit(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1_u64 << 53) as f64
    }
}
