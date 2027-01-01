//! Ordered market shocks, atomic failures and restoration of temporary bumps.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::bumps::{
    BumpMode, BumpSpec, BumpType, BumpUnits, MarketBump, MarketDataTarget,
};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{InflationIndex, MarketScalar};
use finstack_quant_core::market_data::surfaces::VolSurface;
use finstack_quant_core::market_data::term_structures::{
    DiscountCurve, ForwardCurve, InflationCurve,
};
use finstack_quant_core::math::interp::InterpStyle;
use finstack_quant_core::types::CurveId;
use std::sync::Arc;
use time::Month;

fn as_of() -> Date {
    Date::from_calendar_date(2025, Month::January, 1).expect("valid date")
}

fn surface_spec(value: f64) -> BumpSpec {
    BumpSpec {
        mode: BumpMode::Additive,
        units: BumpUnits::Fraction,
        value,
        bump_type: BumpType::Parallel,
    }
}

#[test]
fn ordered_bumps_compose_repeated_scalar_targets() {
    let context =
        MarketContext::new().insert_price("SPOT", MarketScalar::unitless(100.0).expect("100"));
    let bumped = context
        .bump([1.1, 1.2].map(|factor| {
            MarketDataTarget::UnitlessScalar(CurveId::new("SPOT"))
                .into_bump(BumpSpec::multiplier(factor))
        }))
        .expect("ordered scalar bumps");
    let Some(value) = bumped.get_price("SPOT").expect("spot").get_unitless() else {
        panic!("unitless spot");
    };
    assert!((value - 132.0).abs() < 1e-12);
    assert_eq!(
        context.get_price("SPOT").ok(),
        Some(&MarketScalar::unitless(100.0).expect("100"))
    );

    let failed = context.bump([
        MarketDataTarget::UnitlessScalar(CurveId::new("SPOT")).into_bump(BumpSpec::multiplier(1.1)),
        MarketDataTarget::UnitlessScalar(CurveId::new("SPOT"))
            .into_bump(BumpSpec::multiplier(f64::NAN)),
    ]);
    assert!(failed.is_err());
    assert_eq!(
        context.get_price("SPOT").ok(),
        Some(&MarketScalar::unitless(100.0).expect("100"))
    );
}

#[test]
fn ordered_bumps_compose_mixed_bucket_and_parallel_shocks_to_one_curve() {
    let context = MarketContext::new()
        .insert(
            DiscountCurve::flat(
                "USD",
                as_of(),
                0.05,
                finstack_quant_core::dates::DayCount::Act365F,
            )
            .expect("flat discount curve"),
        )
        .expect("insert market curve");
    let bumps = [
        BumpSpec::parallel_bp(10.0),
        BumpSpec::triangular_key_rate_bucket_bp(Some(3.0), 5.0, Some(7.0), 20.0),
        BumpSpec::parallel_bp(-4.0),
    ]
    .map(|spec| MarketDataTarget::DiscountCurve(CurveId::new("USD")).into_bump(spec));
    let batched = context.bump(bumps.clone()).expect("composed curve shocks");
    let sequential = bumps.into_iter().fold(context.clone(), |market, bump| {
        market.bump([bump]).expect("single curve shock")
    });
    let original = context.get_discount("USD").expect("original curve");
    let batched = batched.get_discount("USD").expect("batched curve");
    let sequential = sequential.get_discount("USD").expect("sequential curve");
    // Decimal continuous discount controls at 5% and after a 6 bp parallel
    // plus a 20 bp five-year triangular shock. Allow rounding from sequential shocks.
    for (time, original_df, expected) in [
        (1.0, 0.951229424500714, 0.9506588580330708),
        (3.0, 0.8607079764250578, 0.8591600955781827),
        (4.0, 0.8187307530779818, 0.8135076081503736),
        (5.0, 0.7788007830714049, 0.7687418973111603),
        (6.0, 0.7408182206817179, 0.7337403936903597),
        (7.0, 0.7046880897187134, 0.7017346063984865),
        (10.0, 0.6065306597126334, 0.6029023715038421),
    ] {
        let orig_df = original.df(time).expect("orig df");
        let batch_df = batched.df(time).expect("batch df");
        let seq_df = sequential.df(time).expect("seq df");
        assert!((seq_df - expected).abs() < 1e-14);
        assert!((batch_df - expected).abs() < 1e-14);
        assert!((batch_df - seq_df).abs() < 1e-14);
        assert!((orig_df - original_df).abs() < 1e-14);
    }
}

