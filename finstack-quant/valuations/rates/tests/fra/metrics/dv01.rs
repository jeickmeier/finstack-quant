//! Direct curve sensitivity tests for FRAs without a short-rate quote strip.
//! The SWPM fixtures exercise the market quote convention.

use crate::fra::common::*;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DayCount;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::ForwardCurve;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_test_support::assertions::assert_finite;
use time::macros::date;

#[test]
fn test_dv01_scales_with_notional() {
    let market = standard_market();

    let fra_1m = TestFraBuilder::new()
        .notional(1_000_000.0, Currency::USD)
        .build();
    let fra_10m = TestFraBuilder::new()
        .notional(10_000_000.0, Currency::USD)
        .build();

    let result_1m = fra_1m
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let dv01_1m = *result_1m.get_measures().get("dv01").unwrap();

    let result_10m = fra_10m
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let dv01_10m = *result_10m.get_measures().get("dv01").unwrap();

    // At-par 91-day ACT/360 deposit settled on day 91, signed USD/bp.
    approx_eq(dv01_1m, -24.960_305_229_336_43, 1e-6, "USD 1m DV01");
    approx_eq(dv01_10m, -249.603_052_293_364_3, 1e-5, "USD 10m DV01");
}

#[test]
fn test_dv01_scales_with_tenor() {
    let market = standard_market();

    // 1M FRA
    let start_1m = date!(2024 - 04 - 01);
    let end_1m = date!(2024 - 05 - 01);
    let fra_1m = TestFraBuilder::new()
        .dates(start_1m, start_1m, end_1m)
        .build();

    // 6M FRA
    let start_6m = date!(2024 - 04 - 01);
    let end_6m = date!(2024 - 10 - 01);
    let fra_6m = TestFraBuilder::new()
        .dates(start_6m, start_6m, end_6m)
        .build();

    let dv01_1m = fra_1m
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("dv01")
        .unwrap()
        .abs();

    let dv01_6m = fra_6m
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("dv01")
        .unwrap()
        .abs();

    assert!(
        dv01_6m > dv01_1m,
        "Longer tenor should have higher DV01: 6M={}, 1M={}",
        dv01_6m,
        dv01_1m
    );
}

#[test]
fn test_fra_pv01_matches_forward_pv01() {
    let market = standard_market();
    let fra = create_standard_fra();

    let result = fra
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::Pv01, MetricId::ForwardPv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let pv01 = *result.get_measures().get("pv01").unwrap();
    let forward_pv01 = *result.get_measures().get("forward_pv01").unwrap();

    assert_negative(pv01, "Receive-fixed FRA forward PV01 should be negative");
    approx_eq(
        pv01,
        forward_pv01,
        1e-10,
        "FRA pv01 should alias forward_pv01",
    );
}

#[test]
fn test_fra_dv01_is_not_pv01_for_off_market_fra() {
    let market = standard_market();
    let fra = TestFraBuilder::new().fixed_rate(0.045).build();

    let result = fra
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::Dv01, MetricId::Pv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let dv01 = *result.get_measures().get("dv01").unwrap();
    let pv01 = *result.get_measures().get("pv01").unwrap();

    assert!(
        (dv01 - pv01).abs() > 1e-6,
        "FRA dv01 should include total rate-curve risk, including discount risk"
    );
}

#[test]
fn test_dv01_short_period() {
    let market = standard_market();

    let start = date!(2024 - 02 - 01);
    let end = date!(2024 - 03 - 01);
    let fra = TestFraBuilder::new().dates(start, start, end).build();

    let result = fra
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let dv01 = *result.get_measures().get("dv01").unwrap();

    assert_finite(dv01, "Short period DV01 should be finite");
    // For short-period FRA (1 month), DV01 is smaller than for longer-period FRA
    // But still significant: for 1M notional, typically $2-$10
    assert!(
        dv01.abs() < 10.0,
        "Short FRA DV01 should be smaller than long-period: got {}",
        dv01.abs()
    );
}

#[test]
fn test_dv01_long_period() {
    let market = standard_market();

    let start = date!(2024 - 07 - 01);
    let end = date!(2025 - 01 - 01); // 6M
    let fra = TestFraBuilder::new().dates(start, start, end).build();

    let result = fra
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let dv01 = *result.get_measures().get("dv01").unwrap();

    assert_finite(dv01, "Long period DV01 should be finite");
}

#[test]
fn test_dv01_zero_tau_is_rejected() {
    let market = standard_market();
    let same_date = date!(2024 - 04 - 01);
    let fra = TestFraBuilder::new()
        .dates(same_date, same_date, same_date)
        .build();

    assert!(
        fra.price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .is_err(),
        "zero-length FRA must fail before DV01"
    );
}

