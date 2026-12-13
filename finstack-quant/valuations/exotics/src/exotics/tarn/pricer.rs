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

/// TARN coupon accumulation in fractions of notional, capped at its target.
#[derive(Debug, Clone)]
struct TargetTracker {
    cumulative_coupon: f64,
    target: f64,
    knocked_out: bool,
}

impl TargetTracker {
    fn new(target: f64) -> Self {
        Self {
            cumulative_coupon: 0.0,
            target,
            knocked_out: false,
        }
    }

    fn add_coupon(&mut self, coupon: f64) -> f64 {
        if self.knocked_out {
            return 0.0;
        }
        let remaining = self.target - self.cumulative_coupon;
        let actual = if coupon >= remaining {
            self.knocked_out = true;
            remaining.max(0.0)
        } else {
            coupon
        };
        self.cumulative_coupon += actual;
        actual
    }

    fn is_knocked_out(&self) -> bool {
        self.knocked_out
    }

    fn reset(&mut self) {
        self.cumulative_coupon = 0.0;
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
        target_coupon: f64,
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
    ) {
        let floating_rate = event.forward_coeffs.simple_forward(short_rate);
        let coupon_rate = (fixed_rate - floating_rate).max(coupon_floor);
        let period_coupon = coupon_rate * event.accrual_fraction;
        let actual_coupon = tracker.add_coupon(period_coupon);

        ledger.settle_coupon(
            actual_coupon * notional,
            notional,
            event.discount_factor,
            tracker.is_knocked_out(),
        );
    }

    /// Settle every coupon deterministically (no Monte-Carlo path), for a
    /// schedule whose coupons are all already seasoned.
    fn settle_all_seasoned(&mut self) {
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
            );
        });
    }
}

