use super::types::*;
use super::valuation::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_models::monte_carlo::process::schwartz_smith::SchwartzSmithParams;
use finstack_quant_models::types::ExerciseStyle;

use finstack_quant_core::market_data::surfaces::VolSurface;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, PriceCurve};
use finstack_quant_valuations_core::instruments::{Instrument, SettlementType};

#[test]
fn lognormal_option_rejects_signed_forward_override() {
    let mut option = CommoditySpotOption::example().expect("example");
    option.quoted_forward = Some(-5.0);
    let market = MarketContext::new();
    let as_of = option.expiry - time::Duration::days(30);
    assert!(option.forward_price(&market, as_of).is_err());
}

#[test]
fn settlement_must_be_explicit() {
    let mut value =
        serde_json::to_value(CommoditySpotOption::example().expect("example")).expect("serialize");
    let obj = value
        .as_object_mut()
        .expect("CommoditySpotOption should serialize to an object");
    obj.remove("settlement");
    assert!(serde_json::from_value::<CommoditySpotOption>(value).is_err());
}

#[test]
fn canonical_dependencies_preserve_surface_pairing_and_strike() {
    let mut option = CommoditySpotOption::example().expect("example");
    option.spot_id = Some("WTI-SPOT".into());

    let deps = option.market_dependencies().expect("dependencies");
    assert_eq!(
        deps.curves.discount_curves.as_slice(),
        &[option.discount_curve_id.clone()]
    );
    assert_eq!(
        deps.curves.forward_curves.as_slice(),
        &[option.forward_curve_id.clone()]
    );
    assert_eq!(deps.market_scalar_ids, vec!["WTI-SPOT".to_string()]);
    assert_eq!(deps.volatility_dependencies.len(), 1);
    let volatility = &deps.volatility_dependencies[0];
    assert_eq!(volatility.vol_surface_id, option.vol_surface_id);
    assert_eq!(
        volatility.spot_id.as_ref().map(|id| id.as_str()),
        Some("WTI-SPOT")
    );
    assert_eq!(volatility.reference_strike, Some(option.strike));
}

#[test]
fn commodity_spot_option_default_equals_black76_for_pv_and_raw() {
    let option = CommoditySpotOption::example().expect("example");
    let as_of = Date::from_calendar_date(2025, time::Month::January, 15).expect("valid date");
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (1.0, 0.97)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount curve"),
        )
        .expect("insert market curve")
        .insert(
            PriceCurve::builder("WTI-FORWARD")
                .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
                .base_date(as_of)
                .knots([(0.0, 75.0), (1.0, 76.0)])
                .build()
                .expect("price curve"),
        )
        .expect("insert market curve")
        .insert_surface(
            VolSurface::builder("WTI-VOL")
                .secondary_axis(finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike)
                .quote_type(
                    finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
                )
                .interpolation_mode(
                    finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
                )
                .expiries(&[0.25, 0.5, 1.0])
                .secondary_values(&[60.0, 75.0, 90.0])
                .row(&[0.25, 0.25, 0.25])
                .row(&[0.25, 0.25, 0.25])
                .row(&[0.25, 0.25, 0.25])
                .build()
                .expect("vol surface"),
        );
    let registry = crate::EXOTICS.pricers();

    let default = option
        .price_with_metrics(
            &market,
            as_of,
            &[],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("default commodity-option price");
    let black76 = registry
        .price_with_metrics(
            &option,
            finstack_quant_valuations_core::pricer::ModelKey::Black76,
            &market,
            as_of,
            &[],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("Black76 commodity-option price");
    let default_raw = option
        .value_raw(&market, as_of)
        .expect("default commodity-option raw price");
    let black76_raw = registry
        .price_raw(
            &option,
            finstack_quant_valuations_core::pricer::ModelKey::Black76,
            &market,
            as_of,
        )
        .expect("Black76 commodity-option raw price");

    assert_eq!(default.value, black76.value);
    assert_eq!(default_raw, black76_raw);
}

#[test]
fn bermudan_exercise_requires_schedule() {
    let mut option = CommoditySpotOption::example().expect("example");
    option.exercise_style = ExerciseStyle::Bermudan;
    option.spot_id = Some("WTI-SPOT".into());
    let as_of = Date::from_calendar_date(2025, time::Month::January, 15).expect("valid");
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (1.0, 0.97)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount curve"),
        )
        .expect("insert market curve")
        .insert(
            PriceCurve::builder("WTI-FORWARD")
                .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
                .base_date(as_of)
                .knots([(0.0, 75.0), (1.0, 76.0)])
                .build()
                .expect("price curve"),
        )
        .expect("insert market curve")
        .insert_surface(
            VolSurface::builder("WTI-VOL")
                .secondary_axis(finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike)
                .quote_type(
                    finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
                )
                .interpolation_mode(
                    finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
                )
                .expiries(&[0.25, 0.5, 1.0])
                .secondary_values(&[60.0, 75.0, 90.0])
                .row(&[0.25, 0.25, 0.25])
                .row(&[0.25, 0.25, 0.25])
                .row(&[0.25, 0.25, 0.25])
                .build()
                .expect("vol surface"),
        );
    let err = option
        .value(&market, as_of)
        .expect_err("Bermudan commodity options should require an exercise schedule");
    assert!(err.to_string().contains("exercise_dates"));
}

