use super::*;
use crate::exotics::BermudanCallProvision;
use crate::exotics::range_accrual::{BoundsType, RangeAccrualTerms};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::rates::hull_white::HullWhiteCalibrationParams;
use finstack_quant_models::rates::hw1f::Hw1fMcConfig;
use finstack_quant_valuations_core::pricer::Pricer;
use time::Month;

fn date(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).expect("valid date")
}

fn test_callable(
    call_dates: Vec<Date>,
    lockout_end: Option<Date>,
    coupon_rate: f64,
) -> CallableRangeAccrual {
    let observation_dates = vec![
        date(2025, Month::July, 1),
        date(2026, Month::January, 1),
        date(2026, Month::July, 1),
    ];
    CallableRangeAccrual {
        id: InstrumentId::new("CALLABLE-RA-TEST"),
        range_accrual: RangeAccrualTerms::builder()
            .underlying_ticker("SOFR".to_string())
            .observation_dates(observation_dates)
            .lower_bound(0.02)
            .upper_bound(0.04)
            .bounds_type(BoundsType::Absolute)
            .coupon_rate(coupon_rate)
            .notional(Money::from((1_000_000_i64, Currency::USD)))
            .day_count(DayCount::Act365F)
            .discount_curve_id(CurveId::new("USD-OIS"))
            .start_date(date(2025, Month::January, 1))
            .index_id_opt(Some("SOFR".into()))
            .forward_curve_id_opt(Some(CurveId::new("USD-OIS")))
            .index_tenor_opt(Some(
                finstack_quant_core::dates::Tenor::new(
                    6,
                    finstack_quant_core::dates::TenorUnit::Months,
                )
                .expect("valid tenor fixture"),
            ))
            .spot_id("SOFR-RATE".into())
            .vol_surface_id(CurveId::new("SOFR-VOL"))
            .div_yield_id_opt(None)
            .payment_date_opt(None)
            .past_observations_in_range_opt(None)
            .total_past_observations_opt(None)
            .build()
            .expect("range accrual"),
        call_provision: BermudanCallProvision::new(call_dates, 100.0, lockout_end),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}

fn market(as_of: Date, discount_rate: f64, short_rate: f64) -> MarketContext {
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.5, (-discount_rate * 0.5).exp()),
            (1.5, (-discount_rate * 1.5).exp()),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert_price(
            "SOFR-RATE",
            MarketScalar::unitless(short_rate).expect("valid scalar"),
        )
}

fn deterministic_pricer(paths: usize) -> CallableRangeAccrualPricer {
    CallableRangeAccrualPricer::with_hw_params(
        HullWhiteCalibrationParams::new(0.05, 1e-12).expect("hw params"),
    )
    .with_config(Hw1fMcConfig {
        num_paths: paths,
        antithetic: false,
        min_steps_between_events: 1,
        ..Default::default()
    })
}

/// `mc_basis_degree` must be a live config surface: degree 3+ switches the
/// LSMC continuation regression from the quadratic row to the
/// cubic row, which changes the fitted exercise rule and
/// therefore the price. Guards against the recurring silently-inert-config
/// defect class (config parsed and clamped but never read by the pricer).
#[test]
fn basis_degree_config_changes_lsmc_price() {
    let as_of = date(2025, Month::January, 1);
    let curves = market(as_of, 0.02, 0.03);
    // One mid-life call date, no lockout, rich coupon so the issuer call
    // is genuinely in play and the regression drives exercise decisions.
    let inst = test_callable(vec![date(2025, Month::July, 1)], None, 0.06);

    let pricer_for_degree = |degree: usize| {
        CallableRangeAccrualPricer::with_hw_params(
            HullWhiteCalibrationParams::new(0.05, 0.01).expect("hw params"),
        )
        .with_config(Hw1fMcConfig {
            num_paths: 256,
            antithetic: false,
            min_steps_between_events: 1,
            basis_degree: degree,
            ..Default::default()
        })
    };

    let pv_deg2 = pricer_for_degree(2)
        .price_estimate(&inst, &curves, as_of)
        .expect("degree 2")
        .mean
        .amount();
    let pv_deg3 = pricer_for_degree(3)
        .price_estimate(&inst, &curves, as_of)
        .expect("degree 3")
        .mean
        .amount();

    assert!(
        (pv_deg2 - pv_deg3).abs() > 1e-9,
        "mc_basis_degree must change the LSMC regression basis and price; \
         got identical PV {pv_deg2} for degrees 2 and 3 (inert config)"
    );
    let rel = (pv_deg2 - pv_deg3).abs() / pv_deg2.abs().max(1.0);
    assert!(
        rel < 0.05,
        "basis change is a regression refinement, not a repricing: deg2={pv_deg2}, deg3={pv_deg3}"
    );
}

