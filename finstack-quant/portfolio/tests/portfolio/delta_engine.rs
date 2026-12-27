use crate::common::{sensitivity_spot_market, test_fx_market, with_other_curve};
use crate::repricing_engine::CountedDeposit;
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::bumps::BumpUnits;
use finstack_quant_core::types::CurveId;
use finstack_quant_factor::{BumpSizeConfig, FactorDefinition, MarketMapping};
use finstack_quant_portfolio::sensitivity::DeltaBasedEngine;
use finstack_quant_valuations::instruments::Instrument;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use time::macros::date;

#[test]
fn test_delta_based_engine_curve_parallel_sensitivity() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_spot_market(as_of)?;
    let instrument = CountedDeposit::new("curve-inst", "USD-OIS");
    let positions = vec![("curve-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
    let factors = vec![FactorDefinition {
        id: finstack_quant_factor::FactorId::new("rates"),
        factor_type: finstack_quant_factor::FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    let matrix = DeltaBasedEngine::new(BumpSizeConfig::default()).compute_sensitivities(
        &positions,
        &factors,
        &market,
        as_of,
        Currency::USD,
    )?;

    assert_eq!(matrix.n_positions(), 1);
    assert_eq!(matrix.n_factors(), 1);
    assert!((matrix.delta(0, 0).unwrap() + 9.700000016166667).abs() < 1e-10);
    Ok(())
}

#[test]
fn delta_engine_rejects_non_finite_bumped_pv() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_spot_market(as_of)?;
    let instrument = CountedDeposit::non_finite_raw("bad-inst");
    let positions = vec![("bad-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
    let factors = vec![FactorDefinition {
        id: finstack_quant_factor::FactorId::new("rates"),
        factor_type: finstack_quant_factor::FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    let err = DeltaBasedEngine::new(BumpSizeConfig::default())
        .compute_sensitivities(&positions, &factors, &market, as_of, Currency::USD)
        .expect_err("non-finite bumped PV must fail fast");
    let msg = err.to_string();
    assert!(
        msg.contains("non-finite bumped PV") && !msg.contains("minor 15"),
        "unexpected error: {msg}"
    );
    Ok(())
}

#[test]
fn delta_engine_reports_factor_errors_in_input_order() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_spot_market(as_of)?;
    let instrument = CountedDeposit::new("curve-inst", "USD-OIS");
    let positions = vec![("curve-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
    let factors = vec![
        FactorDefinition {
            id: finstack_quant_factor::FactorId::new("first-factor"),
            factor_type: finstack_quant_factor::FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("MISSING-FIRST")],
                units: BumpUnits::RateBp,
            },
            description: None,
        },
        FactorDefinition {
            id: finstack_quant_factor::FactorId::new("second-factor"),
            factor_type: finstack_quant_factor::FactorType::Rates,
            market_mapping: MarketMapping::CurveParallel {
                curve_ids: vec![CurveId::new("MISSING-SECOND")],
                units: BumpUnits::RateBp,
            },
            description: None,
        },
    ];

    let error = DeltaBasedEngine::new(BumpSizeConfig::default())
        .compute_sensitivities(&positions, &factors, &market, as_of, Currency::USD)
        .expect_err("both factor mappings reference missing curves");
    let message = error.to_string();
    assert!(
        message.contains("MISSING-FIRST"),
        "logical first factor must win: {message}"
    );
    assert!(
        !message.contains("MISSING-SECOND"),
        "later factor error must not win: {message}"
    );
    Ok(())
}

#[test]
fn test_delta_based_engine_equity_spot_sensitivity() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_spot_market(as_of)?;
    let instrument = finstack_quant_valuations::instruments::equity::spot::Equity::new(
        "spot-inst",
        "SPOT",
        Currency::USD,
        "USD",
    )
    .with_spot_id("SPOT");
    let positions = vec![("spot-pos".to_string(), &instrument as &dyn Instrument, 1.0)];
    let factors = vec![FactorDefinition {
        id: finstack_quant_factor::FactorId::new("equity"),
        factor_type: finstack_quant_factor::FactorType::Equity,
        market_mapping: MarketMapping::EquitySpot {
            tickers: vec!["SPOT".to_string()],
        },
        description: None,
    }];

    let matrix = DeltaBasedEngine::new(BumpSizeConfig::default()).compute_sensitivities(
        &positions,
        &factors,
        &market,
        as_of,
        Currency::USD,
    )?;

    assert!((matrix.delta(0, 0).expect("in range") - 1.0).abs() < 1e-9);
    Ok(())
}

#[test]
fn delta_engine_reprices_triangulated_fx_cross_for_any_leg_change() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = test_fx_market()?;
    let instrument = crate::common::eur_forward("eur-jpy", Currency::JPY, 100, 165.);
    let positions = vec![("eur-jpy".to_string(), &instrument as &dyn Instrument, 1.0)];
    let factors = vec![FactorDefinition {
        id: finstack_quant_factor::FactorId::new("usd-eur"),
        factor_type: finstack_quant_factor::FactorType::Fx,
        market_mapping: MarketMapping::FxRate {
            pair: (Currency::USD, Currency::EUR),
        },
        description: None,
    }];

    let matrix = DeltaBasedEngine::new(BumpSizeConfig::default()).compute_sensitivities(
        &positions,
        &factors,
        &market,
        as_of,
        Currency::USD,
    )?;

    assert!(
        (matrix.delta(0, 0).unwrap() + 1.1001100110011).abs() < 1e-10,
        "{matrix:?}"
    );
    Ok(())
}

#[test]
fn delta_engine_skips_proven_unaffected_positions_with_parity() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = with_other_curve(sensitivity_spot_market(as_of)?, as_of)?;
    let affected_calls = Arc::new(AtomicUsize::new(0));
    let unaffected_calls = Arc::new(AtomicUsize::new(0));
    let affected = CountedDeposit::new("affected", "USD-OIS")
        .with_raw_value_calls(Arc::clone(&affected_calls));
    let unaffected = CountedDeposit::new("unaffected", "USD-OTHER")
        .with_raw_value_calls(Arc::clone(&unaffected_calls));
    let positions = vec![
        ("affected".to_string(), &affected as &dyn Instrument, 1.0),
        (
            "unaffected".to_string(),
            &unaffected as &dyn Instrument,
            1.0,
        ),
    ];
    let factors = vec![FactorDefinition {
        id: finstack_quant_factor::FactorId::new("rates"),
        factor_type: finstack_quant_factor::FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    let matrix = DeltaBasedEngine::new(BumpSizeConfig::default()).compute_sensitivities(
        &positions,
        &factors,
        &market,
        as_of,
        Currency::USD,
    )?;
    assert!((matrix.delta(0, 0).unwrap() + 9.700000016166667).abs() < 1e-10);
    assert_eq!(matrix.delta(1, 0).expect("in range"), 0.0);
    assert_eq!(affected_calls.load(Ordering::Relaxed), 2);
    assert_eq!(
        unaffected_calls.load(Ordering::Relaxed),
        0,
        "a resolved position on another curve must not be bumped"
    );
    Ok(())
}

#[test]
fn delta_engine_reprices_dependency_failures_conservatively() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = with_other_curve(sensitivity_spot_market(as_of)?, as_of)?;
    let calls = Arc::new(AtomicUsize::new(0));
    let unresolved = CountedDeposit::new("unresolved", "USD-OTHER")
        .with_dependency_failure()
        .with_raw_value_calls(Arc::clone(&calls));
    let positions = vec![(
        "unresolved".to_string(),
        &unresolved as &dyn Instrument,
        1.0,
    )];
    let factors = vec![FactorDefinition {
        id: finstack_quant_factor::FactorId::new("rates"),
        factor_type: finstack_quant_factor::FactorType::Rates,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    let matrix = DeltaBasedEngine::new(BumpSizeConfig::default()).compute_sensitivities(
        &positions,
        &factors,
        &market,
        as_of,
        Currency::USD,
    )?;

    assert_eq!(matrix.delta(0, 0).expect("in range"), 0.0);
    assert_eq!(
        calls.load(Ordering::Relaxed),
        2,
        "failed dependency introspection must fall back to full repricing"
    );
    Ok(())
}

#[test]
fn delta_engine_routes_curve_mapping_by_actual_market_storage() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = with_other_curve(sensitivity_spot_market(as_of)?, as_of)?;
    let calls = Arc::new(AtomicUsize::new(0));
    let instrument =
        CountedDeposit::new("custom", "USD-OTHER").with_raw_value_calls(Arc::clone(&calls));
    let positions = vec![("custom".to_string(), &instrument as &dyn Instrument, 1.0)];
    let factors = vec![FactorDefinition {
        id: finstack_quant_factor::FactorId::new("custom"),
        factor_type: finstack_quant_factor::FactorType::Custom("curve".to_string()),
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("USD-OIS")],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];

    DeltaBasedEngine::new(BumpSizeConfig::default()).compute_sensitivities(
        &positions,
        &factors,
        &market,
        as_of,
        Currency::USD,
    )?;

    assert_eq!(
        calls.load(Ordering::Relaxed),
        0,
        "declared factor type must not override the exact stored curve role"
    );
    Ok(())
}

#[test]
fn delta_engine_directly_rejects_factors_without_exposure() -> Result<()> {
    let as_of = date!(2025 - 01 - 01);
    let market = sensitivity_spot_market(as_of)?;
    let engine = DeltaBasedEngine::new(BumpSizeConfig::default());

    let credit_hierarchy = vec![FactorDefinition {
        id: finstack_quant_factor::FactorId::new("credit::generic"),
        factor_type: finstack_quant_factor::FactorType::Credit,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![],
            units: BumpUnits::RateBp,
        },
        description: None,
    }];
    let err = engine
        .compute_sensitivities(&[], &credit_hierarchy, &market, as_of, Currency::USD)
        .expect_err("assignment-driven credit factor must be rejected directly by engine");
    assert!(
        matches!(err, finstack_quant_core::Error::Validation(_))
            && err.to_string().contains("credit::generic"),
        "{err}"
    );

    let empty_equity = vec![FactorDefinition {
        id: finstack_quant_factor::FactorId::new("empty-eq"),
        factor_type: finstack_quant_factor::FactorType::Equity,
        market_mapping: MarketMapping::EquitySpot { tickers: vec![] },
        description: None,
    }];
    let err = engine
        .compute_sensitivities(&[], &empty_equity, &market, as_of, Currency::USD)
        .expect_err("empty equity mapping must be rejected directly by engine");
    assert!(
        matches!(err, finstack_quant_core::Error::Validation(_))
            && err.to_string().contains("empty-eq"),
        "{err}"
    );
    Ok(())
}

#[test]
fn delta_engine_rejects_hundred_percent_equity_and_price_curve_bumps() -> Result<()> {
    use finstack_quant_core::market_data::term_structures::{PriceCurve, PriceCurveKind};

    let as_of = date!(2025 - 01 - 01);
    let wti = PriceCurve::builder("WTI")
        .kind(PriceCurveKind::Price)
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Flat)
        .base_date(as_of)
        .knots([(0.0, 80.0), (1.0, 100.0)])
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .build()?;
    let market = sensitivity_spot_market(as_of)?.insert(wti)?;
    let engine = DeltaBasedEngine::new(BumpSizeConfig {
        equity_pct: 100.0,
        ..Default::default()
    });

    let eq_factor = vec![FactorDefinition {
        id: finstack_quant_factor::FactorId::new("eq-100"),
        factor_type: finstack_quant_factor::FactorType::Equity,
        market_mapping: MarketMapping::EquitySpot {
            tickers: vec!["SPOT".to_string()],
        },
        description: None,
    }];
    let err = engine
        .compute_sensitivities(&[], &eq_factor, &market, as_of, Currency::USD)
        .expect_err("100% down equity bump must fail");
    assert!(
        matches!(err, finstack_quant_core::Error::Validation(_)),
        "{err}"
    );

    let cmdty_factor = vec![FactorDefinition {
        id: finstack_quant_factor::FactorId::new("wti-100"),
        factor_type: finstack_quant_factor::FactorType::Commodity,
        market_mapping: MarketMapping::CurveParallel {
            curve_ids: vec![CurveId::new("WTI")],
            units: BumpUnits::Percent,
        },
        description: None,
    }];
    let err = engine
        .compute_sensitivities(&[], &cmdty_factor, &market, as_of, Currency::USD)
        .expect_err("100% down price-curve bump must fail");
    assert!(
        matches!(err, finstack_quant_core::Error::Validation(_)) && err.to_string().contains("WTI"),
        "{err}"
    );
    Ok(())
}