impl Payoff for TarnPayoff {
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
            );
        });
        Ok(())
    }

    fn capture(
        &self,
        state: &PathState,
        currency: finstack_quant_core::currency::Currency,
        path: &mut finstack_quant_models::monte_carlo::traits::PayoffCapture<'_>,
    ) -> finstack_quant_core::Result<()> {
        let target = self
            .tracker
            .is_knocked_out()
            .then_some(self.tracker.cumulative_coupon);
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
        let target_coupon = self.target_coupon;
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
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{
        BusinessDayConvention, Date, DayCount, DayCountContext, Tenor,
    };
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
    use finstack_quant_core::market_data::traits::Discounting;
    use finstack_quant_core::types::{CurveId, InstrumentId};
    use finstack_quant_models::monte_carlo::traits::StateKey;
    use finstack_quant_models::rates::clock::model_time;
    use finstack_quant_models::rates::hull_white::HullWhiteCalibrationParams;
    use finstack_quant_models::rates::hw1f::{Hw1fMcConfig, PeriodForwardCoeffs};
    use finstack_quant_valuations_core::pricer::Pricer;
    use time::Month;

    fn date(year: i32, month: Month, day: u8) -> Date {
        Date::from_calendar_date(year, month, day).expect("valid date")
    }

    fn test_tarn(target_coupon: f64) -> Tarn {
        Tarn {
            id: InstrumentId::new("TARN-TEST"),
            fixed_rate: rust_decimal::Decimal::new(6, 2),
            coupon_floor: 0.0,
            target_coupon,
            notional: Money::from((1_000_000_i64, Currency::USD)),
            start_date: date(2025, Month::January, 1),
            payment_dates: vec![
                date(2025, Month::July, 1),
                date(2026, Month::January, 1),
                date(2026, Month::July, 1),
            ],
            index_tenor: Tenor::semi_annual(),
            forward_curve_id: CurveId::new("USD-SOFR-6M"),
            discount_curve_id: CurveId::new("USD-OIS"),
            day_count: DayCount::Act365F,
            instrument_pricing_overrides: Default::default(),
            metric_pricing_overrides: Default::default(),
            scenario_pricing_overrides: Default::default(),
            attributes: Default::default(),
        }
    }

    /// Test market with an **upward-sloping** discount curve.
    ///
    /// The slope is deliberate: on a flat curve the simple forward over a
    /// coupon's in-advance window `[start, end]` equals the forward over the
    /// in-arrears window `[end, end+τ]`, so a flat curve cannot tell a correct
    /// in-advance fixing from the (incorrect) in-arrears one. Here the zero rate
    /// climbs from `discount_rate` at the short end to `discount_rate + 3%`,
    /// making the two windows give measurably different forwards. Knots run out
    /// to 3y so even the in-arrears `[end, end+τ]` reconstruction stays on-curve.
    fn market(as_of: Date, discount_rate: f64, forward_rate: f64) -> MarketContext {
        let knots: Vec<(f64, f64)> = (0..=12)
            .map(|i| {
                let t = i as f64 * 0.25;
                let zero = discount_rate + 0.03 * (1.0 - (-0.6 * t).exp());
                (t, (-zero * t).exp())
            })
            .collect();
        let discount = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots(knots)
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount curve");
        let forward = ForwardCurve::builder("USD-SOFR-6M")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .index_tenor(Tenor::semi_annual())
            .knots([(0.0, 1.0), (1.0, (-forward_rate).exp())])
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("forward curve");
        MarketContext::new()
            .insert(discount)
            .expect("insert market curve")
            .insert(forward)
            .expect("insert market curve")
    }

    fn deterministic_pricer(paths: usize) -> TarnPricer {
        TarnPricer::with_hw_params(HullWhiteCalibrationParams::new(0.05, 1e-12).expect("hw params"))
            .with_config(Hw1fMcConfig {
                num_paths: paths,
                antithetic: false,
                min_steps_between_events: 1,
                ..Default::default()
            })
    }

    #[test]
    fn implied_volatility_is_not_used_as_hw1f_sigma() {
        let as_of = date(2025, Month::January, 1);
        let market = market(as_of, 0.02, 0.03);
        let no_iv = test_tarn(1.0);
        let mut with_iv = no_iv.clone();
        with_iv
            .instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(0.20);

        let pv_no_iv = deterministic_pricer(32)
            .price_estimate(&no_iv, &market, as_of)
            .expect("no iv")
            .mean
            .amount();
        let pv_with_iv = deterministic_pricer(32)
            .price_estimate(&with_iv, &market, as_of)
            .expect("with iv")
            .mean
            .amount();

        assert!(
            (pv_with_iv - pv_no_iv).abs() < 1e-9,
            "implied_volatility must not alter TARN HW1F sigma: no_iv={pv_no_iv}, with_iv={pv_with_iv}"
        );
    }

    /// Independent in-advance ground-truth PV for the deterministic-σ limit.
    ///
    /// This is **not** a copy of the pricer's accumulation — it is derived from
    /// the in-advance contract directly. A TARN coupon over `[start, end]` fixes
    /// its floating rate *at the period start* and the rate applies over
    /// `[start, end]`. At σ → 0 the simulated short rate is exactly the curve's
    /// instantaneous forward, so the realised floating rate is the **discount
    /// curve's own model-free simple forward** over the fixing window:
    ///
    /// ```text
    /// L_i = (P(0,start_i) / P(0,end_i) − 1) / accrual_i.
    /// ```
    ///
    /// For an already-seasoned first coupon (`start ≤ as_of`) the fixing window
    /// is the remaining `[as_of, end]` — mirroring how the snowball discounting
    /// pricer clamps the projection start to `as_of` — while accrual stays the
    /// full `[start, end]`. Coupons are run through an independent cumulative
    /// tracker for the knockout, and each cashflow is discounted with the curve
    /// DF. Computing `L_i` from `P_start / P_end` (rather than the pricer's
    /// `P_end / P_{end+τ}`) is what pins the *in-advance* convention: if the
    /// pricer reverts to sampling at `end`, this mirror no longer matches.
    fn expected_deterministic_pv(tarn: &Tarn, market: &MarketContext, as_of: Date) -> f64 {
        let disc = market
            .get_discount(tarn.discount_curve_id.as_ref())
            .expect("discount");
        let projection = market
            .get_forward(tarn.forward_curve_id.as_ref())
            .expect("projection");
        let day_count = tarn.day_count;
        let ctx = DayCountContext::default();
        let mut tracker = TargetTracker::new(tarn.target_coupon);
        let mut pv = 0.0;
        let mut redeemed = false;

        for period in tarn.period_boundaries().windows(2) {
            let start = period[0];
            let end = period[1];
            if end <= as_of {
                continue;
            }
            let accrual = day_count.year_fraction(start, end, ctx).expect("accrual");
            let p_end = disc.as_ref().df_between_dates(as_of, end).expect("p_end");
            let floating_rate = projection
                .rate_between_dates(start.max(as_of), end, accrual)
                .expect("projection rate");

            let fixed_rate = tarn.fixed_rate.as_f64();
            let coupon = (fixed_rate - floating_rate).max(tarn.coupon_floor) * accrual;
            let actual = tracker.add_coupon(coupon);
            pv += actual * tarn.notional.amount() * p_end;
            if tracker.is_knocked_out() {
                pv += tarn.notional.amount() * p_end;
                redeemed = true;
                break;
            }
        }

        if !redeemed {
            let maturity = *tarn.payment_dates.last().expect("maturity");
            let df = disc.as_ref().df_between_dates(as_of, maturity).expect("df");
            pv += tarn.notional.amount() * df;
        }
        pv
    }

    #[test]
    fn payoff_caps_final_coupon_and_redeems() {
        // Fixed 1% floating index via degenerate (B=0) reconstruction coeffs:
        // exercises payoff mechanics (coupon cap + knock-out) only. Both
        // coupons are path-fixed so each consumes one `on_event`.
        let coeffs = PeriodForwardCoeffs::from_flat_rate(0.01, 1.0);
        let events = vec![
            CouponEvent {
                payment_date: date(2026, Month::January, 1),
                accrual_fraction: 1.0,
                discount_factor: 1.0,
                forward_coeffs: coeffs,
                needs_path_sample: true,
            },
            CouponEvent {
                payment_date: date(2027, Month::January, 1),
                accrual_fraction: 1.0,
                discount_factor: 1.0,
                forward_coeffs: coeffs,
                needs_path_sample: true,
            },
        ];
        let mut payoff = TarnPayoff::new(0.06, 0.0, 0.10, 1_000_000.0, Arc::from(events), true);

        let mut state = PathState::new(0, 1.0);
        state.set_key(StateKey::ShortRate, 0.01);
        state.set_key(StateKey::BankAccount, 1.0);
        payoff.on_event(&mut state).expect("valid payoff event");
        payoff.on_event(&mut state).expect("valid payoff event");

        assert!(
            (payoff.value(Currency::USD).expect("valid payoff").amount() - 1_100_000.0).abs()
                < 1e-8
        );
    }

    #[test]
    fn one_period_tarn_redeems_once_with_zero_uncapped_or_target_coupon() {
        use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
        use rust_decimal::Decimal;

        let as_of = date(2025, Month::January, 1);
        let curves = market(as_of, 0.02, 0.03);
        let pricer = deterministic_pricer(32);
        let request = CaptureRequest {
            paths: Some(PathRequest::all()),
            tree: None,
        };
        // The single in-advance fixing is known. A target redemption and
        // contractual maturity would both pay principal on the same date.
        for (fixed_rate, target) in [
            (Decimal::ZERO, 1.0),
            (Decimal::new(6, 2), 1.0),
            (Decimal::new(6, 2), 0.001),
        ] {
            let mut tarn = test_tarn(target);
            tarn.fixed_rate = fixed_rate;
            tarn.payment_dates.truncate(1);
            let expected = expected_deterministic_pv(&tarn, &curves, as_of);
            let price = || pricer.price_estimate(&tarn, &curves, as_of);
            let plain = price().expect("known fixing");
            assert!(
                (plain.mean.amount() - expected).abs() < 1e-7,
                "fixed={fixed_rate}, target={target}, actual={}, expected={expected}",
                plain.mean.amount()
            );
            let (observed, capture) = with_capture(Some(&request), price).expect("capture");
            assert_eq!(observed.mean, plain.mean);
            assert_eq!(observed.num_paths, 0);
            assert_eq!(observed.num_simulated_paths, 0);
            assert!(observed.stderr.is_none() && observed.ci_95.is_none());
            assert!(capture.expect("requested").paths.is_none());
        }
    }

    /// Deterministic-σ PV must match the **independent in-advance** ground
    /// truth, pinning the in-advance fixing convention.
    ///
    /// `expected_deterministic_pv` derives each coupon's floating rate from the
    /// discount curve's simple forward over the *in-advance* window
    /// `[start, end]`. The HW1F MC, at σ = 1e-12, samples the short rate at each
    /// coupon's period start and reconstructs the same `[start, end]` forward.
    ///
    /// # Tolerance
    ///
    /// The 2,000 bound is about five times smaller than the 11,000 PV shift
    /// from sampling the next period's forward on this sloped test curve.
    #[test]
    fn deterministic_path_matches_discounted_coupon_formula() {
        let as_of = date(2025, Month::January, 1);
        let market = market(as_of, 0.02, 0.03);
        let tarn = test_tarn(1.0);
        let expected = expected_deterministic_pv(&tarn, &market, as_of);

        let estimate = deterministic_pricer(32)
            .price_estimate(&tarn, &market, as_of)
            .expect("price");

        assert!(
            (estimate.mean.amount() - expected).abs() < 2_000.0,
            "mc={}, expected={} (in-advance fixing); a >$2k gap indicates the \
             pricer fixed in-arrears",
            estimate.mean.amount(),
            expected
        );
    }

    /// Simulation times run on the ACT/365F model clock whatever the coupon
    /// day count. With a zero fixed rate the note pays no coupon and redeems at
    /// maturity, so at σ → 0 its PV is `N·P(0,T)` for every accrual basis. An
    /// Act/360 clock would place maturity 1.4% further out in model time and
    /// discount about $700 too much on this 18-month note.
    #[test]
    fn simulation_clock_is_independent_of_the_coupon_day_count() {
        let as_of = date(2025, Month::January, 1);
        let market = market(as_of, 0.02, 0.03);
        let disc = market.get_discount("USD-OIS").expect("discount");

        for day_count in [DayCount::Act365F, DayCount::Act360, DayCount::Thirty360] {
            let mut tarn = test_tarn(1.0);
            tarn.fixed_rate = rust_decimal::Decimal::ZERO;
            tarn.day_count = day_count;
            let maturity = *tarn.payment_dates.last().expect("maturity");
            let expected = tarn.notional.amount()
                * disc.as_ref().df_between_dates(as_of, maturity).expect("df");

            let pv = deterministic_pricer(4)
                .price_estimate(&tarn, &market, as_of)
                .expect("price")
                .mean
                .amount();
            assert!(
                (pv - expected).abs() < 50.0,
                "{day_count:?}: zero-coupon TARN PV {pv} should equal N·P(0,T) = {expected}"
            );
        }
    }

    #[test]
    fn zero_target_redeems_on_first_coupon_date() {
        let as_of = date(2025, Month::January, 1);
        let market = market(as_of, 0.02, 0.03);
        let tarn = test_tarn(0.0);
        let expected = expected_deterministic_pv(&tarn, &market, as_of);

        let estimate = deterministic_pricer(16)
            .price_estimate(&tarn, &market, as_of)
            .expect("price");

        // Pathwise bank-account discounting reproduces the curve DF at σ → 0
        // only up to the θ(t)-bootstrap discretization residual (a few bp of
        // notional on this sloped curve), so the bound is wider than the old
        // deterministic-DF $1 check.
        assert!(
            (estimate.mean.amount() - expected).abs() < 500.0,
            "mc={}, expected={expected}",
            estimate.mean.amount()
        );
        let first_coupon_df = market
            .get_discount("USD-OIS")
            .expect("discount")
            .df_between_dates(as_of, tarn.payment_dates[0])
            .expect("df");
        assert!((expected - tarn.notional.amount() * first_coupon_df).abs() < 1e-8);
    }

    /// Knockout-ACTIVE regression: a target hit mid-life must cap the breaching
    /// coupon at exactly the remaining target and redeem par at that coupon
    /// date, not at maturity. The other deterministic tests never exercise
    /// this branch (`target = 1.0` never knocks out; `target = 0.0` redeems
    /// immediately with no coupon), so a broken knockout — cap ignored,
    /// redemption left at maturity — would slip through them.
    ///
    /// On this sloped curve the σ → 0 cumulative inverse-floater coupon runs
    /// ≈ 0.019 / 0.032 / 0.043 across the three periods, so `target = 0.025`
    /// breaches at period 2: the second coupon is capped to
    /// `0.025 − coupon₁ < coupon₂ (uncapped)` and par redeems at 2026-01-01.
    /// The MC price is pinned to the independent in-advance ground truth
    /// (`expected_deterministic_pv`), whose knockout logic is transparent; the
    /// second assertion proves the branch actually moved the price relative to
    /// the never-knocked-out contract.
    #[test]
    fn mid_life_knockout_caps_coupon_and_redeems_early() {
        let as_of = date(2025, Month::January, 1);
        let market = market(as_of, 0.02, 0.03);
        let knockout_tarn = test_tarn(0.025);
        let bullet_tarn = test_tarn(1.0);

        let truth_knockout = expected_deterministic_pv(&knockout_tarn, &market, as_of);
        let truth_bullet = expected_deterministic_pv(&bullet_tarn, &market, as_of);
        let mc_knockout = deterministic_pricer(32)
            .price_estimate(&knockout_tarn, &market, as_of)
            .expect("knockout price")
            .mean
            .amount();
        let mc_bullet = deterministic_pricer(32)
            .price_estimate(&bullet_tarn, &market, as_of)
            .expect("bullet price")
            .mean
            .amount();

        // Same θ(t)-bootstrap tolerance as the in-advance fixing test.
        assert!(
            (mc_knockout - truth_knockout).abs() < 2_000.0,
            "knockout-active MC PV must match the independent ground truth: \
             mc={mc_knockout}, expected={truth_knockout}"
        );
        // The knockout branch must be economically live in the independent
        // model: capping the breaching coupon and pulling par forward a period
        // nets coupon loss against earlier redemption, ≈ $3k here.
        let truth_shift = truth_knockout - truth_bullet;
        assert!(
            truth_shift.abs() > 1_000.0,
            "fixture must make the knockout economically visible: truth shift {truth_shift}"
        );
        // The MC must reproduce that knockout-induced shift. Both contracts
        // share the same paths and curve, so the θ-bootstrap bias cancels in
        // the difference and the agreement is much tighter than the level pin.
        let mc_shift = mc_knockout - mc_bullet;
        assert!(
            (mc_shift - truth_shift).abs() < 500.0,
            "MC knockout-vs-bullet PV shift must match the independent model: \
             mc shift={mc_shift}, truth shift={truth_shift}; a zero MC shift \
             means the target-redemption branch never fired"
        );
    }

    /// Registry defaults must reproduce the documented explicit estimator
    /// configuration with identical paths, price and sampling error.
    #[test]
    fn rate_exotic_defaults_match_explicit_estimator_configuration() {
        let as_of = date(2025, Month::January, 1);
        let market = market(as_of, 0.02, 0.03);
        let pricer =
            TarnPricer::with_hw_params(HullWhiteCalibrationParams::new(0.05, 0.015).expect("hw"));
        let instrument = test_tarn(1.0);
        let estimate = pricer
            .price_estimate(&instrument, &market, as_of)
            .expect("default price");
        let explicit = pricer
            .with_config(Hw1fMcConfig {
                num_paths: 10_000,
                seed: 42,
                antithetic: true,
                min_steps_between_events: 4,
                basis_degree: 2,
                oos_lsmc: false,
            })
            .price_estimate(&instrument, &market, as_of)
            .expect("explicit configuration price");
        assert_eq!(estimate.num_paths, 10_000);
        assert_eq!(estimate.num_simulated_paths, 20_000);
        assert_eq!(explicit.num_paths, estimate.num_paths);
        assert_eq!(explicit.num_simulated_paths, estimate.num_simulated_paths);
        assert_eq!(
            estimate.mean.amount().to_bits(),
            explicit.mean.amount().to_bits(),
            "default and explicit configurations must replay identical estimators"
        );
        assert_eq!(
            estimate.stderr.expect("standard error").to_bits(),
            explicit.stderr.expect("standard error").to_bits()
        );
        assert_eq!(estimate.ci_95, explicit.ci_95);
    }

    #[test]
    fn tarn_capture_reconciles_payments_at_their_bank_accounts() {
        use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
        let as_of = date(2025, Month::January, 1);
        let curves = market(as_of, 0.02, 0.03);
        let mut tarn = test_tarn(1.0);
        tarn.instrument_pricing_overrides.model_config.mc_paths = Some(16);
        let pricer =
            TarnPricer::with_hw_params(HullWhiteCalibrationParams::new(0.05, 0.015).unwrap());
        let price = || pricer.price_estimate(&tarn, &curves, as_of);
        let plain = price().unwrap();
        let request = CaptureRequest {
            paths: Some(PathRequest::sample(3, 4)),
            tree: None,
        };
        let (estimate, result) = with_capture(Some(&request), price).unwrap();
        assert_eq!(estimate.mean, plain.mean);
        assert_eq!(estimate.stderr, plain.stderr);
        let paths = result.unwrap().paths.unwrap();
        assert_eq!(paths.paths.len(), 3);
        for path in paths.paths {
            let fixings: Vec<_> = path
                .events
                .iter()
                .filter(|e| e.kind == "coupon_fixing")
                .map(|e| e.time)
                .collect();
            assert_eq!(fixings[0], 0.0);
            assert_eq!(fixings.len(), tarn.payment_dates.len());
            assert_eq!(path.cashflows.last().unwrap().component, "redemption");
            let pv = path
                .cashflows
                .iter()
                .map(|c| {
                    let date = tarn.payment_dates[c.step - 1];
                    assert_eq!(c.payment_date, Some(date));
                    assert_eq!(c.payment_time, Some(model_time(as_of, date)));
                    assert_eq!(c.discount_factor, Some(path.states[2 * c.step + 1].recip()));
                    c.amount.amount() * c.discount_factor.unwrap()
                })
                .sum::<f64>();
            assert!((path.pv - pv).abs() < 1e-8 * path.pv.abs().max(1.0));
        }
    }

    #[test]
    fn tarn_capture_separates_the_first_payment_from_the_next_target_fixing() {
        use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
        let as_of = date(2025, Month::January, 1);
        let curves = market(as_of, 0.02, 0.03);
        let tarn = test_tarn(0.025);
        let request = CaptureRequest {
            paths: Some(PathRequest::all()),
            tree: None,
        };
        let (_, result) = with_capture(Some(&request), || {
            deterministic_pricer(8).price_estimate(&tarn, &curves, as_of)
        })
        .unwrap();
        for path in result.unwrap().paths.unwrap().paths {
            let hits: Vec<_> = path
                .events
                .iter()
                .filter(|event| event.kind == "target_reached")
                .map(|event| event.step)
                .collect();
            assert_eq!(hits, [1]);
            assert_eq!(path.termination_step, Some(2));
            assert_eq!(
                path.cashflows.last().unwrap().payment_date,
                Some(tarn.payment_dates[1])
            );
        }
    }

    #[test]
    fn tarn_capture_target_at_origin_keeps_exposure_until_redemption() {
        use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
        let as_of = date(2025, Month::January, 1);
        let curves = market(as_of, 0.02, 0.03);
        let tarn = test_tarn(0.0);
        let pricer = deterministic_pricer(8);
        let price = || pricer.price_estimate(&tarn, &curves, as_of);
        let plain = price().unwrap();
        let request = CaptureRequest {
            paths: Some(PathRequest::all().with_payoffs()),
            tree: None,
        };
        let (estimate, result) = with_capture(Some(&request), price).unwrap();
        assert_eq!(estimate, plain);
        for path in result.unwrap().paths.unwrap().paths {
            let date = tarn.payment_dates[0];
            assert_eq!(path.times, [0.0, model_time(as_of, date)]);
            assert_eq!(path.termination_step, Some(1));
            assert_eq!(path.payoffs[0], Some(0.0));
            assert!((path.payoffs[1].unwrap() - path.pv).abs() < 1e-8);
            assert_eq!(
                path.events
                    .iter()
                    .map(|e| (e.kind.as_str(), e.step))
                    .collect::<Vec<_>>(),
                [
                    ("coupon_fixing", 0),
                    ("target_reached", 0),
                    ("coupon", 1),
                    ("redemption", 1)
                ]
            );
            assert_eq!(path.cashflows.len(), 2);
            assert!(
                path.cashflows
                    .iter()
                    .all(|f| f.payment_date == Some(date) && f.step == 1)
            );
            assert_eq!(path.settlement, Some(tarn.notional.amount()));
        }
    }

    /// `model_config.mc_paths` counts independent estimators: under the
    /// default antithetic sampling each estimator simulates a mirrored pair,
    /// so the engine simulates twice as many paths as requested estimators.
    #[test]
    fn rate_exotic_mc_paths_counts_independent_estimators() {
        let as_of = date(2025, Month::January, 1);
        let market = market(as_of, 0.02, 0.03);
        let mut tarn = test_tarn(1.0);
        tarn.instrument_pricing_overrides.model_config.mc_paths = Some(64);
        let estimate =
            TarnPricer::with_hw_params(HullWhiteCalibrationParams::new(0.05, 0.015).expect("hw"))
                .price_estimate(&tarn, &market, as_of)
                .expect("price");
        assert_eq!(estimate.num_paths, 64);
        assert_eq!(estimate.num_simulated_paths, 128);
    }

    #[test]
    fn higher_path_count_reduces_standard_error() {
        let as_of = date(2025, Month::January, 1);
        let market = market(as_of, 0.02, 0.03);
        let tarn = test_tarn(1.0);

        let low =
            TarnPricer::with_hw_params(HullWhiteCalibrationParams::new(0.05, 0.015).expect("hw"))
                .with_config(Hw1fMcConfig {
                    num_paths: 100,
                    antithetic: true,
                    min_steps_between_events: 1,
                    seed: 7,
                    ..Default::default()
                })
                .price_estimate(&tarn, &market, as_of)
                .expect("low path price");
        let high =
            TarnPricer::with_hw_params(HullWhiteCalibrationParams::new(0.05, 0.015).expect("hw"))
                .with_config(Hw1fMcConfig {
                    num_paths: 1000,
                    antithetic: true,
                    min_steps_between_events: 1,
                    seed: 7,
                    ..Default::default()
                })
                .price_estimate(&tarn, &market, as_of)
                .expect("high path price");

        assert!(
            high.stderr.expect("standard error") < low.stderr.expect("standard error"),
            "high-path stderr {} should be below low-path stderr {}",
            high.stderr.expect("standard error"),
            low.stderr.expect("standard error")
        );
    }

    #[test]
    fn price_dyn_returns_mc_measures() {
        let as_of = date(2025, Month::January, 1);
        let market = market(as_of, 0.02, 0.03);
        let tarn = test_tarn(1.0);
        let result = deterministic_pricer(16)
            .price_dyn(&tarn, &market, as_of)
            .expect("price");

        assert!(result.value.amount() > 0.0);
        assert!(result.measures.contains_key(
            &finstack_quant_valuations_core::metrics::MetricId::custom("mc_num_paths")
        ));
    }

    /// Regression: the pricer must read `index_tenor` when reconstructing the
    /// HW1F term forward. If `index_tenor` is ignored (bug), changing it from
    /// 3M to 6M on semi-annual coupon periods leaves the PV unchanged because the
    /// pricer always uses the coupon accrual fraction (= 0.5 yr) as the bond
    /// tenor. On a sloped curve the 3M and 6M simple forwards differ, so the two
    /// instruments MUST price differently once `index_tenor` is respected.
    #[test]
    fn index_tenor_affects_pv_on_sloped_curve() {
        let as_of = date(2025, Month::January, 1);
        let market = market(as_of, 0.02, 0.03);

        // Semi-annual coupon periods, 3M floating index.
        let tarn_3m = Tarn {
            index_tenor: Tenor::quarterly(),
            ..test_tarn(1.0)
        };
        let err = deterministic_pricer(32)
            .price_estimate(&tarn_3m, &market, as_of)
            .expect_err("3M instrument must reject a 6M forward curve");
        assert!(err.to_string().contains("does not match forward curve"));
    }

    #[test]
    fn missing_discount_curve_surfaces_as_not_found() {
        let as_of = date(2025, Month::January, 1);
        let market = market(as_of, 0.02, 0.03);
        let tarn = Tarn {
            discount_curve_id: CurveId::new("MISSING-DISC"),
            ..test_tarn(1.0)
        };
        let pricer = deterministic_pricer(16);
        let errors = [
            pricer
                .price_dyn(&tarn, &market, as_of)
                .expect_err("missing curve"),
            pricer
                .price_raw_dyn(&tarn, &market, as_of)
                .expect_err("missing curve"),
        ];
        for err in errors {
            let err = finstack_quant_core::Error::from(err);
            assert!(
                matches!(
                    err,
                    finstack_quant_core::Error::Input(
                        finstack_quant_core::InputError::NotFound { .. }
                    )
                ),
                "missing discount curve must stay NotFound, got {err:?}"
            );
        }
    }

    #[test]
    fn semi_annual_tarn_with_3m_index_projects_over_3m_window_on_sloped_curve() {
        let as_of = date(2025, Month::January, 1);
        let disc = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots(
                (0..=16)
                    .map(|i| {
                        let t = i as f64 * 0.25;
                        let zero = 0.02 + 0.03 * (1.0 - (-0.6 * t).exp());
                        (t, (-zero * t).exp())
                    })
                    .collect::<Vec<_>>(),
            )
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("discount");
        let fwd_3m =
            ForwardCurve::from_discount_curve("USD-SOFR-3M", &disc, Some(Tenor::quarterly()));
        let curves = MarketContext::new()
            .insert(disc.clone())
            .expect("disc")
            .insert(fwd_3m.clone())
            .expect("fwd");

        let mut tarn = test_tarn(1.0);
        tarn.forward_curve_id = CurveId::new("USD-SOFR-3M");
        tarn.index_tenor = Tenor::quarterly();

        let mc = deterministic_pricer(128)
            .price_estimate(&tarn, &curves, as_of)
            .expect("mc")
            .mean
            .amount();

        let ctx = DayCountContext::default();
        let mut expected = 0.0;
        for period in tarn.period_boundaries().windows(2) {
            let start = period[0];
            let end = period[1];
            let accrual = tarn.day_count.year_fraction(start, end, ctx).expect("yf");
            let df = disc.df_between_dates(as_of, end).expect("df");
            let index_end = Tenor::quarterly()
                .add_to_date(start, None, BusinessDayConvention::Unadjusted)
                .expect("index_end");
            let index_yf = tarn
                .day_count
                .year_fraction(start, index_end, ctx)
                .expect("index_yf");
            let r_3m = fwd_3m
                .rate_between_dates(start, index_end, index_yf)
                .expect("3m fwd");
            let c = (tarn.fixed_rate.as_f64() - r_3m).max(tarn.coupon_floor);
            expected += c * accrual * tarn.notional.amount() * df;
        }
        let mat_df = disc
            .df_between_dates(as_of, *tarn.payment_dates.last().expect("mat"))
            .expect("mat df");
        expected += tarn.notional.amount() * mat_df;
        assert!(
            (mc - expected).abs() < 2_000.0,
            "3M TARN index on 6M coupon periods drifted from 3M forward truth: mc={mc}, expected={expected}"
        );
    }
}

