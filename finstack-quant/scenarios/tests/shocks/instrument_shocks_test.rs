//! Tests for instrument-level shock adapters.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::Attributes;
use finstack_quant_scenarios::{ExecutionContext, OperationSpec, ScenarioEngine, ScenarioSpec};
use finstack_quant_statements::types::FinancialModelSpec;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations::pricer::InstrumentType;
use indexmap::IndexMap;
use time::Month;

#[test]
fn test_instrument_type_price_shock_matching() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );

    use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;
    // Create test instruments
    let mut instruments: Vec<Box<dyn Instrument>> = vec![
        Box::new(
            Bond::builder()
                .id("BOND1".into())
                .notional(
                    finstack_quant_core::money::Money::new(100.0, Currency::USD)
                        .expect("valid money fixture"),
                )
                .issue_date(base_date)
                .maturity(base_date + time::Duration::days(365))
                .cashflow_spec(
                    CashflowSpec::fixed(
                        0.05,
                        finstack_quant_core::dates::Tenor::annual(),
                        finstack_quant_core::dates::DayCount::Thirty360,
                    )
                    .expect("finite test coupon"),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
                    std::num::NonZeroU32::MIN,
                ))
                .discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
                .credit_curve_id_opt(None)
                .instrument_pricing_overrides(InstrumentPricingOverrides::default())
                .attributes(Attributes::new())
                .build()
                .unwrap(),
        ),
        Box::new(
            Bond::builder()
                .id("BOND2".into())
                .notional(
                    finstack_quant_core::money::Money::new(100.0, Currency::USD)
                        .expect("valid money fixture"),
                )
                .issue_date(base_date)
                .maturity(base_date + time::Duration::days(730))
                .cashflow_spec(
                    CashflowSpec::fixed(
                        0.04,
                        finstack_quant_core::dates::Tenor::annual(),
                        finstack_quant_core::dates::DayCount::Thirty360,
                    )
                    .expect("finite test coupon"),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
                    std::num::NonZeroU32::MIN,
                ))
                .discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
                .credit_curve_id_opt(None)
                .instrument_pricing_overrides(InstrumentPricingOverrides::default())
                .attributes(Attributes::new())
                .build()
                .unwrap(),
        ),
    ];

    let scenario = ScenarioSpec {
        id: "bond_price_shock".into(),
        name: Some("Bond Price Shock".into()),
        description: None,
        operations: vec![OperationSpec::InstrumentPricePctByType {
            instrument_types: vec![InstrumentType::Bond],
            pct: -5.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: Some(&mut instruments),
        rate_bindings: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 2, "Should shock 2 bonds");
    assert_eq!(report.changes.changed_instrument_indices, vec![0, 1]);
    assert!(report.changes.market_targets.is_empty());

    // Verify shock was applied via scenario_overrides (for instruments that support it)
    // or metadata (for instruments that don't)
    for instrument in &instruments {
        // Bond supports get_scenario_pricing_overrides_mut(), so check there
        if let Some(overrides) = instrument.get_scenario_pricing_overrides() {
            assert!(
                overrides.scenario_price_shock_decimal.is_some(),
                "scenario_price_shock_decimal should be set in scenario_pricing_overrides"
            );
            let shock = overrides.scenario_price_shock_decimal.unwrap();
            assert!(
                (shock - (-0.05)).abs() < 1e-6,
                "Expected -0.05 decimal, got {}",
                shock
            );
        } else {
            panic!("bonds expose scenario pricing overrides");
        }
    }
}

#[test]
fn test_instrument_type_spread_shock_matching() {
    use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );

    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(
        Bond::builder()
            .id("BOND1".into())
            .notional(
                finstack_quant_core::money::Money::new(100.0, Currency::USD)
                    .expect("valid money fixture"),
            )
            .issue_date(base_date)
            .maturity(base_date + time::Duration::days(365))
            .cashflow_spec(
                CashflowSpec::fixed(
                    0.05,
                    finstack_quant_core::dates::Tenor::annual(),
                    finstack_quant_core::dates::DayCount::Thirty360,
                )
                .expect("finite test coupon"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
                std::num::NonZeroU32::MIN,
            ))
            .discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
            .credit_curve_id_opt(None)
            .instrument_pricing_overrides(InstrumentPricingOverrides::default())
            .attributes(Attributes::new())
            .build()
            .unwrap(),
    )];

    let scenario = ScenarioSpec {
        id: "bond_spread_shock".into(),
        name: Some("Bond Spread Shock".into()),
        description: None,
        operations: vec![OperationSpec::InstrumentSpreadBpByType {
            instrument_types: vec![InstrumentType::Bond],
            bp: 100.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: Some(&mut instruments),
        rate_bindings: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 1);

    // Vanilla bonds consume the spread shock via the typed scenario override
    // (applied as an additional flat Z-spread at valuation); no metadata
    // fallback and no fallback warning.
    let overrides = instruments[0]
        .get_scenario_pricing_overrides()
        .expect("bond exposes scenario overrides");
    let stored = overrides
        .scenario_spread_shock_bp
        .expect("spread shock should be stored in scenario overrides");
    assert!(
        (stored - 100.0).abs() < 1e-6,
        "Expected 100.0 bp in scenario overrides, got {stored}"
    );
    assert!(
        !instruments[0]
            .attributes()
            .meta
            .contains_key("scenario_spread_shock_bp"),
        "first-class path must not also write the metadata fallback"
    );
    assert!(
        report.warnings.is_empty(),
        "no fallback warning expected, got {:?}",
        report.warnings
    );
}

/// The spread shock must move PV: a +100bp flat Z-spread widening lowers a
/// vanilla bond's value, and the magnitude is consistent with discounting at
/// curve + 100bp.
#[test]
fn test_instrument_spread_shock_moves_bond_pv() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;

    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(base_date)
        .knots(vec![(0.0, 1.0), (1.0, 0.96), (5.0, 0.82)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::MonotoneConvex)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .unwrap();
    let mut market = MarketContext::new()
        .insert(curve)
        .expect("insert market curve");
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );

    let bond = Bond::builder()
        .id("BOND1".into())
        .notional(
            finstack_quant_core::money::Money::new(1_000_000.0, Currency::USD)
                .expect("valid money fixture"),
        )
        .issue_date(base_date)
        .maturity(base_date + time::Duration::days(1825))
        .cashflow_spec(
            CashflowSpec::fixed(
                0.05,
                finstack_quant_core::dates::Tenor::annual(),
                finstack_quant_core::dates::DayCount::Thirty360,
            )
            .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
        .credit_curve_id_opt(None)
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(Attributes::new())
        .build()
        .unwrap();

    let pv_base = bond.value(&market, base_date).expect("base PV").amount();

    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(bond)];
    let scenario = ScenarioSpec {
        id: "spread_widening".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::InstrumentSpreadBpByType {
            instrument_types: vec![InstrumentType::Bond],
            bp: 100.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: Some(&mut instruments),
        rate_bindings: None,
        calendar: None,
        as_of: base_date,
    };
    engine.apply(&scenario, &mut ctx).unwrap();

    let pv_shocked = instruments[0]
        .value(&market, base_date)
        .expect("shocked PV")
        .amount();

    assert!(
        pv_shocked < pv_base,
        "+100bp spread widening must lower PV: base {pv_base}, shocked {pv_shocked}"
    );
    // ~5y bond: 100bp widening should move PV by roughly 4-5% of notional;
    // assert a loose band so the test pins economics without overfitting.
    let drop = pv_base - pv_shocked;
    assert!(
        drop > 20_000.0 && drop < 60_000.0,
        "PV drop {drop} outside plausible 100bp spread-duration band"
    );
}

#[test]
fn test_instrument_attr_price_shock_matching() {
    use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );

    let mut instruments: Vec<Box<dyn Instrument>> = vec![
        Box::new(
            Bond::builder()
                .id("ENERGY_BBB".into())
                .notional(
                    finstack_quant_core::money::Money::new(100.0, Currency::USD)
                        .expect("valid money fixture"),
                )
                .issue_date(base_date)
                .maturity(base_date + time::Duration::days(365))
                .cashflow_spec(
                    CashflowSpec::fixed(
                        0.05,
                        finstack_quant_core::dates::Tenor::annual(),
                        finstack_quant_core::dates::DayCount::Thirty360,
                    )
                    .expect("finite test coupon"),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
                    std::num::NonZeroU32::MIN,
                ))
                .discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
                .credit_curve_id_opt(None)
                .instrument_pricing_overrides(InstrumentPricingOverrides::default())
                .attributes(
                    Attributes::new()
                        .with_meta("sector", "Energy")
                        .with_meta("rating", "BBB"),
                )
                .build()
                .unwrap(),
        ),
        Box::new(
            Bond::builder()
                .id("TECH_AA".into())
                .notional(
                    finstack_quant_core::money::Money::new(100.0, Currency::USD)
                        .expect("valid money fixture"),
                )
                .issue_date(base_date)
                .maturity(base_date + time::Duration::days(365))
                .cashflow_spec(
                    CashflowSpec::fixed(
                        0.05,
                        finstack_quant_core::dates::Tenor::annual(),
                        finstack_quant_core::dates::DayCount::Thirty360,
                    )
                    .expect("finite test coupon"),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
                    std::num::NonZeroU32::MIN,
                ))
                .discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
                .credit_curve_id_opt(None)
                .instrument_pricing_overrides(InstrumentPricingOverrides::default())
                .attributes(
                    Attributes::new()
                        .with_meta("sector", "Technology")
                        .with_meta("rating", "AA"),
                )
                .build()
                .unwrap(),
        ),
    ];

    let mut attrs = IndexMap::new();
    attrs.insert("SECTOR".into(), "energy".into()); // case-insensitive match
    attrs.insert("rating".into(), "bbb".into());

    let scenario = ScenarioSpec {
        id: "attr_price_shock".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::InstrumentPricePctByAttr { attrs, pct: -4.0 }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: Some(&mut instruments),
        rate_bindings: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 1);

    let first_overrides = instruments[0]
        .get_scenario_pricing_overrides()
        .and_then(|o| o.scenario_price_shock_decimal);
    assert_eq!(first_overrides, Some(-0.04));

    let second_overrides = instruments[1]
        .get_scenario_pricing_overrides()
        .and_then(|o| o.scenario_price_shock_decimal);
    assert_eq!(second_overrides, None);
}