/// Invalid market data cannot stand in for zero cost of carry.
#[test]
fn w13_implied_carry_guards_against_non_finite_inputs() {
    let r = 0.05;
    let t = 0.5;
    assert!(implied_carry(100., f64::NAN, r, t).is_err());
    assert!(implied_carry(f64::NAN, 100., r, t).is_err());
    assert!(implied_carry(100., f64::INFINITY, r, t).is_err());
    assert!(implied_carry(100., 100., r, 0.).is_err());
    // Decimal logarithms of 10^-600 and 2, respectively.
    let extreme = implied_carry(1e-300, 1e300, 0., 1.).unwrap();
    assert!((extreme + 1381.5510557964274).abs() < 1e-12);
    let short = implied_carry(1., 2., 0., 1e-6).unwrap();
    assert!((short + 693147.1805599453).abs() < 1e-9);
    let q_ok = implied_carry(100.0, 105.0, r, t).unwrap();
    // Half-year continuous yield implied by spot 100, forward 105 and r=5%.
    let expected = -0.047580328338864095;
    assert!(
        (q_ok - expected).abs() < 1e-12,
        "well-formed inputs must yield the true implied carry"
    );
}
#[test]
fn schwartz_smith_risk_retains_custom_registry_and_rejects_black_vega() {
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::metrics::MetricId;
    use finstack_quant_valuations_core::pricer::{ModelKey, PricerRegistry};
    use std::sync::Arc;
    let mut option = CommoditySpotOption::example().unwrap();
    option.quoted_forward = Some(76.0);
    option.spot_id = Some("WTI-SPOT".into());
    let as_of = Date::from_calendar_date(2025, time::Month::January, 15).unwrap();
    let market = MarketContext::new()
        .insert_price(
            "WTI-SPOT",
            MarketScalar::unitless(75.0).expect("valid scalar"),
        )
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (5.0, 0.9)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .unwrap(),
        )
        .expect("insert market curve");
    let mut registry = PricerRegistry::new();
    registry
        .register(super::pricer::CommoditySpotOptionMcPricer::new(
            CommodityMcParams {
                params: SchwartzSmithParams::new(1.0, 0.1, 0.0, 0.05, 0.2, 0.0).unwrap(),
                initial_short_deviation: 0.0,
                num_paths: 512,
                seed: 71,
            },
        ))
        .unwrap();
    let registry = Arc::new(registry);
    let options = PricingOptions::default()
        .with_model(ModelKey::MonteCarloSchwartzSmith)
        .with_registry(Arc::clone(&registry));
    let result = option
        .price_with_metrics(&market, as_of, &[], options.clone())
        .unwrap();
    // The position estimate's diagnostics are published as `mc_*` measures:
    // the standard error equals the one in the Monte Carlo details, the 95%
    // bounds bracket the value and the path counts are the registered 512.
    let Some(finstack_quant_valuations_core::results::ValuationDetails::MonteCarlo(details)) =
        &result.details
    else {
        panic!("Monte Carlo details expected");
    };
    let stderr = result.get_measures()["mc_stderr"];
    assert!(stderr > 0.0);
    assert_eq!(Some(stderr), details.standard_error);
    let pv = result.value.amount();
    assert!(
        result.get_measures()["mc_ci_95_low"] < pv && pv < result.get_measures()["mc_ci_95_high"]
    );
    assert_eq!(result.get_measures()["mc_num_paths"], 512.0);
    // Live Schwartz-Smith MC refuses unqualified stochastic FD stencils (Rec 11 Cl. 4).
    for metric in [MetricId::Delta, MetricId::Gamma] {
        let error = option
            .price_with_metrics(&market, as_of, &[metric], options.clone())
            .unwrap_err();
        assert!(
            error.to_string().contains("Unqualified stochastic"),
            "{error}"
        );
    }
    for metric in [MetricId::Vega, MetricId::Vanna, MetricId::Volga] {
        let error = option
            .price_with_metrics(&market, as_of, &[metric], options.clone())
            .unwrap_err();
        assert!(error.to_string().contains("sigma_x/sigma_y"), "{error}");
    }
}
#[test]
fn resolved_spot_claim_keeps_cash_or_physical_delivery_until_payment() {
    use time::macros::date;
    let as_of = date!(2025 - 06 - 16);
    let payment = date!(2025 - 06 - 20);
    let mut option = CommoditySpotOption::example().unwrap();
    option.strike = 90.0;
    option.quantity = 1.0;
    option.exercise = Some(CommoditySpotOptionExercise {
        date: option.expiry,
        spot: 100.0,
        settlement_date: payment,
        exercised: true,
    });
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (1.0, 1.0)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .unwrap(),
        )
        .expect("insert market curve")
        .insert(
            PriceCurve::builder("WTI-FORWARD")
                .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
                .base_date(as_of)
                .knots([(0.0, 80.0), (1.0, 80.0)])
                .build()
                .unwrap(),
        )
        .expect("insert market curve");
    assert!((option.value(&market, as_of).unwrap().amount() - 10.0).abs() < 1e-12);
    option.settlement = SettlementType::Physical;
    assert!((option.value(&market, as_of).unwrap().amount() + 10.0).abs() < 1e-12);
    let rebuilt: CommoditySpotOption =
        serde_json::from_value(serde_json::to_value(&option).unwrap()).unwrap();
    assert_eq!(
        rebuilt.value(&market, as_of).unwrap(),
        option.value(&market, as_of).unwrap()
    );
    assert_eq!(
        rebuilt
            .value(&market, payment.next_day().unwrap())
            .unwrap()
            .amount(),
        0.0
    );
    option.exercise = None;
    assert!(option.value(&market, as_of).is_err());
}

