//! Sensitivity and risk metrics tests for basis swaps.
//!
//! Tests DV01, bucketed DV01, and other risk sensitivities to ensure accurate
//! risk measurement and hedge ratio calculations.

use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use finstack_quant_core::{currency::Currency::USD, math::interp::InterpStyle};
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_rates::FloatLegSpec;
use finstack_quant_valuations_rates::basis_swap::BasisSwap;
use rust_decimal::Decimal;
use time::Month;

fn d(y: i32, m: u8, day: u8) -> Date {
    Date::from_calendar_date(y, Month::try_from(m).unwrap(), day).unwrap()
}

const CALENDAR_ID: &str = "usny";

fn market() -> MarketContext {
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(d(2025, 1, 2))
        .knots(vec![
            (0.0, 1.0),
            (0.5, 0.99),
            (1.0, 0.98),
            (2.0, 0.96),
            (3.0, 0.94),
        ])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let f3m = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(d(2025, 1, 2))
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.125, 0.997487536532938),
            (0.25, 0.994950292856076),
            (0.375, 0.992388490374784),
            (0.5, 0.98980235222721),
            (0.625, 0.98719210325196),
            (0.75, 0.984557969955606),
            (0.875, 0.981900180480004),
            (1.0, 0.97921896456946),
            (1.125, 0.976522182587467),
            (1.25, 0.973817611559672),
            (1.375, 0.971105357458722),
            (1.5, 0.96838552632258),
            (1.625, 0.965658224247723),
            (1.75, 0.962923557382358),
            (1.875, 0.96018163191965),
            (2.0, 0.957432554090967),
            (2.125, 0.954676430159143),
            (2.25, 0.951913366411754),
            (2.375, 0.949143469154417),
            (2.5, 0.946366844704097),
            (2.625, 0.943583599382446),
            (2.75, 0.940793839509148),
            (2.875, 0.937997671395296),
            (3.0, 0.935195201336777),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let f1m = ForwardCurve::builder("USD-SOFR-1M")
        .base_date(d(2025, 1, 2))
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.125, 0.9976122302682),
            (0.25, 0.995199061524078),
            (0.375, 0.992760705844714),
            (0.5, 0.990297377149241),
            (0.625, 0.987809291167626),
            (0.75, 0.985296665409241),
            (0.875, 0.982759719131244),
            (1.0, 0.980198673306755),
            (1.125, 0.97762138823012),
            (1.25, 0.975035644686228),
            (1.375, 0.972441545744155),
            (1.5, 0.969839194590702),
            (1.625, 0.96722869452364),
            (1.75, 0.964610148944963),
            (1.875, 0.961983661354156),
            (2.0, 0.959349335341472),
            (2.125, 0.956707274581219),
            (2.25, 0.954057582825055),
            (2.375, 0.951400363895305),
            (2.5, 0.948735721678285),
            (2.625, 0.946063760117635),
            (2.75, 0.943384583207676),
            (2.875, 0.940698294986776),
            (3.0, 0.938004999530729),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(f3m)
        .expect("insert market curve")
        .insert(f1m)
        .expect("insert market curve")
}

fn make_leg(forward_curve: &str, start: Date, end: Date, spread_bp: Decimal) -> FloatLegSpec {
    FloatLegSpec {
        end_of_month: false,
        fixing_calendar_id: None,
        index_id: forward_curve.into(),
        forward_curve_id: CurveId::new(forward_curve),
        discount_curve_id: CurveId::new("USD-OIS"),
        start,
        end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some(CALENDAR_ID.into()),
        stub: StubKind::ShortFront,
        spread_bp,
        payment_lag_days: 0,
        reset_lag_days: 0,
        compounding: Default::default(),
    }
}