#[test]
fn ordered_bumps_preserve_mixed_surface_operations() {
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
    };
    let surface = VolSurface::builder("VOL")
        .expiries(&[1.0, 2.0])
        .secondary_values(&[90.0, 100.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .row(&[0.2, 0.2])
        .row(&[0.2, 0.2])
        .build()
        .expect("surface");
    let context = MarketContext::new().insert_surface(surface);
    let additive = MarketDataTarget::VolSurface(CurveId::new("VOL")).into_bump(surface_spec(0.1));
    let relative = MarketBump::VolBucketPct {
        vol_surface_id: CurveId::new("VOL"),
        expiries: None,
        secondary_values: None,
        pct: 50.0,
    };
    let add_then_scale = context
        .bump([additive.clone(), relative.clone()])
        .expect("bumps");
    let scale_then_add = context.bump([relative, additive]).expect("bumps");
    for value in add_then_scale.get_surface("VOL").expect("surface").vols() {
        assert!((*value - 0.45).abs() < 1e-12);
    }
    for value in scale_then_add.get_surface("VOL").expect("surface").vols() {
        assert!((*value - 0.4).abs() < 1e-12);
    }
}

#[test]
fn inflation_curve_bump_preserves_realized_same_id_index() {
    use finstack_quant_core::market_data::scalars::InflationObservation;

    let jan = time::macros::date!(2024 - 01 - 01);
    let feb = time::macros::date!(2024 - 02 - 01);
    let cutoff = time::macros::date!(2025 - 01 - 01);
    let index = InflationIndex::new(
        "US-CPI",
        vec![
            InflationObservation {
                reference_month: jan,
                value: 300.0,
                available_on: feb,
            },
            InflationObservation {
                reference_month: feb,
                value: 306.0,
                available_on: time::macros::date!(2024 - 03 - 12),
            },
        ],
        super::test_helpers::sample_cpi_series(),
        cutoff,
    )
    .expect("inflation index");
    let curve = InflationCurve::builder("US-CPI")
        .series(super::test_helpers::sample_cpi_series())
        .base_date(as_of())
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 300.0), (1.0, 306.0)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .expect("inflation curve");
    let context = MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .insert_inflation_index(index);

    let bumped = context
        .bump([MarketDataTarget::InflationCurve(CurveId::new("US-CPI"))
            .into_bump(BumpSpec::inflation_shift_pct(0.01))])
        .expect("inflation market bump");
    assert!(
        bumped
            .get_inflation_curve("US-CPI")
            .expect("curve")
            .cpi(1.0)
            .expect("cpi")
            > 306.0
    );
    assert_eq!(
        bumped
            .get_inflation_index("US-CPI")
            .expect("index")
            .get_observation(feb)
            .expect("CPI")
            .value,
        306.0
    );
}

#[test]
fn inflation_curve_key_rate_bump_preserves_interp_and_extrapolation() {
    let curve = InflationCurve::builder("US-CPI")
        .series(super::test_helpers::sample_cpi_series())
        .base_date(as_of())
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 300.0), (1.0, 306.0), (2.0, 312.0)])
        .interp(InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .expect("inflation curve");
    let bumped = MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .bump([
            MarketDataTarget::InflationCurve(CurveId::new("US-CPI")).into_bump(
                BumpSpec::triangular_key_rate_bucket_bp(Some(0.0), 1.0, Some(2.0), 10.0),
            ),
        ])
        .expect("inflation curve key-rate bump");

    let rebuilt = bumped.get_inflation_curve("US-CPI").expect("bumped curve");
    assert_eq!(rebuilt.interp_style(), InterpStyle::Linear);
    assert_eq!(
        rebuilt.extrapolation(),
        finstack_quant_core::math::interp::ExtrapolationPolicy::Flat
    );
    assert_eq!(rebuilt.id().as_str(), "US-CPI");
}

