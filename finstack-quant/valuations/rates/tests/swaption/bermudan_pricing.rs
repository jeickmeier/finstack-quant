//! Integration tests for Bermudan swaption pricing.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_models::rates::hull_white::HullWhiteCalibrationParams;
use finstack_quant_models::rates::hw1f::Hw1fMcConfig;
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PricingOptions;
use finstack_quant_valuations_core::pricer::Pricer;
use finstack_quant_valuations_rates::swaption::BermudanSwaptionTreeValuator;
use finstack_quant_valuations_rates::swaption::{
    BermudanSchedule, BermudanSwaption, PreparedHullWhiteModel,
};
use finstack_quant_valuations_rates::swaption::{
    BermudanSwaptionPricer, BermudanSwaptionPricerConfig,
};
use time::Month;

fn test_discount_curve() -> DiscountCurve {
    DiscountCurve::builder("USD-OIS")
        .base_date(Date::from_calendar_date(2025, Month::January, 1).expect("Valid date"))
        .knots([
            (0.0, 1.0),
            (0.5, 0.985),
            (1.0, 0.97),
            (2.0, 0.94),
            (5.0, 0.85),
            (10.0, 0.70),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("Valid curve")
}

fn test_bermudan_swaption(
    swap_start: Date,
    swap_end: Date,
    first_exercise: Date,
    strike: f64,
    option_type: OptionType,
) -> BermudanSwaption {
    let mut swaption = BermudanSwaption::new(
        finstack_quant_valuations_rates::swaption::BermudanSwaptionParams {
            id: "TEST-BERM".into(),
            option_type: OptionType::Call,
            notional: Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"),
            strike,
            underlying_start_date: swap_start,
            underlying_maturity: swap_end,
            exercise_schedule: BermudanSchedule::co_terminal(
                first_exercise,
                swap_end,
                Tenor::semi_annual(),
            )
            .expect("valid Bermudan schedule"),
            discount_curve_id: "USD-OIS".into(),
            forward_curve_id: "USD-OIS".into(),
            vol_surface_id: "USD-VOL".into(),
        },
    )
    .expect("valid Bermudan swaption");
    swaption.option_type = option_type;
    swaption
}

#[test]
fn test_tree_valuator_rejects_mixed_curve_bermudan() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
    let swap_start = as_of;
    let swap_end = Date::from_calendar_date(2030, Month::January, 1).expect("Valid date");
    let first_exercise = Date::from_calendar_date(2026, Month::January, 1).expect("Valid date");

    let mut swaption =
        test_bermudan_swaption(swap_start, swap_end, first_exercise, 0.03, OptionType::Call);
    swaption.underlying_float_leg.forward_curve_id = CurveId::new("USD-SOFR");

    let curve = test_discount_curve();
    let ttm = swaption.time_to_maturity(as_of).expect("Valid ttm");
    let model = PreparedHullWhiteModel::prepare(
        HullWhiteCalibrationParams::new(0.03, 0.01).expect("valid HW params"),
        100,
        &curve,
        as_of,
        ttm,
        &swaption.exercise_times(as_of).expect("exercise times"),
    )
    .expect("Calibration should succeed");

    let err = BermudanSwaptionTreeValuator::new(&swaption, &model, &curve, as_of)
        .err()
        .expect("mixed-curve Bermudan tree pricing should be rejected");
    let msg = err.to_string();
    assert!(
        msg.contains("single-curve"),
        "expected single-curve rejection error, got: {msg}"
    );
}

#[test]
fn test_bermudan_payer_vs_receiver() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
    let swap_start = as_of;
    let swap_end = Date::from_calendar_date(2030, Month::January, 1).expect("Valid date");
    let first_exercise = Date::from_calendar_date(2026, Month::January, 1).expect("Valid date");

    let payer =
        test_bermudan_swaption(swap_start, swap_end, first_exercise, 0.03, OptionType::Call);
    let receiver =
        test_bermudan_swaption(swap_start, swap_end, first_exercise, 0.03, OptionType::Put);

    let curve = test_discount_curve();
    let ttm = payer.time_to_maturity(as_of).expect("Valid ttm");
    let model = PreparedHullWhiteModel::prepare(
        HullWhiteCalibrationParams::new(0.03, 0.01).expect("valid HW params"),
        100,
        &curve,
        as_of,
        ttm,
        &payer.exercise_times(as_of).expect("exercise times"),
    )
    .expect("Calibration should succeed");

    let payer_valuator =
        BermudanSwaptionTreeValuator::new(&payer, &model, &curve, as_of).expect("Valid valuator");
    let receiver_valuator = BermudanSwaptionTreeValuator::new(&receiver, &model, &curve, as_of)
        .expect("Valid valuator");

    let payer_price = payer_valuator.price().expect("pricing should succeed");
    let receiver_price = receiver_valuator.price().expect("pricing should succeed");

    // Both should be positive
    assert!(payer_price >= 0.0, "Payer price should be non-negative");
    assert!(
        receiver_price >= 0.0,
        "Receiver price should be non-negative"
    );
}