/// The default estimator count and antithetic convention must reach the
/// pricer unchanged. Same-seed replay verifies the current numerical engine
/// without pinning a retired RNG or discretization's historical output.
#[test]
fn rate_exotic_defaults_match_explicit_estimator_configuration() {
    let as_of = date(2025, Month::January, 1);
    let curves = market(as_of, 0.02, 0.03);
    let inst = test_callable(vec![date(2025, Month::July, 1)], None, 0.06);
    let hw_params = HullWhiteCalibrationParams::new(0.05, 0.015).expect("hw params");
    let default = CallableRangeAccrualPricer::with_hw_params(hw_params)
        .price_estimate(&inst, &curves, as_of)
        .expect("default price");
    let explicit_config = Hw1fMcConfig {
        num_paths: 10_000,
        seed: 42,
        antithetic: true,
        min_steps_between_events: 4,
        basis_degree: 2,
        oos_lsmc: false,
    };
    let explicit = CallableRangeAccrualPricer::with_hw_params(hw_params)
        .with_config(explicit_config)
        .price_estimate(&inst, &curves, as_of)
        .expect("explicit default price");
    assert_eq!(
        default.mean.amount().to_bits(),
        explicit.mean.amount().to_bits()
    );
    assert_eq!(
        default.stderr.expect("standard error").to_bits(),
        explicit.stderr.expect("standard error").to_bits()
    );
    assert_eq!(default.ci_95, explicit.ci_95);
    assert_eq!(default.num_paths, 10_000);
    assert_eq!(explicit.num_paths, 10_000);
    assert_eq!(default.num_simulated_paths, 20_000);
    assert_eq!(explicit.num_simulated_paths, 20_000);

    // Unlike the replay above, this changes both estimator count and path
    // pairing, proving the explicit configuration is consumed.
    let reduced = CallableRangeAccrualPricer::with_hw_params(hw_params)
        .with_config(Hw1fMcConfig {
            num_paths: 127,
            antithetic: false,
            ..explicit_config
        })
        .price_estimate(&inst, &curves, as_of)
        .expect("reduced unpaired sample");
    assert_eq!(reduced.num_paths, 127);
    assert_eq!(reduced.num_simulated_paths, 127);
    assert_ne!(
        default.mean.amount().to_bits(),
        reduced.mean.amount().to_bits()
    );
}

/// A larger issuer redemption amount increases the holder's value under
/// the same stochastic paths and fitted exercise-policy convention.
#[test]
fn higher_call_price_increases_stochastic_note_value() {
    let as_of = date(2025, Month::January, 1);
    let curves = market(as_of, 0.02, 0.03);
    let mut inst = test_callable(vec![date(2025, Month::July, 1)], None, 0.06);
    inst.call_provision.price_pct_of_par = 102.0;
    let pricer = || {
        CallableRangeAccrualPricer::with_hw_params(
            HullWhiteCalibrationParams::new(0.05, 0.015).expect("hw params"),
        )
    };
    let pv = pricer()
        .price_estimate(&inst, &curves, as_of)
        .expect("price")
        .mean
        .amount();
    let at_par = pricer()
        .price_estimate(
            &test_callable(vec![date(2025, Month::July, 1)], None, 0.06),
            &curves,
            as_of,
        )
        .expect("par price")
        .mean
        .amount();
    assert!(
        pv - at_par > 1e-6,
        "a higher issuer call price must increase value: {pv} vs {at_par}"
    );
}

#[test]
fn implied_volatility_is_not_used_as_hw1f_sigma() {
    let as_of = date(2025, Month::January, 1);
    let curves = market(as_of, 0.02, 0.03);
    let no_iv = test_callable(
        vec![date(2025, Month::July, 1)],
        Some(date(2030, Month::January, 1)),
        0.06,
    );
    let mut with_iv = no_iv.clone();
    with_iv
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.20);

    let pv_no_iv = deterministic_pricer(8)
        .price_estimate(&no_iv, &curves, as_of)
        .expect("no iv")
        .mean
        .amount();
    let pv_with_iv = deterministic_pricer(8)
        .price_estimate(&with_iv, &curves, as_of)
        .expect("with iv")
        .mean
        .amount();

    assert!(
        (pv_with_iv - pv_no_iv).abs() < 1e-9,
        "implied_volatility must not alter callable range accrual HW1F sigma: no_iv={pv_no_iv}, with_iv={pv_with_iv}"
    );
}