#[test]
fn inflation_curve_bump_preserves_extrapolation_policy() {
    let curve = InflationCurve::builder("US-CPI")
        .series(super::test_helpers::sample_cpi_series())
        .base_date(as_of())
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .knots([(0.0, 300.0), (1.0, 306.0)])
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()
        .expect("inflation curve");
    let bumped = MarketContext::new()
        .insert(curve)
        .expect("insert market curve")
        .bump([MarketDataTarget::InflationCurve(CurveId::new("US-CPI"))
            .into_bump(BumpSpec::inflation_shift_pct(0.01))])
        .expect("inflation curve bump");

    assert_eq!(
        bumped
            .get_inflation_curve("US-CPI")
            .expect("bumped curve")
            .extrapolation(),
        finstack_quant_core::math::interp::ExtrapolationPolicy::Flat
    );
}

#[test]
fn nested_scratch_failure_keeps_the_outer_restore_point() {
    let mut ctx = MarketContext::new().insert_price("SPOT", MarketScalar::unitless(100.).unwrap());
    let outer = ctx
        .apply_price_bump_fraction_in_place("SPOT", 0.25)
        .unwrap();
    let inner = ctx
        .apply_price_bump_fraction_in_place("SPOT", -0.5)
        .unwrap();
    assert!(
        ctx.apply_price_bump_fraction_in_place("SPOT", f64::NAN)
            .is_err()
    );
    assert_eq!(ctx.get_price("SPOT").unwrap().get_unitless(), Some(62.5));
    ctx.revert_scratch_bump(inner).unwrap();
    assert_eq!(ctx.get_price("SPOT").unwrap().get_unitless(), Some(125.));
    ctx.revert_scratch_bump(outer).unwrap();
    assert_eq!(ctx.get_price("SPOT").unwrap().get_unitless(), Some(100.));
}

#[test]
fn scratch_tokens_reject_foreign_and_out_of_order_restoration_atomically() {
    let mut ctx = MarketContext::new().insert_price("SPOT", MarketScalar::unitless(100.).unwrap());
    let mut other = ctx.clone();
    let foreign = other
        .apply_price_bump_fraction_in_place("SPOT", 0.5)
        .unwrap();
    let outer = ctx
        .apply_price_bump_fraction_in_place("SPOT", 0.25)
        .unwrap();
    assert!(ctx.revert_scratch_bump(foreign).is_err());
    assert_eq!(ctx.get_price("SPOT").unwrap().get_unitless(), Some(125.));
    let inner = ctx
        .apply_price_bump_fraction_in_place("SPOT", -0.5)
        .unwrap();
    assert!(ctx.revert_scratch_bump(outer).is_err());
    assert_eq!(ctx.get_price("SPOT").unwrap().get_unitless(), Some(62.5));
    ctx.revert_scratch_bump(inner).unwrap();
    assert_eq!(ctx.get_price("SPOT").unwrap().get_unitless(), Some(125.));
}

#[test]
fn scratch_price_bump_restores_original_value() {
    let mut ctx =
        MarketContext::new().insert_price("SPOT", MarketScalar::unitless(100.0).expect("100"));

    let token = ctx
        .apply_price_bump_fraction_in_place("SPOT", 0.01)
        .expect("price bump");
    let bumped = ctx.get_price("SPOT").expect("bumped spot");
    match bumped.get_unitless() {
        Some(v) => assert!((v - 101.0).abs() < 1e-12),
        None => panic!("expected unitless price"),
    }

    ctx.revert_scratch_bump(token).expect("revert");
    let restored = ctx.get_price("SPOT").expect("restored spot");
    match restored.get_unitless() {
        Some(v) => assert!((v - 100.0).abs() < 1e-12),
        None => panic!("expected unitless price"),
    }
}

