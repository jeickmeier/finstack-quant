//! `Marginable` implementation for [`EquityTotalReturnSwap`].

use super::EquityTotalReturnSwap;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_margin::Marginable;
use finstack_quant_margin::types::NettingSetId;
use finstack_quant_margin::types::OtcMarginSpec;
use finstack_quant_margin::types::SimmSensitivities;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::margin::{netting_set_id_from_spec, split_ir_tenor};
use finstack_quant_valuations_core::metrics::{
    MetricId, STANDARD_BUCKET_LABELS, STANDARD_BUCKETS_YEARS,
};

impl Marginable for EquityTotalReturnSwap {
    fn id(&self) -> &str {
        self.id.as_str()
    }

    fn margin_spec(&self) -> Option<&OtcMarginSpec> {
        self.margin_spec.as_ref()
    }

    fn netting_set_id(&self) -> Option<NettingSetId> {
        self.margin_spec.as_ref().map(netting_set_id_from_spec)
    }

    fn simm_sensitivities(&self, market: &MarketContext, as_of: Date) -> Result<SimmSensitivities> {
        let currency = self.notional.currency();
        let mut sens = SimmSensitivities::new(currency);

        if as_of >= self.schedule.payment_date_for(self.schedule.end)? {
            return Ok(sens);
        }

        let underlier = &self.underlying.ticker;
        // A pricing failure (missing curve or spot) is an error, not a static
        // notional proxy, so portfolio margin degrades the position.
        let result = self.price_with_metrics(
            market,
            as_of,
            &[MetricId::Delta, MetricId::BucketedDv01],
            PricingOptions::default(),
        )?;
        if as_of < self.schedule.reset_date_for(self.schedule.end)?
            && let Some(&spot_delta) = result.get_measures().get(&MetricId::Delta)
        {
            let scalar = market.get_price(&self.underlying.spot_id)?;
            let spot = finstack_quant_valuations_core::instruments::pricing::market_inputs::scalar_price_amount(
                scalar,
                currency,
            )?;
            let eq_delta_1pct = spot_delta * spot * 0.01;
            if eq_delta_1pct.is_finite() && eq_delta_1pct != 0.0 {
                sens.add_equity_delta(underlier, eq_delta_1pct);
            }
        }

        let mut bucket_totals: std::collections::BTreeMap<&'static str, f64> =
            std::collections::BTreeMap::new();
        let mut curves = vec![
            &self.financing_leg.discount_curve_id,
            &self.financing_leg.forward_curve_id,
        ];
        curves.sort();
        curves.dedup();
        for curve_id in curves {
            for (&tenor, label) in STANDARD_BUCKETS_YEARS
                .iter()
                .zip(STANDARD_BUCKET_LABELS.iter())
            {
                let key = MetricId::composite(&MetricId::BucketedDv01, &[curve_id.as_str(), label]);
                if let Some(&dv01) = result.get_measures().get(&key) {
                    for (vertex, weight) in split_ir_tenor(tenor)? {
                        if weight > 0.0 {
                            *bucket_totals.entry(vertex).or_insert(0.0) += weight * dv01;
                        }
                    }
                }
            }
        }
        for (bucket, dv01) in bucket_totals {
            if dv01.is_finite() && dv01 != 0.0 {
                sens.add_ir_delta(currency, bucket, dv01);
            }
        }
        Ok(sens)
    }

