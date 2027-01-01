//! Bond price, yield, spread, duration, and risk metric calculations.
//!
use crate::bond::Bond;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};

/// Calculates Macaulay duration for bonds.
///
/// Macaulay duration is the weighted average time to receive cashflows, where
/// weights are the present values of each cashflow:
/// ```text
/// D_mac = Σ (t_i * PV(CF_i)) / Price
/// ```
///
/// # Quote-Date Convention
///
/// Macaulay duration is computed relative to the **quote date** (settlement date
/// when `settlement_days` is set, otherwise `as_of`), consistent with YTM.
/// Time to each cashflow is measured from the quote date.
///
/// # Dependencies
///
/// Requires `Ytm` metric to be computed first.
pub(crate) struct MacaulayDurationCalculator;

impl MetricCalculator for MacaulayDurationCalculator {
    fn dependencies(&self) -> &[MetricId] {
        &[MetricId::Ytm]
    }

    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        // YTM dependency ensures cashflows are already built and cached
        let super::YieldRiskBasis {
            yield_rate,
            timed,
            compounding,
            price,
        } = super::yield_risk_basis(context)?;
        let bond: &Bond = context.instrument_as()?;
        let frequency = bond.cashflow_spec.frequency();
        let m = frequency.payments_per_year()?.max(1.0);
        let moosmuller_w = if matches!(
            compounding,
            crate::bond::pricing::quote_conversions::YieldCompounding::Moosmuller
        ) {
            timed
                .iter()
                .map(|&(_, yf, _)| yf)
                .filter(|&yf| yf > 0.0)
                .reduce(f64::min)
                .map(|t_min| {
                    crate::bond::pricing::quote_conversions::moosmuller_anchor_and_k(
                        t_min, t_min, m,
                    )
                    .0
                })
        } else {
            None
        };

        // Calculate Macaulay duration using quote_date as time origin
        let mut weighted_time = finstack_quant_core::math::summation::NeumaierAccumulator::new();

        for &(_, t, amount) in timed.iter() {
            if t <= 0.0 {
                continue;
            }
            let df = match (compounding, moosmuller_w) {
                (
                    crate::bond::pricing::quote_conversions::YieldCompounding::Moosmuller,
                    Some(w),
                ) => {
                    let k_minus_1 = if t <= w + 1e-12 {
                        0.0
                    } else {
                        ((t - w) * m).round().max(0.0)
                    };
                    crate::bond::pricing::quote_conversions::moosmuller_df(
                        yield_rate, m, w, k_minus_1,
                    )?
                }
                _ => crate::bond::pricing::quote_conversions::df_from_yield(
                    yield_rate,
                    t,
                    compounding,
                    frequency,
                )?,
            };
            weighted_time.add(t * amount.amount() * df)?;
        }

        Ok(weighted_time.get_total()? / price)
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
    fn duration_mac_preserves_risk_for_tiny_positive_price() {
        let as_of = date!(2025 - 01 - 01);
        let mut bond = Bond::fixed(
            "DUR-NEAR-ZERO",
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
                &[MetricId::DurationMac],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .expect("duration result");
        assert!(
            *result
                .get_measures()
                .get("duration_mac")
                .expect("duration_mac")
                > 0.0
        );
    }
}