#[test]
fn failed_price_bump_is_atomic_for_non_finite_percentages() {
    for invalid in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let mut ctx =
            MarketContext::new().insert_price("SPOT", MarketScalar::unitless(100.0).expect("100"));

        let Err(error) = ctx.apply_price_bump_fraction_in_place("SPOT", invalid) else {
            panic!("non-finite price bump must fail");
        };

        assert!(error.to_string().contains("finite"));
        match ctx
            .get_price("SPOT")
            .expect("unchanged spot")
            .get_unitless()
        {
            Some(value) => assert_eq!(value.to_bits(), 100.0f64.to_bits()),
            None => panic!("expected unitless price"),
        }
    }
}

#[test]
fn scratch_money_bump_preserves_decimal_precision_and_zero_identity() {
    let original =
        finstack_quant_core::money::Money::from_decimal_str("1.0000000000000001", Currency::USD)
            .expect("exact price");
    let mut ctx = MarketContext::new().insert_price("SPOT", MarketScalar::price(original));
    for (percentage, expected) in [(0.0, "1.0000000000000001"), (0.01, "1.010000000000000101")] {
        let token = ctx
            .apply_price_bump_fraction_in_place("SPOT", percentage)
            .expect("checked bump");
        let Some(actual) = ctx.get_price("SPOT").expect("price").get_price() else {
            panic!("expected Money price");
        };
        assert_eq!(
            actual.amount_decimal(),
            finstack_quant_core::money::Money::from_decimal_str(expected, Currency::USD)
                .expect("expected exact price")
                .amount_decimal()
        );
        ctx.revert_scratch_bump(token).expect("restore");
        let Some(restored) = ctx.get_price("SPOT").expect("price").get_price() else {
            panic!("expected Money price");
        };
        assert_eq!(restored.amount_decimal(), original.amount_decimal());
    }
}

#[test]
fn overflowing_scratch_price_bumps_leave_the_original_price_unchanged() {
    for original in [
        MarketScalar::unitless(f64::MAX).expect("max"),
        MarketScalar::price(
            finstack_quant_core::money::Money::from_decimal_str(
                "10000000000000000000000000000",
                Currency::USD,
            )
            .expect("representable price"),
        ),
    ] {
        let mut ctx = MarketContext::new().insert_price("SPOT", original.clone());
        assert!(ctx.apply_price_bump_fraction_in_place("SPOT", 9.0).is_err());
        let current = ctx.get_price("SPOT").expect("price");
        match (
            current.get_unitless(),
            current.get_price(),
            original.get_unitless(),
            original.get_price(),
        ) {
            (Some(actual), None, Some(expected), None) => {
                assert_eq!(actual.to_bits(), expected.to_bits());
            }
            (None, Some(actual), None, Some(expected)) => {
                assert_eq!(actual.amount_decimal(), expected.amount_decimal());
            }
            _ => panic!("price variant changed after a failed bump"),
        }
    }
}

