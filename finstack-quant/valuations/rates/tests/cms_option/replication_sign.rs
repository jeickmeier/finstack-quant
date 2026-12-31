//! Offline-verified tests for the finite-support piecewise-linear call-price
//! chord CMS replication law (VALUATIONS-RATES-12, Evidence #23).
//!
//! All expected values are fixed, independently justified references prepared
//! outside test execution per ADR 0039.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, Tenor, TenorUnit};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{CurveId, IndexId, InstrumentId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::{Instrument, PricingOptions};
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::pricer::{ModelKey, Pricer};
use finstack_quant_valuations_rates::cms_option::CmsOption;
use finstack_quant_valuations_rates::cms_option::replication_pricer::{
    CmsReplicationPricer, ReplicationSupport, build_chord_distribution,
    build_chord_distribution_from_calls, normalize_payment_measure,
};
use rust_decimal::Decimal;
use time::Month;

fn single_curve_market(
    as_of: Date,
    expiries: &[f64],
    strikes: &[f64],
    rows: &[&[f64]],
) -> MarketContext {
    let disc = DiscountCurve::builder(CurveId::new("USD-FLAT"))
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.25, 0.9925280548191384),
            (0.5, 0.9851119396030626),
            (1.0, 0.9704455335485082),
            (2.0, 0.9417645335842487),
            (3.0, 0.9139311852712282),
            (5.0, 0.8607079764250578),
            (7.0, 0.8105842459701871),
            (10.0, 0.7408182206817179),
            (15.0, 0.6376281516217733),
            (20.0, 0.5488116360940264),
            (30.0, 0.4065696597405991),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");

    let mut builder = VolSurface::builder(CurveId::new("USD-FLAT-VOL"))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(expiries)
        .secondary_values(strikes);
    for row in rows {
        builder = builder.row(row);
    }
    MarketContext::new()
        .insert(disc)
        .expect("insert discount curve")
        .insert_surface(builder.build().expect("vol surface"))
}