#[test]
fn spot_early_exercise_never_substitutes_a_future_for_spot() {
    let mut option = CommoditySpotOption::example().unwrap();
    option.exercise_style = ExerciseStyle::American;
    option.spot_id = None;
    assert!(
        option
            .validate()
            .unwrap_err()
            .to_string()
            .contains("spot_id")
    );
}

#[test]
fn spot_currency_is_checked_at_expiry_and_in_analytic_and_mc_pricing() {
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use time::macros::date;
    let mut option = CommoditySpotOption::example().expect("option");
    option.spot_id = Some("WTI-SPOT".into());
    option.quoted_forward = Some(80.0);
    let as_of = date!(2025 - 01 - 15);
    let market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .knots([(0.0, 1.0), (1.0, 0.97)])
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("discount curve"),
        )
        .expect("insert market curve")
        .insert_surface(
            VolSurface::builder("WTI-VOL")
                .secondary_axis(finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike)
                .quote_type(
                    finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
                )
                .interpolation_mode(
                    finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
                )
                .expiries(&[0.25, 0.5, 1.0])
                .secondary_values(&[60.0, 75.0, 90.0])
                .row(&[0.25, 0.25, 0.25])
                .row(&[0.25, 0.25, 0.25])
                .row(&[0.25, 0.25, 0.25])
                .build()
                .expect("surface"),
        );
    let mc = CommodityMcParams {
        params: SchwartzSmithParams::new(1.0, 0.1, 0.0, 0.05, 0.2, 0.0).expect("model"),
        initial_short_deviation: 0.0,
        num_paths: 64,
        seed: 71,
    };
    let mut american = option.clone();
    american.exercise_style = ExerciseStyle::American;
    let numeric = market.clone().insert_price(
        "WTI-SPOT",
        MarketScalar::unitless(80.0).expect("valid scalar"),
    );
    let matching = market.clone().insert_price(
        "WTI-SPOT",
        MarketScalar::price(Money::new(80.0, Currency::USD).expect("USD spot")),
    );
    assert_eq!(
        option
            .value(&numeric, option.expiry)
            .expect("numeric expiry"),
        option.value(&matching, option.expiry).expect("USD expiry")
    );
    assert_eq!(
        american.value(&numeric, as_of).expect("numeric American"),
        american.value(&matching, as_of).expect("USD American")
    );
    assert_eq!(
        option.price_mc(&mc, &numeric, as_of).expect("numeric MC").0,
        option.price_mc(&mc, &matching, as_of).expect("USD MC").0
    );
    let mismatched = market.insert_price(
        "WTI-SPOT",
        MarketScalar::price(Money::new(80.0, Currency::EUR).expect("EUR spot")),
    );
    for error in [
        option
            .value(&mismatched, option.expiry)
            .expect_err("expiry currency"),
        american
            .value(&mismatched, as_of)
            .expect_err("American currency"),
        option
            .price_mc(&mc, &mismatched, as_of)
            .expect_err("MC currency"),
    ] {
        assert!(
            matches!(
                error,
                finstack_quant_core::Error::CurrencyMismatch {
                    expected: Currency::USD,
                    actual: Currency::EUR,
                }
            ),
            "{error}"
        );
    }
}