#[test]
fn test_instrument_attr_price_shock_no_matches() {
    use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );

    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(
        Bond::builder()
            .id("ENERGY_BBB".into())
            .notional(
                finstack_quant_core::money::Money::new(100.0, Currency::USD)
                    .expect("valid money fixture"),
            )
            .issue_date(base_date)
            .maturity(base_date + time::Duration::days(365))
            .cashflow_spec(
                CashflowSpec::fixed(
                    0.05,
                    finstack_quant_core::dates::Tenor::annual(),
                    finstack_quant_core::dates::DayCount::Thirty360,
                )
                .expect("finite test coupon"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
                std::num::NonZeroU32::MIN,
            ))
            .discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
            .credit_curve_id_opt(None)
            .instrument_pricing_overrides(InstrumentPricingOverrides::default())
            .attributes(Attributes::new().with_meta("sector", "Energy"))
            .build()
            .unwrap(),
    )];

    let mut attrs = IndexMap::new();
    attrs.insert("sector".into(), "Utilities".into());

    let scenario = ScenarioSpec {
        id: "attr_price_shock_none".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::InstrumentPricePctByAttr { attrs, pct: -4.0 }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: Some(&mut instruments),
        rate_bindings: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 0);
    assert_eq!(report.warnings.len(), 1);
    assert!(
        report.warnings[0]
            .to_string()
            .contains("No instruments matched attribute filter")
    );
}