fn single_curve_cms(
    fixing: Date,
    payment: Date,
    strike_rate: f64,
    cms_tenor_years: u32,
    option_type: OptionType,
) -> CmsOption {
    CmsOption {
        id: InstrumentId::new("CMS-CHORD-TEST"),
        strike: Decimal::try_from(strike_rate).expect("valid strike"),
        cms_tenor: Tenor::new(cms_tenor_years, TenorUnit::Years).expect("CMS tenor"),
        fixing_dates: vec![fixing],
        payment_dates: vec![payment],
        accrual_fractions: vec![0.5],
        option_type,
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money"),
        day_count: DayCount::Act365F,
        index_id: Some(IndexId::new("USD-LIBOR-3M")),
        cms_fixing_index_id: None,
        swap_fixed_frequency: Some(Tenor::semi_annual()),
        swap_float_frequency: Some(Tenor::quarterly()),
        swap_fixed_day_count: Some(DayCount::Act365F),
        swap_float_day_count: Some(DayCount::Act365F),
        discount_curve_id: CurveId::new("USD-FLAT"),
        forward_curve_id: CurveId::new("USD-FLAT"),
        vol_surface_id: CurveId::new("USD-FLAT-VOL"),
        replication_support: None,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}

#[test]
fn rec12_support_endpoints_and_deep_strike_payoffs() {
    // Rec 12 independent review evidence:
    // F = 0.04, quotes (.025, .01625), (.04, .005), (.06, .0025).
    // Support [.02, .08] -> masses 1/4, 5/8, 1/8 at .02, .04, .08.
    // Support [.015, .10] -> masses 1/8, 1/8, 5/8, 1/16, 1/16 at .015, .025, .04, .06, .10.
    // Weight w(r) = (1+r)/(2+r) corresponds to A(r) = 1 + 1/(1+r), i.e. schedule [(1.0, 0.0), (1.0, 1.0)], m=1, delay=0.0.
    let quotes = [(0.025, 0.01625), (0.04, 0.005), (0.06, 0.0025)];
    let sched = [(1.0, 0.0), (1.0, 1.0)];

    let d_narrow = build_chord_distribution_from_calls(
        0.04,
        ReplicationSupport::new(0.02, 0.08).expect("narrow"),
        &quotes,
    )
    .expect("narrow dist");
    let r_narrow =
        normalize_payment_measure(&d_narrow, &sched, 1.0, 0.0, 0.98).expect("narrow report");
    assert!((r_narrow.payment_mean - 0.040_140_066_15).abs() < 1e-10);
    assert_eq!(
        r_narrow
            .option_price_undiscounted(0.085, OptionType::Call)
            .expect("call above U"),
        0.0
    );
    assert_eq!(
        r_narrow
            .option_price_undiscounted(0.01, OptionType::Put)
            .expect("put below L"),
        0.0
    );
    assert!(
        (r_narrow
            .option_price_undiscounted(0.01, OptionType::Call)
            .expect("call below L")
            - (r_narrow.payment_mean - 0.01))
            .abs()
            < 1e-15
    );

    let d_wide = build_chord_distribution_from_calls(
        0.04,
        ReplicationSupport::new(0.015, 0.10).expect("wide"),
        &quotes,
    )
    .expect("wide dist");
    let r_wide = normalize_payment_measure(&d_wide, &sched, 1.0, 0.0, 0.98).expect("wide report");
    assert!((r_wide.payment_mean - 0.040_165_339_73).abs() < 1e-10);
    let deep_call = r_wide
        .option_price_undiscounted(0.085, OptionType::Call)
        .expect("deep call");
    assert!(
        (deep_call - 0.000_963_333_565_29).abs() < 1e-12,
        "deep_call={deep_call}"
    );
}

#[test]
fn rec12_non_convex_strip_and_invalid_support_are_rejected() {
    // Rec 12 evidence: F=0.05, support [.01, .10], quotes (.03,.021), (.05,.010), (.07,.008).
    // Interior-to-boundary slopes -.1 and -4/15 violate convexity.
    let err = build_chord_distribution_from_calls(
        0.05,
        ReplicationSupport::new(0.01, 0.10).expect("support"),
        &[(0.03, 0.021), (0.05, 0.010), (0.07, 0.008)],
    )
    .expect_err("non-convex strip must fail");
    assert!(err.to_string().contains("non-convex"), "{err}");

    // Quoted strike outside (L, U).
    assert!(
        build_chord_distribution_from_calls(
            0.05,
            ReplicationSupport::new(0.03, 0.10).expect("support"),
            &[(0.03, 0.021), (0.05, 0.010)],
        )
        .is_err()
    );

    // Support not bracketing F.
    assert!(
        build_chord_distribution_from_calls(
            0.05,
            ReplicationSupport::new(0.06, 0.10).expect("support"),
            &[(0.07, 0.005)],
        )
        .is_err()
    );

    // Non-positive lower support bound.
    assert!(ReplicationSupport::new(0.0, 0.10).is_err());
    assert!(ReplicationSupport::new(-0.01, 0.10).is_err());
}

#[test]
fn rec12_collar_coupon_matches_independent_exact_pv() {
    // Rec 12 evidence: F=0.04, equal annuity masses at .02 and .06, w = 1+r (sched [(1,0)], m=1, delay=-1).
    // Payment probabilities 51/104, 53/104, mean 0.0403846153846.
    // Spread 0.005, floor 0.03, cap 0.05 -> expected coupon 0.0401923076923,
    // PV 19,694.2307692 for N=1,000,000, accrual=0.5, df=0.98.
    let dist = build_chord_distribution_from_calls(
        0.04,
        ReplicationSupport::new(0.02, 0.06).expect("support"),
        &[(0.04, 0.01)],
    )
    .expect("two-point dist");
    let report = normalize_payment_measure(&dist, &[(1.0, 0.0)], 1.0, -1.0, 0.98).expect("report");
    assert!((report.payment_mean - 0.040_384_615_384_6).abs() < 1e-12);
    let coupon = report
        .coupon_rate(0.005, Some(0.05), Some(0.03))
        .expect("collar coupon");
    assert!((coupon - 0.040_192_307_692_3).abs() < 1e-12);
    let pv = coupon * 0.5 * 0.98 * 1_000_000.0;
    assert!((pv - 19_694.230_769_2).abs() < 1e-5, "pv={pv}");
}

#[test]
fn live_skew_high_vol_signed_delay_and_scenario_failures() {
    let as_of = Date::from_calendar_date(2025, Month::January, 2).expect("date");
    let fixing = Date::from_calendar_date(2026, Month::January, 2).expect("date");
    let payment_pos_delay = Date::from_calendar_date(2026, Month::April, 2).expect("date");
    let payment_neg_delay = Date::from_calendar_date(2026, Month::January, 3).expect("date");

    // Live skewed Black surface (within expiry bounds).
    let expiries = [0.5, 1.0, 5.0];
    let strikes = [0.015, 0.025, 0.035, 0.05, 0.08];
    let skew_row = [0.32, 0.25, 0.21, 0.20, 0.23];
    let market = single_curve_market(
        as_of,
        &expiries,
        &strikes,
        &[&skew_row, &skew_row, &skew_row],
    );
    let support = ReplicationSupport::new(0.005, 0.20).expect("support");

    let call_opt = single_curve_cms(fixing, payment_pos_delay, 0.03, 10, OptionType::Call);
    let put_opt = single_curve_cms(fixing, payment_pos_delay, 0.03, 10, OptionType::Put);
    let call_pv = CmsReplicationPricer::price_with_support(&call_opt, &market, as_of, support)
        .expect("call pv")
        .amount();
    let put_pv = CmsReplicationPricer::price_with_support(&put_opt, &market, as_of, support)
        .expect("put pv")
        .amount();
    let exports = CmsReplicationPricer::export_periods(&call_opt, &market, as_of, Some(support))
        .expect("export periods");
    assert_eq!(exports.len(), 1);
    let report = exports[0].report.as_ref().expect("live report");
    let rhs = (report.payment_mean - 0.03) * report.df_pay * 0.5 * 1_000_000.0;
    assert!((call_pv - put_pv - rhs).abs() < 1e-6, "parity mismatch");

    // Signed negative payment delay (payment before T+2 reference swap start) increases convexity mean.
    let neg_delay_opt = single_curve_cms(fixing, payment_neg_delay, 0.03, 10, OptionType::Call);
    let neg_exports =
        CmsReplicationPricer::export_periods(&neg_delay_opt, &market, as_of, Some(support))
            .expect("neg delay export");
    let neg_report = neg_exports[0].report.as_ref().expect("neg delay report");
    assert!(neg_report.payment_delay < 0.0);
    assert!(neg_report.payment_mean > report.payment_mean);

    // High vol strip (80%) stays finite and strictly positive with zero clamping.
    let high_vol_row = [0.80; 5];
    let hv_market = single_curve_market(
        as_of,
        &expiries,
        &strikes,
        &[&high_vol_row, &high_vol_row, &high_vol_row],
    );
    let hv_pv = CmsReplicationPricer::price_with_support(&call_opt, &hv_market, as_of, support)
        .expect("high vol pv")
        .amount();
    assert!(hv_pv.is_finite() && hv_pv > call_pv);

    // Zero-sigma strip collapses to point mass at F.
    let zero_dist = build_chord_distribution(
        0.04,
        1.0,
        &[0.02, 0.06],
        &[0.0, 0.0],
        ReplicationSupport::new(0.01, 0.10).expect("support"),
    )
    .expect("zero vol dist");
    assert!(zero_dist.is_degenerate_zero_vol);
    assert_eq!(zero_dist.atoms.len(), 1);
    assert_eq!(zero_dist.atoms[0].rate, 0.04);
    assert_eq!(zero_dist.atoms[0].mass, 1.0);

    // Scenario-side failures:
    // 1. Live unit-struct StaticReplication without support must fail cleanly (no fallback).
    assert!(
        CmsReplicationPricer
            .price_dyn(&call_opt, &market, as_of)
            .is_err()
    );

    // 2. Expiry outside surface domain must fail (no clamping).
    let far_fixing = Date::from_calendar_date(2035, Month::January, 2).expect("date");
    let far_pay = Date::from_calendar_date(2035, Month::April, 2).expect("date");
    let far_opt = single_curve_cms(far_fixing, far_pay, 0.03, 10, OptionType::Call);
    assert!(CmsReplicationPricer::price_with_support(&far_opt, &market, as_of, support).is_err());

    // 3. ConvexityAdjustmentRisk must NOT mix StaticReplication with Black76 approximation.
    // Use a seasoned option so StaticReplication base pricing succeeds and the
    // request reaches ConvexityAdjustmentRiskCalculator directly.
    let seasoned_fixing = Date::from_calendar_date(2024, Month::December, 1).expect("date");
    let seasoned_pay = Date::from_calendar_date(2025, Month::June, 1).expect("date");
    let mut seasoned_opt =
        single_curve_cms(seasoned_fixing, seasoned_pay, 0.03, 10, OptionType::Call);
    seasoned_opt.cms_fixing_index_id = Some(IndexId::new("USD-CMS-10Y"));
    let seasoned_market = market.insert_series(
        finstack_quant_core::market_data::scalars::ScalarTimeSeries::new(
            finstack_quant_core::market_data::fixings::fixing_series_id("USD-CMS-10Y"),
            vec![(seasoned_fixing, 0.045)],
            None,
            finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
            finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
        )
        .expect("series"),
    );
    let err = seasoned_opt
        .price_with_metrics(
            &seasoned_market,
            as_of,
            &[MetricId::ConvexityAdjustmentRisk],
            PricingOptions::default().with_model(ModelKey::StaticReplication),
        )
        .expect_err("StaticReplication must reject Black ConvexityAdjustmentRisk");
    assert!(
        err.to_string().contains("convexity_adjustment_risk")
            || err.to_string().contains("not applicable"),
        "{err}"
    );
}
