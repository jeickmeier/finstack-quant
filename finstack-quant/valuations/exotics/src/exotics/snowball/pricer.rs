//! Pricers for snowball and inverse-floater structured notes.

use crate::exotics::hw1f_note::{
    Hw1fNote, Hw1fNotePricer, InAdvanceNoteSpec, PathwiseCouponLedger,
    build_in_advance_coupon_schedule, projected_index_forward, run_hw1f_coupon_mc, zero_estimate,
};
use crate::exotics::snowball::types::SnowballCouponSpec;
use crate::exotics::snowball::{Snowball, SnowballVariant};
use finstack_quant_core::Result;
use finstack_quant_core::dates::{Date, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
#[cfg(test)]
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_models::monte_carlo::results::MoneyEstimate;
use finstack_quant_models::monte_carlo::traits::{PathState, Payoff};
use finstack_quant_models::rates::hw1f::CouponEvent;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::ModelConfig;
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext,
};
use finstack_quant_valuations_core::results::ValuationResult;
use std::sync::Arc;

/// Path-local snowball coupon accumulator sharing an immutable event schedule.
#[derive(Debug, Clone)]
struct SnowballPayoff {
    spec: SnowballCouponSpec,
    notional: f64,
    prev_coupon: f64,
    ledger: PathwiseCouponLedger,
}

impl SnowballPayoff {
    fn new(
        spec: SnowballCouponSpec,
        notional: f64,
        events: Arc<[CouponEvent]>,
        pathwise: bool,
    ) -> Self {
        Self {
            spec,
            notional,
            prev_coupon: spec.initial_coupon,
            ledger: PathwiseCouponLedger::new(events, pathwise),
        }
    }

    fn settle_event(
        spec: SnowballCouponSpec,
        notional: f64,
        prev_coupon: &mut f64,
        ledger: &mut PathwiseCouponLedger,
        event: CouponEvent,
        short_rate: f64,
    ) -> Result<()> {
        let floating_rate = event.forward_coeffs.simple_forward(short_rate)?;
        let coupon_rate = spec.compute_coupon(floating_rate, *prev_coupon);
        let coupon_amount = coupon_rate * event.accrual_fraction * notional;
        ledger.settle_coupon(coupon_amount, notional, event.discount_factor, false);
        *prev_coupon = coupon_rate;
        Ok(())
    }

    fn settle_all_seasoned(&mut self) -> Result<()> {
        let spec = self.spec;
        let notional = self.notional;
        let prev = &mut self.prev_coupon;
        self.ledger.drain_seasoned(|ledger, event, r| {
            Self::settle_event(spec, notional, prev, ledger, event, r)
        })
    }
}

impl Payoff for SnowballPayoff {
    fn observes_short_rate(&self) -> bool {
        self.ledger.observes_short_rate()
    }

    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
        let spec = self.spec;
        let notional = self.notional;
        let prev = &mut self.prev_coupon;
        self.ledger.step_event(state, |ledger, event, short_rate| {
            Self::settle_event(spec, notional, prev, ledger, event, short_rate)
        })
    }

    fn capture(
        &self,
        state: &PathState,
        currency: finstack_quant_core::currency::Currency,
        path: &mut finstack_quant_models::monte_carlo::traits::PayoffCapture<'_>,
    ) -> finstack_quant_core::Result<()> {
        self.ledger.capture(state, currency, path, None)
    }
    fn snapshot(
        &self,
        _currency: finstack_quant_core::currency::Currency,
    ) -> finstack_quant_core::Result<Option<f64>> {
        Ok(Some(self.ledger.discounted_pv))
    }

    fn value(
        &self,
        currency: finstack_quant_core::currency::Currency,
    ) -> finstack_quant_core::Result<Money> {
        self.ledger.value(currency)
    }

    fn reset(&mut self) {
        self.prev_coupon = self.spec.initial_coupon;
        self.ledger.reset();
    }
}

