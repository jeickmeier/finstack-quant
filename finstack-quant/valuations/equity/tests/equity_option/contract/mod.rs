//! Equity option inputs, dividend handling and implied volatility.
mod fixtures;

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{Attributes, CurveId, InstrumentId, PriceId};
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::SettlementType;
use finstack_quant_valuations_core::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations_equity::equity_option::EquityOption;
use finstack_quant_valuations_test_support::date::date;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount_with_tenor;
use finstack_quant_valuations_test_support::volatility::{act365f_clock, flat_vol_surface};
use fixtures::{DISC_ID, DIV_ID, SPOT_ID, VOL_ID, base_option, build_market_context};

#[test]
fn canonical_dependencies_preserve_equity_surface_context() {
    let option = EquityOption::example().expect("example");
    let deps = option.market_dependencies().expect("dependencies");

    assert_eq!(
        deps.curves.discount_curves.as_slice(),
        std::slice::from_ref(&option.discount_curve_id)
    );
    let mut expected_spots = vec![option.spot_id.as_str().to_string()];
    expected_spots.extend(option.div_yield_id.iter().map(|id| id.as_str().to_string()));
    assert_eq!(deps.market_scalar_ids, expected_spots);
    assert_eq!(deps.volatility_dependencies.len(), 1);
    let volatility = &deps.volatility_dependencies[0];
    assert_eq!(volatility.vol_surface_id, option.vol_surface_id);
    assert_eq!(volatility.spot_id.as_ref(), Some(&option.spot_id));
    assert_eq!(volatility.reference_strike, Some(option.strike));
    assert!(deps.series_ids.is_empty());
}

#[test]
fn builder_rejects_invalid_equity_option_economics() {
    let option = base_option(date(2025, 12, 31));
    let error = EquityOption::builder()
        .id(option.id)
        .underlying_ticker(option.underlying_ticker)
        .strike(0.0)
        .option_type(option.option_type)
        .expiry(option.expiry)
        .quantity(option.quantity)
        .currency(option.currency)
        .day_count(option.day_count)
        .settlement(option.settlement)
        .discount_curve_id(option.discount_curve_id)
        .spot_id(option.spot_id)
        .vol_surface_id(option.vol_surface_id)
        .attributes(option.attributes)
        .build()
        .expect_err("a zero strike must fail at the builder boundary");

    assert!(error.to_string().contains("strike"));
}

#[test]
fn builder_preserves_explicit_market_ids() {
    let expiry = date(2025, 12, 31);
    let option = EquityOption::builder()
        .id(InstrumentId::new("SPX-CALL-CUSTOM"))
        .underlying_ticker("SPX".to_string())
        .strike(100.0)
        .option_type(OptionType::Call)
        .exercise_style(ExerciseStyle::European)
        .expiry(expiry)
        .quantity(100.0)
        .currency(Currency::USD)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .settlement(SettlementType::Cash)
        .discount_curve_id(CurveId::new(DISC_ID))
        .spot_id(PriceId::new(SPOT_ID))
        .vol_surface_id(CurveId::new(VOL_ID))
        .div_yield_id_opt(Some(PriceId::new(DIV_ID)))
        .attributes(Attributes::new())
        .build()
        .expect("custom market-data builder should succeed");

    assert_eq!(option.id, InstrumentId::new("SPX-CALL-CUSTOM"));
    assert_eq!(option.underlying_ticker, "SPX");
    assert_eq!(option.strike, 100.0);
    assert_eq!(option.option_type, OptionType::Call);
    assert_eq!(option.exercise_style, ExerciseStyle::European);
    assert_eq!(option.expiry, expiry);
    assert_eq!(option.quantity, 100.0);
    assert_eq!(option.currency, Currency::USD);
    assert_eq!(option.discount_curve_id, CurveId::new(DISC_ID));
    assert_eq!(option.spot_id.as_str(), SPOT_ID);
    assert_eq!(option.vol_surface_id, CurveId::new(VOL_ID));
    assert_eq!(option.div_yield_id, Some(PriceId::new(DIV_ID)));
    assert_eq!(option.settlement, SettlementType::Cash);
    assert_eq!(option.day_count, DayCount::Act365F);
}

