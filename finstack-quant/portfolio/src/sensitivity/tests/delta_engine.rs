use super::*;
use crate::sensitivity::FullRepricingEngine;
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
        equity_pct: Some(5.0),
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
                return Err(Error::invalid_input(format!(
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

#[test]
fn multiplicative_bumps_reject_non_positive_multipliers_across_spot_price_curve_and_fx()
-> Result<()> {
    use finstack_quant_core::market_data::term_structures::{PriceCurve, PriceCurveKind};

    let as_of = date!(2025 - 01 - 01);
    let wti = PriceCurve::builder("WTI")
        .kind(PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(as_of)
        .knots([(0.0, 80.0), (1.0, 100.0)])
        .interp(InterpStyle::Linear)
        .build()?;
    let market = MarketContext::new()
        .insert(wti)?
        .insert_price("SPX", MarketScalar::unitless(100.0).expect("valid scalar"));

    let equity_mapping = MarketMapping::EquitySpot {
        tickers: vec!["SPX".into()],
    };
    for (size, units) in [
        (-100.0, BumpUnits::Percent),
        (-150.0, BumpUnits::Percent),
        (-1.0, BumpUnits::Fraction),
        (f64::NAN, BumpUnits::Percent),
    ] {
        let err = mapping_to_market_bumps(&market, &equity_mapping, size, units, as_of)
            .expect_err("non-positive or non-finite equity multiplier must fail");
        assert!(matches!(err, crate::Error::InvalidInput(_)), "{err}");
    }
    let valid_equity =
        mapping_to_market_bumps(&market, &equity_mapping, -99.0, BumpUnits::Percent, as_of)?;
    let (_, spec) = valid_equity[0]
        .target_and_spec()
        .expect("equity scalar bump");
    assert!((spec.value - 0.01).abs() < 1e-12);

    let price_curve_mapping = MarketMapping::CurveParallel {
        curve_ids: vec![CurveId::new("WTI")],
        units: BumpUnits::Percent,
    };
    for size in [-100.0, -150.0, f64::NAN] {
        let err = mapping_to_market_bumps(
            &market,
            &price_curve_mapping,
            size,
            BumpUnits::Percent,
            as_of,
        )
        .expect_err("non-positive or non-finite price-curve multiplier must fail");
        assert!(matches!(err, crate::Error::InvalidInput(_)), "{err}");
        assert!(err.to_string().contains("WTI"), "{err}");
    }

    let fx_mapping = MarketMapping::FxRate {
        pair: (Currency::EUR, Currency::USD),
    };
    for (size, units) in [
        (-100.0, BumpUnits::Percent),
        (-150.0, BumpUnits::Percent),
        (f64::NAN, BumpUnits::Percent),
        (1e307, BumpUnits::Fraction),
    ] {
        let err = mapping_to_market_bumps(&market, &fx_mapping, size, units, as_of)
            .expect_err("non-positive or overflowing FX multiplier must fail");
        assert!(matches!(err, crate::Error::InvalidInput(_)), "{err}");
    }

    Ok(())
}

#[test]
fn non_finite_position_weights_fail_even_with_no_factors() -> Result<()> {
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;

    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_spot_market(as_of)?;
    let instrument = Deposit::builder()
        .id("invalid-weight".into())
        .notional(finstack_quant_core::money::Money::from((
            100_000_i64,
            Currency::USD,
        )))
        .start_date(date!(2025 - 01 - 01))
        .maturity(date!(2026 - 01 - 01))
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .fixed_rate_opt(Some(rust_decimal::Decimal::ZERO))
        .discount_curve_id("USD-OIS".into())
        .business_day_convention(
            finstack_quant_core::dates::BusinessDayConvention::ModifiedFollowing,
        )
        .build()
        .expect("deposit");
    let delta = DeltaBasedEngine::new(BumpSizeConfig::default());
    let full = FullRepricingEngine::new(BumpSizeConfig::default(), 5)?;
    for weight in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let positions = [(
            "invalid-weight".to_string(),
            &instrument as &dyn Instrument,
            weight,
        )];
        let error = delta
            .compute_sensitivities(&positions, &[], &market, as_of, Currency::USD)
            .expect_err("invalid weight must fail before the empty factor pass");
        assert!(error.to_string().contains("weight must be finite"));
        assert!(
            full.compute_pnl_profiles(&positions, &[], &market, as_of, Currency::USD)
                .is_err()
        );
    }
    Ok(())
}

#[test]
fn factor_secant_preserves_extreme_finite_results() -> Result<()> {
    // PORTFOLIO-EXECUTION-013 independent secant examples. The equal
    // amplitudes give unit slope. For h=2 the difference is halved twice.
    assert_eq!(unit_secant(1e308, -1e308, 1e308).checked_value()?, 1.0);
    assert_eq!(unit_secant(1e308, -1e308, 2.0).checked_value()?, 5e307);
    Ok(())
}

#[test]
fn nonzero_spot_displacement_must_survive_conversion_to_a_multiplier() {
    let as_of = date!(2025 - 01 - 01);
    let market = MarketContext::new()
        .insert_price("SPX", MarketScalar::unitless(100.0).expect("valid scalar"));
    let mapping = MarketMapping::EquitySpot {
        tickers: vec!["SPX".into()],
    };
    // In binary64, adding 10^-17 to one leaves one unchanged.
    let error = mapping_to_market_bumps(&market, &mapping, 1e-15, BumpUnits::Percent, as_of)
        .expect_err("unrepresentable bump");
    assert!(error.to_string().contains("unit multiplier"));
}
