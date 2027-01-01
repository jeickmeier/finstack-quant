use super::*;
use crate::exotics::range_accrual::types::RangeAccrual;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::PricingOptions;
use finstack_quant_valuations_core::metrics::MetricId;
use time::Month;

const RANGE_GREEKS: [MetricId; 5] = [
    MetricId::Delta,
    MetricId::Gamma,
    MetricId::Vega,
    MetricId::Vanna,
    MetricId::Volga,
];

fn date(year: i32, month: u8, day: u8) -> Date {
    Date::from_calendar_date(year, Month::try_from(month).expect("valid month"), day)
        .expect("valid date")
}

fn market(as_of: Date) -> MarketContext {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.97), (2.0, 0.94)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let surface = VolSurface::builder("SPX-VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.25, 0.5, 1.0, 2.0])
        .secondary_values(&[80.0, 100.0, 120.0, 140.0])
        .row(&[0.20, 0.20, 0.20, 0.20])
        .row(&[0.20, 0.20, 0.20, 0.20])
        .row(&[0.20, 0.20, 0.20, 0.20])
        .row(&[0.20, 0.20, 0.20, 0.20])
        .build()
        .expect("surface");

    MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert_surface(surface)
        .insert_price(
            "SPX-SPOT",
            MarketScalar::unitless(100.0).expect("valid scalar"),
        )
        .insert_price(
            "SPX-DIV",
            MarketScalar::unitless(0.02).expect("valid scalar"),
        )
}

#[test]
fn same_day_range_coupon_needs_evidence_and_history_until_discharged() {
    let as_of = date(2024, 4, 30);
    let mut inst = RangeAccrual::example().expect("example");
    inst.terms.start_date = date(2023, 12, 31);
    inst.terms.observation_dates = vec![as_of];
    inst.terms.payment_date = Some(as_of);
    inst.terms.past_observations_in_range = None;
    inst.terms.total_past_observations = None;

    let curves = MarketContext::new();
    let mc = RangeAccrualMcPricer::new();
    assert!(compute_pv(&inst, &curves, as_of).is_err());
    assert!(mc.price_internal(&inst, &curves, as_of).is_err());
    inst.payment_status = Some(PaymentDisposition::Pending);
    assert!(compute_pv(&inst, &curves, as_of).is_err());
    assert!(mc.price_internal(&inst, &curves, as_of).is_err());
    inst.payment_status = Some(PaymentDisposition::Discharged);
    let pv = compute_pv(&inst, &curves, as_of).expect("pv");
    assert_eq!(pv.amount(), 0.0);
    assert_eq!(
        mc.price_internal(&inst, &curves, as_of).unwrap().amount(),
        0.0
    );

    // One full ACT/365F year with one qualifying fixing on USD 100,000 at 8%.
    inst.terms.start_date = date(2023, 5, 1);
    inst.payment_status = Some(PaymentDisposition::Pending);
    inst.terms.total_past_observations = Some(1);
    inst.terms.past_observations_in_range = Some(1);
    assert_eq!(compute_pv(&inst, &curves, as_of).unwrap().amount(), 8_000.);
    assert_eq!(
        mc.price_internal(&inst, &curves, as_of).unwrap().amount(),
        8_000.
    );
    assert!(compute_pv(&inst, &curves, date(2024, 5, 1)).is_err());
}

#[test]
fn analytic_range_accrual_payment_date_changes_discounting_only() {
    let as_of = date(2024, 1, 1);
    let mut base = RangeAccrual::example().expect("example");
    base.instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
    let mut delayed = base.clone();
    delayed.terms.payment_date = Some(date(2025, 12, 31));

    let curves = market(as_of);
    let base_pv = compute_pv(&base, &curves, as_of).expect("base pv");
    let delayed_pv = compute_pv(&delayed, &curves, as_of).expect("delayed pv");

    assert!(base_pv.amount() > 0.0);
    assert!(delayed_pv.amount() > 0.0);
    assert!(delayed_pv.amount() < base_pv.amount());
}

#[test]
fn fully_observed_unpaid_range_accrual_is_discounted() {
    let as_of = date(2024, 6, 30);
    let payment_date = date(2025, 6, 30);
    let mut inst = RangeAccrual::example().expect("example");
    inst.terms.observation_dates = vec![date(2024, 1, 31), date(2024, 2, 29)];
    inst.terms.payment_date = Some(payment_date);
    inst.terms.past_observations_in_range = Some(1);
    inst.terms.total_past_observations = Some(2);

    let curves = market(as_of);
    let pv = compute_pv(&inst, &curves, as_of).expect("known unpaid pv");
    // One of two observations, 60-day Act/365F accrual, 0.97 payment DF.
    let expected = 637.8082191780821;
    assert!((pv.amount() - expected).abs() < 1e-10);
    let mc = RangeAccrualMcPricer::new()
        .price_internal(&inst, &curves, as_of)
        .unwrap();
    assert!((mc.amount() - expected).abs() < 1e-10);
}

#[test]
fn last_observation_ends_option_risk_before_cash_settlement() {
    let fixing = date(2024, 12, 31);
    let payment = date(2025, 1, 15);
    let mut inst = RangeAccrual::example().expect("range accrual");
    // No spot or volatility data remains after the last observation.
    let discount = market(fixing).get_discount("USD-OIS").expect("discount");
    let curves = MarketContext::new()
        .insert((*discount).clone())
        .expect("discount only");
    assert_eq!(inst.expiry(), Some(fixing));
    assert_eq!(
        inst.last_payment_date(&curves, fixing).expect("payment"),
        Some(fixing)
    );
    inst.terms.payment_date = Some(payment);
    inst.terms.past_observations_in_range = Some(6);
    inst.terms.total_past_observations = Some(12);
    assert_eq!(inst.expiry(), Some(fixing));
    assert_eq!(
        inst.last_payment_date(&curves, fixing).expect("payment"),
        Some(payment)
    );

    let result = inst
        .price_with_metrics(&curves, fixing, &RANGE_GREEKS, PricingOptions::default())
        .expect("fixed coupon");
    assert!(result.value.amount() > 0.0);
    for id in RANGE_GREEKS {
        assert_eq!(result.metric(id), Some(0.0));
    }
    inst.payment_status = Some(PaymentDisposition::Discharged);
    assert_eq!(
        compute_pv(&inst, &curves, payment)
            .expect("settled")
            .amount(),
        0.0
    );
}