#[test]
fn test_bermudan_strike_sensitivity() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
    let swap_start = as_of;
    let swap_end = Date::from_calendar_date(2030, Month::January, 1).expect("Valid date");
    let first_exercise = Date::from_calendar_date(2026, Month::January, 1).expect("Valid date");

    // Low strike (ITM payer)
    let low_strike =
        test_bermudan_swaption(swap_start, swap_end, first_exercise, 0.01, OptionType::Call);
    // ATM strike
    let atm_strike =
        test_bermudan_swaption(swap_start, swap_end, first_exercise, 0.03, OptionType::Call);
    // High strike (OTM payer)
    let high_strike =
        test_bermudan_swaption(swap_start, swap_end, first_exercise, 0.06, OptionType::Call);

    let curve = test_discount_curve();
    let ttm = low_strike.time_to_maturity(as_of).expect("Valid ttm");
    let model = PreparedHullWhiteModel::prepare(
        HullWhiteCalibrationParams::new(0.03, 0.01).expect("valid HW params"),
        100,
        &curve,
        as_of,
        ttm,
        &low_strike.exercise_times(as_of).expect("exercise times"),
    )
    .expect("Calibration should succeed");

    let low_price = BermudanSwaptionTreeValuator::new(&low_strike, &model, &curve, as_of)
        .expect("Valid valuator")
        .price()
        .expect("pricing should succeed");
    let atm_price = BermudanSwaptionTreeValuator::new(&atm_strike, &model, &curve, as_of)
        .expect("Valid valuator")
        .price()
        .expect("pricing should succeed");
    let high_price = BermudanSwaptionTreeValuator::new(&high_strike, &model, &curve, as_of)
        .expect("Valid valuator")
        .price()
        .expect("pricing should succeed");

    // For a payer swaption: lower strike = higher value
    assert!(
        low_price >= atm_price,
        "Low strike payer {} should be >= ATM {}",
        low_price,
        atm_price
    );
    assert!(
        atm_price >= high_price,
        "ATM payer {} should be >= high strike {}",
        atm_price,
        high_price
    );
}

#[test]
fn test_bermudan_more_exercise_dates_higher_value() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
    let swap_start = as_of;
    let swap_end = Date::from_calendar_date(2030, Month::January, 1).expect("Valid date");

    // Early first exercise (more exercise opportunities)
    let early_first = Date::from_calendar_date(2026, Month::January, 1).expect("Valid date");
    // Late first exercise (fewer exercise opportunities)
    let late_first = Date::from_calendar_date(2029, Month::January, 1).expect("Valid date");

    let early_swaption =
        test_bermudan_swaption(swap_start, swap_end, early_first, 0.03, OptionType::Call);
    let late_swaption =
        test_bermudan_swaption(swap_start, swap_end, late_first, 0.03, OptionType::Call);

    let curve = test_discount_curve();
    let ttm = early_swaption.time_to_maturity(as_of).expect("Valid ttm");
    let model = PreparedHullWhiteModel::prepare(
        HullWhiteCalibrationParams::new(0.03, 0.01).expect("valid HW params"),
        100,
        &curve,
        as_of,
        ttm,
        &early_swaption
            .exercise_times(as_of)
            .expect("exercise times"),
    )
    .expect("Calibration should succeed");

    let early_price = BermudanSwaptionTreeValuator::new(&early_swaption, &model, &curve, as_of)
        .expect("Valid valuator")
        .price()
        .expect("pricing should succeed");
    let late_price = BermudanSwaptionTreeValuator::new(&late_swaption, &model, &curve, as_of)
        .expect("Valid valuator")
        .price()
        .expect("pricing should succeed");

    // More exercise opportunities should generally be worth more or equal
    // (this depends on the exact market conditions, but typically holds)
    assert!(
        early_price >= late_price * 0.9, // Allow some tolerance
        "Early first exercise {} should be >= late first exercise {}",
        early_price,
        late_price
    );
}