#[test]
fn no_eligible_call_dates_prices_like_noncallable_note() {
    let as_of = date(2025, Month::January, 1);
    let curves = market(as_of, 0.02, 0.03);
    // Lockout of 10 periods makes the single call date ineligible, so the note
    // is never called and prices as a bullet: coupon + principal redemption.
    let inst = test_callable(
        vec![date(2025, Month::July, 1)],
        Some(date(2030, Month::January, 1)),
        0.06,
    );
    let maturity = *inst
        .range_accrual
        .observation_dates
        .last()
        .expect("maturity");
    let df = curves
        .get_discount("USD-OIS")
        .expect("discount")
        .df_between_dates(as_of, maturity)
        .expect("df");
    // All observations are in range (deterministic short rate ≈ 3%). The
    // coupon is quoted annually and scales by the contractual accrual year
    // fraction; principal redeems at par.
    let expected = inst.range_accrual.notional.amount()
        * (inst.range_accrual.coupon_rate
            * inst
                .range_accrual
                .accrual_year_fraction()
                .expect("accrual factor")
            + 1.0)
        * df;

    let estimate = deterministic_pricer(8)
        .price_estimate(&inst, &curves, as_of)
        .expect("price");

    assert!((estimate.mean.amount() - expected).abs() < 1.0);
}

#[test]
fn issuer_call_reduces_value_below_bullet_at_realistic_coupon() {
    let as_of = date(2025, Month::January, 1);
    let curves = market(as_of, 0.02, 0.03);
    let call_date = date(2025, Month::July, 1);
    // Callable: one eligible call date (no lockout) at a realistic 6% coupon.
    let callable = test_callable(vec![call_date], None, 0.06);
    // Bullet: the same note but the call is locked out, so it never fires.
    let bullet = test_callable(vec![call_date], Some(date(2030, Month::January, 1)), 0.06);

    let callable_pv = deterministic_pricer(8)
        .price_estimate(&callable, &curves, as_of)
        .expect("callable")
        .mean
        .amount();
    let bullet_pv = deterministic_pricer(8)
        .price_estimate(&bullet, &curves, as_of)
        .expect("bullet")
        .mean
        .amount();

    // The issuer call strips value from the holder: a realistic-coupon
    // callable note must price strictly below the otherwise-identical bullet.
    // (Before the principal-inclusion fix the call never fired and the two
    // were identical.)
    assert!(
        callable_pv < bullet_pv - 1.0,
        "issuer call must reduce note value: callable={callable_pv}, bullet={bullet_pv}"
    );
}

#[test]
fn range_capture_discounts_the_issuer_call_or_delayed_final_cash_at_payment() {
    use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
    let as_of = date(2025, Month::January, 1);
    let early_date = date(2025, Month::July, 1);
    let payment_date = date(2026, Month::September, 1);
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 1.0), (0.5, 0.988), (1.5, 0.958), (3.0, 0.91)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let market = MarketContext::new()
        .insert(discount)
        .unwrap()
        .insert_price("SOFR-RATE", MarketScalar::unitless(0.03).unwrap());
    let pricer = CallableRangeAccrualPricer::with_hw_params(
        HullWhiteCalibrationParams::new(0.05, 0.005).unwrap(),
    )
    .with_config(Hw1fMcConfig {
        num_paths: 32,
        ..Default::default()
    });

    for (date, percent) in [
        (early_date, 50.0),
        (payment_date, 95.0),
        (payment_date, 102.0),
    ] {
        let mut inst = test_callable(vec![date], None, 0.06);
        inst.call_provision.price_pct_of_par = percent;
        inst.range_accrual.payment_date = Some(payment_date);
        let price = || pricer.price_estimate(&inst, &market, as_of);
        let plain = price().unwrap();
        for details in [false, true] {
            let request = CaptureRequest {
                paths: Some(PathRequest {
                    events: details,
                    states: details,
                    ..PathRequest::all()
                }),
                tree: None,
            };
            let (estimate, result) = with_capture(Some(&request), price).unwrap();
            assert_eq!(estimate, plain);
            for path in result.unwrap().paths.unwrap().paths {
                let early = date == early_date;
                assert_eq!(path.cashflows.len(), if early { 1 } else { 2 });
                assert_eq!(path.termination_step, early.then_some(1));
                if details {
                    let decision = path.events.last().unwrap();
                    assert_eq!(
                        decision.kind,
                        if percent < 100.0 { "call" } else { "continue" }
                    );
                    assert_eq!(path.times.last(), Some(&model_time(as_of, date)));
                } else {
                    assert!(path.states.is_empty() && path.events.is_empty());
                }
                let mut pv = 0.0;
                for flow in &path.cashflows {
                    assert_eq!(flow.payment_date, Some(date));
                    assert_eq!(flow.payment_time, Some(model_time(as_of, date)));
                    let df = flow.discount_factor.unwrap();
                    if details {
                        assert_eq!(df, path.states[2 * flow.step + 1].recip());
                    }
                    pv += flow.amount.amount() * df;
                }
                assert!((pv - path.pv).abs() < 1e-8);
            }
        }
    }
}