#[test]
fn spot_and_volatility_greeks_match_fixed_strike_references_in_native_units() {
    let as_of = date(2024, 1, 1);
    let curves = market(as_of);
    let mut inst = RangeAccrual::example().expect("range accrual");
    inst.static_replication_bandwidth = Some(1e-4);
    inst.terms.lower_bound = 0.92;
    inst.terms.upper_bound = 1.15;
    inst.instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
    inst.metric_pricing_overrides.bump_config.spot_bump_decimal = Some(0.0075);
    inst.metric_pricing_overrides.bump_config.vol_bump_decimal = Some(0.005);
    let result = inst
        .price_with_metrics(&curves, as_of, &RANGE_GREEKS, PricingOptions::default())
        .expect("range greeks");

    // Offline outer call spreads [L(1-b), L] and [U, U(1+b)] with bandwidth
    // b = 1e-4, corridor 92..115, Act/365F, 2% dividend and 20% volatility.
    // Spot changes of 0.75 USD and volatility changes of half a point.
    // Values per USD spot unit or vol point, in the order declared by RANGE_GREEKS.
    let expected: [f64; 5] = [
        71.90733974756161,
        -22.85332588871663,
        -159.29824405475847,
        -3.9673388909177447,
        9.081902662168432,
    ];
    for (id, reference) in RANGE_GREEKS.into_iter().zip(expected) {
        let actual = result.metric(id.clone()).expect("requested metric");
        assert!(reference.abs() > 1e-5);
        assert!(
            (actual - reference).abs() < 1e-6,
            "{id:?}: {actual} vs {reference}"
        );
    }
}

#[test]
fn live_central_volatility_greeks_require_positive_active_volatility() {
    let as_of = date(2024, 1, 1);
    let mut inst = RangeAccrual::example().expect("range accrual");
    inst.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.0);
    for id in [MetricId::Vanna, MetricId::Volga] {
        let err = inst
            .price_with_metrics(&market(as_of), as_of, &[id], PricingOptions::default())
            .expect_err("no symmetric vol stencil at zero");
        assert!(
            err.to_string().contains("full downward volatility bump"),
            "{err}"
        );
    }
}

#[test]
fn paid_range_accrual_has_zero_value_without_live_market_inputs() {
    let as_of = date(2025, 7, 1);
    let mut inst = RangeAccrual::example().expect("example");
    inst.terms.observation_dates = vec![date(2024, 1, 31)];
    inst.terms.payment_date = Some(date(2025, 6, 30));
    inst.terms.past_observations_in_range = Some(1);
    inst.terms.total_past_observations = Some(1);

    inst.payment_status = Some(PaymentDisposition::Discharged);
    let pv = compute_pv(&inst, &MarketContext::new(), as_of).expect("settled pv");
    assert_eq!(pv.amount(), 0.0);
}

#[test]
fn configured_dividend_yield_must_exist_and_be_unitless() {
    let as_of = date(2024, 1, 1);
    let mut inst = RangeAccrual::example().expect("example");
    inst.instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
    let base_market = market(as_of);
    let no_div_market = MarketContext::new()
        .insert(
            DiscountCurve::builder("USD-OIS")
                .base_date(as_of)
                .day_count(finstack_quant_core::dates::DayCount::Act365F)
                .knots([(0.0, 1.0), (1.0, 0.97), (2.0, 0.94)])
                .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
                .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
                .build()
                .expect("curve"),
        )
        .expect("insert market curve")
        .insert_surface(
            VolSurface::builder("SPX-VOL")
                .secondary_axis(VolSurfaceAxis::Strike)
                .quote_type(VolQuoteType::BlackLognormal)
                .interpolation_mode(VolInterpolationMode::Vol)
                .expiries(&[0.25, 0.5, 1.0, 2.0])
                .secondary_values(&[80.0, 100.0, 120.0, 140.0])
                .row(&[0.20, 0.20, 0.20, 0.20])
                .row(&[0.20, 0.20, 0.20, 0.20])
                .row(&[0.20, 0.20, 0.20, 0.20])
                .row(&[0.20, 0.20, 0.20, 0.20])
                .build()
                .expect("surface"),
        )
        .insert_price(
            "SPX-SPOT",
            MarketScalar::unitless(100.0).expect("valid scalar"),
        );
    let price_div_market = market(as_of).insert_price(
        "SPX-DIV",
        MarketScalar::price(Money::from((2_i64, Currency::USD))),
    );

    assert!(compute_pv(&inst, &no_div_market, as_of).is_err());
    assert!(compute_pv(&inst, &price_div_market, as_of).is_err());
    let mut no_div_inst = inst;
    no_div_inst.terms.div_yield_id = None;
    let pv_explicit_none = compute_pv(&no_div_inst, &base_market, as_of)
        .expect("explicitly absent dividend yield is zero carry");
    assert!(pv_explicit_none.amount().is_finite());
}