#[test]
fn capture_commodity_mc_reconciles_per_unit_quotes_to_position_value() {
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};

    let mut option = CommoditySpotOption::example().unwrap();
    option.spot_id = Some("WTI-SPOT".into());
    option.quoted_forward = Some(84.0);
    option.quantity = 2.0;
    option.multiplier = 1000.0;
    let as_of = option.expiry - time::Duration::days(365);
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.03, option.day_count).unwrap())
        .unwrap()
        .insert_price("WTI-SPOT", MarketScalar::unitless(80.0).unwrap());
    let mc = CommodityMcParams {
        params: SchwartzSmithParams::new(1.0, 0.1, 0.0, 0.05, 0.2, 0.0).unwrap(),
        initial_short_deviation: 0.0,
        num_paths: 64,
        seed: 71,
    };
    let price = || option.price_mc(&mc, &market, as_of);
    let reference = price().unwrap().0;
    let request = CaptureRequest {
        paths: Some(PathRequest::all()),
        tree: None,
    };
    let ((value, _), capture) = with_capture(Some(&request), price).unwrap();
    assert_eq!(value, reference);
    let data = capture.unwrap().paths.unwrap();
    assert_eq!(data.basis.as_deref(), Some("per_unit"));
    assert_eq!(data.as_of, Some(as_of));
    assert_eq!(data.factors[0].unit, "log_ratio");
    assert_eq!(data.factors[1].unit, "log_spot_quote");
    assert_eq!(data.parameters["quantity"], option.quantity);
    assert_eq!(data.parameters["multiplier"], option.multiplier);
    assert_eq!(data.paths.len(), 64);
    for path in &data.paths {
        assert_eq!(path.dates, [Some(as_of), Some(option.expiry)]);
        let state = path.state(1, 2).unwrap();
        assert!(state.iter().all(|v| v.is_finite()));
        assert!(path.pv.is_finite() && path.pv >= 0.0);
    }
    // A call's path PV cannot fall as the captured terminal log spot (the
    // sum of the two captured factors) rises.
    let mut by_terminal: Vec<(f64, f64)> = data
        .paths
        .iter()
        .map(|path| {
            let state = path.state(1, 2).unwrap();
            (state[0] + state[1], path.pv)
        })
        .collect();
    by_terminal.sort_by(|a, b| a.0.total_cmp(&b.0));
    assert!(
        by_terminal.windows(2).all(|pair| pair[0].1 <= pair[1].1),
        "path PV is not monotone in the terminal log spot: {by_terminal:?}"
    );
    // The position value is the average captured per-unit path PV times the
    // captured quantity and multiplier.
    let scale = data.parameters["quantity"] * data.parameters["multiplier"];
    let path_sum: f64 = data.paths.iter().map(|path| path.pv).sum();
    assert!((value.amount() - path_sum / data.paths.len() as f64 * scale).abs() < 1e-9);
}

