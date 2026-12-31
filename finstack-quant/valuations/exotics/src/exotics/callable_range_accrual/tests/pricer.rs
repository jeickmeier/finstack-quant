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

#[path = "hw1f_curve_repricing.rs"]
mod hw1f_curve_repricing;
#[path = "hw1f_drivers.rs"]
mod hw1f_drivers;
#[path = "issuer_exercise.rs"]
mod issuer_exercise;

// Exercise the generic Hull-White drivers with the real note payoff.
// With a fully observed zero coupon, the only remaining cash is principal.
fn principal_note(
    event_count: usize,
    payment_date: Date,
    notional: f64,
    calls: &[(Date, f64)],
    rate_center: f64,
) -> CallableRangeAccrualPayoff {
    let mut events = vec![CallableRangeAccrualEvent::default(); event_count];
    events.last_mut().expect("payment event").payment_date = Some(payment_date);
    CallableRangeAccrualPayoff {
        lower_bound: 0.02,
        upper_bound: 0.04,
        coupon_rate: 0.0,
        notional,
        events: events.into(),
        calls: Arc::from(calls),
        final_call_fraction: None,
        past_in_range: 0,
        total_past_observations: 1,
        future_observations: 0,
        days_in_range: 0,
        observations_seen: 0,
        next_event: 0,
        log_bank_at_final_payment: None,
        basis: ShortRateBasis::new(2).expect("basis"),
        rate_center,
    }
}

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
    let discount = DiscountCurve::from_zero_rates(
        "USD-OIS",
        as_of,
        &[(0.5, discount_rate), (1.5, discount_rate)],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act365F,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .expect("discount curve");
    MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert_price(
            "SOFR-RATE",
            MarketScalar::unitless(short_rate).expect("valid scalar"),
        )
}

// The 6M forward at a flat 2% rate is 2.01003%, just 1 bp above
// the lower barrier. At 0.1 bp/sqrt(year) the barrier is over eight
// standard deviations away even at the last fixing. This isolates the
// all-in-range exercise cases under stochastic discounting. Discounted
// cash moments give a maximum pair SE of 0.000000790 USD for the
// 10,000-pair estimator. Six SE and floating-point reduction fit in
// 0.00001 USD. The separate 10 bp case exercises random barrier hits.
fn low_vol_params() -> HullWhiteCalibrationParams {
    HullWhiteCalibrationParams::new(0.05, 0.000_01).expect("hw params")
}

fn low_vol_pricer() -> CallableRangeAccrualPricer {
    CallableRangeAccrualPricer::with_hw_params(low_vol_params())
}

// At this positive sigma the default antithetic estimator has a positive
// standard error but its confidence bounds round to the mean. The engine
// must report the lost precision (MC engine and estimation ADR, §7).
#[test]
fn rejects_unresolved_antithetic_interval() {
    let as_of = date(2025, Month::January, 1);
    let curves = market(as_of, 0.02, 0.03);
    let note = test_callable(vec![date(2025, Month::July, 1)], None, 0.06);
    let pricer = CallableRangeAccrualPricer::with_hw_params(
        HullWhiteCalibrationParams::new(0.05, 1e-12).expect("positive volatility"),
    );
    let error = pricer
        .price_estimate(&note, &curves, as_of)
        .expect_err("unresolved 95% interval");
    assert!(
        matches!(error, finstack_quant_core::Error::Validation(ref msg)
        if msg.contains("95% interval must strictly bracket")),
        "{error}"
    );
}

#[test]
fn relative_band_stays_at_the_inception_rate_when_the_fixing_moves() {
    let as_of = date(2025, Month::January, 1);
    let absolute = test_callable(vec![date(2025, Month::July, 1)], None, 0.06);
    let mut relative = absolute.clone();
    relative.range_accrual.bounds_type = BoundsType::RelativeToInitialSpot;
    relative.range_accrual.initial_level = Some(0.04);
    relative.range_accrual.lower_bound = 0.5;
    relative.range_accrual.upper_bound = 1.0;

    let pricer = CallableRangeAccrualPricer::with_hw_params(
        HullWhiteCalibrationParams::new(0.05, 0.01).expect("hw params"),
    );
    let price = |note: &CallableRangeAccrual, fixing: f64| {
        pricer
            .price_estimate(note, &market(as_of, 0.02, fixing), as_of)
            .expect("callable range accrual")
            .mean
    };
    let expected = price(&absolute, 0.03);
    for fixing in [0.01, 0.03, 0.05] {
        assert_eq!(price(&relative, fixing), expected, "fixing {fixing}");
    }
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
        // FNV-1a of the instrument ID, byte 0xff and "base".
        seed: 0xe46f_6424_8854_6ab0,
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

    let pv_no_iv = low_vol_pricer()
        .price_estimate(&no_iv, &curves, as_of)
        .expect("no iv")
        .mean
        .amount();
    let pv_with_iv = low_vol_pricer()
        .price_estimate(&with_iv, &curves, as_of)
        .expect("with iv")
        .mean
        .amount();

    assert!((pv_no_iv - 1057633.2688175982).abs() < 0.00001);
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
    // All three observations in range, 546-day annual coupon and par,
    // discounted at 2% continuous. USD per position.
    let expected = 1057633.2688175982;

    let estimate = low_vol_pricer()
        .price_estimate(&inst, &curves, as_of)
        .expect("price");

    assert!((estimate.mean.amount() - expected).abs() < 0.00001);
}