#[test]
fn test_dv01_different_day_counts() {
    let market = standard_market();

    let fra_360 = TestFraBuilder::new().day_count(DayCount::Act360).build();
    let fra_365 = TestFraBuilder::new().day_count(DayCount::Act365F).build();

    let dv01_360 = fra_360
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("dv01")
        .unwrap()
        .abs();

    let dv01_365 = fra_365
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap()
        .get_measures()
        .get("dv01")
        .unwrap()
        .abs();

    // ACT/360 should have slightly higher DV01 than ACT/365 (larger tau)
    assert!(
        dv01_360 > dv01_365,
        "ACT/360 should have higher DV01 than ACT/365"
    );
}

#[test]
fn test_pv01_standalone() {
    let market = standard_market();
    let fra = create_standard_fra();

    let result = fra
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::Pv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let pv01 = *result.get_measures().get("pv01").unwrap();

    assert_finite(pv01, "Standalone projection PV01 should be finite");
}

#[test]
fn test_fra_quote_replay_is_explicit_opt_in_with_unified_plus_one_bp_sign() {
    use finstack_quant_core::market_data::term_structures::{ShortRatePeriod, ShortRateQuotes};
    use finstack_quant_valuations_core::instruments::PricingOptions;

    let (fixing, start, end) = standard_fra_dates();
    let disc = build_flat_discount_curve(0.05, BASE_DATE, "USD_OIS");
    let fwd = ForwardCurve::from_dates(
        "USD_LIBOR_3M",
        BASE_DATE,
        FIVE_PERCENT,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
        None,
    )
    .unwrap()
    .to_builder_with_id("USD_LIBOR_3M")
    .short_rate_quotes(ShortRateQuotes {
        currency: Currency::USD,
        discount_curve_id: "USD_OIS".into(),
        basis: None,
        periods: vec![
            ShortRatePeriod {
                start: BASE_DATE,
                end: start,
                rate: 0.0495,
            },
            ShortRatePeriod {
                start,
                end,
                rate: 0.05,
            },
        ],
    })
    .build()
    .unwrap();
    let market = MarketContext::new()
        .insert(disc)
        .unwrap()
        .insert(fwd)
        .unwrap();

    // Default (`use_quote_replay: false`): direct curve bump even when short_rate_quotes exists.
    let direct_fra = TestFraBuilder::new().dates(fixing, start, end).build();
    assert!(!direct_fra.use_quote_replay);
    let direct_res = direct_fra
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::Dv01, MetricId::Pv01],
            PricingOptions::default(),
        )
        .unwrap();
    let direct_dv01 = direct_res.get_measures()["dv01"];
    let direct_pv01 = direct_res.get_measures()["pv01"];

    // Compare against an identical market WITHOUT short_rate_quotes to prove no auto-switch.
    let no_quotes_market = standard_market();
    let no_quotes_dv01 = direct_fra
        .price_with_metrics(
            &no_quotes_market,
            BASE_DATE,
            &[MetricId::Dv01],
            PricingOptions::default(),
        )
        .unwrap()
        .get_measures()["dv01"];
    assert!(
        (direct_dv01 - no_quotes_dv01).abs() < 1e-12,
        "use_quote_replay=false must match direct bump: {direct_dv01} vs {no_quotes_dv01}"
    );

    // Opt-in (`use_quote_replay: true`): enters quote-replay path (requiring a
    // recalibration provider on PricingOptions) rather than direct curve bumps.
    let mut quoted_fra = direct_fra;
    quoted_fra.use_quote_replay = true;
    let err = quoted_fra
        .price_with_metrics(
            &market,
            BASE_DATE,
            &[MetricId::Dv01],
            PricingOptions::default(),
        )
        .expect_err("use_quote_replay=true must enter quote-replay path");
    assert!(
        err.to_string().contains("quote recalibration required"),
        "unexpected error: {err}"
    );
    // TestFraBuilder defaults to Receive-fixed (loses on a +1 bp rate increase).
    assert!(
        direct_dv01 < 0.0,
        "direct dv01 must be < 0 for receive-fixed FRA: {direct_dv01}"
    );
    assert!(
        direct_pv01 < 0.0,
        "direct pv01 must be < 0 for receive-fixed FRA: {direct_pv01}"
    );
}