#[test]
fn forced_call_redeems_percent_of_par_on_the_call_date() {
    let as_of = date(2025, Month::January, 1);
    let discount_rate = 0.02;
    let curves = market(as_of, discount_rate, 0.03);
    let call_date = date(2025, Month::July, 1);
    // A 200% coupon makes continuation more expensive to the issuer than
    // either redemption amount. The validated HW APIs require positive
    // sigma, so the end-to-end MC check below is only near deterministic;
    // it still includes numerical theta/bank-account integration.
    let mut inst = test_callable(vec![call_date], None, 2.0);
    let discount = curves.get_discount("USD-OIS").expect("discount");
    let call_df = discount.df_between_dates(as_of, call_date).expect("df");
    let term_forward = Hw1fTermForward::new(
        HullWhiteCalibrationParams::new(0.05, 1e-12).expect("hw params"),
        discount.as_ref(),
        as_of,
    )
    .expect("term forward");
    let notional = inst.range_accrual.notional.amount();
    // The call pays the coupon accrued to the call date: one of the three
    // observations has been made, and it is in range.
    let accrued = notional
        * inst.range_accrual.coupon_rate
        * inst
            .range_accrual
            .accrual_year_fraction()
            .expect("accrual factor")
        / 3.0;
    let mut deterministic_prices = [0.0; 2];
    for (slot, percent_of_par) in deterministic_prices.iter_mut().zip([100.0, 102.0]) {
        inst.call_provision.price_pct_of_par = percent_of_par;
        let mc_price = deterministic_pricer(4)
            .price_estimate(&inst, &curves, as_of)
            .expect("forced call price")
            .mean
            .amount();
        let expected = notional * percent_of_par / 100.0 * call_df;
        // Keep the original end-to-end PV budget. This rejects redemption
        // at maturity without treating positive-sigma MC as exact. The
        // called note also pays the coupon accrued to the call date.
        let expected_called = expected + accrued * call_df;
        assert!(
            (mc_price - expected_called).abs() < 1.0,
            "called note {mc_price} should be worth the call price plus accrued \
             at the call date {expected_called}"
        );

        // Isolate redemption units and scheduled payment timing from MC
        // (a fresh payoff has seen no observation, so no coupon is accrued):
        // evaluate the production schedule/payoff on an exact flat-rate
        // bank account, with no random draws or fitted theta involved.
        let schedule = build_schedule(&inst, as_of, &term_forward).expect("callable schedule");
        assert_eq!(schedule.exercise_times.len(), 1);
        let call_time = schedule.exercise_times[0];
        let payoff = CallableRangeAccrualPayoff {
            lower_bound: 0.02,
            upper_bound: 0.04,
            coupon_rate: inst.range_accrual.coupon_rate
                * inst.range_accrual.accrual_year_fraction().expect("accrual"),
            notional,
            events: schedule.events,
            calls: schedule.calls,
            final_call_fraction: schedule.final_call_fraction,
            past_in_range: 0,
            total_past_observations: 0,
            future_observations: schedule.future_observations,
            days_in_range: 0,
            observations_seen: 0,
            next_event: 0,
            bank_at_final_payment: None,
            basis: ShortRateBasis::new(2).expect("basis"),
            rate_center: discount_rate,
        };
        let redemption = payoff
            .intrinsic_at(0, discount_rate, Currency::USD)
            .expect("redemption")
            .amount();
        let bank_at_call = (discount_rate * call_time).exp();
        *slot = redemption / bank_at_call;
        assert!((*slot - expected).abs() < 1e-6);
    }
    // A 102% redemption pays exactly 2% extra notional on the eligible
    // call date. This check is deterministic and independent of the RNG.
    let expected_premium = 0.02 * notional * call_df;
    assert!(
        (deterministic_prices[1] - deterministic_prices[0] - expected_premium).abs() < 1e-6,
        "redemption premium {}, expected {expected_premium}",
        deterministic_prices[1] - deterministic_prices[0]
    );
}