/// Intrinsic-only discounting pricer for inverse floaters.
///
/// Projects a single deterministic forward per coupon and applies
/// [`Snowball::compute_coupon`], which clamps to the floor/cap. This captures
/// only the **intrinsic** value of the embedded floorlet/caplet and ignores
/// their time value, so it understates a floored/capped inverse floater. It is
/// exact only in the (rare) limit where the floor/cap never bind. The default
/// model for `InverseFloater` is therefore [`ModelKey::MonteCarloHullWhite1F`];
/// this pricer is retained as an explicit, fast approximation for callers who
/// knowingly opt in via the `Discounting` model key.
#[derive(Debug, Clone, Copy, Default)]
pub struct SnowballDiscountingPricer;

impl SnowballDiscountingPricer {
    fn price_raw_internal(
        &self,
        inst: &Snowball,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<f64> {
        inst.validate()?;
        if inst.variant != SnowballVariant::InverseFloater {
            return Err(finstack_quant_core::Error::Validation(
                "Discounting model is only valid for SnowballVariant::InverseFloater; \
                 use monte_carlo_hull_white_1f for path-dependent snowballs"
                    .to_string(),
            ));
        }

        let first_coupon_date = inst.start_date;
        let final_coupon_date = *inst.payment_dates.last().ok_or_else(|| {
            finstack_quant_core::Error::Validation("Snowball requires payment dates".to_string())
        })?;
        if as_of >= final_coupon_date {
            return Ok(0.0);
        }
        if as_of > first_coupon_date {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Seasoned Snowball '{}' requires historical floating-rate fixings; discounting from the valuation date would change an already-fixed coupon",
                inst.id
            )));
        }

        let discount_curve = market.get_discounting(inst.discount_curve_id.as_ref())?;
        market.validate_term_projection(&inst.forward_curve_id)?;
        let forward_curve = market.get_forward(inst.forward_curve_id.as_ref())?;
        finstack_quant_valuations_core::instruments::pricing::term_fixings::validate_term_curve_tenor(
            forward_curve.as_ref(),
            inst.index_tenor,
            inst.id.as_str(),
        )?;

        let spec = SnowballCouponSpec::from_instrument(inst);
        let mut pv = 0.0;
        let mut prev_coupon = spec.initial_coupon;
        for period in inst.period_boundaries().windows(2) {
            let start = period[0];
            let end = period[1];
            if end <= as_of {
                continue;
            }
            let accrual_fraction = coupon_accrual_fraction(inst, start, end)?;
            let discount_factor = discount_curve.as_ref().df_between_dates(as_of, end)?;

            let projection_start = start.max(as_of);
            let floating_rate = projected_index_forward(
                forward_curve.as_ref(),
                inst.day_count,
                projection_start,
                inst.index_tenor,
            )?;
            let coupon_rate = spec.compute_coupon(floating_rate, prev_coupon);
            pv += coupon_rate * accrual_fraction * inst.notional.amount() * discount_factor;
            prev_coupon = coupon_rate;
        }

        let redemption_df = discount_curve
            .as_ref()
            .df_between_dates(as_of, final_coupon_date)?;
        pv += inst.notional.amount() * redemption_df;
        Ok(pv)
    }

    fn price_internal(
        &self,
        inst: &Snowball,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<Money> {
        let pv = self.price_raw_internal(inst, market, as_of)?;
        Money::from_model_value(pv, inst.notional.currency())
    }
}

impl Pricer for SnowballDiscountingPricer {
    fn key(&self) -> PricerKey {
        PricerKey::new(InstrumentType::Snowball, ModelKey::Discounting)
    }