#[test]
fn default_registry_rejects_unconfigured_schwartz_smith_mc() {
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_valuations_core::instruments::PricingOptions;
    use finstack_quant_valuations_core::pricer::ModelKey;

    let mut option = CommoditySpotOption::example().expect("example");
    option.spot_id = Some("WTI-SPOT".into());
    option.quoted_forward = Some(76.0);
    let as_of = option.expiry - time::Duration::days(90);
    let market = MarketContext::new()
        .insert_price("WTI-SPOT", MarketScalar::unitless(75.0).expect("spot"))
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.03, option.day_count).expect("disc"))
        .expect("insert");
    let err = option
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default().with_model(ModelKey::MonteCarloSchwartzSmith),
        )
        .expect_err("default registry must refuse uncalibrated Schwartz-Smith defaults");
    assert!(err.to_string().contains("mc_params"), "{err}");

    // Explicit instrument-owned mc_params succeeds through the default registry.
    option.mc_params = Some(CommodityMcParams {
        params: SchwartzSmithParams::new(0.6, 0.38, 0.0, 0.16, -0.40, 0.025).expect("params"),
        initial_short_deviation: 0.17,
        num_paths: 2_048,
        seed: 7,
    });
    let res = option
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default().with_model(ModelKey::MonteCarloSchwartzSmith),
        )
        .expect("explicit mc_params succeeds");
    assert!(res.value.amount() > 0.0);

    // Live stochastic states still refuse unqualified MC FD stencils.
    for metric in [
        finstack_quant_valuations_core::metrics::MetricId::Delta,
        finstack_quant_valuations_core::metrics::MetricId::Gamma,
    ] {
        let err = option
            .price_with_metrics(
                &market,
                as_of,
                std::slice::from_ref(&metric),
                PricingOptions::default().with_model(ModelKey::MonteCarloSchwartzSmith),
            )
            .expect_err("live Schwartz-Smith MC must refuse unqualified FD Greeks");
        assert!(
            err.to_string().contains("Unqualified stochastic"),
            "{metric:?}: unexpected error {err}"
        );
    }
}