#[test]
fn registry_model_selection_is_independent_of_mc_seed_override() {
    let as_of = date(2024, 1, 1);
    let curves = market(as_of);
    let mut without_seed = RangeAccrual::example().expect("example");
    without_seed.terms.observation_dates = vec![date(2024, 6, 30), date(2024, 12, 31)];
    without_seed.terms.payment_date = Some(date(2025, 1, 2));
    let mut with_seed = without_seed.clone();
    with_seed
        .instrument_pricing_overrides
        .model_config
        .mc_seed_scenario = Some("stress".to_string());

    let direct_analytic =
        compute_pv(&without_seed, &curves, as_of).expect("direct static-replication price");
    let default_without_seed = without_seed
        .price_with_metrics(
            &curves,
            as_of,
            &[],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("default model without seed");
    let default_with_seed = with_seed
        .price_with_metrics(
            &curves,
            as_of,
            &[],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect("default model with seed");
    let direct_without_seed = without_seed
        .value(&curves, as_of)
        .expect("direct default model without seed");
    let direct_with_seed = with_seed
        .value(&curves, as_of)
        .expect("direct default model with seed");

    assert_eq!(default_without_seed.value, direct_analytic);
    assert_eq!(default_with_seed.value, direct_analytic);
    assert_eq!(default_with_seed.value, default_without_seed.value);
    assert_eq!(direct_without_seed, direct_analytic);
    assert_eq!(direct_with_seed, direct_analytic);

    let explicit_mc_without_seed = without_seed
        .price_with_metrics(
            &curves,
            as_of,
            &[],
            finstack_quant_valuations_core::instruments::PricingOptions::default()
                .with_model(ModelKey::MonteCarloGBM),
        )
        .expect("explicit MC without seed");
    let explicit_mc_with_seed = with_seed
        .price_with_metrics(
            &curves,
            as_of,
            &[],
            finstack_quant_valuations_core::instruments::PricingOptions::default()
                .with_model(ModelKey::MonteCarloGBM),
        )
        .expect("explicit MC with seed");
    let repeated_mc_with_seed = with_seed
        .price_with_metrics(
            &curves,
            as_of,
            &[],
            finstack_quant_valuations_core::instruments::PricingOptions::default()
                .with_model(ModelKey::MonteCarloGBM),
        )
        .expect("repeat explicit MC with seed");

    assert_eq!(repeated_mc_with_seed.value, explicit_mc_with_seed.value);
    assert_ne!(explicit_mc_without_seed.value, explicit_mc_with_seed.value);
}

#[test]
fn default_registry_and_direct_paths_share_static_kernel() {
    let as_of = date(2024, 1, 1);
    let mut rate_linked = RangeAccrual::example().expect("example");
    rate_linked.terms.index_id = Some(finstack_quant_core::types::IndexId::new("SOFR"));
    rate_linked.terms.forward_curve_id = Some(finstack_quant_core::types::CurveId::new("SOFR-3M"));
    rate_linked.terms.index_tenor = Some(
        finstack_quant_core::dates::Tenor::new(3, finstack_quant_core::dates::TenorUnit::Months)
            .expect("valid tenor fixture"),
    );

    let direct = rate_linked
        .value(&market(as_of), as_of)
        .expect_err("direct static path must reject a rate-linked contract");
    let registered = rate_linked
        .price_with_metrics(
            &market(as_of),
            as_of,
            &[],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .expect_err("registered static path must reject a rate-linked contract");

    let expected = "cannot use equity static replication";
    assert!(direct.to_string().contains(expected));
    assert!(registered.to_string().contains(expected));
    let settled_kernel = compute_pv(&rate_linked, &MarketContext::new(), date(2100, 1, 1))
        .expect_err("rate-linked guard must precede the settled-payment shortcut");
    assert!(settled_kernel.to_string().contains(expected));
}

fn deterministic_range(as_of: Date) -> RangeAccrual {
    let mut inst = RangeAccrual::example_absolute_bounds().expect("range");
    inst.terms.start_date = as_of;
    inst.terms.observation_dates = vec![date(2025, 7, 2)];
    inst.terms.payment_date = Some(date(2026, 1, 1));
    inst.terms.notional = Money::from((1_000_000_i64, Currency::USD));
    inst.terms.coupon_rate = 0.1;
    inst.terms.spot_id = "SPX-SPOT".into();
    inst.terms.vol_surface_id = "SPX-VOL".into();
    inst.terms.div_yield_id = None;
    inst
}

#[test]
fn capture_range_keeps_real_dates_and_leaves_numerical_steps_undated() {
    use finstack_quant_models::capture::{CaptureRequest, PathRequest, with_capture};
    let as_of = date(2025, 1, 1);
    let inst = deterministic_range(as_of);
    let market = market(as_of);
    let pricer = RangeAccrualMcPricer::new();
    let price = || pricer.price_internal(&inst, &market, as_of);
    let reference = price().unwrap();
    let request = CaptureRequest {
        paths: Some(PathRequest::sample(2, 9)),
        tree: None,
    };
    let (value, capture) = with_capture(Some(&request), price).unwrap();
    assert_eq!(value, reference);
    let data = capture.unwrap().paths.unwrap();
    let observation = inst.terms.observation_dates[0];
    for path in &data.paths {
        assert_eq!(path.dates.len(), path.times.len());
        assert!(path.dates.iter().any(Option::is_none));
        assert_eq!(
            path.dates.iter().flatten().copied().collect::<Vec<_>>(),
            [as_of, observation]
        );
        let step = path
            .dates
            .iter()
            .position(|d| *d == Some(observation))
            .unwrap();
        // The last GBM knot is July 2 (182 ACT/360 days). January 1 is
        // present only on the cashflow, with no additional asset step.
        assert_eq!(path.times[step], 0.5055555555555555);
        assert_eq!(path.times.last(), Some(&0.5055555555555555));
        assert_eq!(path.cashflows.len(), 1);
        assert_eq!(path.cashflows[0].payment_date, Some(date(2026, 1, 1)));
    }
}

#[test]
fn range_mc_uses_dated_carry_and_only_discounts_at_payment() {
    let as_of = date(2025, 1, 1);
    let mut inst = deterministic_range(as_of);
    inst.terms.lower_bound = 99.0;
    inst.terms.upper_bound = 101.0;
    inst.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.0);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 1.0), (0.5, 1.0), (1.0, 0.9), (2.0, 0.8)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let curves = market(as_of).insert(curve).expect("insert market curve");
    // USD 100,000 annual coupon with Act/360 accrual, 182 accrual days.
    for (payment, expected) in [
        (date(2026, 1, 1), 45500.),
        (date(2027, 1, 1), 40444.444444444445),
    ] {
        inst.terms.payment_date = Some(payment);
        let mc = RangeAccrualMcPricer::new()
            .price_internal(&inst, &curves, as_of)
            .expect("MC")
            .amount();
        let analytical = compute_pv(&inst, &curves, as_of)
            .expect("analytical")
            .amount();
        assert!((mc - expected).abs() < 1e-8, "{mc} vs {expected}");
        assert!((analytical - expected).abs() < 1e-8);
    }
}

#[test]
fn deterministic_range_boundaries_are_inclusive_without_changing_stochastic_smiles() {
    let as_of = date(2025, 1, 1);
    let mut inst = deterministic_range(as_of);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (2.0, 1.0)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let surface = VolSurface::builder("SPX-VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.25, 1.0])
        .secondary_values(&[90.0, 100.0, 110.0])
        .row(&[0.0, 0.0, 0.0])
        .row(&[0.0, 0.0, 0.0])
        .build()
        .expect("surface");
    let curves = market(as_of)
        .insert(curve)
        .expect("insert market curve")
        .insert_surface(surface);
    // Full 182-day ACT/360 coupon in USD on a 1mm notional at 10%.
    let full_coupon = 50_555.555_555_555_555;
    for (lower, upper, expected) in [
        (100.0, 110.0, full_coupon),
        (90.0, 100.0, full_coupon),
        (100.01, 110.0, 0.0),
        (90.0, 99.99, 0.0),
        (99.99, 100.01, full_coupon),
    ] {
        inst.terms.lower_bound = lower;
        inst.terms.upper_bound = upper;
        let actual = compute_pv(&inst, &curves, as_of)
            .expect("analytical")
            .amount();
        assert!((actual - expected).abs() < 1e-8, "{actual} vs {expected}");
    }
    // An isolated zero ATM quote is not a deterministic distribution.
    let smile = VolSurface::builder("SPX-VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.5, 1.0])
        .secondary_values(&[90.0, 100.0, 110.0])
        .row(&[0.2, 0.0, 0.2])
        .row(&[0.2, 0.0, 0.2])
        .build()
        .expect("surface");
    inst.terms.lower_bound = 100.0;
    inst.terms.upper_bound = 110.0;
    inst.static_replication_bandwidth = Some(0.01);
    inst.instrument_pricing_overrides
        .model_config
        .vol_surface_extrapolation =
        finstack_quant_valuations_core::instruments::pricing_overrides::VolSurfaceExtrapolation::Clamp;
    // The [0.2, 0.0, 0.2] smile has C(100)=0 < C(110)>0 (monotonicity/convexity arbitrage),
    // so it must NOT trigger the deterministic full-coupon branch and must be rejected.
    let smile_err = compute_pv(&inst, &curves.clone().insert_surface(smile), as_of).expect_err(
        "isolated zero ATM quote with positive wing vol is arbitrage and must not pay full coupon",
    );
    assert!(
        smile_err.to_string().contains("monotonicity")
            || smile_err.to_string().contains("convexity"),
        "unexpected error: {smile_err}"
    );
    inst.static_replication_bandwidth = Some(1e-6);
    inst.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(1e-4);
    let positive_vol_price = compute_pv(&inst, &curves, as_of)
        .expect("small vol")
        .amount();
    assert!(
        positive_vol_price > 20_222.222_222_222_223 && positive_vol_price < 30_333.333_333_333_332
    );
}

#[test]
fn equal_model_time_range_observations_use_their_own_dated_forward() {
    let as_of = date(2025, 1, 1);
    let first = date(2025, 1, 30);
    let second = date(2025, 1, 31);
    let mut inst = deterministic_range(as_of);
    inst.terms.day_count = finstack_quant_core::dates::DayCount::ThirtyE360;
    inst.terms.observation_dates = vec![first, second];
    inst.terms.payment_date = Some(second);
    inst.instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.0);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 1.0), (1.0, 0.951_229_424_500_714)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    // Thin corridor centered on the first day's 5% continuous forward.
    inst.terms.lower_bound = 100.3979503985362;
    inst.terms.upper_bound = 100.3981503985362;
    let curves = market(as_of).insert(curve).expect("insert market curve");
    let expected = 4011.2592318280454;
    let mc = RangeAccrualMcPricer::new()
        .price_internal(&inst, &curves, as_of)
        .expect("MC")
        .amount();
    let analytical = compute_pv(&inst, &curves, as_of)
        .expect("analytical")
        .amount();
    assert!((mc - expected).abs() < 1e-8, "{mc} vs {expected}");
    assert!(
        (analytical - expected).abs() < 1e-8,
        "{analytical} vs {expected}"
    );
}

#[test]
fn positive_vol_quanto_range_matches_lognormal_probability() {
    let as_of = date(2025, 1, 1);
    let mut inst = deterministic_range(as_of);
    inst.static_replication_bandwidth = Some(1e-4);
    inst.terms.lower_bound = 100.0;
    inst.terms.upper_bound = 120.0;
    inst.terms.div_yield_id = Some("SPX-DIV".into());
    inst.instrument_pricing_overrides.model_config.mc_paths = Some(40_000);
    let sigma = 0.20;
    let sigma_fx = 0.15;
    let q = 0.01;
    let payment_curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 1.0), (182.0 / 365.0, 0.99), (1.0, 0.90)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("USD curve");
    let asset_curve = DiscountCurve::builder("EUR-OIS")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 1.0), (182.0 / 365.0, 0.98), (1.0, 0.92)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("EUR curve");
    let fx_surface = VolSurface::builder("EURUSD-VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.1, 2.0])
        .secondary_values(&[0.5, 2.0])
        .row(&[sigma_fx; 2])
        .row(&[sigma_fx; 2])
        .build()
        .expect("FX vol");
    let curves = market(as_of)
        .insert(payment_curve)
        .expect("insert market curve")
        .insert(asset_curve)
        .expect("insert market curve")
        .insert_surface(fx_surface)
        .insert_price("SPX-DIV", MarketScalar::unitless(q).expect("valid scalar"))
        .insert_price("EURUSD", MarketScalar::unitless(1.1).expect("valid scalar"));
    let pricer = RangeAccrualMcPricer {
        config: PathDependentPricerConfig {
            steps_per_year: 4.0,
            min_steps: 1,
            use_parallel: false,
            antithetic: false,
            ..PathDependentPricerConfig {
                chunk_size: 1000,
                ..PathDependentPricerConfig::new(100_000, 42, !cfg!(target_arch = "wasm32"), false)
            }
        },
    };
    // Offline lognormal interval probability and b=1e-4 outer collar values
    // with quanto drift, 182/360 years, 0.90 payment DF and binomial sampling
    // SE for 40,000 paths.
    for (correlation, expected_outer, expected_mc, sampling_stderr) in [
        (
            -0.6,
            19_170.837_786_923_286,
            19_161.316_572_337_273,
            112.32584867874566,
        ),
        (
            0.6,
            17_918.705_445_483_574,
            17_909.622_822_922_63,
            111.14554070942619,
        ),
    ] {
        inst.terms.quanto = Some(
            finstack_quant_valuations_core::instruments::QuantoSpec::new(
                correlation,
                "EURUSD-VOL",
                Currency::EUR,
                "EUR-OIS",
                "EURUSD",
            )
            .expect("quanto"),
        );
        // A flat asset grid and its equivalent scalar quote must give the
        // same asset Greeks. Moving FX vol alongside the grid breaks this.
        let ids = [MetricId::Vega, MetricId::Vanna, MetricId::Volga];
        let grid = inst
            .price_with_metrics(&curves, as_of, &ids, PricingOptions::default())
            .expect("grid Greeks");
        let mut flat = inst.clone();
        flat.instrument_pricing_overrides
            .market_quotes
            .implied_volatility = Some(sigma);
        let scalar = flat
            .price_with_metrics(&curves, as_of, &ids, PricingOptions::default())
            .expect("scalar Greeks");
        for id in ids {
            let surface_risk = grid.metric(id.clone()).expect("grid risk");
            let quote_risk = scalar.metric(id.clone()).expect("scalar risk");
            assert!(
                (surface_risk - quote_risk).abs() < 1e-5,
                "{id:?}: {surface_risk} vs {quote_risk}"
            );
        }
        // Q^USD forward for an EUR asset: S/DF_EUR * exp[-(q+rho*sigma*sigmaFX)*T].
        let analytical = compute_pv(&inst, &curves, as_of)
            .expect("quanto analytical")
            .amount();
        assert!(
            (analytical - expected_outer).abs() < 1e-4,
            "rho={correlation}: analytic={analytical}, expected={expected_outer}"
        );
        let mc = pricer
            .price_internal(&inst, &curves, as_of)
            .expect("quanto MC")
            .amount();
        assert!(
            (mc - expected_mc).abs() < 5.0 * sampling_stderr,
            "rho={correlation}: MC={mc}, expected={expected_mc}, binomial stderr={sampling_stderr}"
        );
    }
}