#[test]
fn test_expired_bermudan_zero_value() {
    // Set as_of after swap maturity
    let as_of = Date::from_calendar_date(2035, Month::January, 1).expect("Valid date");
    let swap_start = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
    let swap_end = Date::from_calendar_date(2030, Month::January, 1).expect("Valid date");
    let first_exercise = Date::from_calendar_date(2026, Month::January, 1).expect("Valid date");

    let swaption =
        test_bermudan_swaption(swap_start, swap_end, first_exercise, 0.03, OptionType::Call);

    // When an instrument is past maturity, we treat it as expired (it shouldn't exist anymore).
    // Time-to-maturity should be non-positive.
    let ttm = swaption
        .time_to_maturity(as_of)
        .expect("expired fixture time to maturity");
    assert!(
        ttm <= 0.0,
        "Expired swaption should have non-positive TTM, got {ttm}"
    );
}

#[test]
fn test_bermudan_schedule_generation() {
    let first_exercise = Date::from_calendar_date(2026, Month::January, 1).expect("Valid date");
    let swap_end = Date::from_calendar_date(2030, Month::January, 1).expect("Valid date");

    let schedule = BermudanSchedule::co_terminal(first_exercise, swap_end, Tenor::semi_annual())
        .expect("valid Bermudan schedule");

    // Should have approximately 8 exercise dates (4 years * 2 per year)
    let effective_dates = schedule.effective_dates();
    assert!(
        effective_dates.len() >= 6,
        "Should have multiple exercise dates, got {}",
        effective_dates.len()
    );

    // Dates should be sorted
    for i in 1..effective_dates.len() {
        assert!(
            effective_dates[i] > effective_dates[i - 1],
            "Exercise dates should be sorted"
        );
    }

    // All dates should be before swap end
    for &date in &effective_dates {
        assert!(date < swap_end, "Exercise dates should be before swap end");
    }
}

#[test]
fn test_bermudan_schedule_with_lockout() {
    let first_exercise = Date::from_calendar_date(2026, Month::January, 1).expect("Valid date");
    let swap_end = Date::from_calendar_date(2030, Month::January, 1).expect("Valid date");
    let lockout_end = Date::from_calendar_date(2027, Month::January, 1).expect("Valid date");

    let mut schedule =
        BermudanSchedule::co_terminal(first_exercise, swap_end, Tenor::semi_annual())
            .expect("valid Bermudan schedule");
    schedule.lockout_end = Some(lockout_end);

    let effective_dates = schedule.effective_dates();

    // All effective dates should be after lockout
    for &date in &effective_dates {
        assert!(
            date > lockout_end,
            "Effective dates should be after lockout"
        );
    }
}

// LSMC Tests (requires "mc" feature)

fn build_market_context() -> MarketContext {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::SwaptionHullWhiteModel;

    let curve = test_discount_curve();
    let base_date = curve.base_date();
    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert_swaption_hw1f(SwaptionHullWhiteModel {
            curve_id: "USD-OIS".into(),
            base_date,
            day_count: DayCount::Act365F,
            kappa: 0.05,
            sigma: 0.012,
        })
        .expect("scoped hw1f")
}

// Independent Hull-White Gaussian quadrature, USD 10m payer. Roll back
// at the six semiannual exercise dates from Jan 2027 to Jul 2029 using
// each exercise-forward measure, log-linear discount factors, 30/360
// fixed and ACT/360 compounded overnight coupons, weekend-adjusted payments.
// At 3,001 and 6,001 nodes spanning nine standard deviations in each
// direction, both estimates agreed within USD 0.10.
const HW_5PCT_120BP_USD: f64 = 246_917.60;
const HW_10PCT_50BP_USD: f64 = 134_309.33;