#[test]
fn test_instrument_shock_empty_list() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );

    let mut instruments: Vec<Box<dyn Instrument>> = vec![];

    let scenario = ScenarioSpec {
        id: "empty_shock".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::InstrumentPricePctByType {
            instrument_types: vec![InstrumentType::Bond],
            pct: -5.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: Some(&mut instruments),
        rate_bindings: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 0, "No instruments to shock");
}

#[test]
fn test_instrument_shock_no_matching_types() {
    use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );

    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(
        Bond::builder()
            .id("BOND1".into())
            .notional(
                finstack_quant_core::money::Money::new(100.0, Currency::USD)
                    .expect("valid money fixture"),
            )
            .issue_date(base_date)
            .maturity(base_date + time::Duration::days(365))
            .cashflow_spec(
                CashflowSpec::fixed(
                    0.05,
                    finstack_quant_core::dates::Tenor::annual(),
                    finstack_quant_core::dates::DayCount::Thirty360,
                )
                .expect("finite test coupon"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
                std::num::NonZeroU32::MIN,
            ))
            .discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
            .credit_curve_id_opt(None)
            .instrument_pricing_overrides(InstrumentPricingOverrides::default())
            .attributes(Attributes::new())
            .build()
            .unwrap(),
    )];

    let scenario = ScenarioSpec {
        id: "no_match_shock".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::InstrumentPricePctByType {
            instrument_types: vec![InstrumentType::Cds], // Looking for CDS, have Bond
            pct: -5.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: Some(&mut instruments),
        rate_bindings: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 0, "No CDS instruments to shock");
}

