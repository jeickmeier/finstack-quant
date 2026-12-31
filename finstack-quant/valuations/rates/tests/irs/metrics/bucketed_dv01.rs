//! Bucketed DV01 metric tests - Risk by tenor bucket.

use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::{DiscountCurve, ForwardCurve};
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_rates::irs::InterestRateSwap;
use time::macros::date;

fn build_flat_discount_curve(rate: f64, base_date: Date) -> DiscountCurve {
    DiscountCurve::from_zero_rates(
        "USD_OIS",
        base_date,
        &[
            (1.0, rate),
            (2.0, rate),
            (3.0, rate),
            (5.0, rate),
            (7.0, rate),
            (10.0, rate),
        ],
        finstack_quant_core::math::Compounding::Continuous,
        DayCount::Act360,
        finstack_quant_core::math::interp::InterpStyle::MonotoneConvex,
        finstack_quant_core::math::interp::ExtrapolationPolicy::Extend,
    )
    .unwrap()
}

fn build_flat_forward_curve(rate: f64, base_date: Date, id: &str) -> ForwardCurve {
    ForwardCurve::flat(id, base_date, rate, DayCount::Act360).unwrap()
}

fn create_swap(as_of: Date, end: Date) -> InterestRateSwap {
    InterestRateSwap {
        adjust_fixed_accrual_dates: false,
        adjust_float_accrual_dates: false,
        id: "IRS_BUCKETED_DV01_TEST".into(),
        notional: Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"),
        side: PayReceive::Receive,
        fixed_leg: finstack_quant_valuations_rates::FixedLegSpec {
            discount_curve_id: "USD_OIS".into(),
            rate: rust_decimal::Decimal::try_from(0.05).expect("valid"),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            stub: StubKind::None,

            payment_lag_days: 0,
            end_of_month: false,
            start: as_of,
            end,
        },
        float_leg: finstack_quant_valuations_rates::FloatLegSpec {
            discount_curve_id: "USD_OIS".into(),
            index_id: "USD_LIBOR_3M".into(),
            forward_curve_id: "USD_LIBOR_3M".into(),
            spread_bp: rust_decimal::Decimal::try_from(0.0).expect("valid"),
            frequency: Tenor::quarterly(),
            day_count: DayCount::Act360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: None,
            fixing_calendar_id: None,
            stub: StubKind::None,
            reset_lag_days: 0, // Use 0 for spot-starting swaps to avoid needing historical fixings
            compounding: Default::default(),
            payment_lag_days: 0,
            end_of_month: false,
            start: as_of,
            end,
        },
        margin_spec: None,
        instrument_pricing_overrides: Default::default(),
        metric_pricing_overrides: Default::default(),
        scenario_pricing_overrides: Default::default(),
        attributes: Default::default(),
    }
}

#[test]
fn test_bucketed_vs_parallel_dv01_sanity() {
    // Sum of key-rate bucketed DV01 should approximate parallel DV01
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let mut swap = create_swap(as_of, end);
    // Make this an OIS-style swap so that pricing depends only on the discount
    // curve; this keeps bucketed vs parallel DV01 comparable in a single-curve
    // setting, which is what this sanity check is targeting.
    // Use lookback=0 to avoid requiring historical fixings at as_of for the first coupon.
    swap.float_leg.compounding = FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 };
    swap.float_leg.forward_curve_id = "USD_OIS".into();
    // New Year's Day start: roll both legs to the first US business day.
    swap.fixed_leg.calendar_id = Some("usny".into());
    swap.float_leg.calendar_id = Some("usny".into());

    let disc_curve = build_flat_discount_curve(0.05, as_of);
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve");

    let result = swap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::BucketedDv01, MetricId::Dv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let mut bucket_sum = 0.0;
    for label in finstack_quant_valuations_core::metrics::STANDARD_BUCKET_LABELS {
        let key = format!("bucketed_dv01::USD_OIS::{label}");
        let bucket = result.get_measures()[key.as_str()];
        assert!(bucket.is_finite(), "{key}");
        bucket_sum += bucket;
    }
    let reported_bucketed = result.get_measures()["bucketed_dv01"];
    assert!(
        (bucket_sum - reported_bucketed).abs() <= 1e-8 * bucket_sum.abs().max(1.0),
        "per-bucket sum {bucket_sum} must match bucketed_dv01 {reported_bucketed}"
    );
    let parallel = result.get_measures()["dv01"];
    assert!(parallel.is_finite() && parallel != 0.0);
    assert!(
        bucket_sum.abs() > 1.0,
        "expected non-zero active bucket exposure, got {bucket_sum}"
    );

    // For single-curve OIS swap, bucketed sum should closely match parallel
    // Allow 1% relative + $50 absolute for numerical differences
    let tolerance = parallel.abs() * 0.01 + 50.0;
    assert!(
        (bucket_sum - parallel).abs() < tolerance,
        "Bucketed sum ({:.2}) should match parallel ({:.2}) within 1%.\n\
         Difference: {:.2} ({:.2}%)",
        bucket_sum,
        parallel,
        (bucket_sum - parallel).abs(),
        (bucket_sum - parallel).abs() / parallel.abs() * 100.0
    );
}

