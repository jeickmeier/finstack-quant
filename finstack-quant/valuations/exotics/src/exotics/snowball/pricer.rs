//! Pricers for snowball and inverse-floater structured notes.

use crate::exotics::hw1f_note::{
    Hw1fNote, Hw1fNotePricer, NodeAction, NoteScheduleInputs, PathwiseCouponLedger,
    PreFixedPayment, ScheduledFixing, build_note_schedule, is_zero_volatility,
    period_accrual_fraction, projected_period_forward, run_hw1f_note_mc, zero_estimate,
};
use crate::exotics::snowball::types::SnowballCouponSpec;
use crate::exotics::snowball::{Snowball, SnowballVariant};
use finstack_quant_core::dates::Date;
use finstack_quant_core::decimal::decimal_to_f64_nearest;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::monte_carlo::results::MoneyEstimate;
use finstack_quant_models::monte_carlo::traits::{PathState, Payoff};
use finstack_quant_valuations_core::instruments::pricing_overrides::ModelConfig;
use finstack_quant_valuations_core::instruments::{Instrument, PaymentDisposition};
use finstack_quant_valuations_core::pricer::{
    InstrumentType, ModelKey, Pricer, PricerKey, PricingError, PricingErrorContext,
};
use finstack_quant_valuations_core::results::ValuationResult;
use std::sync::Arc;

/// Path-local snowball coupon accumulator sharing an immutable node schedule.
#[derive(Debug, Clone)]
struct SnowballPayoff {
    spec: SnowballCouponSpec,
    notional: f64,
    initial_prev_coupon: f64,
    prev_coupon: f64,
    ledger: PathwiseCouponLedger,
}

impl SnowballPayoff {
    fn new(
        spec: SnowballCouponSpec,
        notional: f64,
        initial_prev_coupon: f64,
        total_periods: usize,
        nodes: Arc<[NodeAction]>,
        initial_cash_t0: f64,
        initial_pending: Arc<[PreFixedPayment]>,
    ) -> Self {
        Self {
            spec,
            notional,
            initial_prev_coupon,
            prev_coupon: initial_prev_coupon,
            ledger: PathwiseCouponLedger::new(
                total_periods,
                nodes,
                initial_cash_t0,
                initial_pending,
                false,
            ),
        }
    }

    fn settle_fixing(
        spec: SnowballCouponSpec,
        notional: f64,
        prev_coupon: &mut f64,
        ledger: &mut PathwiseCouponLedger,
        fixing: ScheduledFixing,
        short_rate: f64,
    ) -> Result<()> {
        let floating_rate = fixing.forward_coeffs.simple_forward(short_rate)?;
        let coupon_rate = spec.compute_coupon(floating_rate, *prev_coupon);
        let coupon_amount = coupon_rate * fixing.accrual_fraction * notional;
        ledger.schedule_period_payment(fixing, coupon_amount, notional, false, None);
        *prev_coupon = coupon_rate;
        Ok(())
    }
}

impl Payoff for SnowballPayoff {
    fn observes_short_rate(&self) -> bool {
        self.ledger.observes_short_rate()
    }

    fn on_event(&mut self, state: &mut PathState) -> Result<()> {
        let spec = self.spec;
        let notional = self.notional;
        let prev = &mut self.prev_coupon;
        self.ledger.step_node(state, |ledger, fixing, short_rate| {
            Self::settle_fixing(spec, notional, prev, ledger, fixing, short_rate)
        })
    }

    fn capture(
        &self,
        state: &PathState,
        currency: finstack_quant_core::currency::Currency,
        path: &mut finstack_quant_models::monte_carlo::traits::PayoffCapture<'_>,
    ) -> Result<()> {
        self.ledger.capture(state, currency, path)
    }

    fn snapshot(&self, _currency: finstack_quant_core::currency::Currency) -> Result<Option<f64>> {
        Ok(Some(self.ledger.discounted_pv))
    }

    fn value(&self, currency: finstack_quant_core::currency::Currency) -> Result<Money> {
        self.ledger.value(currency)
    }

    fn reset(&mut self) {
        self.prev_coupon = self.initial_prev_coupon;
        self.ledger.reset();
    }
}

