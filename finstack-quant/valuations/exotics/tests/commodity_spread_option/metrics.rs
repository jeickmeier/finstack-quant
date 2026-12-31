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

    // Zero-strike Kirk == exact Margrabe exchange option (at exact T = 255/365).
    // Offline check via Black-76 call/put with sigma_k = hypot(0.33 - 0.65*0.40, 0.40*sqrt(1-0.65^2)).
    let call_pv = option.value(&market, as_of)?.amount();
    let mut put_opt = option.clone();
    put_opt.option_type = finstack_quant_models::types::OptionType::Put;
    let put_pv = put_opt.value(&market, as_of)?.amount();
    // Exact Margrabe put-call parity: C - P = Q * DF * (F1 - F2 - K) = 2000 * 0.987 * 15 = 29,610.0
    assert!(
        (call_pv - put_pv - 29_610.0).abs() < 1e-8,
        "call={call_pv} put={put_pv}"
    );

    // Cancellation-free correlation endpoints rho = ±1 must succeed cleanly.
    let mut rho_one = option.clone();
    rho_one.correlation = 1.0;
    assert!(rho_one.value(&market, as_of)?.amount().is_finite());
    let mut rho_neg_one = option;
    rho_neg_one.correlation = -1.0;
    assert!(rho_neg_one.value(&market, as_of)?.amount().is_finite());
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