#[test]
fn test_bucketed_dv01_per_curve() {
    // Test per-curve bucketed DV01 for IRS with separate discount and forward curves
    let as_of = date!(2024 - 01 - 01);
    let end = date!(2029 - 01 - 01);

    let swap = create_swap(as_of, end);
    let disc_curve = build_flat_discount_curve(0.05, as_of);
    let fwd_curve = build_flat_forward_curve(0.05, as_of, "USD_LIBOR_3M");
    let market = MarketContext::new()
        .insert(disc_curve)
        .expect("insert market curve")
        .insert(fwd_curve)
        .expect("insert market curve");

    let result = swap
        .price_with_metrics(
            &market,
            as_of,
            &[MetricId::BucketedDv01],
            finstack_quant_valuations_core::instruments::PricingOptions::default(),
        )
        .unwrap();

    let mut sum_disc = 0.0;
    let mut sum_fwd = 0.0;
    for label in finstack_quant_valuations_core::metrics::STANDARD_BUCKET_LABELS {
        let d_val = result.get_measures()[format!("bucketed_dv01::USD_OIS::{label}").as_str()];
        let f_val = result.get_measures()[format!("bucketed_dv01::USD_LIBOR_3M::{label}").as_str()];
        assert!(
            d_val.is_finite() && f_val.is_finite(),
            "{label}: {d_val}, {f_val}"
        );
        sum_disc += d_val;
        sum_fwd += f_val;
    }

    let total_bucketed = sum_disc + sum_fwd;
    let reported_bucketed = result.get_measures()["bucketed_dv01"];
    assert!(
        (total_bucketed - reported_bucketed).abs() <= 1e-8 * total_bucketed.abs().max(1.0),
        "per-curve bucket sums ({sum_disc} + {sum_fwd} = {total_bucketed}) must match bucketed_dv01 {reported_bucketed}"
    );
    assert!(
        sum_fwd.abs() > 100.0,
        "expected material forward-curve exposure, got {sum_fwd}"
    );

    // Parallel sensitivity of the 20 quarterly ACT/360 payments at 5%
    // continuous discount and projection, USD per bp. Allow USD 1 for
    // the difference between local key rates and the parallel shift.
    assert!((total_bucketed - (-450.694_614_969_936_14)).abs() < 1.0);
}