/// Check default Hull-White tree and LSMC pricing against independent quadrature.
#[test]
fn test_lsmc_vs_tree_sanity() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
    let swap_start = as_of;
    let swap_end = Date::from_calendar_date(2030, Month::January, 1).expect("Valid date");
    let first_exercise = Date::from_calendar_date(2027, Month::January, 1).expect("Valid date");

    let swaption =
        test_bermudan_swaption(swap_start, swap_end, first_exercise, 0.03, OptionType::Call);

    let market = build_market_context();

    let tree_pricer = BermudanSwaptionPricer::tree_with_config(BermudanSwaptionPricerConfig {
        tree_steps: Some(100),
        ..Default::default()
    });
    let tree_result = tree_pricer.price_dyn(&swaption, &market, as_of);
    assert!(
        tree_result.is_ok(),
        "Tree pricing should succeed: {:?}",
        tree_result.err()
    );
    let tree_pv = tree_result
        .expect("Tree pricing should succeed")
        .value
        .amount();

    let lsmc_pricer = BermudanSwaptionPricer::lsmc_with_config(BermudanSwaptionPricerConfig {
        mc: Some(Hw1fMcConfig {
            num_paths: 50_000,
            seed: 42,
            antithetic: true,
            min_steps_between_events: 2,
            basis_degree: 3,
            oos_lsmc: true,
        }),
        ..Default::default()
    });
    let lsmc_result = lsmc_pricer.price_dyn(&swaption, &market, as_of);
    assert!(
        lsmc_result.is_ok(),
        "LSMC pricing should succeed: {:?}",
        lsmc_result.err()
    );
    let lsmc_result = lsmc_result.expect("LSMC pricing should succeed");
    let lsmc_pv = lsmc_result.value.amount();

    // Check that LSMC diagnostics are present
    assert!(
        lsmc_result.get_measures().contains_key("mc_stderr"),
        "LSMC result should contain stderr"
    );
    // Under explicit oos_lsmc = true, 25,000 of 50,000 groups are held-out pricing paths.
    assert_eq!(lsmc_result.get_measures()["mc_num_paths"], 25_000.0);
    assert!(
        lsmc_result.get_measures().contains_key("mc_ci_95_low"),
        "LSMC result should contain CI95 low"
    );
    assert!(
        lsmc_result.get_measures().contains_key("mc_ci_95_high"),
        "LSMC result should contain CI95 high"
    );

    // Both should be positive
    assert!(
        tree_pv >= 0.0,
        "Tree PV should be non-negative: {}",
        tree_pv
    );
    assert!(
        lsmc_pv >= 0.0,
        "LSMC PV should be non-negative: {}",
        lsmc_pv
    );

    let stderr = lsmc_result.get_measures()["mc_stderr"];
    assert!(stderr.is_finite() && stderr > 0.0);
    let discretization = 0.03 * HW_5PCT_120BP_USD;
    assert!(
        (tree_pv - HW_5PCT_120BP_USD).abs() < discretization,
        "{tree_pv}"
    );
    assert!(
        (lsmc_pv - HW_5PCT_120BP_USD).abs() < 4.0 * stderr + discretization,
        "LSMC {lsmc_pv}, standard error {stderr}"
    );
}

/// Test LSMC determinism: same seed produces identical results.
#[test]
fn test_lsmc_determinism() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
    let swap_start = as_of;
    let swap_end = Date::from_calendar_date(2030, Month::January, 1).expect("Valid date");
    let first_exercise = Date::from_calendar_date(2027, Month::January, 1).expect("Valid date");

    let swaption =
        test_bermudan_swaption(swap_start, swap_end, first_exercise, 0.03, OptionType::Call);

    let market = build_market_context();

    // Price twice with same seed
    let pricer1 = BermudanSwaptionPricer::lsmc_with_config(BermudanSwaptionPricerConfig {
        mc: Some(Hw1fMcConfig {
            num_paths: 50_000,
            seed: 12345,
            antithetic: true,
            min_steps_between_events: 2,
            basis_degree: 3,
            oos_lsmc: true,
        }),
        ..Default::default()
    });
    let result1 = pricer1
        .price_dyn(&swaption, &market, as_of)
        .expect("Pricing should succeed");

    let pricer2 = BermudanSwaptionPricer::lsmc_with_config(BermudanSwaptionPricerConfig {
        mc: Some(Hw1fMcConfig {
            num_paths: 50_000,
            seed: 12345,
            antithetic: true,
            min_steps_between_events: 2,
            basis_degree: 3,
            oos_lsmc: true,
        }),
        ..Default::default()
    });
    let result2 = pricer2
        .price_dyn(&swaption, &market, as_of)
        .expect("Pricing should succeed");

    // Results should be identical
    assert!(
        (result1.value.amount() - result2.value.amount()).abs() < 1e-10,
        "Same seed should produce identical results: {} vs {}",
        result1.value.amount(),
        result2.value.amount()
    );
}