/// A call on the final payment date changes nothing: the holder receives
/// par and the whole range coupon either way. A call that forfeited the
/// coupon would price this note as a zero-coupon bond.
#[test]
fn call_on_the_final_payment_date_matches_the_noncallable_note() {
    let as_of = date(2025, Month::January, 1);
    let curves = market(as_of, 0.02, 0.03);
    let final_date = date(2026, Month::July, 1);
    let callable = test_callable(vec![final_date], None, 0.06);
    let bullet = test_callable(vec![final_date], Some(date(2030, Month::January, 1)), 0.06);

    let price = |inst: &CallableRangeAccrual| {
        deterministic_pricer(8)
            .price_estimate(inst, &curves, as_of)
            .expect("price")
            .mean
            .amount()
    };
    let (callable_pv, bullet_pv) = (price(&callable), price(&bullet));
    assert!(
        (callable_pv - bullet_pv).abs() < 1e-6,
        "callable at the final date {callable_pv} should equal the bullet {bullet_pv}"
    );
    let zero_coupon = callable.range_accrual.notional.amount()
        * curves
            .get_discount("USD-OIS")
            .expect("discount")
            .df_between_dates(as_of, final_date)
            .expect("df");
    assert!(
        callable_pv > zero_coupon + 50_000.0,
        "the coupon must not be forfeited: {callable_pv} vs zero-coupon {zero_coupon}"
    );
}

#[test]
fn call_date_after_the_final_payment_is_rejected() {
    let as_of = date(2025, Month::January, 1);
    let curves = market(as_of, 0.02, 0.03);
    let inst = test_callable(vec![date(2027, Month::January, 1)], None, 0.06);

    let error = deterministic_pricer(4)
        .price_estimate(&inst, &curves, as_of)
        .expect_err("a call after redemption is not a valid contract");
    assert!(
        error.to_string().contains("after the final payment date"),
        "unexpected error: {error}"
    );
}

#[test]
fn price_dyn_returns_mc_measures() {
    let as_of = date(2025, Month::January, 1);
    let curves = market(as_of, 0.02, 0.03);
    let inst = test_callable(
        vec![date(2025, Month::July, 1)],
        Some(date(2030, Month::January, 1)),
        0.06,
    );
    let result = deterministic_pricer(8)
        .price_dyn(&inst, &curves, as_of)
        .expect("price");

    assert!(result.value.amount() > 0.0);
    assert!(result.measures.contains_key(
        &finstack_quant_valuations_core::metrics::MetricId::custom("mc_num_paths")
    ));
}

#[test]
fn missing_discount_curve_surfaces_as_not_found() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of, 0.02, 0.03);
    let mut callable = test_callable(vec![date(2026, Month::January, 1)], None, 0.05);
    let pricer = deterministic_pricer(16);

    // The single-curve guard is an input error, not a model failure.
    callable.range_accrual.discount_curve_id = CurveId::new("MISSING-DISC");
    let err = finstack_quant_core::Error::from(
        pricer
            .price_dyn(&callable, &market, as_of)
            .expect_err("curve mismatch"),
    );
    assert!(
        matches!(err, finstack_quant_core::Error::Validation(_)),
        "single-curve guard must stay Validation, got {err:?}"
    );

    callable.range_accrual.forward_curve_id = Some(CurveId::new("MISSING-DISC"));
    let errors = [
        pricer
            .price_dyn(&callable, &market, as_of)
            .expect_err("missing curve"),
        pricer
            .price_raw_dyn(&callable, &market, as_of)
            .expect_err("missing curve"),
    ];
    for err in errors {
        let err = finstack_quant_core::Error::from(err);
        assert!(
            matches!(
                err,
                finstack_quant_core::Error::Input(finstack_quant_core::InputError::NotFound { .. })
            ),
            "missing discount curve must stay NotFound, got {err:?}"
        );
    }
}