/// Intrinsic-only discounting approximation for inverse floaters.
///
/// Projects a single deterministic forward per pending coupon and applies
/// [`Snowball::compute_coupon`], which clamps to the floor/cap. This captures
/// only the **intrinsic** value of the embedded floorlet/caplet and ignores
/// their time value and payment-measure convexity, so its error can have either
/// sign. The default model for `InverseFloater` is [`ModelKey::MonteCarloHullWhite1F`];
/// this pricer is retained strictly as an explicit approximation for callers who
/// knowingly select `ModelKey::Discounting`.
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
        if !matches!(inst.variant, SnowballVariant::InverseFloater { .. }) {
            return Err(Error::Validation(
                "Discounting model is only valid for SnowballVariant::InverseFloater; \
                 use monte_carlo_hull_white_1f for path-dependent snowballs"
                    .to_string(),
            ));
        }

        let periods = inst.resolved_periods()?;
        let final_due = periods
            .last()
            .ok_or_else(|| Error::Validation("Snowball requires payment dates".into()))?
            .payment_date;
        let prefix = inst.resolve_seasoned_prefix(&periods, market, as_of)?;
        let principal_payable =
            PaymentDisposition::payable(inst.principal_status, final_due, as_of)?;

        if prefix.processed_periods == periods.len()
            && !principal_payable
            && prefix.payable_coupons.is_empty()
        {
            return Ok(0.0);
        }

        let discount_curve = market.get_discounting(inst.discount_curve_id.as_ref())?;
        let df_at = |due: Date| -> Result<f64> {
            if due == as_of {
                Ok(1.0)
            } else {
                discount_curve.as_ref().df_between_dates(as_of, due)
            }
        };

        let mut pv = 0.0;
        for fixed in &prefix.payable_coupons {
            pv += fixed.amount.amount() * df_at(fixed.period.payment_date)?;
        }

        if prefix.processed_periods < periods.len() {
            market.validate_term_projection(&inst.forward_curve_id)?;
            let forward_curve = market.get_forward(inst.forward_curve_id.as_ref())?;
            finstack_quant_valuations_core::instruments::pricing::term_fixings::validate_term_curve_tenor(
                forward_curve.as_ref(),
                inst.index_tenor,
                inst.id.as_str(),
            )?;

            let spec = SnowballCouponSpec::from_instrument(inst);
            for period in &periods[prefix.processed_periods..] {
                let accrual_fraction =
                    period_accrual_fraction("Snowball", &inst.id, inst.day_count, period)?;
                let floating_rate = projected_period_forward(
                    "Snowball",
                    &inst.id,
                    forward_curve.as_ref(),
                    inst.day_count,
                    period,
                )?;
                let coupon_rate = spec.compute_coupon(floating_rate, 0.0);
                pv += coupon_rate
                    * accrual_fraction
                    * inst.notional.amount()
                    * df_at(period.payment_date)?;
            }
        }

        if principal_payable {
            pv += inst.notional.amount() * df_at(final_due)?;
        }
        Ok(inst.position.sign() * pv)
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