#[test]
fn dv01_per_curve_breakdown() {
    let ctx = market();
    let as_of = d(2025, 1, 2);
    let swap = BasisSwap::new(
        "DV01-NET-TEST",
        Money::new(10_000_000.0, USD).expect("valid money fixture"),
        make_leg("USD-SOFR-3M", d(2025, 1, 2), d(2027, 1, 2), Decimal::ZERO),
        make_leg("USD-SOFR-1M", d(2025, 1, 2), d(2027, 1, 2), Decimal::ZERO),
    )
    .expect("swap construction");

    let res = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Dv01, MetricId::Pv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let dv01_total = res.get_measures()[MetricId::Dv01.as_str()];

    let dv01_discount = res
        .get_measures()
        .get("pv01::USD-OIS")
        .copied()
        .expect("discount-curve PV01 must be present");
    let dv01_primary_fwd = res
        .get_measures()
        .get("pv01::USD-SOFR-3M")
        .copied()
        .expect("primary-forward PV01 must be present");
    let dv01_reference_fwd = res
        .get_measures()
        .get("pv01::USD-SOFR-1M")
        .copied()
        .expect("reference-forward PV01 must be present");

    // QuantLib US settlement and SOFR index dates. Two-year USD 10m
    // exchange of quarterly ACT/360 coupons, log-linear projection
    // factors with 3M and 1M tenor and ±1 bp continuous rate shocks.
    // Total DV01 combines the three separate curve sensitivities.
    assert!(
        (dv01_discount - (-2.484_562_722_180_271_5)).abs() < 1e-6,
        "{dv01_discount}"
    );
    assert!(
        (dv01_primary_fwd - 1_965.654_256_723_239).abs() < 1e-6,
        "{dv01_primary_fwd}"
    );
    assert!(
        (dv01_reference_fwd - (-1_958.350_588_472_472_7)).abs() < 1e-6,
        "{dv01_reference_fwd}"
    );
    // Combined parallel bump differs from sum of single-curve pv01 rows only
    // by second-order O(bp^2) curve curvature/cross terms (matches bucketed_and_parallel_dv01_usd_per_bp).
    let curve_sum = dv01_discount + dv01_primary_fwd + dv01_reference_fwd;
    assert!(
        (curve_sum - 4.819_105_528_586_078).abs() < 1e-6,
        "{curve_sum}"
    );
    assert!(
        (dv01_total - 4.819_105_528_586_078).abs() < 1e-5,
        "{dv01_total}"
    );
}

