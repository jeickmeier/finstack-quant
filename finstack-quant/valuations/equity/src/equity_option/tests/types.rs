#[path = "../../../tests/equity_option/contract/fixtures.rs"]
mod fixtures;

use super::{EquityOption, EquityOptionExercise};
use crate::equity_option::pricing;
use finstack_quant_core::dates::{DayCount, DayCountContext};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::market_data::traits::Discounting;
use finstack_quant_models::closed_form::bs_price;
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

/// API-WIRING check only: `value()` and `OptionGreeksProvider` delegate to
/// `pricing::compute_pv`/`compute_greeks`, so both sides of these
/// assertions run the same code — this cannot detect a formula error.
/// Formula correctness is anchored non-circularly in
/// `models::closed_form` (`analytic_greeks_match_finite_differences_of_price`,
/// `hull_chapter19_worked_example_anchor`).
#[test]
fn npv_and_greeks_match_pricer_outputs() {
    let as_of = date(2025, 1, 3);
    let expiry = date(2025, 7, 3);
    let option = base_option(expiry);
    let curves = build_market_context(as_of, 105.0, 0.22, 0.03, 0.01);

    let price = option
        .value(&curves, as_of)
        .expect("NPV calculation should succeed in test");
    let pricing::inputs::EquityOptionInputs {
        spot,
        r,
        q,
        sigma,
        t_vol: t,
        ..
    } = pricing::collect_inputs(&option, &curves, as_of)
        .expect("Input collection should succeed in test");
    let expected_unit = bs_price(&finstack_quant_models::types::OptionMarketParams {
        spot,
        strike: option.strike,
        rate: r,
        dividend_yield: q,
        volatility: sigma,
        time_to_expiry: t,
        option_type: option.option_type,
    })
    .expect("valid option fixture");
    // Slightly wider tolerance due to MonotoneConvex interpolation (vs Linear)
    approx_eq(price.amount(), expected_unit * option.quantity, 5e-3);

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
fn m13_discrete_dividend01_measures_equivalent_yield() {
    use finstack_quant_valuations_core::metrics::{MetricContext, MetricId};
    let as_of = date(2025, 1, 3);
    let expiry = date(2026, 1, 3);
    let curves = build_market_context(as_of, 100.0, 0.3, 0.02, 0.0);
    let mut option = base_option(expiry);
    option.div_yield_id = None;
    option.discrete_dividends = vec![(date(2025, 7, 3), 2.0)];
    let pv = option.value(&curves, as_of).expect("pv");
    let mut context = MetricContext::new(
        std::sync::Arc::new(option.clone()),
        std::sync::Arc::new(curves.clone()),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    let registry = crate::EQUITY.metrics();
    let results = registry
        .compute(&[MetricId::Dividend01], &mut context)
        .expect("dividend risk");
    let actual = results[&MetricId::Dividend01];
    let delta = pricing::compute_greeks(&option, &curves, as_of)
        .expect("delta")
        .delta;
    let pricing::inputs::EquityOptionInputs {
        spot: prepaid,
        t_vol: t,
        ..
    } = pricing::collect_inputs(&option, &curves, as_of).expect("inputs");
    let expected = -delta * prepaid * t * 1e-4;
    assert!((actual - expected).abs() < 1e-5, "{actual} vs {expected}");
}

#[test]
fn m14_american_high_vol_gamma_converges_to_european_call() {
    let as_of = date(2025, 1, 3);
    let expiry = date(2026, 1, 3);
    let curves = build_market_context(as_of, 100.0, 0.9, 0.02, 0.0);
    let mut option = base_option(expiry);
    let expected = pricing::compute_greeks(&option, &curves, as_of)
        .expect("analytic gamma")
        .gamma;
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

    let npv = option.value(&curves, as_of).expect("should succeed");
    let implied = option
        .implied_vol(&curves, as_of, npv.amount())
        .expect("should succeed");
    approx_eq(implied, 0.30, 1e-5);

    let mut override_option = base_option(expiry);
    let overrides = InstrumentPricingOverrides::default().with_implied_volatility(0.45);
    override_option.instrument_pricing_overrides = overrides;
    let override_price = override_option
        .value(&curves, as_of)
        .expect("should succeed");
    let pricing::inputs::EquityOptionInputs {
        spot,
        r,
        q,
        t_vol: t,
        ..
    } = pricing::collect_inputs(&override_option, &curves, as_of).expect("should succeed");
    let expected = bs_price(&finstack_quant_models::types::OptionMarketParams {
        spot,
        strike: override_option.strike,
        rate: r,
        dividend_yield: q,
        volatility: 0.45,
        time_to_expiry: t,
        option_type: override_option.option_type,
    })
    .expect("valid option fixture")
        * override_option.quantity;
    // Slightly wider tolerance due to MonotoneConvex interpolation (vs Linear)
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
    assert_eq!(pv.amount(), (120.0 - 100.0) * 50.0);

    let greeks = pricing::compute_greeks(&option, &curves, as_of).expect("should succeed");
    assert_eq!(greeks.delta, 0.0);
    assert_eq!(greeks.gamma, 0.0);
    assert_eq!(greeks.vega, 0.0);
    assert_eq!(greeks.theta, 0.0);
    assert_eq!(greeks.rho, 0.0);

    assert!(option.implied_vol(&curves, as_of, pv.amount()).is_err());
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
    let flat_rate: f64 = 0.05;
    let df_5y: f64 = (-flat_rate * 5.0).exp();
    let act360_curve = DiscountCurve::builder(DISC_ID)
        .base_date(as_of)
        .day_count(DayCount::Act360) // OIS convention
        .knots([(0.0, 1.0), (5.0, df_5y)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("DiscountCurve with ACT/360 should build successfully");

    let expiries = [0.25, 0.5, 1.0, 2.0];
    let strikes = [80.0, 90.0, 100.0, 110.0, 120.0];
    let curves = MarketContext::new()
        .insert(act360_curve)
        .expect("insert market curve")
        .insert_surface(
            flat_vol_surface(VOL_ID, &expiries, &strikes, 0.20)
                .with_expiry_clock(act365f_clock(as_of)),
        )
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
    let expected_curve_time = 365.0 / 360.0; // ACT/360 for discounting
    let expected_t_vol = 365.0 / 365.0; // ACT/365F for vol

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
    let df_from_r = (-inputs.r * inputs.t_vol).exp();
    approx_eq(df_from_r, df_curve, 1e-10);

    // W-35 two-clock bridging — CARRY leg.
    // The BSM forward `F = S·e^{(r−q)·t_vol}` must equal the no-arbitrage
    // forward `(S/df)·e^{−q·t_vol}`. This confirms the effective rate is
    // correct for the carry term, not only the discount term — i.e. the
    // single effective `r` is right for BOTH legs despite the clock split.
    let bsm_forward = inputs.spot * ((inputs.r - inputs.q) * inputs.t_vol).exp();
    let no_arb_forward = inputs.spot / df_curve * (-inputs.q * inputs.t_vol).exp();
    approx_eq(bsm_forward, no_arb_forward, 1e-9);

    // Verify greeks are computed correctly
    let greeks = pricing::compute_greeks(&option, &curves, as_of)
        .expect("Greeks should succeed with mixed day counts");
    assert!(greeks.delta > 0.0 && greeks.delta < option.quantity);
    assert!(greeks.gamma > 0.0);
    assert!(greeks.vega > 0.0);

    // Verify price is within Black-Scholes tolerance
    // Using the inputs directly in the BS formula
    let expected_bs = bs_price(&finstack_quant_models::types::OptionMarketParams {
        spot: inputs.spot,
        strike: option.strike,
        rate: inputs.r,
        dividend_yield: inputs.q,
        volatility: inputs.sigma,
        time_to_expiry: inputs.t_vol,
        option_type: option.option_type,
    })
    .expect("valid option fixture")
        * option.quantity;

    // Slightly wider tolerance due to MonotoneConvex interpolation (vs Linear)
    // Same tolerance as other tests in this file
    approx_eq(pv.amount(), expected_bs, 5e-3);
}

#[test]
fn discrete_dividends_adjusts_spot_and_zeroes_yield() {
    let as_of = date(2025, 1, 3);
    let expiry = date(2025, 7, 3);

    // Build option with two discrete dividends
    let mut option = base_option(expiry);
    option.discrete_dividends = vec![
        (date(2025, 3, 15), 1.50), // $1.50 div in ~2.5 months
        (date(2025, 6, 15), 1.50), // $1.50 div in ~5.5 months
    ];

    let curves = build_market_context(as_of, 100.0, 0.25, 0.05, 0.02);

    // Verify inputs reflect spot adjustment and q=0
    let pricing::inputs::EquityOptionInputs {
        spot,
        r,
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
        (q - 0.0).abs() < 1e-12,
        "Dividend yield should be 0 when discrete dividends are present, got {}",
        q
    );
    // PV of two $1.50 dividends at 5% rate should reduce spot by ~$2.97
    let expected_adj = 100.0 - 1.50 * (-r * 71.0 / 365.0).exp() - 1.50 * (-r * 163.0 / 365.0).exp();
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
    option.discrete_dividends = vec![(date(2025, 9, 15), 2.00)];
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
        (date(2025, 3, 15), 1.00), // Already past as_of
        (date(2025, 9, 15), 1.50), // Future — should be included
    ];

    let curves = build_market_context(as_of, 100.0, 0.25, 0.05, 0.0);

    let pricing::inputs::EquityOptionInputs {
        spot,
        r,
        q,
        sigma: _sigma,
        t_vol: _t,
        ..
    } = pricing::collect_inputs(&option, &curves, as_of).expect("collect_inputs should succeed");

    // Only the $1.50 September dividend should reduce spot
    let t_sep = DayCount::Act365F
        .year_fraction(
            as_of,
            date(2025, 9, 15),
            finstack_quant_core::dates::DayCountContext::default(),
        )
        .unwrap();
    let expected_adj = 100.0 - 1.50 * (-r * t_sep).exp();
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
    option.discrete_dividends = vec![(date(2025, 4, 15), 1.00)];

    let curves = build_market_context(as_of, 105.0, 0.22, 0.03, 0.0);

    let greeks = pricing::compute_greeks(&option, &curves, as_of)
        .expect("Greeks should succeed with discrete dividends");

    // For an ITM call with dividends, delta should be positive
    assert!(greeks.delta > 0.0, "Delta should be positive for ITM call");
    assert!(greeks.gamma > 0.0, "Gamma should be positive");
    assert!(greeks.vega > 0.0, "Vega should be positive");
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