/// Hull-White 1F Monte Carlo pricer for path-dependent snowballs and inverse floaters.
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
        let ccy = self.notional.currency();
        let periods = self.resolved_periods()?;
        let final_due = periods
            .last()
            .ok_or_else(|| Error::Validation("Snowball requires payment dates".into()))?
            .payment_date;
        let prefix = self.resolve_seasoned_prefix(&periods, market, as_of)?;
        let principal_payable =
            PaymentDisposition::payable(self.principal_status, final_due, as_of)?;

        // Branch 1: All fixings are already authorized (no stochasticity, no HW params needed).
        if prefix.processed_periods == periods.len() {
            if !principal_payable && prefix.payable_coupons.is_empty() {
                return Ok(zero_estimate(ccy));
            }
            let needs_curve = (principal_payable && final_due > as_of)
                || prefix
                    .payable_coupons
                    .iter()
                    .any(|c| c.period.payment_date > as_of);
            let discount_curve = if needs_curve {
                Some(market.get_discounting(self.discount_curve_id.as_ref())?)
            } else {
                None
            };
            let df_at = |due: Date| -> Result<f64> {
                if due == as_of {
                    Ok(1.0)
                } else {
                    discount_curve
                        .as_ref()
                        .ok_or_else(|| Error::Internal("missing discount curve".into()))?
                        .as_ref()
                        .df_between_dates(as_of, due)
                }
            };
            let mut holder_pv = 0.0;
            for fixed in &prefix.payable_coupons {
                holder_pv += fixed.amount.amount() * df_at(fixed.period.payment_date)?;
            }
            if principal_payable {
                holder_pv += self.notional.amount() * df_at(final_due)?;
            }
            return Ok(MoneyEstimate::deterministic(Money::from_model_value(
                self.position.sign() * holder_pv,
                ccy,
            )?));
        }

        let discount_curve = market.get_discounting(self.discount_curve_id.as_ref())?;
        market.validate_term_projection(&self.forward_curve_id)?;
        let forward_curve = market.get_forward(self.forward_curve_id.as_ref())?;
        finstack_quant_valuations_core::instruments::pricing::term_fixings::validate_term_curve_tenor(
            forward_curve.as_ref(),
            self.index_tenor,
            self.id.as_str(),
        )?;

        let coupon_spec = SnowballCouponSpec::from_instrument(self);
        let notional = self.notional.amount();
        let mut prev_coupon = decimal_to_f64_nearest(prefix.prev_coupon);
        let mut initial_cash_t0 = 0.0;
        let mut initial_pending: Vec<PreFixedPayment> = Vec::new();
        for fixed in &prefix.payable_coupons {
            if fixed.period.payment_date == as_of {
                initial_cash_t0 += fixed.amount.amount();
            } else {
                initial_pending.push(PreFixedPayment {
                    period_index: fixed.period_index,
                    payment_date: fixed.period.payment_date,
                    coupon: Some(fixed.amount.amount()),
                    principal: None,
                    from_origin_fixing: false,
                });
            }
        }

        // Handle an unpublished same-day fixing at `fixing_date == as_of` as a
        // time-zero forward projection (preserving origin fixing behavior).
        let mut first_stochastic_idx = prefix.processed_periods;
        while first_stochastic_idx < periods.len()
            && periods[first_stochastic_idx].fixing_date == as_of
        {
            let period = &periods[first_stochastic_idx];
            let accrual_fraction =
                period_accrual_fraction("Snowball", &self.id, self.day_count, period)?;
            let floating_rate = projected_period_forward(
                "Snowball",
                &self.id,
                forward_curve.as_ref(),
                self.day_count,
                period,
            )?;
            let coupon_rate = coupon_spec.compute_coupon(floating_rate, prev_coupon);
            let coupon_amount = coupon_rate * accrual_fraction * notional;
            prev_coupon = coupon_rate;
            let is_last = first_stochastic_idx + 1 == periods.len();
            if period.payment_date == as_of {
                if PaymentDisposition::payable(None, period.payment_date, as_of)? {
                    initial_cash_t0 += coupon_amount;
                }
            } else {
                initial_pending.push(PreFixedPayment {
                    period_index: first_stochastic_idx,
                    payment_date: period.payment_date,
                    coupon: Some(coupon_amount),
                    principal: is_last.then_some(notional),
                    from_origin_fixing: true,
                });
            }
            first_stochastic_idx += 1;
        }

        // Branch 2: No future stochastic fixings remain (e.g., single-period note starting today).
        if first_stochastic_idx == periods.len() {
            let mut holder_pv = initial_cash_t0;
            for pending in &initial_pending {
                let df = discount_curve
                    .as_ref()
                    .df_between_dates(as_of, pending.payment_date)?;
                holder_pv +=
                    (pending.coupon.unwrap_or(0.0) + pending.principal.unwrap_or(0.0)) * df;
            }
            return Ok(MoneyEstimate::deterministic(Money::from_model_value(
                self.position.sign() * holder_pv,
                ccy,
            )?));
        }

        let hw_params = pricer.effective_hw_params(self, market, as_of)?;

        // Branch 3: Exact deterministic valuation at zero volatility (zero simulated work).
        if is_zero_volatility(&hw_params) {
            let mut holder_pv = initial_cash_t0;
            for pending in &initial_pending {
                let df = discount_curve
                    .as_ref()
                    .df_between_dates(as_of, pending.payment_date)?;
                holder_pv +=
                    (pending.coupon.unwrap_or(0.0) + pending.principal.unwrap_or(0.0)) * df;
            }
            for (idx, period) in periods.iter().enumerate().skip(first_stochastic_idx) {
                let accrual_fraction =
                    period_accrual_fraction("Snowball", &self.id, self.day_count, period)?;
                let floating_rate = projected_period_forward(
                    "Snowball",
                    &self.id,
                    forward_curve.as_ref(),
                    self.day_count,
                    period,
                )?;
                let coupon_rate = coupon_spec.compute_coupon(floating_rate, prev_coupon);
                let coupon_amount = coupon_rate * accrual_fraction * notional;
                prev_coupon = coupon_rate;
                let df = discount_curve
                    .as_ref()
                    .df_between_dates(as_of, period.payment_date)?;
                holder_pv += coupon_amount * df;
                if idx + 1 == periods.len() && principal_payable {
                    holder_pv += notional * df;
                }
            }
            return Ok(MoneyEstimate::deterministic(Money::from_model_value(
                self.position.sign() * holder_pv,
                ccy,
            )?));
        }

        // Branch 4: Live Hull-White 1F Monte Carlo simulation.
        let prepared = build_note_schedule(
            self,
            pricer,
            NoteScheduleInputs {
                label: Self::LABEL,
                id: &self.id,
                discount_curve_id: &self.discount_curve_id,
                forward_curve_id: &self.forward_curve_id,
                index_tenor: self.index_tenor,
                day_count: self.day_count,
                periods: &periods,
                first_stochastic_idx,
                initial_cash_t0,
                initial_pending,
            },
            market,
            as_of,
        )?;
        run_hw1f_note_mc(
            &self.discount_curve_id,
            ccy,
            self.position,
            market,
            as_of,
            prepared,
            |total_periods, nodes, cash_t0, pending| {
                SnowballPayoff::new(
                    coupon_spec,
                    notional,
                    prev_coupon,
                    total_periods,
                    nodes,
                    cash_t0,
                    pending,
                )
            },
        )
    }
}

#[cfg(test)]
#[path = "tests/pricer.rs"]
mod tests;