#[test]
fn scratch_surface_bump_restores_original_surface() {
    use finstack_quant_core::market_data::surfaces::{
        VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
    };
    let surface = VolSurface::from_grid(
        "VOL",
        &[0.5, 1.0],
        &[90.0, 100.0],
        &[0.2; 4],
        VolGridOpts {
            secondary_axis: VolSurfaceAxis::Strike,
            quote_type: VolQuoteType::BlackLognormal,
            interpolation_mode: VolInterpolationMode::Vol,
        },
        None,
    )
    .expect("surface");
    let mut ctx = MarketContext::new().insert_surface(surface);

    let token = ctx
        .apply_surface_bump_in_place("VOL", surface_spec(0.01))
        .expect("surface bump");
    let bumped = ctx.get_surface("VOL").expect("bumped surface");
    assert!((bumped.vols()[0] - 0.21).abs() < 1e-12);

    let point = ctx
        .apply_surface_point_absolute_bump_in_place("VOL", 0.5, 90.0, 0.02)
        .expect("point bump");
    let grid = ctx.get_surface("VOL").expect("point-bumped surface");
    assert!((grid.vols()[0] - 0.23).abs() < 1e-12);
    assert_eq!(&grid.vols()[1..], &bumped.vols()[1..]);

    ctx.revert_scratch_bump(point).expect("revert point");
    assert!(Arc::ptr_eq(
        &ctx.get_surface("VOL").expect("restored grid"),
        &bumped
    ));

    ctx.revert_scratch_bump(token).expect("revert");
    let restored = ctx.get_surface("VOL").expect("restored surface");
    assert!((restored.vols()[0] - 0.2).abs() < 1e-12);
}
#[test]
fn scratch_curve_bump_restores_original_curve() {
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of())
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .knots([(0.0, 1.0), (5.0, 0.85)])
        .build()
        .expect("curve");
    let mut ctx = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");

    let original = ctx.get_discount("USD-OIS").expect("original curve");
    let token = ctx
        .apply_curve_bump_in_place(&CurveId::from("USD-OIS"), BumpSpec::parallel_bp(1.0))
        .expect("curve bump");
    let bumped_zero = ctx
        .get_discount("USD-OIS")
        .expect("bumped curve")
        .zero_rate(5.0, finstack_quant_core::math::Compounding::Continuous)
        .expect("bumped zero");

    ctx.revert_scratch_bump(token).expect("revert");
    assert!(Arc::ptr_eq(
        &ctx.get_discount("USD-OIS").expect("restored curve"),
        &original
    ));
    let restored_zero = ctx
        .get_discount("USD-OIS")
        .expect("restored curve")
        .zero_rate(5.0, finstack_quant_core::math::Compounding::Continuous)
        .expect("restored zero");

    assert!(
        (bumped_zero - restored_zero).abs() > 1e-9,
        "bump should change the curve before restore"
    );
    assert!(
        (restored_zero - 0.03250378589955498).abs() < 1e-12,
        "restored curve should match original"
    );
}