#[test]
fn spot_option_position_and_separate_delivery_and_invoice_dates() {
    use finstack_quant_valuations_core::instruments::Position;
    use finstack_quant_valuations_core::metrics::MetricId;
    use time::macros::date;

    // COMMODITY-SPOT-OPTION independent calculation:
    // Long call on 1,000 units at strike 70, authorized fixing 80 -> cash 10,000,
    // PV 9,850 at payment factor 0.985.
    // Physical election marked at delivery forward 68, delivery DF 0.990, invoice DF 0.985
    // -> PV -1,630 and forward delta +990 per point.
    // Fulfilled delivery -> invoice-only PV -69,860 at factor 0.998.
    let as_of = date!(2025 - 06 - 16);
    let delivery_date = date!(2025 - 06 - 20);
    let invoice_date = date!(2025 - 06 - 25);
    let t_deliv = 4.0 / 365.0;
    let t_inv = 9.0 / 365.0;
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 1.0), (t_deliv, 0.990), (t_inv, 0.985), (1.0, 0.95)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc");
    let fwd = PriceCurve::builder("WTI-FORWARD")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 68.0), (1.0, 68.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .expect("fwd");
    let market = MarketContext::new()
        .insert(disc)
        .expect("insert disc")
        .insert(fwd)
        .expect("insert fwd");

    let mut opt = CommoditySpotOption::example().expect("example");
    opt.strike = 70.0;
    opt.quantity = 1_000.0;
    opt.multiplier = 1.0;
    opt.position = Position::Long;
    opt.settlement = SettlementType::Cash;
    opt.payment_date = Some(invoice_date);
    opt.exercise = Some(CommoditySpotOptionExercise {
        date: opt.expiry,
        spot: 80.0,
        settlement_date: invoice_date,
        exercised: true,
    });
    assert!((opt.value(&market, as_of).expect("cash pv").amount() - 9_850.0).abs() < 1e-8);

    // Short position negates the cash claim.
    opt.position = Position::Short;
    assert!((opt.value(&market, as_of).expect("short cash pv").amount() + 9_850.0).abs() < 1e-8);

    // Physical election with distinct delivery vs invoice dates.
    opt.position = Position::Long;
    opt.settlement = SettlementType::Physical;
    opt.delivery_date = Some(delivery_date);
    opt.invoice_date = Some(invoice_date);
    let phys_res = opt
        .price_with_metrics(&market, as_of, &[MetricId::Delta], Default::default())
        .expect("physical pv and delta");
    assert!((phys_res.value.amount() - (-1_630.0)).abs() < 1e-8);
    assert!((phys_res.metric(MetricId::Delta).expect("delta") - 990.0).abs() < 1e-8);

    // Fulfilled delivery leaves invoice-only PV -69,860 at factor 0.998 and delta 0.
    let disc_inv = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 1.0), (t_inv, 0.998), (1.0, 0.95)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc_inv");
    let inv_market = MarketContext::new().insert(disc_inv).expect("insert");
    opt.delivery_fulfilled = true;
    let inv_res = opt
        .price_with_metrics(&inv_market, as_of, &[MetricId::Delta], Default::default())
        .expect("invoice only");
    assert!((inv_res.value.amount() - (-69_860.0)).abs() < 1e-8);
    assert_eq!(inv_res.metric(MetricId::Delta).expect("delta"), 0.0);
}