#[test]
fn test_instrument_shock_without_instruments_provided() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );

    let scenario = ScenarioSpec {
        id: "no_instruments".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::InstrumentPricePctByType {
            instrument_types: vec![InstrumentType::Bond],
            pct: -5.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: None, // No instruments provided
        rate_bindings: None,
        calendar: None,
        as_of: base_date,
    };

    let error = engine
        .apply(&scenario, &mut ctx)
        .expect_err("instrument-scoped operations need an inventory");
    assert!(
        matches!(&error, finstack_quant_scenarios::Error::Validation(message)
            if message.contains("no instruments were supplied")),
        "{error}"
    );
}

#[test]
fn test_instrument_shock_multiple_types() {
    use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );

    let mut instruments: Vec<Box<dyn Instrument>> = vec![
        Box::new(
            Bond::builder()
                .id("BOND1".into())
                .notional(
                    finstack_quant_core::money::Money::new(100.0, Currency::USD)
                        .expect("valid money fixture"),
                )
                .issue_date(base_date)
                .maturity(base_date + time::Duration::days(365))
                .cashflow_spec(
                    CashflowSpec::fixed(
                        0.05,
                        finstack_quant_core::dates::Tenor::annual(),
                        finstack_quant_core::dates::DayCount::Thirty360,
                    )
                    .expect("finite test coupon"),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
                    std::num::NonZeroU32::MIN,
                ))
                .discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
                .credit_curve_id_opt(None)
                .instrument_pricing_overrides(InstrumentPricingOverrides::default())
                .attributes(Attributes::new())
                .build()
                .unwrap(),
        ),
        Box::new(
            Bond::builder()
                .id("BOND2".into())
                .notional(
                    finstack_quant_core::money::Money::new(100.0, Currency::USD)
                        .expect("valid money fixture"),
                )
                .issue_date(base_date)
                .maturity(base_date + time::Duration::days(730))
                .cashflow_spec(
                    CashflowSpec::fixed(
                        0.04,
                        finstack_quant_core::dates::Tenor::annual(),
                        finstack_quant_core::dates::DayCount::Thirty360,
                    )
                    .expect("finite test coupon"),
                )
                .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
                    std::num::NonZeroU32::MIN,
                ))
                .discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
                .credit_curve_id_opt(None)
                .instrument_pricing_overrides(InstrumentPricingOverrides::default())
                .attributes(Attributes::new())
                .build()
                .unwrap(),
        ),
    ];

    let scenario = ScenarioSpec {
        id: "multi_type_shock".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::InstrumentPricePctByType {
            instrument_types: vec![InstrumentType::Bond, InstrumentType::TermLoan],
            pct: -10.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: Some(&mut instruments),
        rate_bindings: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 2, "Both bonds should be shocked");
}

#[test]
fn test_empty_attr_filter_is_rejected() {
    // Empty `attrs` would silently match every instrument, hiding user intent.
    // Validation now rejects it at engine entry; callers should use
    // `InstrumentPricePctByType` when they mean "all instruments of type T".
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );
    let mut instruments: Vec<Box<dyn Instrument>> = vec![];

    let scenario = ScenarioSpec {
        id: "wildcard_attrs".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::InstrumentPricePctByAttr {
            attrs: IndexMap::new(),
            pct: -2.0,
        }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: Some(&mut instruments),
        rate_bindings: None,
        calendar: None,
        as_of: base_date,
    };

    let err = engine
        .apply(&scenario, &mut ctx)
        .expect_err("empty attrs must be rejected by validation");
    assert!(err.to_string().contains("attrs must not be empty"));
}