#[test]
fn deterministic_range_includes_nonflat_dated_forward_at_either_bound() {
    let as_of = date(2025, 1, 1);
    let mut inst = deterministic_range(as_of);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 1.0), (182.0 / 365.0, 0.8), (1.0, 0.75)])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("curve");
    let zero_surface = VolSurface::builder("SPX-VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.1, 2.0])
        .secondary_values(&[90.0, 150.0])
        .row(&[0.0; 2])
        .row(&[0.0; 2])
        .build()
        .expect("zero vol");
    let curves = market(as_of)
        .insert(curve)
        .expect("insert market curve")
        .insert_surface(zero_surface);
    // S/DF at the observation is exactly 100 / .8 = 125; payment DF is .75.
    let expected = 37916.666666666664;
    for (lower, upper) in [(125.0, 135.0), (115.0, 125.0)] {
        inst.terms.lower_bound = lower;
        inst.terms.upper_bound = upper;
        let actual = compute_pv(&inst, &curves, as_of)
            .expect("dated boundary")
            .amount();
        assert!(
            (actual - expected).abs() < 1e-8,
            "[{lower}, {upper}]: {actual} vs {expected}"
        );
    }
}

#[test]
fn static_replication_is_scale_invariant_across_spx_and_jpy_usd() {
    let as_of = date(2025, 1, 1);
    let sigma = 0.20_f64;
    let df = 0.9704455335485082;
    let obs = date(2026, 1, 1);

    for spot in [5_000.0_f64, 0.0065_f64] {
        let curve = DiscountCurve::builder("USD-OIS")
            .base_date(as_of)
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .knots([(0.0, 1.0), (1.0, df)])
            .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .build()
            .expect("curve");
        let surface = VolSurface::builder("SPX-VOL")
            .secondary_axis(VolSurfaceAxis::Strike)
            .quote_type(VolQuoteType::BlackLognormal)
            .interpolation_mode(VolInterpolationMode::Vol)
            .expiries(&[0.25, 1.0, 2.0])
            .secondary_values(&[spot * 0.5, spot, spot * 1.5])
            .row(&[sigma; 3])
            .row(&[sigma; 3])
            .row(&[sigma; 3])
            .build()
            .expect("surface");
        let curves = MarketContext::new()
            .insert(curve)
            .expect("curve")
            .insert_surface(surface)
            .insert_price("SPX-SPOT", MarketScalar::unitless(spot).expect("spot"))
            .insert_price("SPX-DIV", MarketScalar::unitless(0.0).expect("div"));

        let mut inst = RangeAccrual::example().expect("example");
        inst.static_replication_bandwidth = Some(1e-4);
        inst.terms.start_date = as_of;
        inst.terms.observation_dates = vec![obs];
        inst.terms.payment_date = Some(obs);
        inst.terms.lower_bound = spot * 0.90;
        inst.terms.upper_bound = spot * 1.10;
        inst.terms.bounds_type = crate::exotics::range_accrual::BoundsType::Absolute;
        inst.terms.initial_level = None;
        inst.terms.day_count = finstack_quant_core::dates::DayCount::Act365F;

        // One-year lognormal probability over 90%-110%, USD 8,000 coupon.
        let expected = 2974.3018427506986;
        let actual = compute_pv(&inst, &curves, as_of).expect("pv").amount();
        assert!(
            (actual - expected).abs() < 1e-3 * expected.max(1.0),
            "spot={spot}: actual={actual}, expected={expected}"
        );
    }
}

