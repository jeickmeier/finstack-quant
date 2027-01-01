//! Three-year TARN with an unreachable target and a zero coupon floor.
//!
//! Independent Hull-White decomposition into a bond and a strip of
//! in-advance floorlets. The reference uses the exact bond option formula
//! on the dated curve. Test the production lattice's calibration separately
//! from the production Monte Carlo note price.

#![allow(clippy::expect_used)]
#![allow(clippy::unwrap_used)]

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::rates::hull_white::HullWhiteCalibrationParams;
use finstack_quant_models::rates::hw1f::Hw1fMcConfig;
use finstack_quant_models::trees::hull_white_tree::{HullWhiteTree, HullWhiteTreeConfig};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::Pricer;
use finstack_quant_valuations_exotics::exotics::tarn::{Tarn, TarnPricer};
use time::Month;

fn date(y: i32, m: Month, d: u8) -> Date {
    Date::from_calendar_date(y, m, d).expect("valid date")
}

/// Upward-sloping discount curve — the regime in which a flat-θ Vasicek
/// mis-reprices (so the test genuinely depends on the M6 fix). Zero rate rises
/// from ~2% short to ~4.5% long; knots on a fine grid so the curve is smooth.
fn sloped_discount_curve(as_of: Date) -> DiscountCurve {
    // Quarterly zero rates rise from 2% toward 4.5% with decay 0.4.
    let knots = [
        (0.0, 1.0),
        (0.25, 0.9944208554202255),
        (0.5, 0.9878090535140495),
        (0.75, 0.9803362456472571),
        (1.0, 0.9721530784065027),
        (1.25, 0.9633910094987721),
        (1.5, 0.9541641439881372),
        (1.75, 0.944571028203021),
        (2.0, 0.9346963593500858),
        (2.25, 0.9246125846206169),
        (2.5, 0.9143813753016311),
        (2.75, 0.9040549699283826),
        (3.0, 0.8936773865376109),
        (3.25, 0.883285508182407),
        (3.5, 0.8729100485210152),
        (3.75, 0.8625764058684036),
        (4.0, 0.8523054148950319),
        (4.25, 0.842114005398862),
        (4.5, 0.8320157774370269),
        (4.75, 0.8220215017122201),
        (5.0, 0.8121395535614712),
        (5.25, 0.8023762882609543),
        (5.5, 0.7927363646892369),
        (5.75, 0.7832230237171423),
        (6.0, 0.7738383270380853),
    ];
    DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots(knots)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("sloped discount curve")
}

fn market(as_of: Date) -> MarketContext {
    let discount = sloped_discount_curve(as_of);
    // Use a projection curve consistent with the discount curve so this test
    // isolates MC-vs-tree discretization rather than a deterministic basis.
    let forward =
        finstack_quant_core::market_data::term_structures::ForwardCurve::from_discount_curve(
            "USD-SOFR-6M",
            &discount,
            Some(finstack_quant_core::dates::Tenor::semi_annual()),
        );
    MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(forward)
        .expect("insert market curve")
}

/// The large target excludes early redemption over these six periods.
fn floating_note_tarn(start_date: Date, payment_dates: Vec<Date>) -> Tarn {
    Tarn {
        id: InstrumentId::new("TARN-PARITY"),
        position: finstack_quant_valuations_core::instruments::Position::Long,
        fixed_rate: rust_decimal::Decimal::new(6, 2),
        coupon_floor: rust_decimal::Decimal::ZERO,
        target_coupon: rust_decimal::Decimal::new(1_000_000_000, 0),
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        start_date,
        payment_dates,
        periods: None,
        seasoned_state: None,
        principal_status: None,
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

#[test]
fn tarn_floating_note_mc_and_hw_tree_match_independent_values() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);
    let discount_curve = market.get_discount("USD-OIS").expect("discount");

    // Semi-annual coupons over 3 years.
    let payment_dates = vec![
        date(2025, Month::July, 1),
        date(2026, Month::January, 1),
        date(2026, Month::July, 1),
        date(2027, Month::January, 1),
        date(2027, Month::July, 1),
        date(2028, Month::January, 1),
    ];
    let tarn = floating_note_tarn(date(2025, Month::January, 1), payment_dates);

    // Reversion 10%, rate volatility 40 bp.
    let hw = HullWhiteCalibrationParams::new(0.10, 0.004).expect("hw params");

    // --- Monte-Carlo (M6/M7 path) -------------------------------------------
    let mc_result = TarnPricer::with_hw_params(hw)
        .with_config(Hw1fMcConfig {
            num_paths: 60_000,
            antithetic: true,
            min_steps_between_events: 8,
            seed: 20_260_516,
            ..Default::default()
        })
        .price_dyn(&tarn, &market, as_of)
        .expect("mc price");
    let mc_pv = mc_result.value.amount();
    let mc_stderr = *mc_result
        .get_measures()
        .get(&MetricId::custom("mc_stderr"))
        .expect("mc_stderr measure");

    // Offline Hull-White floorlets, each equivalent to a call on the
    // period-end bond. USD 1m principal, 6% annual strike, Act/365F.
    // Keep the three standard errors and five basis points budget.
    let expected = 957_067.533_121_699_5;
    assert!(
        (mc_pv - expected).abs() < 3.0 * mc_stderr + 500.0,
        "{mc_pv} vs {expected}"
    );
    assert!(mc_pv > 500_000.0 && mc_pv < 1_500_000.0);

    // Hagan-West discount factors at the six mandatory grid times.
    let times = [
        0.4958904109589041,
        1.0,
        1.4958904109589042,
        2.,
        2.495890410958904,
        3.,
    ];
    let dfs = [
        0.9879247736683465,
        0.9721530784065027,
        0.9543188252084225,
        0.9346963593500858,
        0.9145503510833968,
        0.8936773865376109,
    ];
    let tree = HullWhiteTree::calibrate(
        HullWhiteTreeConfig::new(hw.kappa, hw.sigma, 1400),
        discount_curve.as_ref(),
        3.0,
        &times,
    )
    .expect("calibrated tree");
    for (time, expected) in times.into_iter().zip(dfs) {
        let step = tree.step_at_time(time).expect("mandatory payment date");
        assert!(tree.num_nodes(step).expect("valid lattice index") > 0);
        let actual = tree
            .bond_price(0, 0, time, discount_curve.as_ref())
            .expect("zero price");
        assert!(
            (actual - expected).abs() < 1e-12,
            "{time}: {actual} vs {expected}"
        );
        // The lattice's own forward induction, not only the input curve:
        // the Arrow-Debreu prices of the step add up to the discount factor
        // the drift was calibrated to.
        let state_price_sum: f64 = (0..tree.num_nodes(step).expect("valid lattice index"))
            .map(|node| tree.state_price(step, node).expect("valid lattice index"))
            .sum();
        assert!(
            (state_price_sum - expected).abs() < 1e-10,
            "{time}: state prices sum to {state_price_sum}, discount factor {expected}"
        );
    }
}