#[test]
fn curve_bump_shares_every_other_curve_with_the_original_context() {
    let ids = ["USD-OIS", "EUR-OIS", "GBP-OIS"];
    let mut ctx = MarketContext::new();
    for id in ids {
        let curve = DiscountCurve::builder(id)
            .base_date(as_of())
            .day_count(finstack_quant_core::dates::DayCount::Act365F)
            .interp(InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .knots([(0.0, 1.0), (5.0, 0.85)])
            .build()
            .expect("curve");
        ctx.insert_mut(curve).expect("insert market curve");
    }

    let bumped = ctx
        .bump([MarketDataTarget::DiscountCurve(CurveId::from("EUR-OIS"))
            .into_bump(BumpSpec::parallel_bp(1.0))])
        .expect("curve bump");

    for id in ids {
        assert_eq!(
            Arc::ptr_eq(
                &ctx.get_discount(id).expect("original curve"),
                &bumped.get_discount(id).expect("curve after the bump"),
            ),
            id != "EUR-OIS",
            "{id}"
        );
    }
}

#[test]
fn failed_scratch_and_copy_bumps_leave_live_curves_unchanged() {
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of())
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .knots([(0.0, 1.0), (5.0, 0.85)])
        .build()
        .expect("discount curve");
    let forward = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(as_of())
        .day_count(finstack_quant_core::dates::DayCount::Act360)
        .interp(InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .knots([(0.0, 1.0), (5.0, 0.84)])
        .build()
        .expect("forward curve");
    let mut scratch = MarketContext::new()
        .insert(discount)
        .expect("insert market curve")
        .insert(forward)
        .expect("insert market curve");
    let discount_before = scratch
        .get_discount("USD-OIS")
        .expect("discount")
        .zero_rate(5.0, finstack_quant_core::math::Compounding::Continuous)
        .expect("zero rate");
    let forward_before = scratch
        .get_forward("USD-SOFR-3M")
        .expect("forward")
        .df(5.0)
        .expect("factor");

    assert!(
        scratch
            .apply_curve_bump_in_place(
                &CurveId::from("USD-SOFR-3M"),
                BumpSpec::parallel_bp(f64::NAN),
            )
            .is_err()
    );
    assert_eq!(
        scratch
            .get_forward("USD-SOFR-3M")
            .expect("forward")
            .df(5.0)
            .expect("factor")
            .to_bits(),
        forward_before.to_bits()
    );

    assert!(
        scratch
            .bump([
                MarketDataTarget::DiscountCurve(CurveId::from("USD-OIS"))
                    .into_bump(BumpSpec::parallel_bp(1.0)),
                MarketDataTarget::ForwardCurve(CurveId::from("USD-SOFR-3M"))
                    .into_bump(BumpSpec::parallel_bp(f64::INFINITY)),
            ])
            .is_err()
    );
    assert_eq!(
        scratch
            .get_discount("USD-OIS")
            .expect("discount")
            .zero_rate(5.0, finstack_quant_core::math::Compounding::Continuous)
            .expect("zero rate")
            .to_bits(),
        discount_before.to_bits()
    );
    assert_eq!(
        scratch
            .get_forward("USD-SOFR-3M")
            .expect("forward")
            .df(5.0)
            .expect("factor")
            .to_bits(),
        forward_before.to_bits()
    );
}

#[test]
fn missing_curve_bumps_report_the_first_missing_id_in_caller_order() {
    let discount = DiscountCurve::builder("USD-OIS")
        .base_date(as_of())
        .knots([(0.0, 1.0), (5.0, 0.85)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let market = MarketContext::new()
        .insert(discount)
        .expect("insert market curve");
    // Several missing ids in an order unrelated to their hash order; the
    // error must name the first one the caller passed, on every target.
    let ids = [
        "ZZ-MISSING",
        "AA-MISSING",
        "MM-MISSING",
        "QQ-MISSING",
        "BB-MISSING",
    ];
    let bumps = std::iter::once(
        MarketDataTarget::DiscountCurve(CurveId::from("USD-OIS"))
            .into_bump(BumpSpec::parallel_bp(1.0)),
    )
    .chain(ids.iter().map(|id| {
        MarketDataTarget::DiscountCurve(CurveId::from(*id)).into_bump(BumpSpec::parallel_bp(1.0))
    }));
    let err = market.bump(bumps).expect_err("missing curves must fail");
    assert!(
        err.to_string().contains("ZZ-MISSING"),
        "expected the first missing id, got {err}"
    );
}

#[test]
fn namespace_local_vol_ids_coexist_and_typed_bumps_isolate_stores() {
    use finstack_quant_core::contract::LoadLimits;
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    use finstack_quant_core::market_data::surfaces::{
        FxDeltaVolSurface, SabrParameterData, VolCube,
    };

    let surface = {
        use finstack_quant_core::market_data::surfaces::{
            VolGridOpts, VolInterpolationMode, VolQuoteType, VolSurfaceAxis,
        };
        VolSurface::from_grid(
            "SHARED-ID",
            &[1.0],
            &[100.0],
            &[0.2],
            VolGridOpts {
                secondary_axis: VolSurfaceAxis::Strike,
                quote_type: VolQuoteType::BlackLognormal,
                interpolation_mode: VolInterpolationMode::Vol,
            },
            None,
        )
        .expect("surface")
    };
    let sabr = SabrParameterData::new(0.2, 0.5, 0.3, -0.2, None).expect("sabr");
    let cube = VolCube::from_grid("SHARED-ID", &[1.0], &[5.0], &[sabr], &[0.03]).expect("cube");
    let pair = finstack_quant_core::money::fx::CurrencyPair::new(
        finstack_quant_core::currency::Currency::EUR,
        finstack_quant_core::currency::Currency::USD,
    )
    .expect("valid pair");
    let fx_delta = FxDeltaVolSurface::from_params(
        finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
            id: "SHARED-ID".into(),
            pair,
            expiries: vec![1.0],
            atm_vols: vec![0.09],
            rr_25d: vec![0.01],
            bf_25d: vec![0.005],
            rr_10d: None,
            bf_10d: None,
            expiry_clock: None,
        },
    )
    .expect("fx delta surface");
    let curve = DiscountCurve::flat(
        "SHARED-ID",
        as_of(),
        0.04,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("discount");
    let series = ScalarTimeSeries::new(
        "SHARED-ID",
        vec![(as_of(), 1.0)],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("scalar time series");

    let multi = MarketContext::new()
        .insert_surface(surface)
        .insert_vol_cube(cube)
        .insert_fx_delta_vol_surface(fx_delta)
        .insert(curve)
        .expect("curve collection is distinct")
        .insert_price("SHARED-ID", MarketScalar::unitless(1.0).expect("1.0"))
        .insert_series(series);
    assert!(multi.get_surface("SHARED-ID").is_ok());
    assert!(multi.get_vol_cube("SHARED-ID").is_ok());
    assert!(multi.get_fx_delta_vol_surface("SHARED-ID").is_ok());
    assert!(multi.get_discount("SHARED-ID").is_ok());
    assert!(multi.get_price("SHARED-ID").is_ok());
    assert!(multi.get_series("SHARED-ID").is_ok());

    // Typed bumps target only their declared store and leave sibling stores unchanged.
    let bumped = multi
        .bump([
            MarketDataTarget::DiscountCurve(CurveId::new("SHARED-ID"))
                .into_bump(BumpSpec::parallel_bp(10.0)),
            MarketDataTarget::UnitlessScalar(CurveId::new("SHARED-ID"))
                .into_bump(BumpSpec::multiplier(2.0)),
            MarketDataTarget::VolSurface(CurveId::new("SHARED-ID")).into_bump(surface_spec(0.05)),
        ])
        .expect("typed bumps on shared id succeed cleanly");
    assert!(
        (bumped
            .get_discount("SHARED-ID")
            .expect("discount")
            .zero_rate(1.0, finstack_quant_core::math::Compounding::Continuous)
            .expect("zero rate")
            - 0.041)
            .abs()
            < 1e-6
    );
    assert_eq!(
        bumped
            .get_price("SHARED-ID")
            .expect("scalar")
            .get_unitless(),
        Some(2.0)
    );
    assert!((bumped.get_surface("SHARED-ID").expect("surface").vols()[0] - 0.25).abs() < 1e-12);
    assert!(bumped.get_vol_cube("SHARED-ID").is_ok());
    assert!(bumped.get_fx_delta_vol_surface("SHARED-ID").is_ok());
    assert_eq!(
        bumped
            .get_series("SHARED-ID")
            .expect("series")
            .get_value(as_of())
            .expect("value"),
        1.0
    );

    // Persisted state also permits the same ID across vol namespaces.
    let bytes = serde_json::to_vec(&multi).expect("serialize state");
    let (restored, _report) = MarketContext::from_state_slice(&bytes, &LoadLimits::default())
        .expect("namespace-local vol IDs deserialize cleanly");
    assert!(restored.get_surface("SHARED-ID").is_ok());
    assert!(restored.get_vol_cube("SHARED-ID").is_ok());
    assert!(restored.get_fx_delta_vol_surface("SHARED-ID").is_ok());
}

#[test]
fn vol_cube_and_fx_delta_surface_bumps_fail_closed_naming_registry_kind() {
    use finstack_quant_core::market_data::surfaces::{
        FxDeltaVolSurface, SabrParameterData, VolCube,
    };
    use finstack_quant_core::money::fx::CurrencyPair;

    let sabr = SabrParameterData::new(0.2, 0.5, 0.3, -0.2, None).expect("sabr");
    let cube = VolCube::from_grid("CUBE-VOL", &[1.0], &[5.0], &[sabr], &[0.03]).expect("cube");
    let pair = CurrencyPair::new(
        finstack_quant_core::currency::Currency::EUR,
        finstack_quant_core::currency::Currency::USD,
    )
    .expect("valid pair");
    let fx_delta = FxDeltaVolSurface::from_params(
        finstack_quant_core::market_data::surfaces::FxDeltaVolSurfaceParams {
            id: "FXD-VOL".into(),
            pair,
            expiries: vec![1.0],
            atm_vols: vec![0.09],
            rr_25d: vec![0.01],
            bf_25d: vec![0.005],
            rr_10d: None,
            bf_10d: None,
            expiry_clock: None,
        },
    )
    .expect("fx delta surface");
    let mut ctx = MarketContext::new()
        .insert_vol_cube(cube)
        .insert_fx_delta_vol_surface(fx_delta);

    for (id, expected_kind) in [("CUBE-VOL", "VolCube"), ("FXD-VOL", "FxDeltaVolSurface")] {
        let Err(err_surface) = ctx.apply_surface_bump_in_place(id, surface_spec(0.01)) else {
            panic!("surface bump must fail closed");
        };
        assert!(err_surface.to_string().contains(expected_kind));

        let Err(err_point) = ctx.apply_surface_point_absolute_bump_in_place(id, 1.0, 0.03, 0.01)
        else {
            panic!("point bump must fail closed");
        };
        assert!(err_point.to_string().contains(expected_kind));

        let err_bucket = ctx
            .bump([MarketBump::VolBucketPct {
                vol_surface_id: CurveId::new(id),
                expiries: None,
                secondary_values: None,
                pct: 10.0,
            }])
            .expect_err("bucket bump must fail closed");
        assert!(err_bucket.to_string().contains(expected_kind));

        let err_curve = ctx
            .bump([MarketDataTarget::VolSurface(CurveId::new(id)).into_bump(surface_spec(0.01))])
            .expect_err("curve/surface bump must fail closed");
        assert!(err_curve.to_string().contains(expected_kind));
    }
}

#[test]
fn price_bump_fraction_rejects_non_positive_shocked_multipliers_atomically() {
    for invalid in [-1.0, -1.5] {
        let mut ctx =
            MarketContext::new().insert_price("SPOT", MarketScalar::unitless(100.0).expect("100"));
        let Err(err) = ctx.apply_price_bump_fraction_in_place("SPOT", invalid) else {
            panic!("non-positive multiplier must fail");
        };
        assert!(err.to_string().contains("1.0 + bump_fraction > 0"));
        let Some(value) = ctx.get_price("SPOT").expect("spot").get_unitless() else {
            panic!("expected unitless spot");
        };
        assert_eq!(value.to_bits(), 100.0f64.to_bits());
    }
}

#[test]
fn credit_index_rebind_and_negative_roll_forward_fail_atomically() {
    use finstack_quant_core::market_data::term_structures::{
        BaseCorrelationCurve, CreditIndexData, HazardCurve,
    };

    let hazard = HazardCurve::builder("CDX-HZD")
        .base_date(as_of())
        .recovery_rate(0.4)
        .knots([(1.0, 0.01), (5.0, 0.015)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .build()
        .expect("hazard");
    let corr = BaseCorrelationCurve::builder("CDX-CORR")
        .knots([(3.0, 0.2), (10.0, 0.45)])
        .build()
        .expect("base correlation");
    let index = CreditIndexData::builder()
        .homogeneous(125, 0.4)
        .index_credit_curve(Arc::new(hazard.clone()))
        .base_correlation_curve(Arc::new(corr.clone()))
        .build()
        .expect("credit index");

    let mut ctx = MarketContext::new()
        .insert(hazard)
        .expect("insert market curve")
        .insert(corr)
        .expect("insert market curve")
        .insert_credit_index("CDX-IG", index)
        .expect("insert credit index");

    let replacement_discount = DiscountCurve::flat(
        "CDX-HZD",
        as_of(),
        0.03,
        finstack_quant_core::dates::DayCount::Act365F,
    )
    .expect("discount curve");
    let err = ctx
        .insert_mut(replacement_discount)
        .expect_err("replacing referenced hazard curve with discount curve must fail");
    assert!(err.to_string().contains("CDX-HZD"));
    assert!(ctx.get_hazard("CDX-HZD").is_ok());
    assert!(ctx.get_credit_index("CDX-IG").is_ok());

    let roll_err = ctx
        .condition(as_of() - time::Duration::days(1))
        .expect_err("conditioning before source_base_date must fail");
    assert!(!roll_err.to_string().is_empty());
}