#[test]
fn validates_nonpositive_bounds_positive_asset_support_phantom_history_and_thirty_e360_observation()
{
    let as_of = date(2025, 1, 1);
    let obs = date(2026, 1, 1);

    // ASSET-RANGE-ACCRUAL Cl. 4: non-positive lower bounds are admitted on positive-asset
    // contracts and priced via exact positive-asset support [max(L, 0), U].
    let mut neg_lower = deterministic_range(as_of);
    neg_lower.terms.observation_dates = vec![obs];
    neg_lower.terms.payment_date = Some(obs);
    neg_lower.terms.day_count = finstack_quant_core::dates::DayCount::Act365F;
    neg_lower.terms.lower_bound = -10.0;
    neg_lower.terms.upper_bound = 105.0;
    neg_lower.static_replication_bandwidth = Some(0.005);
    assert!(neg_lower.validate().is_ok());

    let mut zero_lower = neg_lower.clone();
    zero_lower.terms.lower_bound = 0.0;
    assert!(zero_lower.validate().is_ok());

    // Offline 60-digit Decimal reference: S=100, DF(1y)=0.97 (Act365F), q=0, sigma=20%, T=1.0,
    // F = 100 / 0.97, U=105, b=0.005 -> K3=105.525,
    // P_collar = 1 - (C(105) - C(105.525)) / 0.525,
    // PV = 1_000_000 * 0.10 * 1.0 * P_collar * 0.97 = 56_344.7335159632081... USD.
    const EXPECTED_NONPOS_LOWER_PV: f64 = 56_344.733_515_963_21;
    let pv_neg = compute_pv(&neg_lower, &market(as_of), as_of)
        .expect("non-positive lower bound PV")
        .amount();
    let pv_zero = compute_pv(&zero_lower, &market(as_of), as_of)
        .expect("zero lower bound PV")
        .amount();
    assert!(
        (pv_neg - EXPECTED_NONPOS_LOWER_PV).abs() < 1e-6,
        "L=-10 PV={pv_neg} vs offline 60-digit reference {EXPECTED_NONPOS_LOWER_PV}"
    );
    assert!(
        (pv_zero - pv_neg).abs() < 1e-12,
        "L=0 PV={pv_zero} must equal L=-10 PV={pv_neg} under positive-asset support"
    );

    // Non-positive upper bound: [L, U] ∩ (0, inf) = ∅ => exact PV = 0.0.
    let mut nonpos_upper = neg_lower;
    nonpos_upper.terms.lower_bound = -10.0;
    nonpos_upper.terms.upper_bound = 0.0;
    let pv_empty = compute_pv(&nonpos_upper, &market(as_of), as_of)
        .expect("non-positive upper bound PV")
        .amount();
    assert_eq!(pv_empty, 0.0);

    let mut phantom_hist = RangeAccrual::example().expect("example");
    phantom_hist.terms.start_date = date(2025, 1, 1);
    phantom_hist.terms.observation_dates = vec![date(2025, 6, 30)];
    phantom_hist.terms.payment_date = Some(date(2025, 6, 30));
    phantom_hist.terms.past_observations_in_range = Some(1);
    phantom_hist.terms.total_past_observations = Some(1);
    assert!(compute_pv(&phantom_hist, &market(as_of), as_of).is_err());
    let mc = RangeAccrualMcPricer::new();
    let error = mc
        .price_internal(&phantom_hist, &market(as_of), as_of)
        .unwrap_err();
    assert!(error.to_string().contains("historical"), "{error}");

    // Invalid settled contract (inverted bounds L >= U) must still error before returning 0.0.
    let mut bad_settled = RangeAccrual::example().expect("example");
    bad_settled.terms.lower_bound = 0.10;
    bad_settled.terms.upper_bound = 0.05;
    assert!(compute_pv(&bad_settled, &MarketContext::new(), date(2030, 1, 1)).is_err());

    // ThirtyE360 Jan 30 -> Jan 31 has t_obs == 0.0 despite date > as_of: must not be dropped.
    let jan30 = date(2025, 1, 30);
    let jan31 = date(2025, 1, 31);
    let mut thirty = deterministic_range(jan30);
    thirty.terms.day_count = finstack_quant_core::dates::DayCount::ThirtyE360;
    thirty.terms.observation_dates = vec![jan31, date(2025, 6, 30)];
    thirty.terms.payment_date = Some(date(2025, 6, 30));
    thirty.terms.lower_bound = 99.0;
    thirty.terms.upper_bound = 101.0;
    thirty
        .instrument_pricing_overrides
        .market_quotes
        .implied_volatility = Some(0.0);

    let curves = market(jan30);
    let error = mc.price_internal(&thirty, &curves, jan30).unwrap_err();
    assert!(error.to_string().contains("positive model time"), "{error}");
    let pv = compute_pv(&thirty, &curves, jan30).expect("thirty e360 future obs");
    // Jan 31 in range and June 30 outside. One half of a 150-day
    // 30E/360 coupon, discounted on the Act/365F curve.
    let expected_jan30_obs_plus_jun30 = 20574.148745331036;
    assert!(
        (pv.amount() - expected_jan30_obs_plus_jun30).abs() < 1e-6,
        "pv={}, expected={expected_jan30_obs_plus_jun30}",
        pv.amount()
    );
}