#[test]
fn tarn_zero_target_redeems_par_at_first_payment_with_zero_coupon() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);
    let payment_dates = vec![
        date(2025, Month::July, 1),
        date(2026, Month::January, 1),
        date(2026, Month::July, 1),
    ];
    let mut tarn = floating_note_tarn(as_of, payment_dates);
    tarn.target_coupon = rust_decimal::Decimal::ZERO;
    let hw = HullWhiteCalibrationParams::new(0.10, 0.004).expect("hw params");
    let res = TarnPricer::with_hw_params(hw)
        .with_config(Hw1fMcConfig {
            num_paths: 1_000,
            antithetic: true,
            min_steps_between_events: 4,
            seed: 42,
            ..Default::default()
        })
        .price_dyn(&tarn, &market, as_of)
        .expect("zero-target tarn");
    // Exact deterministic redemption at T1: 1,000,000 * DF(181/365) = 987,924.7736683465
    // with zero Monte Carlo simulation (TARN-TARGET Clause 3).
    let expected = 987_924.773_668_346_5;
    assert_eq!(
        res.get_measures().get(&MetricId::custom("mc_num_paths")),
        Some(&0.0)
    );
    assert_eq!(
        res.get_measures()
            .get(&MetricId::custom("mc_num_simulated_paths")),
        Some(&0.0)
    );
    assert!(
        !res.get_measures()
            .contains_key(&MetricId::custom("mc_stderr")),
        "zero-target deterministic TARN must have no mc_stderr"
    );
    assert!(
        (res.value.amount() - expected).abs() < 1e-8,
        "zero-target PV {} vs expected {expected}",
        res.value.amount()
    );
}

#[test]
fn tarn_binding_target_and_binding_floor_cap_total_coupon_at_target() {
    let as_of = date(2025, Month::January, 1);
    let market = market(as_of);
    let payment_dates = vec![
        date(2025, Month::July, 1),
        date(2026, Month::January, 1),
        date(2026, Month::July, 1),
        date(2027, Month::January, 1),
    ];
    // High binding floor (4% annual -> ~2% per semi-annual period) with target
    // 0.03 guarantees every path knocks out on the second payment date,
    // paying ~2% + truncated ~1% + par = 1,030,000 USD on a deterministic curve.
    let mut tarn = floating_note_tarn(as_of, payment_dates);
    tarn.coupon_floor = rust_decimal::Decimal::new(4, 2);
    tarn.target_coupon = rust_decimal::Decimal::new(3, 2);
    tarn.fixed_rate = rust_decimal::Decimal::new(1, 2); // 1% fixed < float -> floor binds!
    let hw = HullWhiteCalibrationParams::new(0.10, 0.004).expect("hw params");
    let res = TarnPricer::with_hw_params(hw)
        .with_config(Hw1fMcConfig {
            num_paths: 4_000,
            antithetic: true,
            min_steps_between_events: 4,
            seed: 99,
            ..Default::default()
        })
        .price_dyn(&tarn, &market, as_of)
        .expect("binding-target tarn");
    // Exact offline reference:
    //   c1 = (181/365) * 0.04, c2 = 0.03 - c1
    //   PV = 1,000,000 * (c1 * 0.9879247736683465 + (c2 + 1.0) * 0.9721530784065027)
    //      = 1,001,630.5120564944 USD
    // Pad of 50 USD covers HW1F 4-substep discretization and short-rate volatility sampling.
    let expected = 1_001_630.512_056_494_4;
    let stderr = *res
        .get_measures()
        .get(&MetricId::custom("mc_stderr"))
        .expect("mc_stderr");
    assert!(
        (res.value.amount() - expected).abs() < 4.0 * stderr + 50.0,
        "binding-target/floor PV {} vs expected {expected} (stderr {stderr})",
        res.value.amount()
    );
}
