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
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::margin::{netting_set_id_from_spec, simm_ir_subcurve_deltas};

impl Marginable for EquityTotalReturnSwap {
    fn id(&self) -> &str {
        self.id.as_str()
    }

    fn margin_spec(&self) -> Option<&OtcMarginSpec> {
        self.margin_spec.as_ref()
    }

    fn netting_set_id(&self) -> Option<NettingSetId> {
        self.margin_spec.as_ref().and_then(netting_set_id_from_spec)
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
        if as_of < self.schedule.reset_date_for(self.schedule.end)? {
            let bumped = finstack_quant_valuations_core::metrics::bump_scalar_price(
                market,
                &self.underlying.spot_id,
                0.01,
            )?;
            let base_pv = self.value_raw(market, as_of)?;
            let up_pv = self.value_raw(&bumped, as_of)?;
            let eq_delta_1pct = up_pv - base_pv;
            if eq_delta_1pct.is_finite() && eq_delta_1pct != 0.0 {
                sens.add_equity_delta(underlier, eq_delta_1pct);
            }
        }

        let mut curves = vec![
            self.financing_leg.discount_curve_id.clone(),
            self.financing_leg.forward_curve_id.clone(),
        ];
        if let Some(carry_curve_id) = &self.carry_curve_id {
            curves.push(carry_curve_id.clone());
        }
        for (curve_id, vertex, dv01) in simm_ir_subcurve_deltas(self, market, as_of, &curves)? {
            sens.add_ir_subcurve_delta(currency, curve_id.as_str(), vertex, dv01);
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
            !live_sens.ir_subcurve_delta.is_empty(),
            "live TRS should emit subcurve IR delta"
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
        assert!(expired_sens.ir_subcurve_delta.is_empty());
    }

    #[test]
    fn trs_emits_distinct_ir_subcurves_and_deduplicates_curve_ids() {
        let trs = EquityTotalReturnSwap::example().expect("example");
        let as_of = trs.schedule.start;
        let market = simm_market(as_of);
        let sens = trs.simm_sensitivities(&market, as_of).expect("simm");
        let subcurves: std::collections::BTreeSet<&str> = sens
            .ir_subcurve_delta
            .keys()
            .map(|(_, sc, _)| sc.as_str())
            .collect();
        assert_eq!(
            subcurves,
            std::collections::BTreeSet::from(["USD-OIS", "USD-SOFR-3M"]),
            "TRS must preserve distinct discount and forward subcurves"
        );
        assert!(sens.ir_delta.is_empty());

        let deduped = finstack_quant_valuations_core::margin::simm_ir_subcurve_deltas(
            &trs,
            &market,
            as_of,
            &[
                trs.financing_leg.discount_curve_id.clone(),
                trs.financing_leg.discount_curve_id.clone(),
                trs.financing_leg.forward_curve_id.clone(),
            ],
        )
        .expect("deduped subcurve deltas");
        let expected = finstack_quant_valuations_core::margin::simm_ir_subcurve_deltas(
            &trs,
            &market,
            as_of,
            &[
                trs.financing_leg.discount_curve_id.clone(),
                trs.financing_leg.forward_curve_id.clone(),
            ],
        )
        .expect("unique subcurve deltas");
        assert_eq!(deduped, expected);
    }

    #[test]
    fn simm_sensitivities_include_distinct_carry_curve_id() {
        let mut trs = EquityTotalReturnSwap::example().expect("example");
        trs.carry_curve_id = Some(finstack_quant_core::types::CurveId::new("USD-CARRY"));
        let as_of = trs.schedule.start;
        let carry =
            DiscountCurve::flat("USD-CARRY", as_of, 0.05, DayCount::Act365F).expect("carry curve");
        let market = simm_market(as_of).insert(carry).expect("insert carry");
        let sens = trs.simm_sensitivities(&market, as_of).expect("simm");
        let subcurves: std::collections::BTreeSet<&str> = sens
            .ir_subcurve_delta
            .keys()
            .map(|(_, sc, _)| sc.as_str())
            .collect();
        assert!(
            subcurves.contains("USD-CARRY"),
            "distinct carry_curve_id must appear in IR subcurve deltas, got {subcurves:?}"
        );
    }
}
