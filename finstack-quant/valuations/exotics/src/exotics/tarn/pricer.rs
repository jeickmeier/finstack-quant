//! Hull-White 1F Monte Carlo pricer for TARNs.

use crate::exotics::hw1f_note::{
    Hw1fNote, Hw1fNotePricer, InAdvanceNoteSpec, PathwiseCouponLedger,
    build_in_advance_coupon_schedule, run_hw1f_coupon_mc, zero_estimate,
};
use crate::exotics::tarn::Tarn;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::InstrumentId;
use finstack_quant_models::monte_carlo::results::MoneyEstimate;
use finstack_quant_models::monte_carlo::traits::{PathState, Payoff};
use finstack_quant_models::rates::hw1f::CouponEvent;
use finstack_quant_valuations_core::instruments::pricing_overrides::ModelConfig;
use finstack_quant_valuations_core::pricer::InstrumentType;
use std::sync::Arc;

use rust_decimal::Decimal;
use rust_decimal::prelude::{FromPrimitive, ToPrimitive};

/// Exact Decimal TARN coupon entitlement ledger (fractions of notional).
///
/// Tracks cumulative earned coupon entitlement against the target without
/// binary64 rounding drift (accepted `TARN-TARGET` Clauses 1–2).
#[derive(Debug, Clone)]
struct TargetTracker {
    cumulative_coupon: Decimal,
    target: Decimal,
    knocked_out: bool,
}

impl TargetTracker {
    fn new(target: Decimal) -> Self {
        Self {
            cumulative_coupon: Decimal::ZERO,
            target,
            knocked_out: false,
        }
    }

    #[cfg(test)]
    fn try_new(target: f64) -> Result<Self> {
        let target_dec = Decimal::from_f64(target).ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "TARN target_coupon ({target}) is not exactly representable as Decimal"
            ))
        })?;
        Ok(Self::new(target_dec))
    }

    fn add_coupon(&mut self, coupon: f64) -> Result<f64> {
        if self.knocked_out {
            return Ok(0.0);
        }
        let coupon_dec = Decimal::from_f64(coupon).ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "TARN candidate coupon ({coupon}) is not representable as Decimal"
            ))
        })?;
        let remaining = self
            .target
            .checked_sub(self.cumulative_coupon)
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "TARN remaining target subtraction overflowed Decimal".to_string(),
                )
            })?;
        let actual = if coupon_dec >= remaining {
            self.knocked_out = true;
            remaining.max(Decimal::ZERO)
        } else {
            coupon_dec
        };
        self.cumulative_coupon = self.cumulative_coupon.checked_add(actual).ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "TARN cumulative coupon addition overflowed Decimal".to_string(),
            )
        })?;
        actual.to_f64().ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "TARN credited coupon is not representable as f64".to_string(),
            )
        })
    }

    fn cumulative_f64(&self) -> Result<f64> {
        self.cumulative_coupon.to_f64().ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "TARN cumulative coupon is not representable as f64".to_string(),
            )
        })
    }

    fn is_knocked_out(&self) -> bool {
        self.knocked_out
    }

    fn reset(&mut self) {
        self.cumulative_coupon = Decimal::ZERO;
        self.knocked_out = false;
    }
}

/// Path-local TARN payoff accumulator.
///
/// The immutable coupon-event schedule is shared across all simulated paths
/// via `Arc`, so per-path payoff clones only bump the reference count instead
/// of deep-copying the event vector.
#[derive(Debug, Clone)]
struct TarnPayoff {
    fixed_rate: f64,
    coupon_floor: f64,
    notional: f64,
    tracker: TargetTracker,
    ledger: PathwiseCouponLedger,
}

impl TarnPayoff {
    fn new(
        fixed_rate: f64,
        coupon_floor: f64,
        target_coupon: Decimal,
        notional: f64,
        events: Arc<[CouponEvent]>,
        pathwise: bool,
    ) -> Self {
        Self {
            fixed_rate,
            coupon_floor,
            notional,
            tracker: TargetTracker::new(target_coupon),
            ledger: PathwiseCouponLedger::new(events, pathwise),
        }
    }

    fn settle_event(
        fixed_rate: f64,
        coupon_floor: f64,
        notional: f64,
        tracker: &mut TargetTracker,
        ledger: &mut PathwiseCouponLedger,
        event: CouponEvent,
        short_rate: f64,
    ) -> Result<()> {
        let floating_rate = event.forward_coeffs.simple_forward(short_rate)?;
        let coupon_rate = (fixed_rate - floating_rate).max(coupon_floor);
        let period_coupon = coupon_rate * event.accrual_fraction;
        let actual_coupon = tracker.add_coupon(period_coupon)?;

        ledger.settle_coupon(
            actual_coupon * notional,
            notional,
            event.discount_factor,
            tracker.is_knocked_out(),
        );
        Ok(())
    }

    /// Settle every coupon deterministically (no Monte-Carlo path), for a
    /// schedule whose coupons are all already seasoned.
    fn settle_all_seasoned(&mut self) -> Result<()> {
        let fixed_rate = self.fixed_rate;
        let coupon_floor = self.coupon_floor;
        let notional = self.notional;
        let tracker = &mut self.tracker;
        self.ledger.drain_seasoned(|ledger, event, short_rate| {
            Self::settle_event(
                fixed_rate,
                coupon_floor,
                notional,
                tracker,
                ledger,
                event,
                short_rate,
            )
        })
    }
}

