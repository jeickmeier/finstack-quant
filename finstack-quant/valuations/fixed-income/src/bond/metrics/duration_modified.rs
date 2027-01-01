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
        let frequency = bond.cashflow_spec.frequency();
        let m_coupon = frequency.payments_per_year()?.max(1.0);
        let d_mac = context.computed_metric(&MetricId::DurationMac)?;
        let basis = super::yield_risk_basis(context)?;
        match basis.compounding {
            YieldCompounding::Moosmuller => {
                let Some(w) = basis.moosmuller_w.or_else(|| {
                    basis
                        .timed
                        .iter()
                        .map(|&(_, yf, _)| yf)
                        .filter(|&yf| yf > 0.0)
                        .reduce(f64::min)
                        .map(|t_min| {
                            crate::bond::pricing::quote_conversions::moosmuller_anchor_and_k(
                                t_min, t_min, m_coupon,
                            )
                            .0
                        })
                }) else {
                    return Ok(0.0);
                };
                let simple_denom = 1.0 + basis.yield_rate * w;
                let periodic_base = 1.0 + basis.yield_rate / m_coupon;
                if simple_denom <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(
                        "Modified duration requires positive Moosmüller denominators".into(),
                    ));
                }
                let u = 1.0 / simple_denom;
                let mut d_price = finstack_quant_core::math::summation::NeumaierAccumulator::new();
                for &(_date, t, amount) in basis.timed.iter() {
                    if t <= 0.0 {
                        continue;
                    }
                    let p = if t <= w + 1e-12 {
                        0.0
                    } else {
                        ((t - w) * m_coupon).round().max(0.0)
                    };
                    let (df, tail_term) = if p <= 0.0 {
                        (u, 0.0)
                    } else {
                        if periodic_base <= 0.0 {
                            return Err(finstack_quant_core::Error::Validation(
                                "Modified duration requires positive Moosmüller denominators"
                                    .into(),
                            ));
                        }
                        (u * periodic_base.powf(-p), (p / m_coupon) / periodic_base)
                    };
                    d_price.add(amount.amount() * df * (w * u + tail_term))?;
                }
                Ok(d_price.get_total()? / basis.price)
            }
            YieldCompounding::Rate(finstack_quant_core::math::Compounding::Continuous) => {
                // D_mod = -(1/P) dP/dy = Σ t_i CF_i e^{-y t_i} / P = D_mac.
                Ok(d_mac)
            }
            YieldCompounding::Rate(finstack_quant_core::math::Compounding::Simple) => {
                // Exact derivative of Σ CF_i / (1 + y t_i):
                // -(1/P) dP/dy = Σ CF_i t_i / (1 + y t_i)^2 / P.
                let mut d_price = finstack_quant_core::math::summation::NeumaierAccumulator::new();
                for &(_, t, amount) in basis.timed.iter() {
                    if t <= 0.0 {
                        continue;
                    }
                    let df = crate::bond::pricing::quote_conversions::df_from_yield(
                        basis.yield_rate,
                        t,
                        basis.compounding,
                        frequency,
                    )?;
                    d_price.add(amount.amount() * t * df * df)?;
                }
                Ok(d_price.get_total()? / basis.price)
            }
            YieldCompounding::Rate(finstack_quant_core::math::Compounding::Periodic(m_rate)) => {
                let m = f64::from(m_rate.get());
                let denom = 1.0 + basis.yield_rate / m;
                if denom <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(
                        "Modified duration requires a positive yield denominator".to_string(),
                    ));
                }
                Ok(d_mac / denom)
            }
            YieldCompounding::Street => {
                let denom = 1.0 + basis.yield_rate / m_coupon;
                if denom <= 0.0 {
                    return Err(finstack_quant_core::Error::Validation(
                        "Modified duration requires a positive yield denominator".to_string(),
                    ));
                }
                Ok(d_mac / denom)
            }
        }
    }
}