#[test]
fn locked_note_prices_random_in_range_observations() {
    let as_of = date(2025, Month::January, 1);
    let curves = market(as_of, 0.02, 0.03);
    let note = test_callable(
        vec![date(2025, Month::July, 1)],
        Some(date(2030, Month::January, 1)),
        0.06,
    );
    // At 10 bp volatility each fixing has a material chance of landing
    // on either side of 2%. Gaussian 6M log bond ratios under the final
    // payment measure give this USD price. Bivariate normal integration
    // gives SE 74.2014 USD for 10,000 pairs, or 446 USD at six SE.
    let pricer = CallableRangeAccrualPricer::with_hw_params(
        HullWhiteCalibrationParams::new(0.05, 0.001).expect("hw params"),
    );
    let estimate = pricer.price_estimate(&note, &curves, as_of).expect("price");
    assert!(
        (estimate.mean.amount() - 1017922.9856673282).abs() < 446.0,
        "{estimate:?}"
    );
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

    let callable_pv = low_vol_pricer()
        .price_estimate(&callable, &curves, as_of)
        .expect("callable")
        .mean
        .amount();
    let bullet_pv = low_vol_pricer()
        .price_estimate(&bullet, &curves, as_of)
        .expect("bullet")
        .mean
        .amount();

    // First-date redemption with one accrued observation versus
    // redemption at maturity with all three observations in range.
    assert!(
        (callable_pv - 1019753.7667364194).abs() < 0.00001,
        "{callable_pv}"
    );
    assert!(
        (bullet_pv - 1057633.2688175982).abs() < 0.00001,
        "{bullet_pv}"
    );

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
        // Literal FNV-1a seed for CALLABLE-RA-TEST and scenario base.
        seed: 0xe46f_6424_8854_6ab0,
        num_paths: 32,
        ..Default::default()
    });

    // Deterministic regression pin using Random123 Philox4x32-10, HW1F covariance Cholesky,
    // LSMC training/pricing populations, and the 6M HW bond formula.
    let samples: std::collections::BTreeMap<String, Vec<[f64; 4]>> =
        serde_json::from_str(include_str!("path_references.json")).expect("seeded path references");
    // Mean controls are the offline arithmetic means of the 64 listed PVs.
    for (date, percent, rows, expected_mean_pv, decision, redemption, termination_step) in [
        (
            early_date,
            50.,
            &samples["50"],
            523_615.512_406_839_35,
            "call",
            None,
            Some(1),
        ),
        (
            payment_date,
            95.,
            &samples["95"],
            982_740.167_396_145,
            "call",
            Some(950_000.),
            None,
        ),
        (
            payment_date,
            102.,
            &samples["102"],
            1_030_382.494_433_134_1,
            "continue",
            Some(1_000_000.),
            None,
        ),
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
            let data = result.unwrap().paths.unwrap();
            assert_eq!(data.run.as_ref().unwrap().seed, Some(0xe46f_6424_8854_6ab0));
            let paths = data.paths;
            assert_eq!(paths.len(), rows.len());
            assert!((plain.mean.amount() - expected_mean_pv).abs() < 1e-8);
            for path in paths {
                assert_eq!(path.termination_step, termination_step);
                assert_eq!(path.cashflows.len(), 1 + usize::from(redemption.is_some()));
                assert_eq!(
                    path.cashflows.get(1).map(|flow| flow.amount.amount()),
                    redemption
                );
                if details {
                    assert_eq!(path.events.last().expect("decision").kind, decision);
                    assert_eq!(path.times.last(), Some(&model_time(as_of, date)));
                } else {
                    assert!(path.states.is_empty() && path.events.is_empty());
                }
                let [bank, expected_df, expected_pv, first] = rows[path.path_id];
                assert!((path.cashflows[0].amount.amount() - first).abs() < 1e-8);
                for flow in &path.cashflows {
                    assert_eq!(flow.payment_date, Some(date));
                    assert_eq!(flow.payment_time, Some(model_time(as_of, date)));
                    let df = flow.discount_factor.unwrap();
                    if details {
                        assert!((path.states[2 * flow.step + 1] - bank).abs() < 1e-14);
                    }
                    assert!((df - expected_df).abs() < 1e-14);
                }
                assert!((expected_pv - path.pv).abs() < 1e-8);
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
    // At a 200% coupon continuation costs more than either redemption amount.
    let mut inst = test_callable(vec![call_date], None, 2.0);
    let discount = curves.get_discount("USD-OIS").expect("discount");
    assert!(
        (discount.df_between_dates(as_of, call_date).expect("DF") - 0.9901312110523333).abs()
            < 1e-14
    );
    let term_forward = Hw1fTermForward::new(
        low_vol_params().try_into().expect("model"),
        discount.as_ref(),
        as_of,
    )
    .expect("term forward");
    let notional = inst.range_accrual.notional.amount();
    // The call pays the coupon accrued to the call date: one of the three
    // observations has been made, and it is in range.
    // Par and 102% call references, annual coupon of 200% over 546
    // days, 1/3 in range, paid on day 181 with 2% continuous discount.
    for (percent_of_par, expected_redemption, expected_called) in [
        (100.0, 1_000_000., 1977549.733855208),
        (102.0, 1_020_000., 1997352.3580762546),
    ] {
        inst.call_provision.price_pct_of_par = percent_of_par;
        let estimate = low_vol_pricer()
            .price_estimate(&inst, &curves, as_of)
            .expect("forced call price");
        assert!(estimate.stderr.is_some_and(|error| error > 0.0));
        let mc_price = estimate.mean.amount();
        assert!(
            (mc_price - expected_called).abs() < 0.00001,
            "called note {mc_price} should be worth the call price plus accrued \
             at the call date {expected_called}"
        );

        // The unsampled payoff exposes the undiscounted redemption alone.
        let schedule = build_schedule(&inst, as_of, &term_forward).expect("callable schedule");
        assert_eq!(schedule.exercise_times.len(), 1);
        assert_eq!(schedule.exercise_times[0], 0.4958904109589041);
        let payoff = CallableRangeAccrualPayoff {
            lower_bound: 0.02,
            upper_bound: 0.04,
            coupon_rate: 2.9917808219178084,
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
            log_bank_at_final_payment: None,
            basis: ShortRateBasis::new(2).expect("basis"),
            rate_center: discount_rate,
        };
        let redemption = payoff
            .intrinsic_at(0, discount_rate, Currency::USD)
            .expect("redemption")
            .amount();
        assert_eq!(redemption, expected_redemption);
    }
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
        low_vol_pricer()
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
    // Par plus the full 6% coupon for 546 ACT/365F days at a flat
    // 2% continuous rate. Same pair variance as the locked note.
    let expected = 1_057_633.268_817_598_5;
    assert!((callable_pv - expected).abs() < 0.00001, "{callable_pv}");
    assert!((bullet_pv - expected).abs() < 0.00001, "{bullet_pv}");
}

#[test]
fn call_date_after_the_final_payment_is_rejected() {
    let as_of = date(2025, Month::January, 1);
    let curves = market(as_of, 0.02, 0.03);
    let inst = test_callable(vec![date(2027, Month::January, 1)], None, 0.06);

    let error = low_vol_pricer()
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
    let result = low_vol_pricer()
        .price_dyn(&inst, &curves, as_of)
        .expect("price");

    assert!((result.value.amount() - 1057633.2688175982).abs() < 0.00001);
    assert_eq!(
        result.get_measures()
            [&finstack_quant_valuations_core::metrics::MetricId::custom("mc_num_paths")],
        10_000.0,
    );
}

#[test]
fn missing_discount_curve_surfaces_as_not_found() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of, 0.02, 0.03);
    let mut callable = test_callable(vec![date(2026, Month::January, 1)], None, 0.05);
    let pricer = low_vol_pricer();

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