    #[tracing::instrument(
        name = "snowball.discounting.price_dyn",
        level = "debug",
        skip(self, instrument, market),
        fields(inst_id = %instrument.id(), as_of = %as_of),
        err,
    )]
    fn price_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<ValuationResult, PricingError> {
        let snowball = finstack_quant_valuations_core::pricer::expect_inst::<Snowball>(
            instrument,
            InstrumentType::Snowball,
        )?;
        let value = self.price_internal(snowball, market, as_of).map_err(|e| {
            PricingError::from_core(
                e,
                PricingErrorContext::from_instrument(instrument)
                    .model(ModelKey::Discounting)
                    .curve_ids([
                        snowball.discount_curve_id.as_str().to_string(),
                        snowball.forward_curve_id.as_str().to_string(),
                    ]),
            )
        })?;
        Ok(ValuationResult::stamped(snowball.id.as_str(), as_of, value))
    }

    fn price_raw_with_currency_dyn(
        &self,
        instrument: &dyn Instrument,
        market: &MarketContext,
        as_of: Date,
    ) -> std::result::Result<(f64, finstack_quant_core::currency::Currency), PricingError> {
        let snowball = finstack_quant_valuations_core::pricer::expect_inst::<Snowball>(
            instrument,
            InstrumentType::Snowball,
        )?;
        self.price_raw_internal(snowball, market, as_of)
            .map(|pv| (pv, snowball.notional.currency()))
            .map_err(|e| {
                PricingError::from_core(
                    e,
                    PricingErrorContext::from_instrument(instrument)
                        .model(ModelKey::Discounting)
                        .curve_ids([
                            snowball.discount_curve_id.as_str().to_string(),
                            snowball.forward_curve_id.as_str().to_string(),
                        ]),
                )
            })
    }
}

/// Hull-White 1F Monte Carlo pricer for path-dependent snowballs.
pub type SnowballHw1fMcPricer = Hw1fNotePricer<Snowball>;

impl Hw1fNote for Snowball {
    const INSTRUMENT_TYPE: InstrumentType = InstrumentType::Snowball;
    const LABEL: &'static str = "Snowball";

    fn note_id(&self) -> &InstrumentId {
        &self.id
    }

    fn hw1f_model_key(&self) -> finstack_quant_core::market_data::context::CapFloorHullWhiteKey {
        finstack_quant_core::market_data::context::CapFloorHullWhiteKey {
            discount_curve_id: self.discount_curve_id.clone(),
            forward_curve_id: self.forward_curve_id.clone(),
            index_id: self.forward_curve_id.as_str().into(),
        }
    }

    fn model_config(&self) -> &ModelConfig {
        &self.instrument_pricing_overrides.model_config
    }

    fn error_curve_ids(&self) -> Vec<String> {
        vec![
            self.discount_curve_id.as_str().to_string(),
            self.forward_curve_id.as_str().to_string(),
        ]
    }

    fn hw1f_estimate(
        &self,
        pricer: &SnowballHw1fMcPricer,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<MoneyEstimate> {
        self.validate()?;

        let spec = InAdvanceNoteSpec {
            label: Self::LABEL,
            id: &self.id,
            start_date: self.start_date,
            payment_dates: &self.payment_dates,
            index_tenor: self.index_tenor,
            forward_curve_id: &self.forward_curve_id,
            discount_curve_id: &self.discount_curve_id,
            day_count: self.day_count,
            currency: self.notional.currency(),
        };
        let seasoned_msg = format!(
            "Seasoned Snowball '{}' requires the last realized coupon and historical floating-rate fixings; pricing without that state is not supported",
            self.id
        );
        let Some(prepared) =
            build_in_advance_coupon_schedule(self, pricer, &spec, market, as_of, &seasoned_msg)?
        else {
            return Ok(zero_estimate(self.notional.currency()));
        };

        let coupon_spec = SnowballCouponSpec::from_instrument(self);
        let notional = self.notional.amount();
        run_hw1f_coupon_mc(
            &spec,
            market,
            as_of,
            prepared,
            |events, pathwise| SnowballPayoff::new(coupon_spec, notional, events, pathwise),
            SnowballPayoff::settle_all_seasoned,
        )
    }
}

/// Positive, finite accrual fraction of the coupon period `[start, end]`.
fn coupon_accrual_fraction(inst: &Snowball, start: Date, end: Date) -> Result<f64> {
    let accrual_fraction = inst
        .day_count
        .year_fraction(start, end, DayCountContext::default())?;
    if !accrual_fraction.is_finite() || accrual_fraction <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Snowball {} has invalid accrual fraction {accrual_fraction} for {start} to {end}",
            inst.id.as_str()
        )));
    }
    Ok(accrual_fraction)
}

#[cfg(test)]
#[path = "tests/pricer.rs"]
mod tests;