#[test]
fn dv01_scales_with_notional() {
    let ctx = market();
    let as_of = d(2025, 1, 2);
    for (notional, expected_usd) in [
        (1_000_000.0, 99.275_391_435_920_03),
        (5_000_000.0, 496.376_957_179_600_15),
        (10_000_000.0, 992.753_914_359_200_3),
    ] {
        let swap = BasisSwap::new(
            format!("DV01-SCALE-{}", notional),
            Money::new(notional, USD).expect("valid money fixture"),
            make_leg("USD-SOFR-3M", d(2025, 1, 2), d(2026, 1, 2), Decimal::ZERO),
            make_leg("USD-SOFR-1M", d(2025, 1, 2), d(2026, 1, 2), Decimal::ZERO),
        )
        .expect("valid basis swap");

        let res = swap
            .price_with_metrics(
                &ctx,
                as_of,
                &[MetricId::Dv01, MetricId::Pv01],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap();

        let dv01 = res
            .get_measures()
            .get("pv01::USD-SOFR-3M")
            .copied()
            .expect("primary-forward PV01 must be present");
        assert!((dv01 - expected_usd).abs() < 1e-6, "{notional}: {dv01}");
    }
}

#[test]
fn primary_dv01_one_year() {
    let as_of = d(2025, 1, 2);
    let ctx_base = market();

    let swap = BasisSwap::new(
        "DV01-BUMP-TEST",
        Money::new(10_000_000.0, USD).expect("valid money fixture"),
        make_leg("USD-SOFR-3M", d(2025, 1, 2), d(2026, 1, 2), Decimal::ZERO),
        make_leg("USD-SOFR-1M", d(2025, 1, 2), d(2026, 1, 2), Decimal::ZERO),
    )
    .expect("swap construction");

    let res_base = swap
        .price_with_metrics(
            &ctx_base,
            as_of,
            &[MetricId::Dv01, MetricId::Pv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let dv01_metric = res_base
        .get_measures()
        .get("pv01::USD-SOFR-3M")
        .copied()
        .expect("primary-forward PV01 must be present");

    assert!(
        (dv01_metric - 992.753_914_359_200_3).abs() < 1e-6,
        "DV01 should be positive and finite: got {}",
        dv01_metric
    );
}

#[test]
fn annuity_positive_and_increasing() {
    let ctx = market();
    let as_of = d(2025, 1, 2);
    let maturities = vec![d(2026, 1, 2), d(2027, 1, 2), d(2028, 1, 2)];

    let mut annuities = Vec::new();

    for maturity in &maturities {
        let swap = BasisSwap::new(
            format!("ANNUITY-{}", maturity),
            Money::new(10_000_000.0, USD).expect("valid money fixture"),
            make_leg("USD-SOFR-3M", d(2025, 1, 2), *maturity, Decimal::ZERO),
            make_leg("USD-SOFR-1M", d(2025, 1, 2), *maturity, Decimal::ZERO),
        )
        .expect("valid basis swap");

        let res = swap
            .price_with_metrics(
                &ctx,
                as_of,
                &[MetricId::AnnuityPrimary],
                finstack_quant_valuations_core::instruments::PricingOptions::default(),
            )
            .unwrap();
        annuities.push(res.get_measures()[MetricId::AnnuityPrimary.as_str()]);
    }

    for annuity in &annuities {
        assert!(*annuity > 0.0, "Annuity should be positive");
    }

    assert!(annuities[1] > annuities[0], "2Y annuity should exceed 1Y");
    assert!(annuities[2] > annuities[1], "3Y annuity should exceed 2Y");
}

#[test]
fn bucketed_and_parallel_dv01_usd_per_bp() {
    let ctx = market();
    let as_of = d(2025, 1, 2);
    let swap = BasisSwap::new(
        "BUCKETED-DV01-TEST",
        Money::new(10_000_000.0, USD).expect("valid money fixture"),
        make_leg("USD-SOFR-3M", d(2025, 1, 2), d(2027, 1, 2), Decimal::ZERO),
        make_leg("USD-SOFR-1M", d(2025, 1, 2), d(2027, 1, 2), Decimal::ZERO),
    )
    .expect("swap construction");

    let res = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::Dv01, MetricId::BucketedDv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let dv01_total = res.get_measures()[MetricId::Dv01.as_str()];
    // QuantLib SOFR calendar, 2-day settlement, 3M and 1M quoted
    // tenors on quarterly coupons. Central 1 bp continuous shifts.
    assert!(
        (dv01_total - 4.819_105_528_586_078).abs() < 1e-5,
        "{dv01_total}"
    );
    let bucketed = res.get_measures()["bucketed_dv01"];
    assert!(
        (bucketed - 4.819_105_528_586_078).abs() < 1e-4,
        "{bucketed}"
    );
}

#[test]
fn dv01_leg_components_reasonable() {
    let ctx = market();
    let as_of = d(2025, 1, 2);
    let notional = 10_000_000.0;

    let swap = BasisSwap::new(
        "DV01-COMPONENTS-TEST",
        Money::new(notional, USD).expect("valid money fixture"),
        make_leg("USD-SOFR-3M", d(2025, 1, 2), d(2026, 1, 2), Decimal::ZERO),
        make_leg("USD-SOFR-1M", d(2025, 1, 2), d(2026, 1, 2), Decimal::ZERO),
    )
    .expect("swap construction");

    let res = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[
                MetricId::Dv01,
                MetricId::Pv01,
                MetricId::AnnuityPrimary,
                MetricId::AnnuityReference,
            ],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let dv01_primary = res
        .get_measures()
        .get("pv01::USD-SOFR-3M")
        .copied()
        .expect("primary-forward PV01 must be present");
    let dv01_reference = res
        .get_measures()
        .get("pv01::USD-SOFR-1M")
        .copied()
        .expect("reference-forward PV01 must be present");

    // Same conventions, one-year trade. Independently bump each
    // forward curve in isolation and leave the discount factors fixed.
    assert!(
        (dv01_primary - 992.753_914_359_200_3).abs() < 1e-5,
        "{dv01_primary}"
    );
    assert!(
        (dv01_reference - (-989.161_843_450_929_2)).abs() < 1e-5,
        "{dv01_reference}"
    );
}

#[test]
fn sensitivity_to_spread() {
    let ctx = market();
    let as_of = d(2025, 1, 2);
    // Independent USD PVs on the same one-year schedule, changing
    // only the spread on the received three-month SOFR coupons.
    for (spread, expected_usd) in [
        (Decimal::ZERO, 11_683.823_470_615_083),
        (Decimal::from(10), 21_695.909_290_354_582),
        (Decimal::from(20), 31_707.995_110_094_053),
    ] {
        let swap = BasisSwap::new(
            format!("SPREAD-SENS-{}", spread),
            Money::new(10_000_000.0, USD).expect("valid money fixture"),
            make_leg("USD-SOFR-3M", d(2025, 1, 2), d(2026, 1, 2), spread),
            make_leg("USD-SOFR-1M", d(2025, 1, 2), d(2026, 1, 2), Decimal::ZERO),
        )
        .expect("valid basis swap");

        let npv = swap.value(&ctx, as_of).unwrap().amount();
        assert!((npv - expected_usd).abs() < 1e-5, "{spread} bp: {npv}");
    }
}

/// Invariant test: Annuity with payment lag should differ from annuity without lag.
#[test]
fn annuity_with_payment_lag_differs_from_no_lag() {
    let disc = DiscountCurve::builder("USD-OIS")
        .base_date(d(2025, 1, 2))
        .knots(vec![(0.0, 1.0), (0.5, 0.92), (1.0, 0.85), (2.0, 0.72)])
        .interp(InterpStyle::LogLinear)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let f3m = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(d(2025, 1, 2))
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.125, 0.997487536532938),
            (0.25, 0.994950292856076),
            (0.375, 0.992388490374784),
            (0.5, 0.98980235222721),
            (0.625, 0.98719210325196),
            (0.75, 0.984557969955606),
            (0.875, 0.981900180480004),
            (1.0, 0.97921896456946),
            (1.125, 0.976514553537717),
            (1.25, 0.973787180234803),
            (1.375, 0.971037079013718),
            (1.5, 0.968264485696987),
            (1.625, 0.96546963754307),
            (1.75, 0.962652773212653),
            (1.875, 0.95981413273481),
            (2.0, 0.956953957473047),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let f1m = ForwardCurve::builder("USD-SOFR-1M")
        .base_date(d(2025, 1, 2))
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([
            (0.0, 1.0),
            (0.125, 0.9976122302682),
            (0.25, 0.995199061524078),
            (0.375, 0.992760705844714),
            (0.5, 0.990297377149241),
            (0.625, 0.987809291167626),
            (0.75, 0.985296665409241),
            (0.875, 0.982759719131244),
            (1.0, 0.980198673306755),
            (1.125, 0.977613750592859),
            (1.25, 0.975005175298418),
            (1.375, 0.972373173351715),
            (1.5, 0.969717972267931),
            (1.625, 0.967039801116463),
            (1.75, 0.96433889048808),
            (1.875, 0.961615472461945),
            (2.0, 0.958869780572485),
        ])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();

    let ctx = MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(f3m)
        .expect("insert market curve")
        .insert(f1m)
        .expect("insert market curve");

    let as_of = d(2025, 1, 2);

    let swap_no_lag = BasisSwap::new(
        "ANNUITY-NO-LAG",
        Money::new(10_000_000.0, USD).expect("valid money fixture"),
        make_leg("USD-SOFR-3M", d(2025, 1, 2), d(2027, 1, 2), Decimal::ZERO),
        make_leg("USD-SOFR-1M", d(2025, 1, 2), d(2027, 1, 2), Decimal::ZERO),
    )
    .expect("swap construction");

    let primary_with_lag = FloatLegSpec {
        payment_lag_days: 10,
        ..make_leg("USD-SOFR-3M", d(2025, 1, 2), d(2027, 1, 2), Decimal::ZERO)
    };
    let reference_with_lag = FloatLegSpec {
        payment_lag_days: 10,
        ..make_leg("USD-SOFR-1M", d(2025, 1, 2), d(2027, 1, 2), Decimal::ZERO)
    };
    let swap_with_lag = BasisSwap::new(
        "ANNUITY-WITH-LAG",
        Money::new(10_000_000.0, USD).expect("valid money fixture"),
        primary_with_lag,
        reference_with_lag,
    )
    .expect("swap construction");

    let res_no_lag = swap_no_lag
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::AnnuityPrimary],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();
    let res_with_lag = swap_with_lag
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::AnnuityPrimary],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let annuity_no_lag = res_no_lag.get_measures()[MetricId::AnnuityPrimary.as_str()];
    let annuity_with_lag = res_with_lag.get_measures()[MetricId::AnnuityPrimary.as_str()];

    // Eight ACT/360 coupons discounted on the log-linear curve.
    // QuantLib FederalReserve for USNY payment dates. July 3, 2026 is
    // open for Fedwire, so the ten-day lag from July 2 ends on July 16.
    assert!(
        (annuity_no_lag - 1.693_485_596_434_121_6).abs() < 1e-12,
        "{annuity_no_lag}"
    );
    assert!(
        (annuity_with_lag - 1.682_317_186_038_537_3).abs() < 1e-12,
        "{annuity_with_lag}"
    );
}