    fn mtm_for_vm(&self, market: &MarketContext, as_of: Date) -> Result<Money> {
        use finstack_quant_valuations_core::instruments::Instrument;
        self.value(market, as_of)
    }
    /// Regulatory notional for schedule IM: the trade notional in its own
    /// currency.
    fn regulatory_notional(&self) -> Result<Option<Money>> {
        Ok(Some(self.notional))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::{Date, DayCount};
    use finstack_quant_core::market_data::scalars::{
        MarketScalar, ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use time::Month;

    fn d(year: i32, month: Month, day: u8) -> Date {
        Date::from_calendar_date(year, month, day).expect("valid date")
    }

    fn simm_market(as_of: Date) -> MarketContext {
        let disc =
            DiscountCurve::flat("USD-OIS", as_of, 0.04, DayCount::Act365F).expect("discount curve");
        let fwd = ForwardCurve::from_discount_curve(
            "USD-SOFR-3M",
            &disc,
            Some(finstack_quant_core::dates::Tenor::quarterly()),
        );
        MarketContext::new()
            .insert(disc)
            .expect("disc")
            .insert(fwd)
            .expect("fwd")
            .insert_price("SPX-SPOT", MarketScalar::unitless(105.0).expect("spot"))
            .insert_price("SPX-DIV", MarketScalar::unitless(0.02).expect("div"))
            // Term SOFR fixes two business days before a period starting on `as_of`.
            .insert_series(
                ScalarTimeSeries::new(
                    "FIXING:USD-SOFR-3M",
                    (1..=7)
                        .rev()
                        .map(|days| (as_of - time::Duration::days(days), 0.04))
                        .collect(),
                    None,
                    SeriesInterpolation::Step,
                    SeriesExtrapolation::Error,
                )
                .expect("fixing series"),
            )
    }

    #[test]
    fn simm_sensitivities_respect_lifecycle() {
        let mut trs = EquityTotalReturnSwap::example().expect("example");
        trs.initial_level = Some(100.0);
        trs.underlying.div_yield_id = None;

        let live_as_of = trs.schedule.start;
        let live_sens = trs
            .simm_sensitivities(&simm_market(live_as_of), live_as_of)
            .expect("live simm");
        let eq_delta = live_sens
            .equity_delta
            .get("SPX")
            .expect("live SPX exposure");
        // 50,000 index units with a 1.05 point move. Allow USD 500 for
        // settlement timing, one basis point of the USD 5m notional.
        assert!((*eq_delta - 52_500.0).abs() < 500.0, "SPX delta {eq_delta}");
        assert!(
            !live_sens.ir_delta.is_empty(),
            "live TRS should emit IR delta"
        );

        // A forward-starting trade struck at its authored initial level is
        // already long the same 50,000 index units before its start.
        let fwd_as_of = d(2023, Month::December, 1);
        let fwd_sens = trs
            .simm_sensitivities(&simm_market(fwd_as_of), fwd_as_of)
            .expect("fwd simm");
        let fwd_delta = fwd_sens
            .equity_delta
            .get("SPX")
            .expect("struck forward-start SPX exposure");
        assert!(
            (*fwd_delta - 52_500.0).abs() < 500.0,
            "SPX delta {fwd_delta}"
        );

        // Without a struck level the first period prices as fully future:
        // spot cancels from its return and no equity delta is reported.
        let mut unstruck = trs.clone();
        unstruck.initial_level = None;
        let unstruck_sens = unstruck
            .simm_sensitivities(&simm_market(fwd_as_of), fwd_as_of)
            .expect("unstruck fwd simm");
        assert!(
            unstruck_sens.equity_delta.is_empty(),
            "unstruck forward-starting TRS should have zero equity delta, got {:?}",
            unstruck_sens.equity_delta
        );

        let expired_as_of = trs
            .schedule
            .payment_date_for(trs.schedule.end)
            .expect("payment date");
        let expired_sens = trs
            .simm_sensitivities(&simm_market(expired_as_of), expired_as_of)
            .expect("expired simm");
        assert!(expired_sens.equity_delta.is_empty());
        assert!(expired_sens.ir_delta.is_empty());
    }

    #[test]
    fn trs_ir_delta_reconciles_with_deduplicated_bucketed_dv01() {
        let mut trs = EquityTotalReturnSwap::example().expect("example");
        trs.initial_level = Some(100.0);
        trs.underlying.div_yield_id = None;
        let as_of = trs.schedule.start;
        let market = simm_market(as_of);

        let dv01_result = trs
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::BucketedDv01],
                PricingOptions::default(),
            )
            .expect("bucketed dv01");
        let mut curves = vec![
            &trs.financing_leg.discount_curve_id,
            &trs.financing_leg.forward_curve_id,
        ];
        curves.sort();
        curves.dedup();
        let expected_total: f64 = curves
            .into_iter()
            .flat_map(|curve_id| {
                STANDARD_BUCKET_LABELS.iter().filter_map(|label| {
                    let key =
                        MetricId::composite(&MetricId::BucketedDv01, &[curve_id.as_str(), label]);
                    dv01_result.get_measures().get(&key).copied()
                })
            })
            .sum();

        let simm = trs.simm_sensitivities(&market, as_of).expect("simm");
        let simm_total: f64 = simm.ir_delta.values().copied().sum();
        assert!(
            (simm_total - expected_total).abs() < 1e-8,
            "TRS IR delta mismatch: simm_total={simm_total}, expected={expected_total}"
        );
    }
}