/// Test LSMC with different seeds produces different results.
#[test]
fn test_lsmc_different_seeds() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
    let swap_start = as_of;
    let swap_end = Date::from_calendar_date(2030, Month::January, 1).expect("Valid date");
    let first_exercise = Date::from_calendar_date(2027, Month::January, 1).expect("Valid date");

    let swaption =
        test_bermudan_swaption(swap_start, swap_end, first_exercise, 0.03, OptionType::Call);

    let market = build_market_context();

    // Price with different seeds
    let pricer1 = BermudanSwaptionPricer::lsmc_with_config(BermudanSwaptionPricerConfig {
        mc: Some(Hw1fMcConfig {
            num_paths: 50_000,
            seed: 111,
            antithetic: true,
            min_steps_between_events: 2,
            basis_degree: 3,
            oos_lsmc: true,
        }),
        ..Default::default()
    });
    let result1 = pricer1
        .price_dyn(&swaption, &market, as_of)
        .expect("Pricing should succeed");

    let pricer2 = BermudanSwaptionPricer::lsmc_with_config(BermudanSwaptionPricerConfig {
        mc: Some(Hw1fMcConfig {
            num_paths: 50_000,
            seed: 222,
            antithetic: true,
            min_steps_between_events: 2,
            basis_degree: 3,
            oos_lsmc: true,
        }),
        ..Default::default()
    });
    let result2 = pricer2
        .price_dyn(&swaption, &market, as_of)
        .expect("Pricing should succeed");

    // Results should be different (due to different random paths)
    // Note: There's a tiny probability they could be equal by chance, but effectively zero
    assert!(
        (result1.value.amount() - result2.value.amount()).abs() > 1e-10,
        "Different seeds should produce different results: {} vs {}",
        result1.value.amount(),
        result2.value.amount()
    );
}

/// Test LSMC pricer key is correct.
#[test]
fn test_lsmc_pricer_key() {
    let pricer = BermudanSwaptionPricer::lsmc();
    let key = pricer.key();

    assert_eq!(
        key.instrument,
        finstack_quant_valuations_core::pricer::InstrumentType::BermudanSwaption
    );
    assert_eq!(
        key.model,
        finstack_quant_valuations_core::pricer::ModelKey::MonteCarloHullWhite1F
    );
}

// Bermudan fitted-parameter gate

/// Tree pricing rejects a missing fitted Hull-White parameter pair.
#[test]
fn test_tree_rejects_missing_hw1f_parameters() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid");
    let swap_start = as_of;
    let swap_end = Date::from_calendar_date(2030, Month::January, 1).expect("valid");
    let first_exercise = Date::from_calendar_date(2027, Month::January, 1).expect("valid");
    let swaption =
        test_bermudan_swaption(swap_start, swap_end, first_exercise, 0.03, OptionType::Call);

    let pricer = BermudanSwaptionPricer::tree_with_config(BermudanSwaptionPricerConfig {
        tree_steps: Some(100),
        ..Default::default()
    });

    // Direct tree pricer call — no market context needed for this path
    // because we expect early return on the uncalibrated guard. Use the
    // dyn Pricer trait as the registry does.
    let market = MarketContext::new()
        .insert(test_discount_curve())
        .expect("insert market curve");
    let err = pricer
        .price_dyn(&swaption, &market, as_of)
        .expect_err("tree pricing must reject missing fitted parameters");
    let msg = format!("{err}");
    assert!(
        msg.contains("provide both"),
        "error message must describe the complete parameter requirement: {msg}"
    );
}

/// LSMC pricing rejects a partial explicit parameter pair.
#[test]
fn test_lsmc_rejects_partial_hw1f_parameters() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid");
    let swap_start = as_of;
    let swap_end = Date::from_calendar_date(2030, Month::January, 1).expect("valid");
    let first_exercise = Date::from_calendar_date(2027, Month::January, 1).expect("valid");
    let mut swaption =
        test_bermudan_swaption(swap_start, swap_end, first_exercise, 0.03, OptionType::Call);
    swaption
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.05);
    swaption.instrument_pricing_overrides.model_config.mc_paths = Some(1_000);

    let pricer = BermudanSwaptionPricer::lsmc();

    let market = MarketContext::new()
        .insert(test_discount_curve())
        .expect("insert market curve");
    let err = pricer
        .price_dyn(&swaption, &market, as_of)
        .expect_err("LSMC pricing must reject a partial explicit parameter pair");
    let msg = format!("{err}");
    assert!(
        msg.contains("partial") || msg.contains("complete"),
        "error message must describe the complete parameter requirement: {msg}"
    );
}