/// Seasoned note on a band of 87.5%-112.5% of an inception level of 100, with
/// one of two past observations in range and two observations left, at exactly
/// one and two years.
fn seasoned_relative_range() -> RangeAccrual {
    let mut inst = RangeAccrual::example().expect("example");
    inst.terms.start_date = date(2024, 1, 1);
    inst.terms.observation_dates = vec![
        date(2024, 7, 1),
        date(2024, 10, 1),
        date(2026, 1, 1),
        date(2027, 1, 1),
    ];
    inst.terms.initial_level = Some(100.0);
    inst.terms.lower_bound = 0.875;
    inst.terms.upper_bound = 1.125;
    inst.terms.past_observations_in_range = Some(1);
    inst.terms.total_past_observations = Some(2);
    inst
}

fn seasoned_market(as_of: Date, spot: f64) -> MarketContext {
    market(as_of).insert_price("SPX-SPOT", MarketScalar::unitless(spot).expect("spot"))
}

#[test]
fn relative_band_stays_at_the_inception_level_when_spot_moves() {
    let as_of = date(2025, 1, 1);
    let mut inst = seasoned_relative_range();
    inst.static_replication_bandwidth = Some(1e-4);
    inst.instrument_pricing_overrides = inst
        .instrument_pricing_overrides
        .clone()
        .with_mc_paths(40_000);
    // Offline outer collar (b = 1e-4) and exact lognormal probabilities of
    // [87.5, 112.5] at one and two years: 20% volatility, 2% dividend yield,
    // discount factors .97 and .94. USD 100,000 at 8% over 1,096/365 years,
    // history one of two, paid at two years.
    // One path has a standard deviation of at most 4,153, so the 40,000-path
    // tolerance is four standard errors. A band rescaled to spot would give
    // 10,235.27 in both cases.
    for (spot, expected_outer, expected_mc) in [
        (85.0, 9_248.951_457_625_34, 9_247.581_006_902_25),
        (130.0, 8_240.991_917_431_964, 8_239.933_105_864_386),
    ] {
        let curves = seasoned_market(as_of, spot);
        let analytic = compute_pv(&inst, &curves, as_of)
            .expect("static replication")
            .amount();
        assert!(
            (analytic - expected_outer).abs() < 1e-5,
            "spot {spot}: static {analytic} vs {expected_outer}"
        );
        let simulated = RangeAccrualMcPricer::new()
            .price_internal(&inst, &curves, as_of)
            .expect("Monte Carlo")
            .amount();
        assert!(
            (simulated - expected_mc).abs() < 84.0,
            "spot {spot}: Monte Carlo {simulated} vs {expected_mc}"
        );
    }
}