#[test]
fn test_fra_allows_reset_lag_over_31_and_explicit_index_id() {
    use finstack_quant_core::market_data::scalars::{
        ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
    };
    use finstack_quant_core::types::IndexId;

    let (_, start, end) = standard_fra_dates();
    let fixing = date!(2024 - 03 - 28);
    let mut fra = TestFraBuilder::new().dates(fixing, start, end).build();
    fra.reset_lag_days = 45;
    fra.index_id = Some(IndexId::new("USD-SOFR-3M"));
    fra.validate()
        .expect("reset_lag_days > 31 and explicit index_id must be valid");
    assert_ne!(
        fra.index_id.as_ref().unwrap().as_str(),
        fra.forward_curve_id.as_str()
    );

    // As of fixing date (4 ACT/360 days before upfront settlement) with a
    // published fixing keyed under index_id (not forward_curve_id), pricing
    // uses the observed fixing rather than projecting the curve.
    let series = ScalarTimeSeries::new(
        finstack_quant_core::market_data::fixings::fixing_series_id("USD-SOFR-3M"),
        vec![(fixing, 0.06)],
        None,
        SeriesInterpolation::Step,
        SeriesExtrapolation::Error,
    )
    .unwrap();
    let market = standard_market()
        .insert_series(series)
        .with_published_fixings(fixing, vec!["USD-SOFR-3M".to_string()])
        .unwrap();
    let pv_fixed = fra
        .npv_raw(&market, fixing)
        .expect("should resolve fixing under index_id");
    // Receive-fixed FRA: 1M * (0.05 - 0.06) * (91/360) / (1 + 0.06 * 91/360) * exp(-0.05 * 4/360)
    let expected = -2_488.629_630_740_820_6_f64;
    assert!(
        (pv_fixed - expected).abs() < 1e-4,
        "pv_fixed={pv_fixed} vs {expected}"
    );
}

#[test]
fn test_fra_quote_replay_single_curve_pv01_uses_forward_rate_without_basis_quote() {
    use finstack_quant_core::market_data::term_structures::{ShortRatePeriod, ShortRateQuotes};
    use finstack_quant_valuations_core::instruments::PricingOptions;

    let (fixing, start, end) = standard_fra_dates();
    let disc = build_flat_discount_curve(0.05, BASE_DATE, "USD_OIS");
    let fwd = ForwardCurve::from_dates(
        "USD_LIBOR_3M",
        BASE_DATE,
        FIVE_PERCENT,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::LogLinear,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
        None,
    )
    .unwrap()
    .to_builder_with_id("USD_LIBOR_3M")
    .short_rate_quotes(ShortRateQuotes {
        discount_curve_id: "USD_OIS".into(),
        currency: Currency::USD,
        periods: vec![ShortRatePeriod {
            start,
            end,
            rate: 0.05,
        }],
        basis: None,
    })
    .build()
    .unwrap();
    let market_with_quotes = MarketContext::new()
        .insert(disc)
        .unwrap()
        .insert(fwd)
        .unwrap();

    let mut fra = TestFraBuilder::new().dates(fixing, start, end).build();
    fra.use_quote_replay = true;

    // Single-curve FRA (`basis: None`): `pv01` uses direct `ShockBasis::ForwardRate`
    // and equals `forward_pv01` without failing (02-fra.md §§144-147).
    let res = fra
        .price_with_metrics(
            &market_with_quotes,
            BASE_DATE,
            &[MetricId::Pv01, MetricId::ForwardPv01],
            PricingOptions::default(),
        )
        .expect("single-curve use_quote_replay=true PV01 should use direct ForwardRate");
    let pv01 = res.get_measures()["pv01"];
    let fwd_pv01 = res.get_measures()["forward_pv01"];
    // Offline 60-digit Decimal central-FD reference for $1M ReceiveFixed 3M×6M FRA
    // at K=5%, ACT/360, flat 5% discount, bumped forward curve +/- 1 bp: -24.960305231994563 USD/bp.
    const EXPECTED_SINGLE_CURVE_PV01: f64 = -24.960_305_231_994_563;
    approx_eq(
        pv01,
        EXPECTED_SINGLE_CURVE_PV01,
        1e-6,
        "single-curve FRA PV01 vs offline reference",
    );
    assert!(
        (pv01 - fwd_pv01).abs() < 1e-12,
        "pv01={pv01} should match forward_pv01={fwd_pv01}"
    );

    // Missing `short_rate_quotes` altogether must still fail closed.
    let err = fra
        .price_with_metrics(
            &standard_market(),
            BASE_DATE,
            &[MetricId::Pv01],
            PricingOptions::default(),
        )
        .expect_err("use_quote_replay=true without short_rate_quotes must fail closed");
    assert!(
        err.to_string().contains("carries no short_rate_quotes"),
        "unexpected error: {err}"
    );
}