#[test]
fn capture_commodity_tree_retains_spot_forward_carry_and_contract_scale() {
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_models::capture::CaptureRequest;
    use finstack_quant_valuations_core::instruments::PricingOptions;

    let mut option = CommoditySpotOption::example().expect("WTI option");
    option.exercise_style = ExerciseStyle::American;
    option.spot_id = Some("WTI-SPOT".into());
    option.quoted_forward = Some(84.0);
    option.quantity = 2.0;
    option.multiplier = 1000.0;
    option.instrument_pricing_overrides.model_config.tree_steps = Some(3);
    option
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.25);
    let as_of = option.expiry - time::Duration::days(365);
    let market = MarketContext::new()
        .insert(DiscountCurve::flat("USD-OIS", as_of, 0.03, option.day_count).expect("OIS"))
        .expect("discount curve")
        .insert_price(
            "WTI-SPOT",
            MarketScalar::price(Money::new(80.0, Currency::USD).expect("spot")),
        );
    let expected = option.value(&market, as_of).expect("price without capture");
    let request = CaptureRequest {
        paths: None,
        tree: Some(Default::default()),
    };
    let captured = option
        .price_with_metrics(
            &market,
            as_of,
            &[],
            PricingOptions::default().with_capture(request),
        )
        .expect("captured commodity premium");
    assert_eq!(captured.value, expected);
    let tree = captured
        .capture
        .expect("capture")
        .tree
        .expect("commodity tree");
    assert_eq!(tree.currency.as_deref(), Some("USD"));
    assert_eq!(tree.quantity, Some(2000.0));
    assert_eq!(tree.nodes[0].spot, Some(80.0));
    // Independent three-step Leisen-Reimer calculation with F=84,
    // S=80, K=75, sigma=25%, r=3%, T=1. Down and up branches in USD.
    let edges: Vec<_> = tree.edges.iter().filter(|edge| edge.step == 0).collect();
    assert_eq!(edges.len(), 2);
    for (child, spot, probability) in [
        (0, 68.857_287_001_900_02, 0.413_670_324_579_088_26),
        (1, 90.098_616_010_784_9, 0.586_329_675_420_911_7),
    ] {
        let edge = edges
            .iter()
            .find(|edge| edge.child == child)
            .expect("branch");
        assert!((edge.probability - probability).abs() < 1e-12);
        assert!((tree.nodes[child + 1].spot.expect("child spot") - spot).abs() < 1e-12);
    }
    assert!((tree.root_value.expect("root") - 12.792_407_333_960_941).abs() < 1e-12);
    assert!((captured.value.amount() - 25_584.814_667_921_884).abs() < 1e-9);
}

#[test]
fn scalar_spot_still_requires_a_finite_positive_amount() {
    use finstack_quant_core::market_data::scalars::MarketScalar;
    let mut option = CommoditySpotOption::example().expect("option");
    option.spot_id = Some("WTI-SPOT".into());
    for value in [0.0, -1.0] {
        let market = MarketContext::new().insert_price(
            "WTI-SPOT",
            MarketScalar::unitless(value).expect("valid scalar"),
        );
        assert!(option.required_spot(&market).is_err());
    }
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        assert!(MarketScalar::unitless(bad).is_err());
    }
}

#[test]
fn low_vol_analytical_greeks_succeed_without_negative_vol_bump() {
    let as_of = time::macros::date!(2025 - 01 - 02);
    let mut option = CommoditySpotOption::example().expect("example");
    option.strike = 75.0;
    option
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.005);
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.96)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("disc");
    let fwd = PriceCurve::builder("WTI-FORWARD")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 76.0), (1.0, 76.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .expect("fwd");
    let surf = VolSurface::from_grid(
        "WTI-VOL",
        &[0.1, 1.0],
        &[50.0, 100.0],
        &[0.005; 4],
        finstack_quant_core::market_data::surfaces::VolGridOpts {
            secondary_axis: finstack_quant_core::market_data::surfaces::VolSurfaceAxis::Strike,
            quote_type: finstack_quant_core::market_data::surfaces::VolQuoteType::BlackLognormal,
            interpolation_mode:
                finstack_quant_core::market_data::surfaces::VolInterpolationMode::Vol,
        },
        None,
    )
    .expect("surf");
    let market = MarketContext::new()
        .insert(disc)
        .expect("disc")
        .insert(fwd)
        .expect("fwd")
        .insert_surface(surf);

    let metrics = [
        finstack_quant_valuations_core::metrics::MetricId::Delta,
        finstack_quant_valuations_core::metrics::MetricId::Gamma,
        finstack_quant_valuations_core::metrics::MetricId::Vega,
        finstack_quant_valuations_core::metrics::MetricId::Vanna,
        finstack_quant_valuations_core::metrics::MetricId::Volga,
    ];
    let res = option
        .price_with_metrics(&market, as_of, &metrics, Default::default())
        .expect("low-vol Black-76 analytical Greeks must succeed");
    for id in metrics {
        let val = res.metric(id.clone()).expect("metric");
        assert!(val.is_finite(), "{id:?} not finite: {val}");
    }
}
