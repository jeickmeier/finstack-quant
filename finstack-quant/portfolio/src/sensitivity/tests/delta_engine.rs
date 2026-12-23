use super::*;
use crate::test_utils::sensitivity_spot_market;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::math::interp::InterpStyle;
use time::macros::date;

#[test]
fn commodity_factor_moves_price_knots_by_relative_percent() -> Result<()> {
    use finstack_quant_core::market_data::term_structures::{PriceCurve, PriceCurveKind};

    let as_of = date!(2025 - 01 - 01);
    let curve = PriceCurve::builder("WTI")
        .kind(PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(as_of)
        .knots([(0.0, 80.0), (1.0, 100.0)])
        .interp(InterpStyle::Linear)
        .build()?;
    let market = MarketContext::new().insert(curve)?;
    let factor = FactorDefinition {
        id: finstack_quant_factor::FactorId::new("commodity::wti"),
        factor_type: finstack_quant_factor::FactorType::Commodity,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("WTI")],
            units: BumpUnits::Percent,
        },
        description: None,
    };
    let bumps = BumpSizeConfig {
        equity_pct: 5.0,
        ..Default::default()
    };
    let (size, units) = factor_bump(&bumps, &factor)?;
    let up = bump_factor_market(&market, &factor.market_mapping, size, units, as_of)?;
    assert_eq!(up.get_price_curve("WTI")?.prices(), &[84.0, 105.0]);
    let down = bump_factor_market(&market, &factor.market_mapping, -size, units, as_of)?;
    assert_eq!(down.get_price_curve("WTI")?.prices(), &[76.0, 95.0]);
    Ok(())
}

#[test]
fn test_mapping_to_market_bumps_curve_parallel() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_spot_market(as_of)?;
    let mapping = MarketMapping::CurveParallel {
        curve_ids: vec![CurveId::new("USD-OIS")],
        units: BumpUnits::RateBp,
    };

    let bumps = mapping_to_market_bumps(&market, &mapping, 1.0, BumpUnits::RateBp, as_of)?;

    assert_eq!(bumps.len(), 1);
    let (target, spec) = bumps[0].target_and_spec().expect("curve bump");
    assert_eq!(target, &MarketDataTarget::DiscountCurve("USD-OIS".into()));
    assert_eq!(spec.value, 1.0);
    assert_eq!(spec.units, BumpUnits::RateBp);
    Ok(())
}

#[test]
fn test_mapping_to_market_bumps_curve_bucketed() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_spot_market(as_of)?;
    let mapping = MarketMapping::CurveBucketed {
        curve_id: CurveId::new("USD-OIS"),
        tenor_weights: vec![(2.0, 0.5), (5.0, 1.0), (10.0, 0.5)],
    };

    let bumps = mapping_to_market_bumps(&market, &mapping, 1.0, BumpUnits::RateBp, as_of)?;

    assert_eq!(bumps.len(), 3);
    let (target, spec) = bumps[1].target_and_spec().expect("curve bump");
    assert_eq!(target, &MarketDataTarget::DiscountCurve("USD-OIS".into()));
    assert_eq!(spec.value, 1.0);
    assert_eq!(
        spec.bump_type,
        BumpType::TriangularKeyRate {
            prev_bucket: Some(2.0),
            target_bucket: 5.0,
            next_bucket: Some(10.0),
        }
    );
    Ok(())
}

/// `mapping_to_market_bumps` must reject a factor-unit that
/// disagrees with the mapping's declared `BumpUnits`, so a
/// rates-bp magnitude routed into a percent-denominated mapping
/// fails at bump construction instead of scaling the shock 100×
/// silently.
#[test]
fn mapping_rejects_bump_unit_mismatch_on_curve_parallel() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_spot_market(as_of)?;
    let mapping = MarketMapping::CurveParallel {
        curve_ids: vec![CurveId::new("USD-OIS")],
        units: BumpUnits::RateBp,
    };
    let result = mapping_to_market_bumps(&market, &mapping, 1.0, BumpUnits::Percent, as_of);
    assert!(result.is_err(), "unit mismatch must be rejected");
    let msg = result.err().map(|e| e.to_string()).unwrap_or_default();
    assert!(
        msg.contains("factor bump units") && msg.contains("incompatible"),
        "error should name the offending unit: {msg}"
    );
    Ok(())
}

/// `EquitySpot` must accept any unit and convert to a fractional
/// multiplier, so a 2 % shock and a 0.02 fractional shock produce
/// the same `1.02` multiplier (closing the old hardcoded
/// `bump_size / 100.0` assumption that required callers to speak
/// percent).
#[test]
fn equity_spot_converts_any_unit_to_fractional_multiplier() -> Result<()> {
    let market = MarketContext::new()
        .insert_price("SPX", MarketScalar::unitless(100.0).expect("valid scalar"));
    let mapping = MarketMapping::EquitySpot {
        tickers: vec!["SPX".into()],
    };
    let pct = mapping_to_market_bumps(
        &market,
        &mapping,
        2.0,
        BumpUnits::Percent,
        date!(2025 - 01 - 01),
    )?;
    let frac = mapping_to_market_bumps(
        &market,
        &mapping,
        0.02,
        BumpUnits::Fraction,
        date!(2025 - 01 - 01),
    )?;
    // Both should yield a multiplier bump of 1.02.
    for bumps in [&pct, &frac] {
        assert_eq!(bumps.len(), 1);
        let spec = match &bumps[0] {
            MarketBump::Target {
                target: MarketDataTarget::UnitlessScalar(_),
                spec,
            } => spec,
            other => {
                return Err(Error::Validation(format!(
                    "expected UnitlessScalar bump, got {other:?}"
                )));
            }
        };
        assert!(
            (spec.value - 1.02).abs() < 1e-12,
            "expected 1.02 multiplier, got {}",
            spec.value
        );
    }
    Ok(())
}
