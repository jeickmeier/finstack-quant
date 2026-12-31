//! Absolute operational error carried through CDS option repricing stencils.
//! A sign flag accompanies the original value without changing its magnitude.
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::metrics::{MetricContext, MetricId};

#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Estimate {
    pub value: f64,
    pub allowance: f64,
}

impl Estimate {
    pub(super) fn new(value: f64, allowance: f64) -> Result<Self> {
        if !value.is_finite() || !allowance.is_finite() || allowance < 0.0 {
            return Err(Error::Validation(
                "Non-finite CDS option estimate or allowance".into(),
            ));
        }
        Ok(Self { value, allowance })
    }

    pub(super) fn scale(self, factor: f64) -> Result<Self> {
        let value = self.value * factor;
        Self::new(
            value,
            self.allowance * factor.abs() + f64::EPSILON * value.abs(),
        )
    }

    pub(super) fn difference(self, low: Self, width: f64) -> Result<Self> {
        if width <= 0.0 || !width.is_finite() {
            return Err(Error::Validation(
                "CDS option stencil requires a positive finite span".into(),
            ));
        }
        let rounding = 4.0 * f64::EPSILON * (self.value.abs() + low.value.abs());
        Self::new(
            (self.value - low.value) / width,
            (self.allowance + low.allowance + rounding) / width,
        )
    }

    /// Bound the numerator change and displacement of the reference span.
    pub(super) fn hedge(self, span: Self) -> Result<Self> {
        let resolved = span.value.abs() - span.allowance;
        if resolved <= 0.0 {
            return Err(Error::Validation(
                "CDS option hedge span is numerically unresolved".into(),
            ));
        }
        let ratio = self.value / span.value;
        Self::new(
            ratio,
            (self.allowance + ratio.abs() * span.allowance) / resolved + f64::EPSILON * ratio.abs(),
        )
    }

    pub(super) fn publish(self, context: &mut MetricContext, id: &MetricId) -> f64 {
        let prefix = MetricId::custom("cds_option_allowance");
        let unresolved = self.allowance > 0.0 && self.value.abs() <= self.allowance;
        for (kind, amount) in [
            ("absolute", self.allowance),
            ("unresolved", if unresolved { 1.0 } else { 0.0 }),
        ] {
            context
                .computed
                .insert(MetricId::composite(&prefix, &[kind, id.as_str()]), amount);
        }
        self.value
    }

    /// Shared rate and spread engines reprice each bucket up then down.
    pub(super) fn buckets(
        context: &mut MetricContext,
        base: &MetricId,
        labels: &[String],
        endpoints: &[Self],
        bp: f64,
        total: f64,
    ) -> Result<Self> {
        if labels.len() * 2 != endpoints.len() {
            return Err(Error::Internal(
                "Missing CDS option bucket repricing".into(),
            ));
        }
        let mut allowance = 0.0;
        for (label, pair) in labels.iter().zip(endpoints.as_chunks::<2>().0) {
            let key = MetricId::composite(base, &[label]);
            let estimate = pair[0].difference(pair[1], 2.0 * bp)?;
            if context.computed.get(&key) != Some(&estimate.value) {
                return Err(Error::Internal(format!(
                    "Unmatched CDS option bucket {key}"
                )));
            }
            estimate.publish(context, &key);
            allowance += estimate.allowance + 4.0 * f64::EPSILON * estimate.value.abs();
        }
        Self::new(total, allowance)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hedge_requires_separation_of_the_reference_interval_from_zero() -> Result<()> {
        let numerator = Estimate::new(15.0, 1.0)?;
        // Any reference interval touching zero makes the ratio unavailable.
        for width in [-0.5, 0.0, 0.25, 0.5] {
            let denominator = Estimate::new(width, 0.5)?;
            let err = numerator.hedge(denominator).expect_err("unresolved hedge");
            assert!(err.to_string().contains("hedge span"));
        }
        let risk = numerator.hedge(Estimate::new(5.0, 0.5)?)?;
        assert_eq!(risk.value, 3.0);
        // The extreme quotient 16 / 4.5 exceeds three by 5/9. The
        // independently bounded interval includes quotient roundoff.
        assert!((risk.allowance - 0.555_555_555_555_555_6).abs() < 2e-15);
        assert!(numerator.difference(Estimate::default(), 0.0).is_err());
        assert!(numerator.difference(Estimate::default(), f64::NAN).is_err());
        Ok(())
    }
}
