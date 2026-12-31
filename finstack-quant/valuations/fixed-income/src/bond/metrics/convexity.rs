//! Bond quoted-yield convexity calculation (unscaled `(1/P) · d²P/dy²`).
//!
use crate::bond::Bond;
use crate::bond::pricing::quote_conversions::YieldCompounding;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};

/// Calculates unscaled convexity for bonds on the quoted-yield basis.
///
/// ```text
/// Convexity = (1 / P) * d²P/dy²
/// ```
/// where `P` is the yield-implied dirty price and `y` uses the bond's yield
/// compounding convention (Street/periodic by default, Simple, or Moosmüller).
/// Effective (curve-bumped / OAS) convexity belongs to the effective risk
/// metrics rather than `bond_risk_basis` (VALUATIONS-BONDS-14 & -15).
///
/// # Dependencies
///
/// Requires `Ytm` metric to be computed first.
pub(crate) struct ConvexityCalculator;

impl MetricCalculator for ConvexityCalculator {
    fn dependencies(&self) -> &[MetricId] {
        &[MetricId::Ytm]
    }

    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let super::YieldRiskBasis {
            yield_rate,
            timed,
            compounding,
            price,
        } = super::yield_risk_basis(context)?;
        let bond: &Bond = context.instrument_as()?;
        let frequency = bond.cashflow_spec.frequency();
        let m = frequency.payments_per_year()?.max(1.0);

        let moosmuller_first_w = if matches!(compounding, YieldCompounding::Moosmuller) {
            timed.iter().map(|&(_, yf, _)| yf).find(|&yf| yf > 0.0)
        } else {
            None
        };
        let mut moosmuller_k: u32 = 0;
        let mut moosmuller_date = None;

        let mut d2_price = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        for &(date, t, amount) in timed.iter() {
            if t <= 0.0 {
                continue;
            }
            let (df, normalized_curvature) = match (compounding, moosmuller_first_w) {
                (YieldCompounding::Moosmuller, Some(w)) => {
                    if moosmuller_date != Some(date) {
                        moosmuller_k = moosmuller_k.saturating_add(1);
                        moosmuller_date = Some(date);
                    }
                    let p = f64::from(moosmuller_k.saturating_sub(1));
                    let simple_denom = 1.0 + yield_rate * w;
                    let periodic_base = 1.0 + yield_rate / m;
                    if simple_denom <= 0.0 || (p > 0.0 && periodic_base <= 0.0) {
                        return Err(finstack_quant_core::Error::Validation(
                            "Moosmüller compounding denominator must be positive for convexity"
                                .into(),
                        ));
                    }
                    let u = 1.0 / simple_denom;
                    let v = 1.0 / periodic_base;
                    let df = if p <= 0.0 {
                        u
                    } else {
                        u * periodic_base.powf(-p)
                    };
                    let g1 = w * u + (p / m) * v;
                    let curv = g1 * g1 + w * w * u * u + (p / (m * m)) * v * v;
                    (df, curv)
                }
                (YieldCompounding::Rate(finstack_quant_core::math::Compounding::Simple), _) => {
                    let df = crate::bond::pricing::quote_conversions::df_from_yield(
                        yield_rate,
                        t,
                        compounding,
                        frequency,
                    )?;
                    (df, 2.0 * (t * df).powi(2))
                }
                _ => {
                    let df = crate::bond::pricing::quote_conversions::df_from_yield(
                        yield_rate,
                        t,
                        compounding,
                        frequency,
                    )?;
                    let c = m * t;
                    (df, c * (c + 1.0) / (m + yield_rate).powi(2))
                }
            };
            d2_price.add(amount.amount() * df * normalized_curvature)?;
        }

        Ok(d2_price.get_total()? / price)
    }
}

#[cfg(test)]
mod tests {
    use crate::bond::Bond;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::instruments::Instrument;
    use finstack_quant_valuations_core::metrics::MetricId;
    use time::macros::date;

    #[test]
    fn convexity_preserves_risk_for_tiny_positive_price() {
        let as_of = date!(2025 - 01 - 01);
        let mut bond = Bond::fixed(
            "CVX-NEAR-ZERO",
            Money::new(1e-12, Currency::USD).expect("valid money fixture"),
            finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture"),
            as_of,
            date!(2030 - 01 - 01),
            finstack_quant_core::dates::StubKind::ShortFront,
            "USD-OIS",
        )
        .expect("bond");
        bond.instrument_pricing_overrides =
            finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides::default()
                .with_quoted_clean_price_pct(100.0);

        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .knots([(0.0, 1.0), (5.0, 0.8)])
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let market = MarketContext::new()
            .insert(curve)
            .expect("insert market curve");

        let result = bond
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::Convexity],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("convexity result");
        assert!(*result.get_measures().get("convexity").expect("convexity") > 0.0);
    }
}