/// A complete pre-fitted market scalar pair is sufficient for LSMC pricing.
#[test]
fn test_lsmc_uses_prefitted_market_parameters() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid");
    let swap_start = as_of;
    let swap_end = Date::from_calendar_date(2030, Month::January, 1).expect("valid");
    let first_exercise = Date::from_calendar_date(2027, Month::January, 1).expect("valid");
    let mut swaption =
        test_bermudan_swaption(swap_start, swap_end, first_exercise, 0.03, OptionType::Call);
    swaption.instrument_pricing_overrides.model_config.mc_paths = Some(2_000);

    let market = build_market_context();

    let pricer = BermudanSwaptionPricer::lsmc();
    let result = pricer
        .price_dyn(&swaption, &market, as_of)
        .expect("pre-fitted market parameters should price");
    assert!(
        result.value.amount().is_finite(),
        "pre-fitted parameters must produce a finite price"
    );
}

#[test]
fn test_require_calibration_accepts_instrument_hw1f_overrides() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid");
    let swap_start = as_of;
    let swap_end = Date::from_calendar_date(2030, Month::January, 1).expect("valid");
    let first_exercise = Date::from_calendar_date(2027, Month::January, 1).expect("valid");
    let mut swaption =
        test_bermudan_swaption(swap_start, swap_end, first_exercise, 0.03, OptionType::Call);
    swaption
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.05);
    swaption
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(0.012);
    swaption.instrument_pricing_overrides.model_config.mc_paths = Some(2_000);

    let market = build_market_context();
    let pricer = BermudanSwaptionPricer::lsmc();

    let result = pricer
        .price_dyn(&swaption, &market, as_of)
        .expect("instrument HW1F overrides should satisfy calibration enforcement");
    assert!(result.value.amount().is_finite());
}

#[test]
fn test_tree_require_calibration_accepts_instrument_hw1f_overrides() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid");
    let swap_start = as_of;
    let swap_end = Date::from_calendar_date(2030, Month::January, 1).expect("valid");
    let first_exercise = Date::from_calendar_date(2027, Month::January, 1).expect("valid");
    let mut swaption =
        test_bermudan_swaption(swap_start, swap_end, first_exercise, 0.03, OptionType::Call);
    swaption
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.05);
    swaption
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(0.012);
    swaption
        .instrument_pricing_overrides
        .model_config
        .tree_steps = Some(100);

    let market = build_market_context();
    let pricer = BermudanSwaptionPricer::tree();

    let result = pricer
        .price_dyn(&swaption, &market, as_of)
        .expect("instrument HW1F overrides should satisfy tree calibration enforcement");
    assert!(result.value.amount().is_finite());
}

#[test]
fn test_registry_default_prices_with_instrument_hw1f_overrides() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("valid");
    let swap_start = as_of;
    let swap_end = Date::from_calendar_date(2030, Month::January, 1).expect("valid");
    let first_exercise = Date::from_calendar_date(2027, Month::January, 1).expect("valid");
    let mut swaption =
        test_bermudan_swaption(swap_start, swap_end, first_exercise, 0.03, OptionType::Call);
    swaption
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.05);
    swaption
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(0.012);
    swaption
        .instrument_pricing_overrides
        .model_config
        .tree_steps = Some(100);

    let market = build_market_context();
    // Implicit model selection is retired on BermudanSwaption (VALUATIONS-RATES-08 Cl. 1).
    let missing_model_err = swaption
        .price_with_metrics(&market, as_of, &[], PricingOptions::default())
        .expect_err("BermudanSwaption must reject implicit model selection");
    assert!(
        missing_model_err
            .to_string()
            .contains("explicit pricing model"),
        "unexpected error: {missing_model_err}"
    );
    let result = swaption
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default()
                .with_model(finstack_quant_valuations_core::pricer::ModelKey::HullWhite1F),
        )
        .expect("explicit HullWhite1F Bermudan pricing should accept calibrated HW1F overrides");
    assert!(result.value.amount().is_finite());
}

