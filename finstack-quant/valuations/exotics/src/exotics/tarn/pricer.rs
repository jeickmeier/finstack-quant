//! Hull-White 1F Monte Carlo pricer for TARNs.

use crate::exotics::hw1f_note::{
    Hw1fNote, Hw1fNotePricer, NodeAction, NoteScheduleInputs, PathwiseCouponLedger,
    PreFixedPayment, ScheduledFixing, build_note_schedule, is_zero_volatility,
    period_accrual_fraction, projected_period_forward, run_hw1f_note_mc, zero_estimate,
};
use crate::exotics::tarn::Tarn;
use crate::exotics::tarn::types::{TargetTracker, tarn_candidate_coupon_decimal};
use finstack_quant_core::dates::Date;
use finstack_quant_core::decimal::f64_to_decimal;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_core::{Error, Result};
use finstack_quant_models::monte_carlo::results::MoneyEstimate;
use finstack_quant_models::monte_carlo::traits::{PathState, Payoff};
use finstack_quant_valuations_core::instruments::PaymentDisposition;
use finstack_quant_valuations_core::instruments::pricing_overrides::ModelConfig;
use finstack_quant_valuations_core::pricer::InstrumentType;
use rust_decimal::Decimal;
use std::sync::Arc;

/// Exact Decimal contractual terms carried by each TARN path payoff.
#[derive(Debug, Clone, Copy)]
struct TarnPayoffTerms {
    fixed_rate: Decimal,
    coupon_floor: Decimal,
    notional: Money,
}

/// Path-local TARN payoff accumulator.
///
/// The immutable node schedule is shared across all simulated paths via `Arc`.
/// Candidate coupon fractions, target truncation, and notional multiplication
/// all run in exact [`Decimal`] / [`Money`] arithmetic.
#[derive(Debug, Clone)]
struct TarnPayoff {
    terms: TarnPayoffTerms,
    tracker: TargetTracker,
    ledger: PathwiseCouponLedger,
}

impl TarnPayoff {
    fn new(
        terms: TarnPayoffTerms,
        tracker: TargetTracker,
        total_periods: usize,
        nodes: Arc<[NodeAction]>,
        initial_cash_t0: f64,
        initial_pending: Arc<[PreFixedPayment]>,
    ) -> Self {
        let initial_redeemed = tracker.is_knocked_out();
        Self {
            terms,
            tracker,
            ledger: PathwiseCouponLedger::new(
                total_periods,
                nodes,
                initial_cash_t0,
                initial_pending,
                initial_redeemed,
            ),
        }
    }

    fn settle_fixing(
        terms: TarnPayoffTerms,
        tracker: &mut TargetTracker,
        ledger: &mut PathwiseCouponLedger,
        fixing: ScheduledFixing,
        short_rate: f64,
    ) -> Result<()> {
        let floating_rate = fixing.forward_coeffs.simple_forward(short_rate)?;
        let floating_dec = f64_to_decimal(floating_rate)?;
        let accrual_dec = f64_to_decimal(fixing.accrual_fraction)?;
        let candidate = tarn_candidate_coupon_decimal(
            terms.fixed_rate,
            terms.coupon_floor,
            floating_dec,
            accrual_dec,
        )?;
        let actual_coupon = tracker.add_coupon(candidate)?;
        let coupon_money = terms.notional.checked_mul(actual_coupon)?;
        let reached = tracker.is_knocked_out();
        let reached_value = reached.then(|| tracker.cumulative_f64());

        ledger.schedule_period_payment(
            fixing,
            coupon_money.amount(),
            terms.notional.amount(),
            reached,
            reached_value,
        );
        Ok(())
    }
}

impl Payoff for TarnPayoff {
    fn observes_short_rate(&self) -> bool {
        self.ledger.observes_short_rate()
    }