#[test]
fn relative_band_has_the_value_and_greeks_of_the_same_absolute_band() {
    let as_of = date(2025, 1, 1);
    let curves = seasoned_market(as_of, 85.0);
    let relative = seasoned_relative_range();
    let mut absolute = relative.clone();
    absolute.terms.bounds_type = crate::exotics::range_accrual::BoundsType::Absolute;
    absolute.terms.initial_level = None;
    absolute.terms.lower_bound = 87.5;
    absolute.terms.upper_bound = 112.5;

    let [relative, absolute] = [relative, absolute].map(|inst| {
        inst.price_with_metrics(&curves, as_of, &RANGE_GREEKS, PricingOptions::default())
            .expect("range greeks")
    });
    assert_eq!(relative.value, absolute.value);
    for id in RANGE_GREEKS {
        let greek = relative.metric(id.clone()).expect("relative greek");
        assert_ne!(greek, 0.0, "{id:?}");
        assert_eq!(Some(greek), absolute.metric(id.clone()), "{id:?}");
    }
}

#[test]
fn theta_tests_a_crossed_observation_against_the_inception_band() {
    let inst = seasoned_relative_range();
    let as_of = date(2025, 12, 31);
    // Spot is held over the roll: 85 is below 87.5, 100 is inside the band.
    for (spot, in_range) in [(85.0, 1), (100.0, 2)] {
        let rolled = inst
            .terms
            .rolled_for_theta(
                &seasoned_market(as_of, spot),
                as_of,
                date(2026, 1, 2),
                "RangeAccrual",
                &inst.id,
            )
            .expect("roll")
            .expect("one observation crossed");
        assert_eq!(rolled.total_past_observations, Some(3));
        assert_eq!(
            rolled.past_observations_in_range,
            Some(in_range),
            "spot {spot}"
        );
    }
}

#[test]
fn static_replication_rejects_non_representable_call_spread_width() {
    let as_of = date(2025, 1, 1);
    let mut inst = deterministic_range(as_of);
    inst.static_replication_bandwidth = Some(1e-17);
    let err = compute_pv(&inst, &market(as_of), as_of)
        .expect_err("non-representable outer call-spread width must error");
    assert!(
        err.to_string().contains("not representable"),
        "unexpected error: {err}"
    );
}

