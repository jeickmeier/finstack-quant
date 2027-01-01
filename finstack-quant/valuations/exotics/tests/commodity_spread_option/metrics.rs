//! Metrics tests for commodity spread options.
//!
//! Exercises the registered-but-previously-untested metric calculators:
//! `Delta` (leg-1 forward sensitivity), `Vega`, `Dv01`, and `BucketedDv01`.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::{CurveId, InstrumentId};
use finstack_quant_models::types::OptionType;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::{MetricContext, MetricId};
use finstack_quant_valuations_exotics::EXOTICS;
use finstack_quant_valuations_exotics::commodity::commodity_spread_option::CommoditySpreadOption;
use finstack_quant_valuations_test_support::commodity_curves::flat_price_curve;
use finstack_quant_valuations_test_support::date::date;
use finstack_quant_valuations_test_support::discount_forward_curves::flat_discount_with_tenor;
use finstack_quant_valuations_test_support::volatility::flat_vol_surface;
use std::sync::Arc;

/// Build an ITM commodity spread call (F1 > F2, small strike) plus its market.
/// Two price curves (LEG1-FWD, LEG2-FWD), two vol surfaces (LEG1-VOL,
/// LEG2-VOL), and a discount curve.
fn spread_call() -> (CommoditySpreadOption, MarketContext, Date) {
    let as_of = date(2025, 1, 1);
    let expiry = date(2025, 7, 1);

    let leg1_fwd = flat_price_curve(
        "LEG1-FWD",
        as_of,
        100.0,
        finstack_quant_core::dates::DayCount::Act365F,
    );
    let leg2_fwd = flat_price_curve(
        "LEG2-FWD",
        as_of,
        80.0,
        finstack_quant_core::dates::DayCount::Act365F,
    );
    let leg1_vol = flat_vol_surface(
        "LEG1-VOL",
        &[0.25, 1.0, 2.0],
        &[50.0, 100.0, 150.0],
        0.30,
        None,
    );
    let leg2_vol = flat_vol_surface(
        "LEG2-VOL",
        &[0.25, 1.0, 2.0],
        &[50.0, 100.0, 150.0],
        0.30,
        None,
    );
    let discount_curve = flat_discount_with_tenor("USD-OIS", as_of, 0.03, 2.0);

    let market = MarketContext::new()
        .insert(leg1_fwd)
        .expect("insert market curve")
        .insert(leg2_fwd)
        .expect("insert market curve")
        .insert_surface(leg1_vol)
        .insert_surface(leg2_vol)
        .insert(discount_curve)
        .expect("insert market curve");

    let option = CommoditySpreadOption::builder()
        .id(InstrumentId::new("SPREAD-METRICS"))
        .currency(Currency::USD)
        .option_type(OptionType::Call)
        .expiry(expiry)
        .strike(5.0)
        .quantity(1.0)
        .leg1_forward_curve_id(CurveId::new("LEG1-FWD"))
        .leg2_forward_curve_id(CurveId::new("LEG2-FWD"))
        .leg1_vol_surface_id(CurveId::new("LEG1-VOL"))
        .leg2_vol_surface_id(CurveId::new("LEG2-VOL"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .correlation(0.3)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .position(finstack_quant_valuations_core::instruments::Position::Long)
        .build()
        .expect("should build");
    (option, market, as_of)
}

/// `Delta` (leg-1 forward sensitivity) and `Vega` are registered but were
/// previously unexercised. For a long call on F1 - F2, the leg-1 delta is
/// positive (observed > 0) and vega is positive.
#[test]
fn test_commodity_spread_option_delta_and_vega() -> finstack_quant_core::Result<()> {
    let registry = EXOTICS.metrics();
    let (option, market, as_of) = spread_call();
    let pv = option.value(&market, as_of)?;
    let mut ctx = MetricContext::new(
        Arc::new(option),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    let leg1 = MetricId::custom("delta::leg1");
    let leg2 = MetricId::custom("delta::leg2");
    let res = registry.compute(&[leg1.clone(), leg2.clone(), MetricId::Vega], &mut ctx)?;
    let delta1 = *res.get(&leg1).expect("delta::leg1");
    let delta2 = *res.get(&leg2).expect("delta::leg2");
    let vega = *res.get(&MetricId::Vega).expect("vega");

    // Bare `delta` is retired per COMMODITY-SPREAD Clause 5; explicit leg
    // deltas must have opposite signs for a long F1 - F2 call.
    assert!(
        delta1.is_finite() && delta1 > 0.0,
        "spread leg-1 delta should be positive, got {delta1}"
    );
    assert!(
        delta2.is_finite() && delta2 < 0.0,
        "spread leg-2 delta should be negative, got {delta2}"
    );
    assert!(
        vega.is_finite() && vega > 0.0,
        "long spread option vega should be positive, got {vega}"
    );

    Ok(())
}

#[test]
fn test_commodity_spread_kirk_model_key_and_domain_references() -> finstack_quant_core::Result<()> {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, PriceCurve};
    use finstack_quant_valuations_core::pricer::ModelKey;

    let (mut option, _, as_of) = spread_call();
    assert_eq!(option.default_model(), ModelKey::Kirk);

    // COMMODITY-SPREAD independent calculation:
    // F1=95, F2=80, sigma1=0.33, sigma2=0.40, rho=0.65, T=0.70, DF=0.987, Q=2000.
    // Expiry date 2025-09-14 is 255.5 days; use 255 days? Compute DF directly at exact ACT/365F.
    let expiry = as_of + time::Duration::days(255);
    let t = 255.0 / 365.0;
    let r = -(0.987_f64.ln()) / t;
    let disc = DiscountCurve::flat("USD-OIS", as_of, r, DayCount::Act365F)?;
    let p1 = PriceCurve::builder("LEG1")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 95.0), (2.0, 95.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()?;
    let p2 = PriceCurve::builder("LEG2")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 80.0), (2.0, 80.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()?;
    let opts = finstack_quant_core::market_data::surfaces::VolGridOpts {
        secondary_axis: VolSurfaceAxis::Strike,
        quote_type: VolQuoteType::BlackLognormal,
        interpolation_mode: VolInterpolationMode::Vol,
    };
    let v1 = VolSurface::from_grid("V1", &[0.1, 2.0], &[10.0, 200.0], &[0.33; 4], opts, None)?;
    let v2 = VolSurface::from_grid("V2", &[0.1, 2.0], &[10.0, 200.0], &[0.40; 4], opts, None)?;
    let market = MarketContext::new()
        .insert(disc)?
        .insert(p1)?
        .insert(p2)?
        .insert_surface(v1)
        .insert_surface(v2);

    option.leg1_forward_curve_id = finstack_quant_core::types::CurveId::new("LEG1");
    option.leg2_forward_curve_id = finstack_quant_core::types::CurveId::new("LEG2");
    option.leg1_vol_surface_id = finstack_quant_core::types::CurveId::new("V1");
    option.leg2_vol_surface_id = finstack_quant_core::types::CurveId::new("V2");
    option.discount_curve_id = finstack_quant_core::types::CurveId::new("USD-OIS");
    option.expiry = expiry;
    option.quantity = 2_000.0;
    option.correlation = 0.65;
    option.strike = 0.0;

    // F2 + K == 0.0 must fail closed (outside Kirk's lognormal domain).
    let mut bad = option.clone();
    bad.strike = -80.0;
    assert!(bad.value(&market, as_of).is_err());

    // Bare `delta` is retired per COMMODITY-SPREAD Clause 5; requesting it must fail.
    let registry = EXOTICS.metrics();
    let pv = option.value(&market, as_of)?;
    let mut ctx = MetricContext::new(
        Arc::new(option.clone()),
        Arc::new(market.clone()),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    let bare_err = registry.compute(&[MetricId::Delta], &mut ctx);
    assert!(
        bare_err.is_err(),
        "bare MetricId::Delta must be unregistered on CommoditySpreadOption"
    );

    // Zero-strike Kirk == exact Margrabe exchange option (at T = 255/365).
    // Offline Black-76 pins:
    //   rho = 0.65: sk = 0.311929479209644, call = 36_443.941598040554, put = 6_833.941598040577
    //   rho = 1.00: sk = 0.07,              call = 29_614.793937567796, put = 4.793937567787
    //   rho = -1.0: sk = 0.73,              call = 57_783.014198191362, put = 28_173.014198191377
    for (rho, expected_call, expected_put) in [
        (0.65, 36_443.941_598_040_554, 6_833.941_598_040_577),
        (1.0, 29_614.793_937_567_796, 4.793_937_567_787),
        (-1.0, 57_783.014_198_191_36, 28_173.014_198_191_377),
    ] {
        let mut call_opt = option.clone();
        call_opt.correlation = rho;
        let call_pv = call_opt.value(&market, as_of)?.amount();
        assert!(
            (call_pv - expected_call).abs() < 1e-8,
            "call rho={rho}: {call_pv} vs {expected_call}"
        );
        let mut put_opt = call_opt;
        put_opt.option_type = finstack_quant_models::types::OptionType::Put;
        let put_pv = put_opt.value(&market, as_of)?.amount();
        assert!(
            (put_pv - expected_put).abs() < 1e-8,
            "put rho={rho}: {put_pv} vs {expected_put}"
        );
    }

    // Exact cancellation boundary: sigma1 == w * sigma2 and rho == 1.0 -> sigma_kirk == 0.0 -> intrinsic.
    let v_equal =
        VolSurface::from_grid("V_EQ", &[0.1, 2.0], &[10.0, 200.0], &[0.33; 4], opts, None)?;
    let cancel_market = market.clone().insert_surface(v_equal);
    let mut cancel_opt = option.clone();
    cancel_opt.leg2_vol_surface_id = finstack_quant_core::types::CurveId::new("V_EQ");
    cancel_opt.correlation = 1.0;
    cancel_opt.strike = 0.0;
    let cancel_pv = cancel_opt.value(&cancel_market, as_of)?.amount();
    // Intrinsic = 2000 * 0.987 * (95 - 80) = 29,610.0.
    assert!(
        (cancel_pv - 29_610.0).abs() < 1e-8,
        "cancellation intrinsic={cancel_pv}"
    );

    // Tiny positive adjusted strike (F2 + K = 1e-12, previously rejected by removed 1e-10 floor).
    let mut tiny_adj = option;
    tiny_adj.strike = -80.0 + 1e-12;
    assert!(
        tiny_adj.value(&market, as_of).is_ok(),
        "F2 + K = 1e-12 must be admitted after removing KIRK_DENOM_EPSILON"
    );
    Ok(())
}

/// `Dv01` and `BucketedDv01` are registered but were previously unexercised.
/// Both must compute to finite values and the bucketed aggregate must reconcile
/// with the parallel DV01.
#[test]
fn test_commodity_spread_option_dv01_and_bucketed_dv01() -> finstack_quant_core::Result<()> {
    let registry = EXOTICS.metrics();
    let (option, market, as_of) = spread_call();
    let pv = option.value(&market, as_of)?;
    let mut ctx = MetricContext::new(
        Arc::new(option),
        Arc::new(market),
        as_of,
        pv,
        MetricContext::default_config(),
    );
    let res = registry.compute(&[MetricId::Dv01, MetricId::BucketedDv01], &mut ctx)?;
    let dv01 = *res.get(&MetricId::Dv01).expect("dv01");
    let bucketed = *res.get(&MetricId::BucketedDv01).expect("bucketed_dv01");

    assert!(dv01.is_finite(), "DV01 should be finite, got {dv01}");
    assert!(
        bucketed.is_finite(),
        "BucketedDv01 aggregate should be finite, got {bucketed}"
    );
    assert!(
        (bucketed - dv01).abs() <= 1.0 + 0.05 * dv01.abs(),
        "BucketedDv01 ({bucketed}) should reconcile with parallel DV01 ({dv01})"
    );

    Ok(())
}

#[test]
fn commodity_spread_vega_bumps_each_market_surface_once() -> finstack_quant_core::Result<()> {
    // Offline Kirk central differences, USD per vol point, F1=100, F2=80,
    // K=5, 30% vol, 0.3 correlation, Act/365F. A shared surface moves once.
    for shared_surface in [false, true] {
        for (bump, expected) in [
            (0.005, 232.71392907108748),
            (0.01, 232.67605006642043),
            (0.02, 232.52416931712287),
        ] {
            let (mut option, market, as_of) = spread_call();
            option.quantity = 1000.0;
            if shared_surface {
                option.leg2_vol_surface_id = option.leg1_vol_surface_id.clone();
            }
            option.metric_pricing_overrides = Default::default();
            option.metric_pricing_overrides =
                option.metric_pricing_overrides.with_vol_bump_decimal(bump);
            let pv = option.value(&market, as_of)?;
            let mut context = MetricContext::new(
                Arc::new(option.clone()),
                Arc::new(market),
                as_of,
                pv,
                MetricContext::default_config(),
            );
            context.set_metric_pricing_overrides(Some(option.metric_pricing_overrides));
            let actual = finstack_quant_valuations_exotics::EXOTICS
                .metrics()
                .compute(&[MetricId::Vega], &mut context)?[&MetricId::Vega];
            assert!(
                (actual - expected).abs() < 1e-8,
                "actual={actual}, expected={expected}"
            );
        }
    }
    Ok(())
}

#[test]
fn commodity_spread_leg_deltas_resample_native_atm_smile() -> finstack_quant_core::Result<()> {
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, PriceCurve};

    // COMMODITY-SPREAD independent calculation #2:
    // F1=83, F2=74, K=5, T=0.6 (219/365), DF=0.985, Q=1000, rho=0.45.
    // Native ATM vol profiles:
    //   sigma1(F1) = 0.31 + 0.0025 * (F1 - 83)
    //   sigma2(F2) = 0.28 - 0.0015 * (F2 - 74)
    // Matched ±1% one-leg shocks with ATM resampling give:
    //   delta::leg1 = 656.9053315, delta::leg2 = -540.5627895.
    let as_of = date(2025, 1, 1);
    let expiry = as_of + time::Duration::days(219);
    let t = 219.0 / 365.0;
    let r = -(0.985_f64.ln()) / t;
    let disc = DiscountCurve::flat("USD-OIS", as_of, r, DayCount::Act365F)?;
    let p1 = PriceCurve::builder("LEG1")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 83.0), (2.0, 83.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()?;
    let p2 = PriceCurve::builder("LEG2")
        .kind(finstack_quant_core::market_data::term_structures::PriceCurveKind::Price)
        .base_date(as_of)
        .day_count(DayCount::Act365F)
        .knots([(0.0, 74.0), (2.0, 74.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .build()?;
    let v1 = VolSurface::builder("V1")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.2, 2.0])
        .secondary_values(&[70.0, 100.0])
        .row(&[
            0.31 + 0.0025 * (70.0 - 83.0),
            0.31 + 0.0025 * (100.0 - 83.0),
        ])
        .row(&[
            0.31 + 0.0025 * (70.0 - 83.0),
            0.31 + 0.0025 * (100.0 - 83.0),
        ])
        .build()?;
    let v2 = VolSurface::builder("V2")
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiries(&[0.2, 2.0])
        .secondary_values(&[60.0, 90.0])
        .row(&[0.28 - 0.0015 * (60.0 - 74.0), 0.28 - 0.0015 * (90.0 - 74.0)])
        .row(&[0.28 - 0.0015 * (60.0 - 74.0), 0.28 - 0.0015 * (90.0 - 74.0)])
        .build()?;
    let market = MarketContext::new()
        .insert(disc)?
        .insert(p1)?
        .insert(p2)?
        .insert_surface(v1)
        .insert_surface(v2);

    let opt = CommoditySpreadOption::builder()
        .id(InstrumentId::new("SMILE-DELTA"))
        .currency(Currency::USD)
        .option_type(OptionType::Call)
        .expiry(expiry)
        .strike(5.0)
        .quantity(1_000.0)
        .leg1_forward_curve_id(CurveId::new("LEG1"))
        .leg2_forward_curve_id(CurveId::new("LEG2"))
        .leg1_vol_surface_id(CurveId::new("V1"))
        .leg2_vol_surface_id(CurveId::new("V2"))
        .discount_curve_id(CurveId::new("USD-OIS"))
        .correlation(0.45)
        .day_count(DayCount::Act365F)
        .position(finstack_quant_valuations_core::instruments::Position::Long)
        .build()?;
    let res = opt.price_with_metrics(
        &market,
        as_of,
        &[
            MetricId::custom("delta::leg1"),
            MetricId::custom("delta::leg2"),
        ],
        Default::default(),
    )?;
    let d1 = res.metric(MetricId::custom("delta::leg1")).expect("d1");
    let d2 = res.metric(MetricId::custom("delta::leg2")).expect("d2");
    assert!((d1 - 656.905_331_5).abs() < 1e-4, "d1={d1}");
    assert!((d2 - (-540.562_789_5)).abs() < 1e-4, "d2={d2}");
    Ok(())
}