    fn on_event(&mut self, state: &mut PathState) -> Result<()> {
        let terms = self.terms;
        let tracker = &mut self.tracker;
        self.ledger.step_node(state, |ledger, fixing, short_rate| {
            Self::settle_fixing(terms, tracker, ledger, fixing, short_rate)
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

    fn economic_end(&self) -> Option<usize> {
        self.ledger.redemption_step
    }

    fn snapshot(&self, _currency: finstack_quant_core::currency::Currency) -> Result<Option<f64>> {
        Ok(Some(self.ledger.discounted_pv))
    }

    fn value(&self, currency: finstack_quant_core::currency::Currency) -> Result<Money> {
        self.ledger.value(currency)
    }

    fn reset(&mut self) {
        self.tracker.reset();
        self.ledger.reset();
    }
}

/// TARN pricer using short-rate paths from the shared HW1F Monte Carlo harness.
pub type TarnPricer = Hw1fNotePricer<Tarn>;

impl Hw1fNote for Tarn {
    const INSTRUMENT_TYPE: InstrumentType = InstrumentType::Tarn;
    const LABEL: &'static str = "TARN";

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
        pricer: &TarnPricer,
        market: &MarketContext,
        as_of: Date,
    ) -> Result<MoneyEstimate> {
        self.validate()?;
        let ccy = self.notional.currency();
        let periods = self.resolved_periods()?;

        // Branch 1: Zero-target deterministic shortcut (TARN-TARGET Clause 3).
        // Schedules par at the first contractual coupon payment with zero
        // interest, requiring no fixing, forward curve, or simulated work.
        if self.target_coupon.is_zero() {
            let first_due = periods[0].payment_date;
            if !PaymentDisposition::payable(self.principal_status, first_due, as_of)? {
                return Ok(zero_estimate(ccy));
            }
            let df = if first_due == as_of {
                1.0
            } else {
                market
                    .get_discounting(self.discount_curve_id.as_ref())?
                    .df_between_dates(as_of, first_due)?
            };
            let pv = self.position.sign() * self.notional.amount() * df;
            return Ok(MoneyEstimate::deterministic(Money::from_model_value(
                pv, ccy,
            )?));
        }

        let prefix = self.resolve_seasoned_prefix(&periods, market, as_of)?;

        // Branch 2: Target already reached or all fixings authorized in seasoned state.
        if prefix.triggered_period.is_some() || prefix.processed_periods == periods.len() {
            let redemption_idx = prefix.triggered_period.unwrap_or(periods.len() - 1);
            let redemption_due = periods[redemption_idx].payment_date;
            let principal_payable =
                PaymentDisposition::payable(self.principal_status, redemption_due, as_of)?;
            if !principal_payable && prefix.payable_coupons.is_empty() {
                return Ok(zero_estimate(ccy));
            }
            let needs_curve = (principal_payable && redemption_due > as_of)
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
                holder_pv += self.notional.amount() * df_at(redemption_due)?;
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

        let mut tracker =
            TargetTracker::with_initial(self.target_coupon, prefix.cumulative_coupon, false);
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

        // Handle an unpublished same-day fixing at `fixing_date == as_of` deterministically.
        let mut first_stochastic_idx = prefix.processed_periods;
        while !tracker.is_knocked_out()
            && first_stochastic_idx < periods.len()
            && periods[first_stochastic_idx].fixing_date == as_of
        {
            let period = &periods[first_stochastic_idx];
            let accrual_fraction =
                period_accrual_fraction("TARN", &self.id, self.day_count, period)?;
            let floating_rate = projected_period_forward(
                "TARN",
                &self.id,
                forward_curve.as_ref(),
                self.day_count,
                period,
            )?;
            let candidate = tarn_candidate_coupon_decimal(
                self.fixed_rate,
                self.coupon_floor,
                f64_to_decimal(floating_rate)?,
                f64_to_decimal(accrual_fraction)?,
            )?;
            let actual = tracker.add_coupon(candidate)?;
            let coupon_money = self.notional.checked_mul(actual)?;
            let redeems_here =
                tracker.is_knocked_out() || first_stochastic_idx + 1 == periods.len();
            if period.payment_date == as_of {
                if PaymentDisposition::payable(None, period.payment_date, as_of)? {
                    initial_cash_t0 += coupon_money.amount();
                }
                if redeems_here
                    && PaymentDisposition::payable(
                        self.principal_status,
                        period.payment_date,
                        as_of,
                    )?
                {
                    initial_cash_t0 += self.notional.amount();
                }
            } else {
                initial_pending.push(PreFixedPayment {
                    period_index: first_stochastic_idx,
                    payment_date: period.payment_date,
                    coupon: Some(coupon_money.amount()),
                    principal: redeems_here.then_some(self.notional.amount()),
                    from_origin_fixing: true,
                });
            }
            first_stochastic_idx += 1;
        }

        // Branch 3: Target already triggered at origin or no future stochastic fixings remain.
        if tracker.is_knocked_out() || first_stochastic_idx == periods.len() {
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

        // Branch 4: Exact deterministic valuation at zero volatility (zero simulated work).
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
                if tracker.is_knocked_out() {
                    break;
                }
                let accrual_fraction =
                    period_accrual_fraction("TARN", &self.id, self.day_count, period)?;
                let floating_rate = projected_period_forward(
                    "TARN",
                    &self.id,
                    forward_curve.as_ref(),
                    self.day_count,
                    period,
                )?;
                let candidate = tarn_candidate_coupon_decimal(
                    self.fixed_rate,
                    self.coupon_floor,
                    f64_to_decimal(floating_rate)?,
                    f64_to_decimal(accrual_fraction)?,
                )?;
                let actual = tracker.add_coupon(candidate)?;
                let coupon_money = self.notional.checked_mul(actual)?;
                let redeems_here = tracker.is_knocked_out() || idx + 1 == periods.len();
                let df = discount_curve
                    .as_ref()
                    .df_between_dates(as_of, period.payment_date)?;
                holder_pv += coupon_money.amount() * df;
                if redeems_here {
                    holder_pv += self.notional.amount() * df;
                }
            }
            return Ok(MoneyEstimate::deterministic(Money::from_model_value(
                self.position.sign() * holder_pv,
                ccy,
            )?));
        }

        // Branch 5: Live Hull-White 1F Monte Carlo simulation.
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
        let terms = TarnPayoffTerms {
            fixed_rate: self.fixed_rate,
            coupon_floor: self.coupon_floor,
            notional: self.notional,
        };
        let initial_tracker =
            TargetTracker::with_initial(self.target_coupon, tracker.cumulative(), false);
        run_hw1f_note_mc(
            &self.discount_curve_id,
            ccy,
            self.position,
            market,
            as_of,
            prepared,
            |total_periods, nodes, cash_t0, pending| {
                TarnPayoff::new(
                    terms,
                    initial_tracker.clone(),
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

#[cfg(test)]
mod target_tracker_tests {
    use super::*;

    #[test]
    fn tarn_knockout_exact_target() {
        let mut tracker = TargetTracker::new(Decimal::new(10, 2));
        let c1 = tracker.add_coupon(Decimal::new(5, 2)).expect("c1");
        assert_eq!(c1, Decimal::new(5, 2));
        assert!(!tracker.is_knocked_out());

        let c2 = tracker.add_coupon(Decimal::new(5, 2)).expect("c2");
        assert_eq!(c2, Decimal::new(5, 2));
        assert!(tracker.is_knocked_out());
    }

    #[test]
    fn tarn_knockout_decimal_exact_no_binary64_drift() {
        // In binary64, 0.1 + 0.2 == 0.30000000000000004 > 0.3; with exact
        // Decimal entitlement, 0.1 + 0.2 == 0.3 triggers on exact equality
        // with zero residual drift.
        let mut tracker = TargetTracker::new(Decimal::new(3, 1));
        let c1 = tracker.add_coupon(Decimal::new(1, 1)).expect("c1");
        assert_eq!(c1, Decimal::new(1, 1));
        assert!(!tracker.is_knocked_out());
        let c2 = tracker.add_coupon(Decimal::new(2, 1)).expect("c2");
        assert_eq!(c2, Decimal::new(2, 1));
        assert!(tracker.is_knocked_out());
        assert_eq!(tracker.cumulative(), Decimal::new(3, 1));
    }

    #[test]
    fn tarn_knockout_mid_period() {
        let mut tracker = TargetTracker::new(Decimal::new(10, 2));
        let c1 = tracker.add_coupon(Decimal::new(6, 2)).expect("c1");
        assert_eq!(c1, Decimal::new(6, 2));
        assert!(!tracker.is_knocked_out());

        // Next coupon would overshoot: 0.06 + 0.07 = 0.13 > 0.10
        let c2 = tracker.add_coupon(Decimal::new(7, 2)).expect("c2");
        assert_eq!(c2, Decimal::new(4, 2));
        assert!(tracker.is_knocked_out());
    }

    #[test]
    fn tarn_no_coupon_after_knockout() {
        let mut tracker = TargetTracker::new(Decimal::new(5, 2));
        tracker.add_coupon(Decimal::new(5, 2)).expect("c1");
        assert!(tracker.is_knocked_out());

        let c = tracker.add_coupon(Decimal::new(3, 2)).expect("c2");
        assert_eq!(c, Decimal::ZERO);
    }

    #[test]
    fn reset_clears_to_initial_state() {
        let mut tracker =
            TargetTracker::with_initial(Decimal::new(10, 2), Decimal::new(2, 2), false);
        tracker.add_coupon(Decimal::new(8, 2)).expect("c1");
        assert!(tracker.is_knocked_out());

        tracker.reset();
        assert!(!tracker.is_knocked_out());
        assert_eq!(tracker.cumulative(), Decimal::new(2, 2));
        assert_eq!(
            tracker.add_coupon(Decimal::new(5, 2)).expect("c1"),
            Decimal::new(5, 2)
        );
        assert_eq!(
            tracker.add_coupon(Decimal::new(5, 2)).expect("c2"),
            Decimal::new(3, 2)
        );
        assert!(tracker.is_knocked_out());
    }
}