#[test]
fn outer_call_spread_matches_accepted_record_calculations_and_rejects_convexity_arbitrage() {
    use finstack_quant_core::dates::DayCount;

    // Accepted record `asset-range-accrual.md` independent calculations:
    // F = 100, T = 0.5, vol = 0.20, band = [95, 105]
    // Outer collar weights:
    //   b = 0.01  -> 0.30226723114124
    //   b = 0.005 -> 0.28921165634651
    // Convexity arbitrage check: changing only lower-limit vol (K=95) to 0.21 at b=0.01
    // yields slopes (0.35717832, 0.49927858, 0.32604728), violating convexity despite s0 - s2 in [0, 1].
    let as_of = date(2025, 1, 1);
    let obs = date(2025, 7, 2); // 182 days -> use 182.5/365 or exact 0.5 via Act360 (180 days)!
    let obs_180 = date(2025, 6, 30); // 180 / 360 = 0.5 exact!
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .day_count(DayCount::Act360)
        .knots([(0.0, 1.0), (1.0, 1.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .expect("flat zero curve");
    let flat_surface = VolSurface::builder("SPX-VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.25, 0.5, 1.0])
        .secondary_values(&[90.0, 94.05, 95.0, 105.0, 106.05, 110.0])
        .row(&[0.20, 0.20, 0.20, 0.20, 0.20, 0.20])
        .row(&[0.20, 0.20, 0.20, 0.20, 0.20, 0.20])
        .row(&[0.20, 0.20, 0.20, 0.20, 0.20, 0.20])
        .build()
        .expect("flat surface");
    let mkt = MarketContext::new()
        .insert(curve.clone())
        .expect("curve")
        .insert_surface(flat_surface)
        .insert_price(
            "SPX-SPOT",
            MarketScalar::unitless(100.0).expect("valid scalar"),
        )
        .insert_price(
            "SPX-DIV",
            MarketScalar::unitless(0.0).expect("valid scalar"),
        );

    let mut inst = RangeAccrual::example().expect("example");
    inst.terms.start_date = date(2024, 7, 5); // 360 days before 2025-06-30 -> Act360 accrual = 1.0
    inst.terms.day_count = DayCount::Act360;
    inst.terms.observation_dates = vec![obs_180];
    inst.terms.payment_date = Some(obs_180);
    inst.terms.bounds_type = crate::exotics::range_accrual::BoundsType::Absolute;
    inst.terms.initial_level = None;
    inst.terms.lower_bound = 95.0;
    inst.terms.upper_bound = 105.0;
    inst.terms.notional = Money::from((1_i64, Currency::USD));
    inst.terms.coupon_rate = 1.0;

    // Missing explicit bandwidth must error.
    inst.static_replication_bandwidth = None;
    let err = compute_pv(&inst, &mkt, as_of).expect_err("missing bandwidth must fail");
    assert!(
        err.to_string().contains("static_replication_bandwidth"),
        "{err}"
    );

    // Exact match to independent calculations at b = 0.01 and b = 0.005.
    let _ = obs;
    for (b, expected) in [(0.01, 0.302_267_231_141_24), (0.005, 0.289_211_656_346_51)] {
        inst.static_replication_bandwidth = Some(b);
        let pv = compute_pv(&inst, &mkt, as_of).expect("outer collar pv");
        assert!(
            (pv.amount() - expected).abs() < 1e-11,
            "b={b}: got {}, expected {expected}",
            pv.amount()
        );
    }

    // Convexity violation: raise only lower-limit vol (K = 95) to 0.21 at b = 0.01.
    let arb_surface = VolSurface::builder("SPX-VOL")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.25, 0.5, 1.0])
        .secondary_values(&[90.0, 94.05, 95.0, 105.0, 106.05, 110.0])
        .row(&[0.20, 0.20, 0.21, 0.20, 0.20, 0.20])
        .row(&[0.20, 0.20, 0.21, 0.20, 0.20, 0.20])
        .row(&[0.20, 0.20, 0.21, 0.20, 0.20, 0.20])
        .build()
        .expect("arb surface");
    let arb_mkt = MarketContext::new()
        .insert(curve)
        .expect("curve")
        .insert_surface(arb_surface)
        .insert_price(
            "SPX-SPOT",
            MarketScalar::unitless(100.0).expect("valid scalar"),
        )
        .insert_price(
            "SPX-DIV",
            MarketScalar::unitless(0.0).expect("valid scalar"),
        );
    inst.static_replication_bandwidth = Some(0.01);
    let arb_err = compute_pv(&inst, &arb_mkt, as_of)
        .expect_err("convexity-violating smile must be rejected, not clamped");
    assert!(
        arb_err.to_string().contains("convexity"),
        "unexpected error: {arb_err}"
    );
}

#[test]
fn range_accrual_position_authority_and_floating_accrual_schedule() {
    use finstack_quant_cashflows::CashflowScheduleSource;
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_valuations_core::instruments::Position;

    let as_of = date(2025, 1, 1);
    let mut inst = RangeAccrual::example().expect("example");
    inst.terms.start_date = date(2024, 1, 1);
    inst.terms.observation_dates = vec![date(2024, 7, 1), date(2024, 12, 31)];
    inst.terms.payment_date = Some(date(2025, 1, 15));
    inst.terms.day_count = DayCount::Act365F;
    inst.terms.coupon_rate = 0.08;
    inst.terms.notional = Money::from((100_000_i64, Currency::USD));
    inst.terms.past_observations_in_range = Some(1);
    inst.terms.total_past_observations = Some(2);
    inst.payment_status = Some(PaymentDisposition::Pending);

    // Missing observation_authority with historical tallies is rejected.
    let mut missing_auth = inst.clone();
    missing_auth.observation_authority = None;
    assert!(missing_auth.validate().is_err());

    let curves = market(as_of);
    let long_pv = compute_pv(&inst, &curves, as_of).expect("long pv").amount();
    let mut short_inst = inst;
    short_inst.position = Position::Short;
    let short_pv = compute_pv(&short_inst, &curves, as_of)
        .expect("short pv")
        .amount();
    assert!((long_pv + short_pv).abs() < 1e-12);
    assert!(short_pv < 0.0);

    // Floating row attaches CashFlowAccrual context and respects holder position sign.
    let sched = short_inst
        .raw_cashflow_schedule(&curves, as_of)
        .expect("short floating schedule");
    let flows = sched.get_flows();
    assert_eq!(flows.len(), 1);
    assert_eq!(flows[0].get_kind(), CFKind::Floating);
    assert!((flows[0].get_amount().amount() + 4_000.0).abs() < 1e-9);
    let accrual = flows[0]
        .get_accrual()
        .as_ref()
        .expect("CashFlowAccrual must be attached on CFKind::Floating");
    assert_eq!(accrual.get_start(), date(2024, 1, 1));
    assert_eq!(accrual.get_end(), date(2024, 12, 31));
    assert_eq!(accrual.get_day_count(), DayCount::Act365F);
}
