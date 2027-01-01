#[path = "../../../tests/equity_option/contract/fixtures.rs"]
mod fixtures;

use super::{EquityOption, EquityOptionExercise};
use crate::equity_option::pricing;
use finstack_quant_core::dates::{DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_models::types::ExerciseStyle;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_test_support::date::date;
use finstack_quant_valuations_test_support::volatility::{act365f_clock, flat_vol_surface};
use fixtures::{DISC_ID, DIV_ID, SPOT_ID, VOL_ID, base_option, build_market_context};

fn approx_eq(actual: f64, expected: f64, tol: f64) {
    let diff = (actual - expected).abs();
    assert!(
        diff <= tol,
        "expected {expected}, got {actual} (diff {diff} > {tol})"
    );
}

/// The USD price is an independent QuantLib 1.43 BlackCalculator reference.
/// The Greek checks verify routing to the kernel for each requested metric.
#[test]
fn npv_and_greeks_match_pricer_outputs() {
    let as_of = date(2025, 1, 3);
    let expiry = date(2025, 7, 3);
    let option = base_option(expiry);
    let curves = build_market_context(as_of, 105.0, 0.22, 0.03, 0.01);

    let price = option
        .value(&curves, as_of)
        .expect("NPV calculation should succeed in test");
    // 100 calls, 181 ACT/365F days at 22% volatility.
    approx_eq(price.amount(), 968.935185906171, 5e-3);

    let expected = pricing::compute_greeks(&option, &curves, as_of)
        .expect("Greeks computation should succeed in test");

    use finstack_quant_valuations_core::instruments::{
        GreekBumps, OptionGreekKind, OptionGreeksProvider, OptionGreeksRequest,
    };
    for (kind, expected_value) in [
        (OptionGreekKind::Delta, expected.delta),
        (OptionGreekKind::Gamma, expected.gamma),
        (OptionGreekKind::Vega, expected.vega),
        (OptionGreekKind::Theta, expected.theta),
        (OptionGreekKind::Rho, expected.rho),
    ] {
        let result = option
            .option_greeks(
                &curves,
                as_of,
                &OptionGreeksRequest {
                    greek: kind,
                    base_pv: None,
                    bumps: GreekBumps::default(),
                },
            )
            .expect("direct kernel provider");
        let value = match kind {
            OptionGreekKind::Delta => result.delta,
            OptionGreekKind::Gamma => result.gamma,
            OptionGreekKind::Vega => result.vega,
            OptionGreekKind::Theta => result.theta,
            OptionGreekKind::Rho => result.rho_bp,
            _ => unreachable!(),
        }
        .expect("requested Greek");
        approx_eq(value, expected_value, 1e-12);
    }
}

#[test]
fn m13_discrete_dividend01_rejects_discrete_only_synthetic_yield() {
    use finstack_quant_valuations_core::metrics::{MetricContext, MetricId};
    let as_of = date(2025, 1, 3);
    let expiry = date(2026, 1, 3);
    let curves = build_market_context(as_of, 100.0, 0.3, 0.02, 0.0);
    let mut option = base_option(expiry);
    option.div_yield_id = None;
    option.discrete_dividends = vec![
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-0",
            date(2025, 7, 3),
            date(2025, 7, 3),
            finstack_quant_core::money::Money::new(
                2.0,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("div money"),
        )
        .expect("div event"),
    ];
    let pv = option.value(&curves, as_of).expect("pv");
    let mut context = MetricContext::new(
        std::sync::Arc::new(option),
        std::sync::Arc::new(curves),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    let registry = crate::EQUITY.metrics();
    let err = registry
        .compute(&[MetricId::Dividend01], &mut context)
        .expect_err("discrete-only Dividend01 must reject synthetic yield");
    assert!(
        err.to_string().contains("synthetic yield"),
        "unexpected error: {err}"
    );
}

#[test]
fn m14_american_high_vol_gamma_converges_to_european_call() {
    let as_of = date(2025, 1, 3);
    let expiry = date(2026, 1, 3);
    let curves = build_market_context(as_of, 100.0, 0.9, 0.02, 0.0);
    let mut option = base_option(expiry);
    // QuantLib 1.43 European gamma for 100 calls at 90% volatility.
    let expected: f64 = 0.396501707642003;
    option.exercise_style = ExerciseStyle::American;
    for steps in [101, 201, 401] {
        option.instrument_pricing_overrides.model_config.tree_steps = Some(steps);
        let actual = pricing::compute_greeks(&option, &curves, as_of)
            .expect("tree gamma")
            .gamma;
        assert!(
            (actual / expected - 1.0).abs() < 0.01,
            "{steps}: {actual} vs {expected}"
        );
    }
}

#[test]
fn implied_volatility_recovers_surface_value_and_respects_override() {
    let as_of = date(2025, 1, 3);
    let expiry = date(2025, 7, 3);
    let option = base_option(expiry);
    let curves = build_market_context(as_of, 100.0, 0.30, 0.02, 0.01);

    // QuantLib 1.43 USD premiums at 30% and 45%, respectively.
    let premium = 859.84302896716;
    approx_eq(
        option.value(&curves, as_of).unwrap().amount(),
        premium,
        5e-3,
    );
    let controls = finstack_quant_models::closed_form::IvControls::new(20.0, 1e-14, 150, 0.0, 1e-8)
        .expect("iv controls");
    let implied = option
        .implied_vol(&curves, as_of, premium, &controls)
        .expect("should succeed");
    approx_eq(implied, 0.30, 1e-5);

    let mut override_option = base_option(expiry);
    let overrides = InstrumentPricingOverrides::default().with_implied_volatility(0.45);
    override_option.instrument_pricing_overrides = overrides;
    let override_price = override_option
        .value(&curves, as_of)
        .expect("should succeed");
    let expected = 1274.36607493896;
    approx_eq(override_price.amount(), expected, 5e-3);
}

#[test]
fn expired_options_return_intrinsic_value_and_static_greeks() {
    let expiry = date(2025, 1, 3);
    let as_of = expiry;
    let mut option = base_option(expiry);
    option.quantity = 50.0;
    option.exercise = Some(EquityOptionExercise::new(expiry, 120.0, expiry, true));
    let curves = build_market_context(as_of, 120.0, 0.25, 0.01, 0.0);

    let pv = option.value(&curves, as_of).expect("should succeed");
    assert_eq!(pv.amount(), 1_000.0);

    let greeks = pricing::compute_greeks(&option, &curves, as_of).expect("should succeed");
    assert_eq!(greeks.delta, 0.0);
    assert_eq!(greeks.gamma, 0.0);
    assert_eq!(greeks.vega, 0.0);
    assert_eq!(greeks.theta, 0.0);
    assert_eq!(greeks.rho, 0.0);

    let controls = finstack_quant_models::closed_form::IvControls::new(20.0, 1e-14, 150, 0.0, 1e-8)
        .expect("iv controls");
    assert!(
        option
            .implied_vol(&curves, as_of, pv.amount(), &controls)
            .is_err()
    );
}

/// Tests that separate day count handling works correctly when the discount curve
/// uses ACT/360 (typical OIS convention) and volatility uses ACT/365F (equity standard).
///
/// Market standard: Equity options use ACT/365F for vol time, but may discount on OIS
/// curves with ACT/360. Mixing bases without proper separation rescales vols/rates
/// and misstates greeks/theta.
#[test]
fn mixed_day_count_act365_vol_act360_discount() {
    let as_of = date(2025, 1, 3);
    let expiry = date(2026, 1, 3); // 1 year expiry

    // Create an ACT/360 discount curve (typical OIS convention)
    let act360_curve = DiscountCurve::flat(DISC_ID, as_of, 0.05, DayCount::Act360)
        .expect("DiscountCurve with ACT/360 should build successfully");

    let expiries = [0.25, 0.5, 1.0, 2.0];
    let strikes = [80.0, 90.0, 100.0, 110.0, 120.0];
    let curves = MarketContext::new()
        .insert(act360_curve)
        .expect("insert market curve")
        .insert_surface(flat_vol_surface(
            VOL_ID,
            &expiries,
            &strikes,
            0.20,
            Some(act365f_clock(as_of)),
        ))
        .insert_price(
            SPOT_ID,
            MarketScalar::unitless(100.0).expect("valid scalar"),
        )
        .insert_price(DIV_ID, MarketScalar::unitless(0.02).expect("valid scalar"));

    let option = base_option(expiry);

    // Verify the curve and model clocks remain separate.
    let inputs =
        pricing::collect_inputs(&option, &curves, as_of).expect("collect_inputs should succeed");
    let discount_curve = curves.get_discount(DISC_ID).expect("discount curve");
    let curve_time = discount_curve
        .day_count()
        .year_fraction(as_of, expiry, DayCountContext::default())
        .expect("curve day-count fraction");

    // ACT/360: 365 days / 360 = 1.01389 years
    // ACT/365F: 365 days / 365 = 1.0 years
    let expected_curve_time = 1.013_888_888_888_889;
    let expected_t_vol = 1.0;

    approx_eq(curve_time, expected_curve_time, 1e-4);
    approx_eq(inputs.t_vol, expected_t_vol, 1e-4);

    // The difference between the curve and model clocks should be non-trivial.
    let time_diff = (curve_time - inputs.t_vol).abs();
    assert!(
        time_diff > 0.01,
        "curve and model clocks should differ with ACT/360 vs ACT/365F: got {time_diff}"
    );

    // Verify pricing works and produces reasonable values
    let pv = option
        .value(&curves, as_of)
        .expect("NPV should succeed with mixed day counts");
    assert!(pv.amount() > 0.0, "Call option should have positive value");

    // W-35 two-clock bridging — DISCOUNT leg.
    // The curve uses its own day-count clock in the date-to-date lookup,
    // while BSM applies the effective rate over the ACT/365F model clock.
    let df_curve = discount_curve
        .df_between_dates(as_of, expiry)
        .expect("date-to-date discount factor");
    // Independently tabulated 5% continuous ACT/360 discount and
    // effective ACT/365F carry inputs for the 365-day expiry.
    approx_eq(df_curve, 0.950569077825055, 1e-10);
    approx_eq(inputs.r, 0.0506944444444444, 1e-12);
    approx_eq(inputs.q, 0.02, 1e-12);
    approx_eq(inputs.spot, 100.0, 1e-9);

    // Verify greeks are computed correctly
    let greeks = pricing::compute_greeks(&option, &curves, as_of)
        .expect("Greeks should succeed with mixed day counts");
    assert!(greeks.delta > 0.0 && greeks.delta < option.quantity);
    assert!(greeks.gamma > 0.0);
    assert!(greeks.vega > 0.0);

    // QuantLib 1.43 USD value with ACT/360 discount and ACT/365F vol.
    approx_eq(pv.amount(), 926.138516538937, 5e-3);
}

#[test]
fn discrete_dividends_adjusts_spot_and_zeroes_yield() {
    let as_of = date(2025, 1, 3);
    let expiry = date(2025, 7, 3);

    // Build option with two discrete dividends
    let mut option = base_option(expiry);
    option.discrete_dividends = vec![
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-0",
            date(2025, 3, 15),
            date(2025, 3, 15),
            finstack_quant_core::money::Money::new(
                1.50,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("div money"),
        )
        .expect("div event"),
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-1",
            date(2025, 6, 15),
            date(2025, 6, 15),
            finstack_quant_core::money::Money::new(
                1.50,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("div money"),
        )
        .expect("div event"),
    ];

    let curves = build_market_context(as_of, 100.0, 0.25, 0.05, 0.02);

    // Combining continuous div_yield_id with future discrete dividends is rejected.
    let err = pricing::collect_inputs(&option, &curves, as_of)
        .expect_err("combining div_yield_id and discrete_dividends must fail");
    assert!(
        err.to_string()
            .contains("cannot combine continuous div_yield_id"),
        "unexpected error: {err}"
    );

    // With div_yield_id cleared, spot is adjusted and q is 0.0.
    option.div_yield_id = None;
    let pricing::inputs::EquityOptionInputs {
        spot,
        q,
        sigma: _sigma,
        t_vol: _t,
        ..
    } = pricing::collect_inputs(&option, &curves, as_of).expect("collect_inputs should succeed");
    assert!(
        spot < 100.0,
        "Adjusted spot should be less than raw spot of 100.0, got {}",
        spot
    );
    assert!(
        q.abs() < 1e-12,
        "Expected zero continuous yield for discrete-only option, got {}",
        q
    );
    // PV of two $1.50 dividends at 5% rate should reduce spot by ~$2.97
    let expected_adj = 97.0476403118128;
    assert!(
        (spot - expected_adj).abs() < 0.05,
        "Spot adjustment mismatch: got {}, expected ~{}",
        spot,
        expected_adj
    );
}

#[test]
fn discrete_dividends_empty_falls_back_to_continuous_yield() {
    let as_of = date(2025, 1, 3);
    let expiry = date(2025, 7, 3);
    let option = base_option(expiry);
    let curves = build_market_context(as_of, 100.0, 0.25, 0.05, 0.02);

    // With empty discrete_dividends (default), should use continuous yield
    let pricing::inputs::EquityOptionInputs {
        spot,
        r: _r,
        q,
        sigma: _sigma,
        t_vol: _t,
        ..
    } = pricing::collect_inputs(&option, &curves, as_of).expect("collect_inputs should succeed");

    assert!(
        (spot - 100.0).abs() < 1e-10,
        "Spot should be unadjusted: got {}",
        spot
    );
    assert!(
        (q - 0.02).abs() < 1e-10,
        "Dividend yield should be 0.02: got {}",
        q
    );
}

#[test]
fn discrete_dividends_after_expiry_are_excluded() {
    let as_of = date(2025, 1, 3);
    let expiry = date(2025, 7, 3);

    let mut option = base_option(expiry);
    // Only dividend is after expiry — should be excluded
    option.discrete_dividends = vec![
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-0",
            date(2025, 9, 15),
            date(2025, 9, 15),
            finstack_quant_core::money::Money::new(
                2.00,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("div money"),
        )
        .expect("div event"),
    ];
    // Also clear div_yield_id to ensure we get q=0 from the discrete path
    option.div_yield_id = None;

    let curves = build_market_context(as_of, 100.0, 0.25, 0.05, 0.0);

    let pricing::inputs::EquityOptionInputs {
        spot,
        r: _r,
        q,
        sigma: _sigma,
        t_vol: _t,
        ..
    } = pricing::collect_inputs(&option, &curves, as_of).expect("collect_inputs should succeed");

    // No future dividends within option life — spot unadjusted, q=0
    assert!(
        (spot - 100.0).abs() < 1e-10,
        "Spot should be unadjusted when all dividends are after expiry: got {}",
        spot
    );
    assert!(
        (q - 0.0).abs() < 1e-12,
        "q should be 0.0 when discrete divs are empty (after filtering): got {}",
        q
    );
}

#[test]
fn discrete_dividends_past_dates_are_excluded() {
    let as_of = date(2025, 6, 1);
    let expiry = date(2025, 12, 31);

    let mut option = base_option(expiry);
    option.div_yield_id = None;
    option.discrete_dividends = vec![
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-0",
            date(2025, 3, 15),
            date(2025, 3, 15),
            finstack_quant_core::money::Money::new(
                1.00,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("div money"),
        )
        .expect("div event"),
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-1",
            date(2025, 9, 15),
            date(2025, 9, 15),
            finstack_quant_core::money::Money::new(
                1.50,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("div money"),
        )
        .expect("div event"),
    ];

    let curves = build_market_context(as_of, 100.0, 0.25, 0.05, 0.0);

    let pricing::inputs::EquityOptionInputs {
        spot,
        q,
        sigma: _sigma,
        t_vol: _t,
        ..
    } = pricing::collect_inputs(&option, &curves, as_of).expect("collect_inputs should succeed");

    // Only the $1.50 September dividend should reduce spot
    let expected_adj = 98.5216234498139;
    assert!(
        (spot - expected_adj).abs() < 0.02,
        "Only future dividend should adjust spot: got {}, expected ~{}",
        spot,
        expected_adj
    );
    assert!(
        (q - 0.0).abs() < 1e-12,
        "q should be 0.0 with discrete dividends: got {}",
        q
    );
}

#[test]
fn discrete_dividend_greeks_are_computed() {
    let as_of = date(2025, 1, 3);
    let expiry = date(2025, 7, 3);

    let mut option = base_option(expiry);
    option.div_yield_id = None;
    option.discrete_dividends = vec![
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-0",
            date(2025, 4, 15),
            date(2025, 4, 15),
            finstack_quant_core::money::Money::new(
                1.00,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("div money"),
        )
        .expect("div event"),
    ];

    let curves = build_market_context(as_of, 105.0, 0.22, 0.03, 0.0);

    let greeks = pricing::compute_greeks(&option, &curves, as_of)
        .expect("Greeks should succeed with discrete dividends");

    // For an ITM call with dividends, delta should be positive
    assert!(greeks.delta > 0.0, "Delta should be positive for ITM call");
    assert!(greeks.gamma > 0.0, "Gamma should be positive");
    assert!(greeks.vega > 0.0, "Vega should be positive");
}

#[test]
fn cashflow_schedule_honors_discharged_and_overdue_exercise() {
    use finstack_quant_cashflows::CashflowScheduleSource;

    let expiry = date(2025, 7, 3);
    let settle = date(2025, 7, 7);
    let mut option = base_option(expiry);
    option.strike = 100.0;
    option.quantity = 10.0;
    option.exercise = Some(EquityOptionExercise::new(expiry, 112.0, settle, true));
    let market = MarketContext::new();

    // Unpaid exercise exports the contractual cash settlement.
    let unpaid = option
        .raw_cashflow_schedule(&market, expiry)
        .expect("unpaid schedule");
    assert_eq!(unpaid.get_flows().len(), 1);
    assert_eq!(unpaid.get_flows()[0].get_date(), settle);
    assert_eq!(unpaid.get_flows()[0].get_amount().amount(), 120.0);

    // Overdue without discharge proof must error.
    let overdue_err = option
        .raw_cashflow_schedule(&market, date(2025, 7, 8))
        .expect_err("overdue undischarge must fail");
    assert!(overdue_err.to_string().contains("discharge proof"));

    // Discharged exercise emits no remaining cashflow on or after settlement.
    option.exercise =
        Some(EquityOptionExercise::new(expiry, 112.0, settle, true).with_discharged(true));
    let discharged = option
        .raw_cashflow_schedule(&market, expiry)
        .expect("discharged schedule");
    assert!(discharged.get_flows().is_empty());
    let after = option
        .raw_cashflow_schedule(&market, date(2025, 7, 8))
        .expect("discharged post-settlement schedule");
    assert!(after.get_flows().is_empty());
}

#[test]
fn period_cash_override_reports_discharged_cash_exercise_once_in_window() {
    use finstack_quant_core::currency::Currency;

    let t0 = date(2025, 7, 2);
    let expiry = date(2025, 7, 3);
    let settle = date(2025, 7, 7);
    let t1 = date(2025, 7, 8);
    let mut option = base_option(expiry);
    option.strike = 100.0;
    option.quantity = 10.0;
    option.exercise =
        Some(EquityOptionExercise::new(expiry, 112.0, settle, true).with_discharged(true));
    let known_market = MarketContext::new().with_fixings_known_through(t1);

    // Interior settlement in (t0, t1]: realized cash = (112 - 100) * 10 = 120.
    let inside = option
        .period_cash_override(&known_market, t0, t1, Currency::USD)
        .expect("inside")
        .expect("override");
    assert_eq!(inside.total.amount(), 120.0);
    assert_eq!(inside.income.amount(), 0.0);

    // Boundary settlement on closing date (due == end) counts once; next window (due == start) is zero.
    let closing = option
        .period_cash_override(&known_market, t0, settle, Currency::USD)
        .expect("closing")
        .expect("override");
    assert_eq!(closing.total.amount(), 120.0);
    let next_window = option
        .period_cash_override(&known_market, settle, t1, Currency::USD)
        .expect("next window")
        .expect("override");
    assert_eq!(next_window.total.amount(), 0.0);

    // Without fixings known through settlement, defer to terminal_settlement held-market roll.
    let unknown_market = MarketContext::new();
    assert!(
        option
            .period_cash_override(&unknown_market, t0, t1, Currency::USD)
            .expect("unknown")
            .is_none()
    );
}

#[test]
fn bermudan_pricing_is_rejected_without_schedule() {
    let as_of = date(2025, 1, 3);
    let expiry = date(2025, 7, 3);
    let mut option = base_option(expiry);
    option.exercise_style = ExerciseStyle::Bermudan;
    let curves = build_market_context(as_of, 100.0, 0.25, 0.02, 0.01);

    let result = option.value(&curves, as_of);
    assert!(
        result.is_err(),
        "Expected Bermudan pricing to fail without exercise schedule"
    );

    let greeks = pricing::compute_greeks(&option, &curves, as_of);
    assert!(
        greeks.is_err(),
        "Expected Bermudan greeks to fail without exercise schedule"
    );
}

/// The unit Black-Scholes inputs are the ones the Black pricer reads: the
/// market's spot, flat surface volatility and dividend yield, the strike and
/// type of the option, and the pricer's own rate and model time.
#[test]
fn option_market_params_are_the_black_pricer_inputs() {
    let as_of = date(2025, 1, 3);
    let expiry = date(2026, 1, 3);
    let option = base_option(expiry);
    let curves = build_market_context(as_of, 105.0, 0.25, 0.03, 0.01);
    let params = option
        .option_market_params(&curves, as_of)
        .expect("market params");
    let inputs = pricing::collect_inputs(&option, &curves, as_of).expect("inputs");
    assert_eq!(params.spot, 105.0);
    assert_eq!(params.strike, option.strike);
    assert_eq!(params.option_type, option.option_type);
    assert_eq!(params.dividend_yield, 0.01);
    approx_eq(params.volatility, 0.25, 1e-12);
    assert_eq!(
        (params.rate, params.time_to_expiry),
        (inputs.r, inputs.t_vol)
    );
}