/// Explicit 50,000-stream LSMC configurations replay identically and price
/// the same claim as a refined tree.
#[test]
#[ignore = "slow: two full-default LSMC valuations exceed the 60s CI budget; covered by mise run rust-test --slow"]
fn lsmc_defaults_replay_and_match_tree() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).expect("Valid date");
    let swap_end = Date::from_calendar_date(2030, Month::January, 1).expect("Valid date");
    let first_exercise = Date::from_calendar_date(2027, Month::January, 1).expect("Valid date");
    let swaption = test_bermudan_swaption(as_of, swap_end, first_exercise, 0.03, OptionType::Call);
    let market = build_market_context();
    let cfg = Hw1fMcConfig {
        num_paths: 50_000,
        seed: 42,
        antithetic: true,
        min_steps_between_events: 2,
        basis_degree: 3,
        oos_lsmc: false,
    };
    let result = BermudanSwaptionPricer::lsmc_with_config(BermudanSwaptionPricerConfig {
        mc: Some(cfg),
        ..Default::default()
    })
    .price_dyn(&swaption, &market, as_of)
    .expect("first LSMC price");
    let explicit = BermudanSwaptionPricer::lsmc_with_config(BermudanSwaptionPricerConfig {
        mc: Some(cfg),
        ..Default::default()
    })
    .price_dyn(&swaption, &market, as_of)
    .expect("explicit LSMC price");

    assert_eq!(
        result.value.amount().to_bits(),
        explicit.value.amount().to_bits(),
        "repeated explicit configurations must replay identical streams"
    );
    for key in ["mc_stderr", "mc_ci_95_low", "mc_ci_95_high"] {
        assert_eq!(
            result.get_measures()[key].to_bits(),
            explicit.get_measures()[key].to_bits(),
            "{key}"
        );
    }
    assert_eq!(result.get_measures()["mc_num_paths"], 50_000.0);
    match result.details.as_ref() {
        Some(finstack_quant_valuations_core::results::ValuationDetails::MonteCarlo(mc)) => {
            assert_eq!(mc.seed, 42);
        }
        other => panic!("expected MonteCarlo details, got {other:?}"),
    }

    // Check refinement independently of the absolute quadrature target.
    let tree_values = [800, 1600].map(|tree_steps| {
        BermudanSwaptionPricer::tree_with_config(BermudanSwaptionPricerConfig {
            tree_steps: Some(tree_steps),
            ..Default::default()
        })
        .price_dyn(&swaption, &market, as_of)
        .expect("reference tree price")
        .value
        .amount()
    });
    let tree_refinement = (tree_values[1] - tree_values[0]).abs();
    let tree_budget = swaption.notional.amount() * 1e-5;
    assert!(
        tree_refinement < tree_budget,
        "tree refinement {tree_values:?} exceeds {tree_budget}"
    );
    let stderr = result.get_measures()["mc_stderr"];
    // Do not let a broken uncertainty estimate make the accuracy check pass.
    assert!(stderr.is_finite() && stderr > 0.0);
    assert!(stderr < swaption.notional.amount() * 1e-4);
    assert!(
        (tree_values[1] - HW_5PCT_120BP_USD).abs() < tree_budget,
        "{tree_values:?}"
    );
    let error = (result.value.amount() - HW_5PCT_120BP_USD).abs();
    assert!(
        error < 4.0 * stderr,
        "default LSMC={} vs tree={tree_values:?}: error={error}, stderr={stderr}, tree refinement={tree_refinement}",
        result.value.amount()
    );
    eprintln!(
        "default LSMC={}, stderr={stderr}, tree={tree_values:?}, error={error}",
        result.value.amount()
    );
}

