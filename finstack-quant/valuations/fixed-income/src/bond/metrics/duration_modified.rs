//! Bond quoted-yield modified duration calculation.
//!
use crate::bond::Bond;
use crate::bond::pricing::quote_conversions::YieldCompounding;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};

/// Calculates modified duration for bonds on the quoted-yield basis.
///
/// ```text
/// D_mod = -(1 / P) * dP/dy
/// ```
/// Under periodic/Street compounding this reduces to `D_mac / (1 + y/m)`.
/// Under Moosmüller compounding it evaluates the exact first derivative
/// `Σ CF_k · DF_k · (w / (1 + y·w) + (k − 1) / (m + y)) / P`.
/// Effective (curve-bumped / OAS) duration belongs to the effective risk
/// metrics rather than `bond_risk_basis` (VALUATIONS-BONDS-14 & -15).
///
/// # Dependencies
///
/// Requires `DurationMac` and `Ytm` metrics.
pub(crate) struct ModifiedDurationCalculator;

impl MetricCalculator for ModifiedDurationCalculator {
    fn dependencies(&self) -> &[MetricId] {
        &[MetricId::DurationMac, MetricId::Ytm]
    }

    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let bond: &Bond = context.instrument_as()?;
        let frequency = bond.cashflow_spec.frequency().payments_per_year()?.max(1.0);
        let d_mac = context.computed_metric(&MetricId::DurationMac)?;
        let basis = super::yield_risk_basis(context)?;
        if matches!(basis.compounding, YieldCompounding::Moosmuller) {
            let Some(w) = basis
                .timed
                .iter()
                .map(|&(_, yf, _)| yf)
                .find(|&yf| yf > 0.0)
            else {
                return Ok(0.0);
            };
            let simple_denom = 1.0 + basis.yield_rate * w;
            let periodic_base = 1.0 + basis.yield_rate / frequency;
            if simple_denom <= 0.0 {
                return Err(finstack_quant_core::Error::Validation(
                    "Modified duration requires positive Moosmüller denominators".into(),
                ));
            }
            let u = 1.0 / simple_denom;
            let mut d_price = finstack_quant_core::math::summation::NeumaierAccumulator::new();
            let mut k: u32 = 0;
            let mut prev_date = None;
            for &(date, t, amount) in basis.timed.iter() {
                if t <= 0.0 {
                    continue;
                }
                if prev_date != Some(date) {
                    k = k.saturating_add(1);
                    prev_date = Some(date);
                }
                let p = f64::from(k.saturating_sub(1));
                let (df, tail_term) = if p <= 0.0 {
                    (u, 0.0)
                } else {
                    if periodic_base <= 0.0 {
                        return Err(finstack_quant_core::Error::Validation(
                            "Modified duration requires positive Moosmüller denominators".into(),
                        ));
                    }
                    (u * periodic_base.powf(-p), (p / frequency) / periodic_base)
                };
                d_price.add(amount.amount() * df * (w * u + tail_term))?;
            }
            return Ok(d_price.get_total()? / basis.price);
        }
        let denom = if matches!(
            basis.compounding,
            YieldCompounding::Rate(finstack_quant_core::math::Compounding::Simple)
        ) {
            1.0 + basis.yield_rate * d_mac
        } else {
            1.0 + basis.yield_rate / frequency
        };
        if denom <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "Modified duration requires a positive yield denominator".to_string(),
            ));
        }
        Ok(d_mac / denom)
    }
}
