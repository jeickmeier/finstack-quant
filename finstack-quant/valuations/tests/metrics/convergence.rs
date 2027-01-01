//! Independent European option references and registered bucketed risk.
//! Direct and registry paths must agree before comparing the returned risk
//! to the external reference. Bucket totals are read from production.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::market_data::surfaces::{
    VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
};
use finstack_quant_core::market_data::term_structures::DiscountCurve;
use finstack_quant_core::money::Money;
use finstack_quant_models::types::{ExerciseStyle, OptionType};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::SettlementType;
use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
use finstack_quant_valuations::metrics::{MetricContext, MetricId};
use finstack_quant_valuations::pricer::STANDARD;
use finstack_quant_valuations_test_support::volatility::act365f_clock;
use std::sync::Arc;
use time::macros::date;

fn create_option_market(as_of: Date, spot: f64, vol: f64, rate: f64) -> MarketContext {
    let disc_curve = DiscountCurve::flat("USD-OIS", as_of, rate, DayCount::Act365F).unwrap();

    let vol_surface = VolSurface::builder("AAPL_VOL")
        .expiry_clock(act365f_clock(as_of))
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.5, 1.0, 2.0])
        .secondary_values(&[80.0, 90.0, 100.0, 110.0, 120.0])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .row(&[vol, vol, vol, vol, vol])
        .build()
        .unwrap();

    MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert_surface(vol_surface)
        .insert_price(
            "AAPL",
            MarketScalar::price(Money::new(spot, Currency::USD).expect("valid money fixture")),
        )
}

#[test]
fn test_equity_option_instantaneous_analytical_greeks() {
    // Instantaneous analytical Greeks match between direct calls and registry.
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);

    let option = EquityOption {
        id: "ANALYTICAL_GREEKS_TEST".into(),
        underlying_ticker: "AAPL".to_string(),
        strike: 100.0,
        option_type: OptionType::Call,
        exercise_style: ExerciseStyle::European,
        expiry,
        payment_date: None,
        quantity: 100.0,
        currency: Currency::USD,
        day_count: DayCount::Act365F,
        settlement: SettlementType::Cash,
        exercise: None,
        discount_curve_id: "USD-OIS".into(),
        spot_id: "AAPL".into(),
        vol_surface_id: "AAPL_VOL".into(),
        div_yield_id: None,
        discrete_dividends: Vec::new(),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        exercise_dates: None,
        attributes: Default::default(),
    };

    let market = create_option_market(as_of, 100.0, 0.25, 0.05);

    use finstack_quant_valuations::instruments::{OptionGreekKind, PricingOptions};
    // Closed-form Black–Scholes on 366 ACT/365F days, no dividends.
    // Delta and gamma are per USD spot, vega per vol point, rho per bp.
    // The tolerance permits normal CDF and discount interpolation roundoff.
    for (id, kind, expected) in [
        (
            MetricId::Delta,
            OptionGreekKind::Delta,
            62.757_781_132_350_51,
        ),
        (
            MetricId::Gamma,
            OptionGreekKind::Gamma,
            1.511_391_343_663_376_8,
        ),
        (MetricId::Vega, OptionGreekKind::Vega, 37.888_303_546_629_86),
        (MetricId::Rho, OptionGreekKind::Rho, 0.505_400_153_126_248_5),
    ] {
        let direct =
            crate::metrics::common::direct_equity_greek(&option, &market, as_of, kind).unwrap();
        let result = option
            .price_with_metrics(
                &market,
                as_of,
                std::slice::from_ref(&id),
                PricingOptions::default(),
            )
            .unwrap();
        let reported = result.get_measures()[&id];
        assert!((direct - reported).abs() < 1e-10, "{id}: dispatch");
        assert!((reported - expected).abs() < 1e-10, "{id}: {reported}");
    }
}