#[test]
fn test_bucketed_dv01_per_curve() {
    let ctx = market();
    let as_of = d(2025, 1, 2);

    let swap = BasisSwap::new(
        "BUCKETED-DV01-TEST",
        Money::new(10_000_000.0, USD).expect("valid money fixture"),
        make_leg("USD-SOFR-3M", d(2025, 1, 2), d(2027, 1, 2), Decimal::ZERO),
        make_leg("USD-SOFR-1M", d(2025, 1, 2), d(2027, 1, 2), Decimal::ZERO),
    )
    .expect("swap construction");

    let res = swap
        .price_with_metrics(
            &ctx,
            as_of,
            &[MetricId::BucketedDv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    for curve in ["USD-OIS", "USD-SOFR-3M", "USD-SOFR-1M"] {
        for bucket in finstack_quant_valuations_core::metrics::STANDARD_BUCKET_LABELS {
            let key = format!("bucketed_dv01::{curve}::{bucket}");
            assert!(res.get_measures()[key.as_str()].is_finite(), "{key}");
        }
    }
    // Same two-year USD 10m trade as the parallel and bucketed check.
    let total = res.get_measures()["bucketed_dv01"];
    assert!((total - 4.819_105_528_586_078).abs() < 1e-4, "{total}");

    // Conservation: the scalar is the sum of every per-curve bucket.
    let mut sum_all = 0.0;
    for curve in ["USD-OIS", "USD-SOFR-3M", "USD-SOFR-1M"] {
        let prefix = format!("bucketed_dv01::{curve}::");
        let mut buckets = 0;
        for (key, value) in res.get_measures() {
            if key.as_str().starts_with(&prefix) {
                buckets += 1;
                sum_all += value;
            }
        }
        assert!(buckets > 0, "no buckets under {prefix}*");
    }
    assert!(
        (total - sum_all).abs() < 1.0,
        "Total DV01 ({total}) should equal sum of per-curve DV01s ({sum_all})"
    );
}