#[test]
fn continuation_basis_uses_normalized_fraction_and_interaction() {
    let payment_date = date(2026, Month::July, 1);
    let events = vec![CallableRangeAccrualEvent::default(); 2];
    let payoff = CallableRangeAccrualPayoff {
        lower_bound: 0.02,
        upper_bound: 0.04,
        coupon_rate: 0.05,
        notional: 1_000_000.0,
        events: events.into(),
        calls: Arc::from([(payment_date, 1.0)]),
        final_call_fraction: None,
        past_in_range: 1,
        total_past_observations: 2,
        future_observations: 2,
        days_in_range: 1,
        observations_seen: 2,
        next_event: 2,
        log_bank_at_final_payment: None,
        basis: ShortRateBasis::new(2).expect("basis"),
        rate_center: 0.03,
    };
    let row = payoff.continuation_basis(0, 0.5, 0.05);
    assert_eq!(row.len(), 5, "basis must be [1, x, x^2, h, x*h]: {row:?}");
    // x = 0.05 - 0.03 = 0.02, h = (1 + 1) / (2 + 2) = 0.5, x * h = 0.01.
    for (actual, expected) in row.into_iter().zip([1.0, 0.02, 0.0004, 0.5, 0.01]) {
        assert!((actual - expected).abs() < 1e-15, "{actual} vs {expected}");
    }
}