#[test]
fn test_bucketed_dv01_sums_to_parallel() {
    // Test that bucketed DV01 sums to approximately parallel DV01 using the
    // triangular key-rate implementation.
    //
    // NOTE: Due to Money type rounding to cents (2 decimal places), small bucket
    // sensitivities may be lost. This test uses a large notional ($10M) to ensure
    // bucket DV01s are above the precision threshold.
    //
    // The triangular weights partition unity across the bucket grid, ensuring:
    //   sum(bucketed DV01) ≈ parallel DV01
    let as_of = date!(2025 - 01 - 01);

    // Use large notional ($10M) to ensure bucket DV01s are above Money precision threshold
    let bond = {
    let __issue = as_of;
    let __maturity = date!(2035 - 01 - 01);
    let __rate: finstack_quant_core::types::Rate = finstack_quant_core::types::Rate::from_decimal(0.05).expect("valid rate fixture");
    finstack_quant_core::decimal::f64_to_decimal(__rate.as_decimal()).and_then(|__dec_rate| {
        let __schedule = finstack_quant_cashflows::builder::ScheduleParams::new(
            finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: finstack_quant_core::dates::Tenor::semi_annual(),
                day_count: finstack_quant_core::dates::DayCount::Thirty360,
                business_day_convention: finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
                calendar_id: Some("usny".into()),
                stub: finstack_quant_core::dates::StubKind::ShortFront,
                grid: if finstack_quant_core::dates::DateExt::end_of_month(__issue) == __issue
                    && finstack_quant_core::dates::DateExt::end_of_month(__maturity) == __maturity
                {
                    finstack_quant_core::dates::GridMode::EndOfMonth
                } else {
                    finstack_quant_core::dates::GridMode::Natural
                },
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            },
        )?;
        finstack_quant_valuations::instruments::fixed_income::bond::Bond::builder()
            .id("BUCKETED_TEST".into())
            .notional(Money::new(10_000_000.0, Currency::USD).expect("valid money fixture"))
            .issue_date(__issue)
            .maturity(__maturity)
            .cashflow_spec(finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec::Fixed(
                finstack_quant_cashflows::builder::FixedCouponSpec {
                    coupon_type: finstack_quant_cashflows::builder::CouponType::Cash,
                    rate: __dec_rate,
                    schedule: __schedule,
                },
            ))
            .quote_compounding(finstack_quant_core::math::Compounding::SEMI_ANNUAL)
            .discount_curve_id("USD-OIS".into())
            .settlement_convention(finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 1,
                settlement_calendar_id: Some("usny".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: Some("usny".into()),
            })
            .build()
    })
}
    .unwrap();

    // Create curve with dense knots (semi-annual) to properly capture cashflow sensitivity.
    let quotes: Vec<_> = (0..=60).map(|i| (f64::from(i) * 0.5, 0.05)).collect();
    let disc_curve = DiscountCurve::from_zero_rates(
        "USD-OIS",
        as_of,
        &quotes,
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act365F,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap();

    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");
    let registry = STANDARD.metrics();
    let pv = bond.value(&market, as_of).unwrap();
    let mut context = MetricContext::new(
        Arc::new(bond),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );

    // Compute both total DV01 and bucketed DV01
    let results = registry
        .compute(&[MetricId::Dv01, MetricId::BucketedDv01], &mut context)
        .unwrap();

    let total_dv01 = *results.get(&MetricId::Dv01).unwrap();
    let series: Vec<(String, f64)> = context
        .computed
        .iter()
        .filter_map(|(k, v)| {
            k.as_str()
                .strip_prefix("bucketed_dv01::USD-OIS::")
                .map(|label| (label.to_string(), *v))
        })
        .collect();

    assert!(!series.is_empty(), "USD-OIS key rates should be populated");
    let sum_bucketed: f64 = series.iter().map(|(_, v)| *v).sum();
    let reported_bucketed = results[&MetricId::BucketedDv01];
    assert!(
        (sum_bucketed - reported_bucketed).abs() <= 1e-8 * sum_bucketed.abs().max(1.0),
        "Per-bucket DV01 sum ({sum_bucketed}) should match scalar BucketedDv01 ({reported_bucketed})"
    );

    // Verify basic properties
    assert!(
        sum_bucketed.is_finite(),
        "Bucketed DV01 sum should be finite"
    );
    assert!(total_dv01.abs() > 1e-6, "Total DV01 should be non-trivial");
    assert!(
        total_dv01 < 0.0,
        "Parallel DV01 should be negative for long bond"
    );
    assert!(
        sum_bucketed < 0.0,
        "Sum of bucketed DV01 should be negative"
    );

    // Sum of bucketed DV01 should equal parallel DV01 within 0.01%
    // Triangular weights partition unity across the bucket grid, so this should be near-exact.
    // Using value_raw() for high-precision calculations enables tight tolerance.
    let diff_pct = ((sum_bucketed - total_dv01) / total_dv01).abs();
    assert!(
        diff_pct < 0.0001,
        "Sum of bucketed DV01 ({:.4}) should be within 0.01% of parallel DV01 ({:.4}), got {:.3}%",
        sum_bucketed,
        total_dv01,
        diff_pct * 100.0
    );

    // The 10y bucket should capture most of the sensitivity
    let ten_year_dv01 = series
        .iter()
        .find(|(label, _)| label == "10y")
        .expect("10y bucket")
        .1;
    assert!(ten_year_dv01 < 0.0, "10Y bucket DV01 should be negative");

    // At least some intermediate buckets should have non-zero DV01
    let nonzero_buckets = series.iter().filter(|(_, v)| v.abs() > 0.01).count();
    assert!(
        nonzero_buckets >= 3,
        "At least 3 buckets should have significant DV01, got {}",
        nonzero_buckets
    );
}