#[test]
fn test_attr_filter_ignores_tags_uses_meta_only() {
    use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();
    let mut model = FinancialModelSpec::new(
        "test",
        finstack_quant_core::dates::PeriodPlan::new(
            finstack_quant_core::dates::PeriodCalendar::Gregorian,
            vec![],
        )
        .expect("valid period plan"),
    );

    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(
        Bond::builder()
            .id("TAGONLY".into())
            .notional(
                finstack_quant_core::money::Money::new(100.0, Currency::USD)
                    .expect("valid money fixture"),
            )
            .issue_date(base_date)
            .maturity(base_date + time::Duration::days(365))
            .cashflow_spec(
                CashflowSpec::fixed(
                    0.05,
                    finstack_quant_core::dates::Tenor::annual(),
                    finstack_quant_core::dates::DayCount::Thirty360,
                )
                .expect("finite test coupon"),
            )
            .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
                std::num::NonZeroU32::MIN,
            ))
            .discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
            .credit_curve_id_opt(None)
            .instrument_pricing_overrides(InstrumentPricingOverrides::default())
            .attributes(Attributes::new().with_tag("Energy"))
            .build()
            .unwrap(),
    )];

    let mut attrs = IndexMap::new();
    attrs.insert("sector".into(), "Energy".into());

    let scenario = ScenarioSpec {
        id: "meta_only".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::InstrumentPricePctByAttr { attrs, pct: -3.0 }],
        priority: 0,
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: Some(&mut model),
        instruments: Some(&mut instruments),
        rate_bindings: None,
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 0);
    assert!(
        report
            .warnings
            .iter()
            .any(|w| w.to_string().contains("No instruments matched")),
        "expected no match when only tags overlap: {:?}",
        report.warnings
    );
}

/// M2 / D3: the CDS pricer reads no scenario spread override, so a spread shock
/// on a CDS cannot be honoured. It must be skipped honestly: no operation
/// counted, no changed instrument index, one `InstrumentShockNotApplied`
/// warning naming the CDS, and PV unchanged (no inert metadata written).
#[test]
fn spread_shock_on_cds_is_reported_not_applied() {
    use finstack_quant_scenarios::Warning;
    use finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwap;

    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();
    let cds = CreditDefaultSwap::example().expect("cds example");
    let cds_id = cds.id().to_string();
    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(cds)];
    let scenario = ScenarioSpec {
        id: "cds_spread".into(),
        operations: vec![OperationSpec::InstrumentSpreadBpByType {
            instrument_types: vec![InstrumentType::Cds],
            bp: 100.0,
        }],
        ..Default::default()
    };
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        rate_bindings: None,
        calendar: None,
        as_of: base_date,
    };
    let report = ScenarioEngine::new().apply(&scenario, &mut ctx).unwrap();

    assert_eq!(report.operations_applied, 0, "seen {report:?}");
    assert!(report.changes.changed_instrument_indices.is_empty());
    assert_eq!(
        report.warnings,
        vec![Warning::InstrumentShockNotApplied {
            shock_kind: "spread".into(),
            inst_type: InstrumentType::Cds,
            instrument_id: cds_id,
        }]
    );
    assert!(
        !instruments[0]
            .attributes()
            .meta
            .contains_key("scenario_spread_shock_bp"),
        "no inert metadata may be written"
    );
}

/// The SVB case: an attribute filter whose only match is a CDS reports the
/// CDS as not applied, and only that. It did match, so no no-match warning.
#[test]
fn attr_spread_shock_matching_only_a_cds_reports_one_not_applied_warning() {
    use finstack_quant_scenarios::Warning;
    use finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwap;

    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();
    let mut cds = CreditDefaultSwap::example().expect("cds example");
    cds.attributes = Attributes::new().with_meta("sector", "regional_banks");
    let cds_id = cds.id().to_string();
    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(cds)];
    let scenario = ScenarioSpec {
        id: "svb_spread".into(),
        operations: vec![OperationSpec::InstrumentSpreadBpByAttr {
            attrs: IndexMap::from([("sector".to_string(), "regional_banks".to_string())]),
            bp: 150.0,
        }],
        ..Default::default()
    };
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        rate_bindings: None,
        calendar: None,
        as_of: base_date,
    };
    let report = ScenarioEngine::new().apply(&scenario, &mut ctx).unwrap();

    assert_eq!(report.operations_applied, 0);
    assert!(report.changes.changed_instrument_indices.is_empty());
    assert_eq!(
        report.warnings,
        vec![Warning::InstrumentShockNotApplied {
            shock_kind: "spread".into(),
            inst_type: InstrumentType::Cds,
            instrument_id: cds_id,
        }]
    );
}