#[test]
fn adjacent_projection_parallel_and_bucketed_coupon_controls() {
    use finstack_quant_cashflows::CashflowProvider;
    use finstack_quant_core::cashflow::CFKind;
    use finstack_quant_core::market_data::bumps::{BumpSpec, MarketDataTarget};
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_valuations_core::instruments::PricingOptions;

    // A single 90-day floating coupon, with reset and payment landing
    // exactly on the first two key rates. Both projection factor signs
    // and all eight independently shocked markets share the same swap.
    let controls: serde_json::Value =
        serde_json::from_str(include_str!("adjacent_projection.json")).unwrap();
    let swap: InterestRateSwap =
        serde_json::from_value(controls["swap"]["instrument"]["spec"].clone()).unwrap();
    let as_of = date!(2024 - 10 - 04);
    let markets = controls["markets"].as_object().unwrap();
    let metrics = controls["flat_metrics"].as_object().unwrap();
    assert_eq!(markets.len(), 13);
    assert_eq!(metrics.len(), 24);
    let market_for = |row: &serde_json::Value| {
        let discount = DiscountCurve::builder("USD-DISC")
            .base_date(as_of)
            .day_count(DayCount::Act360)
            .knots([(0.0, 1.0), (0.5, row["df"].as_f64().unwrap())])
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        let projection = ForwardCurve::builder("USD-TERM")
            .base_date(as_of)
            .day_count(DayCount::Act360)
            .knots([
                (0.0, 1.0),
                (0.25, row["start"].as_f64().unwrap()),
                (0.5, row["end"].as_f64().unwrap()),
            ])
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .unwrap();
        MarketContext::new()
            .insert(discount)
            .unwrap()
            .insert(projection)
            .unwrap()
    };
    for (id, row) in markets {
        let market = market_for(row);
        if let Some(raw) = row["unadmitted_rate"].as_f64() {
            // CASHFLOWS-006 rejects an unrepresentable contractual quote.
            // Requesting risk must preserve the same admission decision.
            let rate = market
                .get_forward("USD-TERM")
                .unwrap()
                .rate_between(0.25, 0.5, 0.25)
                .unwrap();
            assert!((rate - raw).abs() < 2e-31, "{id}: {rate}");
            let error = swap.cashflow_schedule(&market, as_of).unwrap_err();
            assert!(
                matches!(
                    error,
                    finstack_quant_core::Error::Input(
                        finstack_quant_core::InputError::ConversionOverflow
                    )
                ),
                "{id}: {error}"
            );
            for requested in [
                vec![],
                vec![MetricId::PvFloat],
                vec![MetricId::PvFloat, MetricId::Dv01, MetricId::BucketedDv01],
            ] {
                let err = swap
                    .price_with_metrics(&market, as_of, &requested, PricingOptions::default())
                    .unwrap_err();
                assert!(
                    err.to_string().contains("Decimal conversion overflow"),
                    "{id}: {err}"
                );
            }
            continue;
        }
        let schedule = swap.cashflow_schedule(&market, as_of).unwrap();
        let mut floating = schedule
            .get_flows()
            .iter()
            .filter(|flow| flow.get_kind() == CFKind::Floating);
        let flow = floating.next().unwrap();
        assert!(floating.next().is_none());
        assert_eq!(flow.get_date(), date!(2025 - 04 - 02));
        assert!(
            (flow.get_amount().amount() - row["coupon"].as_f64().unwrap()).abs()
                < row["tolerance"].as_f64().unwrap(),
            "{id}: {flow:?}"
        );
        let plain = swap
            .price_with_metrics(
                &market,
                as_of,
                &[MetricId::PvFloat],
                PricingOptions::default(),
            )
            .unwrap();
        assert!(
            (plain.get_measures()["pv_float"] - row["pv_float"].as_f64().unwrap()).abs()
                < row["tolerance"].as_f64().unwrap(),
            "{id}"
        );
        assert!(
            (plain.value.amount() - row["price"].as_f64().unwrap()).abs() < 2e-10,
            "{id}"
        );
        let risk = swap.price_with_metrics(
            &market,
            as_of,
            &[MetricId::PvFloat, MetricId::Dv01, MetricId::BucketedDv01],
            PricingOptions::default(),
        );
        // Reversing a rounded factor shock leaves a residual outside the
        // admitted Decimal domain. The unshocked price is still checked above.
        if row["residual_rate"].is_number() {
            let error = risk.unwrap_err();
            assert!(
                error.to_string().contains("Decimal conversion overflow"),
                "{id}: {error}"
            );
            continue;
        }
        let result = risk.unwrap();
        let coupon = result.get_measures()["pv_float"];
        assert!(
            (coupon - row["pv_float"].as_f64().unwrap()).abs() < row["tolerance"].as_f64().unwrap(),
            "{id}: {coupon}"
        );
        assert!(
            (result.value.amount() - row["price"].as_f64().unwrap()).abs() < 2e-10,
            "{id}"
        );
        if id == "flat" {
            for (key, expected) in metrics {
                let value = result.get_measures()[key.as_str()];
                let target = expected.as_f64().unwrap();
                if target == 0.0 {
                    assert_eq!(value, 0.0, "{key}");
                } else if key == "dv01" {
                    // The parallel difference subtracts two net PVs near USD -100,000.
                    assert!((value - target).abs() < 4e-11, "{key}: {value}");
                } else {
                    assert!((value - target).abs() < 2e-12, "{key}: {value}");
                }
            }
        }
    }

    // Independently exercise Core's continuous bump operations through
    // the ordinary floating-leg price. The analytic DV01 is checked above.
    let base = market_for(&markets["base"]);
    let flat = market_for(&markets["flat"]);
    let disc = |spec| MarketDataTarget::DiscountCurve("USD-DISC".into()).into_bump(spec);
    let fwd = |spec| MarketDataTarget::ForwardCurve("USD-TERM".into()).into_bump(spec);
    for (direction, bp) in [("up", 1.0), ("down", -1.0)] {
        let parallel = BumpSpec::parallel_bp(bp);
        let three = BumpSpec::triangular_key_rate_bucket_bp(None, 0.25, Some(0.5), bp);
        let six = BumpSpec::triangular_key_rate_bucket_bp(Some(0.25), 0.5, Some(1.0), bp);
        for (scope, bumps) in [
            ("parallel", vec![disc(parallel), fwd(parallel)]),
            ("forward_3m", vec![fwd(three)]),
            ("forward_6m", vec![fwd(six)]),
            ("discount_6m", vec![disc(six)]),
        ] {
            let id = format!("{scope}_{direction}");
            for (source, reference, rejected) in [
                (
                    &base,
                    &markets[&id]["continuous_float"],
                    markets[&id]["unadmitted_rate"].is_number(),
                ),
                (&flat, &controls["flat_shock_pv_float"][&id], false),
            ] {
                let market = source.bump(bumps.clone()).unwrap();
                if rejected {
                    let error = swap
                        .price_with_metrics(
                            &market,
                            as_of,
                            &[MetricId::PvFloat],
                            PricingOptions::default(),
                        )
                        .unwrap_err();
                    assert!(
                        error.to_string().contains("Decimal conversion overflow"),
                        "{id}: {error}"
                    );
                    continue;
                }
                let result = swap
                    .price_with_metrics(
                        &market,
                        as_of,
                        &[MetricId::PvFloat],
                        PricingOptions::default(),
                    )
                    .unwrap();
                let coupon = result.get_measures()["pv_float"];
                let target = reference.as_f64().unwrap();
                // Each shocked factor rounds before division, costing up to
                // a few binary64 units at a notional of USD 10 million.
                let limit = if scope == "discount_6m" { 2e-23 } else { 6e-9 };
                assert!((coupon - target).abs() < limit, "{id}: {coupon}");
            }
        }
    }
}