#[test]
fn test_bucketed_vega_reports_raw_total_and_residual() {
    // Point buckets remain their own finite-difference derivatives.
    let as_of = date!(2024 - 01 - 01);
    let expiry = date!(2025 - 01 - 01);

    let option = EquityOption {
        id: "BUCKETED_VEGA_TEST".into(),
        underlying_ticker: "AAPL".to_string(),
        strike: 100.0,
        option_type: OptionType::Call,
        exercise_style: ExerciseStyle::European,
        expiry,
        payment_date: None,
        quantity: 100.0,
        currency: Currency::USD,
        day_count: DayCount::Act365F,
        settlement: SettlementType::Cash,
        exercise: None,
        discount_curve_id: "USD-OIS".into(),
        spot_id: "AAPL".into(),
        vol_surface_id: "AAPL_VOL".into(),
        div_yield_id: None,
        discrete_dividends: Vec::new(),
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        exercise_dates: None,
        attributes: Default::default(),
    };

    let market = create_option_market(as_of, 100.0, 0.25, 0.05);
    let registry = STANDARD.metrics();
    let pv = option.value(&market, as_of).unwrap();
    let mut context = MetricContext::new(
        Arc::new(option),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );

    // Compute both total Vega and bucketed Vega
    let results = registry
        .compute(&[MetricId::Vega, MetricId::BucketedVega], &mut context)
        .unwrap();

    let total_vega = *results.get(&MetricId::Vega).unwrap();
    let reported_bucket_total = *results.get(&MetricId::BucketedVega).unwrap();

    let bucket_count = context
        .computed
        .keys()
        .filter(|key| key.decode_components(&MetricId::BucketedVega).is_some())
        .count();
    // Offline Black–Scholes node shifts of ±1 vol point. Linear vol
    // interpolation puts the 366-day expiry just beyond the one-year knot.
    // All non-ATM and six-month nodes have zero weight. Compare USD per
    // point at the same precision used for the residual reconciliation.
    assert_eq!(bucket_count, 15);
    for (expiry, expected_row) in [
        ("0.5y", [0.0; 5]),
        ("1y", [0.0, 0.0, 37.783_141_336_308_52, 0.0, 0.0]),
        ("2y", [0.0, 0.0, 0.103_803_571_333_060_06, 0.0, 0.0]),
    ] {
        for (strike, expected) in ["80", "90", "100", "110", "120"]
            .into_iter()
            .zip(expected_row)
        {
            let key = MetricId::composite(&MetricId::BucketedVega, &["AAPL_VOL", expiry, strike]);
            let value = context.computed[&key];
            assert!((value - expected).abs() < 1e-10, "{key}: {value}");
        }
    }
    assert!((total_vega - 37.888_303_546_629_86).abs() < 1e-10);
    assert!((reported_bucket_total - 37.886_944_907_641_58).abs() < 1e-10);
    // Record 11 §7: BucketedVegaResidual compares the node sum against a matched
    // simultaneous ±1 vol-point FD shock over the selected node union (37.8869336691),
    // not the analytic Vega metric (37.8883035466). Independent BS check gives
    // fd_parallel - raw_total = -0.000011238559978.
    let residual = context.computed[&MetricId::BucketedVegaResidual];
    assert!(
        (residual - (-0.000_011_238_559_978)).abs() < 1e-10,
        "residual {residual}"
    );
}