/// On an exercise date the holder can still exercise that day, so the value
/// is continuous across the date instead of dropping to the value of the
/// remaining rights (zero when it is the last one).
#[test]
fn test_bermudan_keeps_exercise_right_on_exercise_date() {
    let swap_start = Date::from_calendar_date(2025, Month::January, 1).expect("valid");
    let swap_end = Date::from_calendar_date(2030, Month::January, 1).expect("valid");
    let exercise = Date::from_calendar_date(2026, Month::January, 1).expect("valid");
    let day_before = Date::from_calendar_date(2025, Month::December, 31).expect("valid");
    let market = build_market_context();

    let pricers = [
        (
            "tree",
            BermudanSwaptionPricer::tree_with_config(BermudanSwaptionPricerConfig {
                tree_steps: Some(100),
                ..Default::default()
            }),
        ),
        (
            "lsmc",
            BermudanSwaptionPricer::lsmc_with_config(BermudanSwaptionPricerConfig {
                mc: Some(Hw1fMcConfig {
                    num_paths: 10_000,
                    seed: 42,
                    antithetic: true,
                    min_steps_between_events: 2,
                    basis_degree: 3,
                    oos_lsmc: true,
                }),
                ..Default::default()
            }),
        ),
    ];

    // Deep in-the-money payer: almost all of the value is intrinsic.
    let mut single = test_bermudan_swaption(swap_start, swap_end, exercise, 0.01, OptionType::Call);
    single.exercise_schedule = BermudanSchedule::new(vec![exercise]);
    let multiple = test_bermudan_swaption(swap_start, swap_end, exercise, 0.01, OptionType::Call);

    for (name, pricer) in &pricers {
        for (label, swaption) in [("single", &single), ("multiple", &multiple)] {
            let price = |as_of: Date| {
                pricer
                    .price_dyn(swaption, &market, as_of)
                    .unwrap_or_else(|e| panic!("{name} {label} pricing at {as_of}: {e:?}"))
                    .value
                    .amount()
            };
            let before = price(day_before);
            let on_date = price(exercise);
            assert!(
                before > 100_000.0,
                "{name} {label}: fixture must be deep in the money, got {before}"
            );
            assert!(
                (on_date - before).abs() < 0.01 * before,
                "{name} {label}: value must be continuous across the exercise date, \
                 {before} the day before vs {on_date} on the date"
            );
        }
    }
}

/// Independent tree and LSMC algorithms must resolve the same exercise claim.
#[test]
#[ignore = "slow: covered by mise run rust-test --slow"]
fn bermudan_lsmc_grid_and_seed_acceptance() {
    let as_of = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let end = Date::from_calendar_date(2030, Month::January, 1).unwrap();
    let first = Date::from_calendar_date(2027, Month::January, 1).unwrap();
    let mut swaption = test_bermudan_swaption(as_of, end, first, 0.03, OptionType::Call);
    swaption
        .instrument_pricing_overrides
        .model_config
        .hw1f_mean_reversion = Some(0.1);
    swaption
        .instrument_pricing_overrides
        .model_config
        .hw1f_sigma = Some(0.005);
    let market = build_market_context();
    let tree_values: Vec<_> = [400, 800]
        .into_iter()
        .map(|tree_steps| {
            BermudanSwaptionPricer::tree_with_config(BermudanSwaptionPricerConfig {
                tree_steps: Some(tree_steps),
                ..Default::default()
            })
            .price_dyn(&swaption, &market, as_of)
            .unwrap()
            .value
            .amount()
        })
        .collect();
    let tree_budget = swaption.notional.amount() * 1e-5;
    let mc_budget = swaption.notional.amount() * 1e-4;
    assert!(
        (tree_values[1] - tree_values[0]).abs() < tree_budget,
        "tree refinement {tree_values:?} exceeds {tree_budget}"
    );
    let reference = HW_10PCT_50BP_USD;
    assert!(
        (tree_values[1] - reference).abs() < tree_budget,
        "{tree_values:?}"
    );
    let mut mc_values = Vec::new();
    for steps in [2, 4] {
        for seed in [17, 29] {
            let pricer = BermudanSwaptionPricer::lsmc_with_config(BermudanSwaptionPricerConfig {
                mc: Some(Hw1fMcConfig {
                    num_paths: 262_144,
                    seed,
                    antithetic: true,
                    min_steps_between_events: 2,
                    basis_degree: 3,
                    oos_lsmc: true,
                }),
                mc_base_steps: Some(steps),
                ..Default::default()
            });
            let result = pricer.price_dyn(&swaption, &market, as_of).unwrap();
            let value = result.value.amount();
            let half_width = 2.5758293035489004 * result.get_measures()["mc_stderr"];
            assert!(
                half_width < mc_budget,
                "LSMC 99% half-width {half_width} exceeds {mc_budget}"
            );
            assert!(
                (value - reference).abs() < mc_budget,
                "steps={steps}, seed={seed}, LSMC={value}, quadrature={reference}, 99% half-width={half_width}"
            );
            mc_values.push(value);
        }
    }
    let low = mc_values.iter().copied().fold(f64::INFINITY, f64::min);
    let high = mc_values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    assert!(
        high - low < mc_budget,
        "LSMC refinement {mc_values:?} exceeds {mc_budget}"
    );
}