impl Payoff for TarnPayoff {
    fn observes_short_rate(&self) -> bool {
        self.ledger.observes_short_rate()
    }

    fn on_event(&mut self, state: &mut PathState) -> finstack_quant_core::Result<()> {
        let fixed_rate = self.fixed_rate;
        let coupon_floor = self.coupon_floor;
        let notional = self.notional;
        let tracker = &mut self.tracker;
        self.ledger.step_event(state, |ledger, event, short_rate| {
            Self::settle_event(
                fixed_rate,
                coupon_floor,
                notional,
                tracker,
                ledger,
                event,
                short_rate,
            )
        })
    }

    fn capture(
        &self,
        state: &PathState,
        currency: finstack_quant_core::currency::Currency,
        path: &mut finstack_quant_models::monte_carlo::traits::PayoffCapture<'_>,
    ) -> finstack_quant_core::Result<()> {
        let target = if self.tracker.is_knocked_out() {
            Some(self.tracker.cumulative_f64()?)
        } else {
            None
        };
        self.ledger.capture(state, currency, path, target)
    }

    fn economic_end(&self) -> Option<usize> {
        self.ledger.redemption_step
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
            "Seasoned TARN '{}' requires realized cumulative coupon, knockout/redemption state, and historical fixings; pricing without that state is not supported",
            self.id
        );
        let Some(prepared) =
            build_in_advance_coupon_schedule(self, pricer, &spec, market, as_of, &seasoned_msg)?
        else {
            return Ok(zero_estimate(self.notional.currency()));
        };

        let fixed_rate = self.fixed_rate.as_f64();
        let coupon_floor = self.coupon_floor;
        let target_coupon = Decimal::from_f64(self.target_coupon).ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "TARN target_coupon ({}) is not representable as Decimal",
                self.target_coupon
            ))
        })?;
        let notional = self.notional.amount();
        run_hw1f_coupon_mc(
            &spec,
            market,
            as_of,
            prepared,
            |events, pathwise| {
                TarnPayoff::new(
                    fixed_rate,
                    coupon_floor,
                    target_coupon,
                    notional,
                    events,
                    pathwise,
                )
            },
            TarnPayoff::settle_all_seasoned,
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
        let mut tracker = TargetTracker::try_new(0.10).expect("decimal target");
        let c1 = tracker.add_coupon(0.05).expect("c1");
        assert!((c1 - 0.05).abs() < 1e-12);
        assert!(!tracker.is_knocked_out());

        let c2 = tracker.add_coupon(0.05).expect("c2");
        assert!((c2 - 0.05).abs() < 1e-12);
        assert!(tracker.is_knocked_out());
    }

    #[test]
    fn tarn_knockout_decimal_exact_no_binary64_drift() {
        // In binary64, 0.1 + 0.2 == 0.30000000000000004 > 0.3; with exact
        // Decimal entitlement, 0.1 + 0.2 == 0.3 triggers on exact equality
        // with zero residual drift.
        let mut tracker = TargetTracker::try_new(0.3).expect("decimal target");
        let c1 = tracker.add_coupon(0.1).expect("c1");
        assert_eq!(c1, 0.1);
        assert!(!tracker.is_knocked_out());
        let c2 = tracker.add_coupon(0.2).expect("c2");
        assert_eq!(c2, 0.2);
        assert!(tracker.is_knocked_out());
        assert_eq!(tracker.cumulative_coupon, Decimal::new(3, 1));
    }

    #[test]
    fn tarn_knockout_mid_period() {
        let mut tracker = TargetTracker::try_new(0.10).expect("decimal target");
        let c1 = tracker.add_coupon(0.06).expect("c1");
        assert!((c1 - 0.06).abs() < 1e-12);
        assert!(!tracker.is_knocked_out());

        // Next coupon would overshoot: 0.06 + 0.07 = 0.13 > 0.10
        let c2 = tracker.add_coupon(0.07).expect("c2");
        assert!((c2 - 0.04).abs() < 1e-12); // capped to remaining
        assert!(tracker.is_knocked_out());
    }

    #[test]
    fn tarn_no_coupon_after_knockout() {
        let mut tracker = TargetTracker::try_new(0.05).expect("decimal target");
        tracker.add_coupon(0.05).expect("c1");
        assert!(tracker.is_knocked_out());

        let c = tracker.add_coupon(0.03).expect("c2");
        assert!((c).abs() < 1e-12);
    }

    #[test]
    fn reset_clears_state() {
        let mut tracker = TargetTracker::try_new(0.10).expect("decimal target");
        tracker.add_coupon(0.10).expect("c1");
        assert!(tracker.is_knocked_out());

        tracker.reset();
        assert!(!tracker.is_knocked_out());
        assert!((tracker.add_coupon(0.06).expect("c1") - 0.06).abs() < 1e-12);
        assert!((tracker.add_coupon(0.06).expect("c2") - 0.04).abs() < 1e-12);
        assert!(tracker.is_knocked_out());
    }
}