#[test]
fn m13_tiny_discrete_dividend_risk_reaches_zero_cash_schedule() {
    use finstack_quant_valuations_core::metrics::{MetricContext, MetricId};
    let as_of = date(2025, 1, 3);
    let curves = build_market_context(as_of, 100.0, 0.3, 0.02, 0.1);
    let mut option = base_option(date(2026, 1, 3));
    option.exercise_style = ExerciseStyle::American;
    option.discrete_dividends = vec![
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-0",
            date(2025, 7, 3),
            date(2025, 7, 3),
            finstack_quant_core::money::Money::new(
                1e-6,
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
    let values = finstack_quant_valuations_equity::EQUITY
        .metrics()
        .compute(&[MetricId::Dividend01], &mut context)
        .expect("risk with zero downside cash dividends");
    let risk = values[&MetricId::Dividend01];
    assert!(risk.is_finite() && risk < -0.1 && risk > -1.0, "{risk}");
}

#[test]
fn m13_implied_vol_uses_exercise_engine_and_model_clock() {
    let as_of = date(2025, 1, 3);
    let expiry = date(2026, 1, 3);
    let curves = build_market_context(as_of, 90.0, 0.30, 0.08, 0.01);
    for style in [
        ExerciseStyle::European,
        ExerciseStyle::American,
        ExerciseStyle::Bermudan,
    ] {
        let mut option = base_option(expiry);
        option.option_type = OptionType::Put;
        option.exercise_style = style;
        option.day_count = DayCount::Act360;
        option.exercise_dates = Some(vec![date(2025, 7, 3), expiry]);
        if style == ExerciseStyle::European {
            option.div_yield_id = None;
        }
        option.discrete_dividends = vec![
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-0",
                date(2025, 4, 3),
                date(2025, 4, 3),
                finstack_quant_core::money::Money::new(
                    2.0,
                    finstack_quant_core::currency::Currency::USD,
                )
                .expect("div money"),
            )
            .expect("div event"),
        ];
        option.instrument_pricing_overrides =
            InstrumentPricingOverrides::default().with_implied_volatility(0.45);
        let pv = option.value(&curves, as_of).expect("price");
        let controls =
            finstack_quant_models::closed_form::IvControls::new(20.0, 1e-14, 150, 0.0, 1e-8)
                .expect("iv controls");
        if style == ExerciseStyle::European {
            let iv = option
                .implied_vol(&curves, as_of, pv.amount(), &controls)
                .expect("European implied_vol round-trip");
            assert!((iv - 0.45).abs() < 1e-7, "{style:?}: {iv}");
        } else {
            assert!(
                option
                    .implied_vol(&curves, as_of, pv.amount(), &controls)
                    .is_err(),
                "{style:?} implied_vol must reject non-European exercise"
            );
        }
    }
}

#[test]
fn implied_vol_uses_zero_volatility_for_the_deterministic_tree_endpoint() {
    let as_of = date(2025, 1, 3);
    let curves = build_market_context(as_of, 100.0, 0.20, 0.05, 0.02);
    let mut option = base_option(date(2026, 1, 3));
    option.option_type = OptionType::Put;
    option.exercise_style = ExerciseStyle::American;
    // At zero volatility the forward stays above strike. At 1e-8 the
    // positive put tail is too small to represent, even though the
    // market premium has a well-resolved implied volatility.
    let price = option.value(&curves, as_of).expect("market premium");
    let controls = finstack_quant_models::closed_form::IvControls::new(20.0, 1e-14, 150, 0.0, 1e-8)
        .expect("iv controls");
    assert!(
        option
            .implied_vol(&curves, as_of, price.amount(), &controls)
            .is_err(),
        "American implied_vol must reject non-European exercise"
    );
}

#[test]
fn m13_implied_vol_rejects_invalid_inputs() {
    let as_of = date(2025, 1, 3);
    let curves = build_market_context(as_of, 100.0, 0.30, 0.02, 0.01);
    let mut option = base_option(date(2026, 1, 3));
    let controls = finstack_quant_models::closed_form::IvControls::new(20.0, 1e-14, 150, 0.0, 1e-8)
        .expect("iv controls");
    for price in [-1.0, f64::NAN, f64::INFINITY] {
        assert!(
            option
                .implied_vol(&curves, as_of, price, &controls)
                .is_err()
        );
    }
    option.quantity = -10.0;
    assert!(option.implied_vol(&curves, as_of, 10.0, &controls).is_err());
    option.quantity = 0.0;
    assert!(option.implied_vol(&curves, as_of, 10.0, &controls).is_err());
}

#[test]
fn implied_vol_recovers_short_position_volatility() {
    let as_of = date(2025, 1, 3);
    let expiry = date(2026, 1, 3);
    let curves = build_market_context(as_of, 100.0, 0.30, 0.05, 0.01);
    let mut option = base_option(expiry);
    option.quantity = -100.0;
    option.instrument_pricing_overrides =
        InstrumentPricingOverrides::default().with_implied_volatility(0.35);
    let pv = option.value(&curves, as_of).expect("short option price");
    assert!(
        pv.amount() < 0.0,
        "short option PV should be negative, got {pv}"
    );
    let controls = finstack_quant_models::closed_form::IvControls::new(20.0, 1e-14, 150, 0.0, 1e-8)
        .expect("iv controls");
    let iv = option
        .implied_vol(&curves, as_of, pv.amount(), &controls)
        .expect("short option implied vol");
    assert!((iv - 0.35).abs() < 1e-7, "short option IV: {iv}");
}

/// Tests that pricing fails with a clear error when div_yield_id is set but missing from
/// the market context.
///
/// This validates the fix for the silent fallback to 0.0 issue identified in the quant
/// code review. Market data configuration errors should not be masked.
#[test]
fn pricing_fails_when_dividend_yield_missing() {
    let as_of = date(2025, 1, 3);
    let expiry = date(2025, 7, 3);

    // Create option with div_yield_id that won't exist in market context
    let mut option = base_option(expiry);
    option.div_yield_id = Some(PriceId::new("MISSING-DIV-YIELD"));

    // Build market context WITHOUT the dividend yield
    let expiries = [0.25, 0.5, 1.0, 2.0];
    let strikes = [80.0, 90.0, 100.0, 110.0, 120.0];
    let curves = MarketContext::new()
        .insert(flat_discount_with_tenor(DISC_ID, as_of, 0.03, 5.0))
        .expect("insert market curve")
        .insert_surface(flat_vol_surface(
            VOL_ID,
            &expiries,
            &strikes,
            0.25,
            Some(act365f_clock(as_of)),
        ))
        .insert_price(
            SPOT_ID,
            MarketScalar::unitless(100.0).expect("valid scalar"),
        );
    // Note: NOT inserting dividend yield

    // Pricing should fail with a validation error
    let result = option.value(&curves, as_of);
    assert!(
        result.is_err(),
        "Expected pricing to fail when div_yield_id is set but missing from market context"
    );

    let err = result.unwrap_err();
    let err_msg = err.to_string();
    assert!(
        err_msg.contains("MISSING-DIV-YIELD") || err_msg.contains("dividend yield"),
        "Error message should mention the missing dividend yield ID, got: {}",
        err_msg
    );
}

/// Tests that pricing fails when div_yield_id returns a Price scalar instead of Unitless.
///
/// Dividend yield should be a unitless decimal (e.g., 0.02 for 2%), not a price.
/// This validates type safety in market data configuration.
#[test]
fn pricing_fails_when_dividend_yield_wrong_type() {
    let as_of = date(2025, 1, 3);
    let expiry = date(2025, 7, 3);
    let option = base_option(expiry);

    // Build market context with dividend yield as a Price instead of Unitless
    let expiries = [0.25, 0.5, 1.0, 2.0];
    let strikes = [80.0, 90.0, 100.0, 110.0, 120.0];
    let curves = MarketContext::new()
        .insert(flat_discount_with_tenor(DISC_ID, as_of, 0.03, 5.0))
        .expect("insert market curve")
        .insert_surface(flat_vol_surface(
            VOL_ID,
            &expiries,
            &strikes,
            0.25,
            Some(act365f_clock(as_of)),
        ))
        .insert_price(
            SPOT_ID,
            MarketScalar::unitless(100.0).expect("valid scalar"),
        )
        // Wrong type: Price instead of Unitless
        .insert_price(
            DIV_ID,
            MarketScalar::price(Money::new(0.02, Currency::USD).expect("valid money fixture")),
        );

    // Pricing should fail with a validation error about wrong scalar type
    let result = option.value(&curves, as_of);
    assert!(
        result.is_err(),
        "Expected pricing to fail when div_yield_id returns Price instead of Unitless"
    );

    let err = result.unwrap_err();
    let err_msg = err.to_string();
    assert!(
        err_msg.contains("unitless") || err_msg.contains("Price"),
        "Error message should mention the type mismatch, got: {}",
        err_msg
    );
}

#[test]
fn discrete_vs_continuous_pricing_comparison() {
    // Verify that discrete dividends produce a different (but reasonable) price
    // compared to continuous yield
    let as_of = date(2025, 1, 3);
    let expiry = date(2025, 7, 3);

    let continuous_option = base_option(expiry);
    let curves = build_market_context(as_of, 100.0, 0.25, 0.05, 0.02);

    let continuous_pv = continuous_option
        .value(&curves, as_of)
        .expect("should succeed")
        .amount();

    // Create a discrete dividend option with roughly equivalent total yield
    // 2% annual on $100 over ~6 months ≈ $1 total dividends
    let mut discrete_option = base_option(expiry);
    discrete_option.div_yield_id = None;
    discrete_option.discrete_dividends = vec![
        finstack_quant_core::market_data::dividends::DividendEvent::new(
            "div-0",
            date(2025, 3, 15),
            date(2025, 3, 15),
            finstack_quant_core::money::Money::new(
                0.50,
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
                0.50,
                finstack_quant_core::currency::Currency::USD,
            )
            .expect("div money"),
        )
        .expect("div event"),
    ];

    let discrete_curves = build_market_context(as_of, 100.0, 0.25, 0.05, 0.0);
    let discrete_pv = discrete_option
        .value(&discrete_curves, as_of)
        .expect("should succeed")
        .amount();

    // QuantLib 1.43 BlackCalculator in USD for 100 shares. The dated
    // dividends leave an escrowed spot of 99.0158801039376.
    assert!(
        (continuous_pv - 764.9347228255258).abs() < 1e-8,
        "continuous {continuous_pv}"
    );
    assert!(
        (discrete_pv - 765.0915773588299).abs() < 1e-8,
        "discrete {discrete_pv}"
    );
}

#[test]
fn live_american_option_rejects_zero_model_time_before_expiry() {
    let as_of = date(2025, 1, 30);
    let expiry = date(2025, 1, 31);
    let mut option = base_option(expiry);
    option.exercise_style = ExerciseStyle::American;
    option.day_count = finstack_quant_core::dates::DayCount::ThirtyE360;
    let market = build_market_context(as_of, 105.0, 0.22, 0.03, 0.0);
    for dividends in [
        vec![
            finstack_quant_core::market_data::dividends::DividendEvent::new(
                "div-0",
                expiry,
                expiry,
                finstack_quant_core::money::Money::new(1.0, Currency::USD).expect("div money"),
            )
            .expect("div event"),
        ],
        vec![],
    ] {
        option.discrete_dividends = dividends;
        let error = option.value(&market, as_of).expect_err("zero model time");
        assert!(error.to_string().contains("positive model time"), "{error}");
    }
}

#[test]
fn equity_option_rejects_retired_theta_day_basis_field() {
    let option = EquityOption::example().expect("example option");
    let mut value = serde_json::to_value(&option).expect("serialize");
    // schema-rejection-test: `EquityOption.theta_day_basis` (now `metric_pricing_overrides.theta_day_basis`)
    value["theta_day_basis"] = serde_json::json!("trading_252");
    let err = serde_json::from_value::<EquityOption>(value)
        .expect_err("retired instrument field must be rejected");
    assert!(err.to_string().contains("theta_day_basis"), "{err}");
}