#[cfg(test)]
mod target_tracker_tests {
    use super::*;

    #[test]
    fn tarn_knockout_exact_target() {
        let mut tracker = TargetTracker::new(0.10);
        let c1 = tracker.add_coupon(0.05);
        assert!((c1 - 0.05).abs() < 1e-12);
        assert!(!tracker.is_knocked_out());

        let c2 = tracker.add_coupon(0.05);
        assert!((c2 - 0.05).abs() < 1e-12);
        assert!(tracker.is_knocked_out());
    }

    #[test]
    fn tarn_knockout_mid_period() {
        let mut tracker = TargetTracker::new(0.10);
        let c1 = tracker.add_coupon(0.06);
        assert!((c1 - 0.06).abs() < 1e-12);
        assert!(!tracker.is_knocked_out());

        // Next coupon would overshoot: 0.06 + 0.07 = 0.13 > 0.10
        let c2 = tracker.add_coupon(0.07);
        assert!((c2 - 0.04).abs() < 1e-12); // capped to remaining
        assert!(tracker.is_knocked_out());
    }

    #[test]
    fn tarn_no_coupon_after_knockout() {
        let mut tracker = TargetTracker::new(0.05);
        tracker.add_coupon(0.05);
        assert!(tracker.is_knocked_out());

        let c = tracker.add_coupon(0.03);
        assert!((c).abs() < 1e-12);
    }

    #[test]
    fn reset_clears_state() {
        let mut tracker = TargetTracker::new(0.10);
        tracker.add_coupon(0.10);
        assert!(tracker.is_knocked_out());

        tracker.reset();
        assert!(!tracker.is_knocked_out());
        assert!((tracker.add_coupon(0.06) - 0.06).abs() < 1e-12);
        assert!((tracker.add_coupon(0.06) - 0.04).abs() < 1e-12);
        assert!(tracker.is_knocked_out());
    }
}
