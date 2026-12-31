use finstack_quant_core::math::scaled::ScaledFloat;

/// Running Neumaier sum in exponent-separated units. A path can contain
/// oversized fixing products or multiple near-maximum capped returns.
#[derive(Debug, Clone, Copy)]
pub(super) struct ScaledAccumulator {
    total: ScaledFloat,
    compensation: ScaledFloat,
}

impl Default for ScaledAccumulator {
    fn default() -> Self {
        Self {
            total: ScaledFloat::new(0.),
            compensation: ScaledFloat::new(0.),
        }
    }
}

impl ScaledAccumulator {
    pub(super) fn add(&mut self, term: ScaledFloat) {
        if term.is_zero() {
            return;
        }
        let next = self.total.add_scaled(term);
        let larger_total = self
            .total
            .abs()
            .add_scaled(term.abs().neg_scaled())
            .significand()
            >= 0.0;
        let (hi, lo) = if larger_total {
            (self.total, term)
        } else {
            (term, self.total)
        };
        let residual = hi.add_scaled(next.neg_scaled()).add_scaled(lo);
        self.compensation = self.compensation.add_scaled(residual);
        self.total = next;
    }

    pub(super) fn sum(self) -> ScaledFloat {
        self.total.add_scaled(self.compensation)
    }
}
