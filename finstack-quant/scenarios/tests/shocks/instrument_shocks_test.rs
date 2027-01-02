//! Tests for instrument-level shock adapters.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::types::Attributes;
use finstack_quant_scenarios::{ExecutionContext, OperationSpec, ScenarioEngine, ScenarioSpec};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::instruments::pricing_overrides::InstrumentPricingOverrides;
use finstack_quant_valuations::pricer::InstrumentType;
use indexmap::IndexMap;
use time::Month;

fn test_bond(
    id: &str,
    base_date: Date,
    notional: f64,
    days: i64,
    coupon: f64,
    attributes: Attributes,
) -> Bond {
    use finstack_quant_valuations::instruments::fixed_income::bond::CashflowSpec;

    Bond::builder()
        .id(id.into())
        .notional(
            finstack_quant_core::money::Money::new(notional, Currency::USD)
                .expect("valid money fixture"),
        )
        .issue_date(base_date)
        .maturity(base_date + time::Duration::days(days))
        .cashflow_spec(
            CashflowSpec::fixed(
                coupon,
                finstack_quant_core::dates::Tenor::annual(),
                finstack_quant_core::dates::DayCount::Thirty360,
            )
            .expect("finite test coupon"),
        )
        .quote_compounding(finstack_quant_core::math::Compounding::Periodic(
            std::num::NonZeroU32::MIN,
        ))
        .discount_curve_id(finstack_quant_core::types::CurveId::new("USD-OIS"))
        .settlement_convention(
            finstack_quant_valuations::instruments::fixed_income::bond::BondSettlementConvention {
                settlement_days: 0,
                settlement_calendar_id: Some("weekends_only".into()),
                ex_coupon_days: 0,
                ex_coupon_after_record: false,
                ex_coupon_calendar_id: None,
            },
        )
        .credit_curve_id_opt(None)
        .instrument_pricing_overrides(InstrumentPricingOverrides::default())
        .attributes(attributes)
        .build()
        .unwrap()
}

#[test]
fn test_instrument_type_price_shock_matching() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();

    // Create test instruments
    let mut instruments: Vec<Box<dyn Instrument>> = vec![
        Box::new(test_bond(
            "BOND1",
            base_date,
            100.0,
            365,
            0.05,
            Attributes::new(),
        )),
        Box::new(test_bond(
            "BOND2",
            base_date,
            100.0,
            730,
            0.04,
            Attributes::new(),
        )),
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
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
        as_of: base_date,
    };

    let report = engine.apply(&scenario, &mut ctx).unwrap();
    assert_eq!(report.operations_applied, 2, "Should shock 2 bonds");
    assert_eq!(report.changes.changed_instrument_indices, vec![0, 1]);
    assert!(report.changes.market_targets.is_empty());

    // Price shocks are carried exclusively by typed overrides.
    for instrument in &instruments {
        // Bond supports get_scenario_pricing_overrides_mut(), so check there
        if let Some(overrides) = instrument.get_scenario_pricing_overrides() {
            assert!(
                overrides.scenario_price_shock_decimal.is_some(),
                "scenario_price_shock_decimal should be set in scenario_pricing_overrides"
            );
            let shock = overrides.scenario_price_shock_decimal.unwrap();
            assert!(
                (shock - (-0.05)).abs() < 1e-12,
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
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();

    let mut bond = test_bond("BOND1", base_date, 100.0, 365, 0.05, Attributes::new());
    bond.instrument_pricing_overrides
        .market_quotes
        .quoted_z_spread = Some(0.0);
    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(bond)];

    let scenario = ScenarioSpec {
        id: "bond_spread_shock".into(),
        name: Some("Bond Spread Shock".into()),
        description: None,
        operations: vec![OperationSpec::InstrumentSpreadBpByType {
            instrument_types: vec![InstrumentType::Bond],
            bp: 100.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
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
        (stored - 100.0).abs() < 1e-12,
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

    let mut bond = test_bond(
        "BOND1",
        base_date,
        1_000_000.0,
        1825,
        0.05,
        Attributes::new(),
    );

    let pv_base = bond.value(&market, base_date).expect("base PV").amount();

    // Explicitly bind the existing zero-Z basis for the shocked route.
    // The opening model valuation above remains independently unquoted.
    bond.instrument_pricing_overrides
        .market_quotes
        .quoted_z_spread = Some(0.0);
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
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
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
    // Annual USD 50k coupons ending Dec 31 2029, weekend Following,
    // ACT/365F Hagan-West discounts and annually compounded Z-spread.
    // Independent cashflow PVs, with a microdollar roundoff tolerance.
    assert!(
        (pv_base - 1042071.3955709524).abs() < 1e-6,
        "base {pv_base}"
    );
    assert!(
        (pv_shocked - 997683.2594318239).abs() < 1e-6,
        "spread {pv_shocked}"
    );
}

#[test]
fn test_instrument_attr_price_shock_matching() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();

    let mut instruments: Vec<Box<dyn Instrument>> = vec![
        Box::new(test_bond(
            "ENERGY_BBB",
            base_date,
            100.0,
            365,
            0.05,
            Attributes::new()
                .with_meta("sector", "Energy")
                .with_meta("rating", "BBB"),
        )),
        Box::new(test_bond(
            "TECH_AA",
            base_date,
            100.0,
            365,
            0.05,
            Attributes::new()
                .with_meta("sector", "Technology")
                .with_meta("rating", "AA"),
        )),
    ];

    let mut attrs = IndexMap::new();
    attrs.insert("SECTOR".into(), "energy".into());
    attrs.insert("rating".into(), "bbb".into());

    let scenario = ScenarioSpec {
        id: "attr_price_shock".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::InstrumentPricePctByAttr { attrs, pct: -4.0 }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
        as_of: base_date,
    };

    let err = engine
        .apply(&scenario, &mut ctx)
        .expect_err("case mismatch must not select");
    assert!(matches!(
        err,
        finstack_quant_scenarios::Error::NoInstrumentMatch { .. }
    ));
    for instrument in ctx.instruments.as_ref().expect("inventory").iter() {
        assert!(
            instrument
                .get_scenario_pricing_overrides()
                .expect("overrides")
                .is_empty()
        );
    }
    for (k, v, rating) in [
        ("SECTOR", "Energy", "BBB"),
        ("sector", "energy", "BBB"),
        ("sector", "Energy", "AA"),
    ] {
        let mismatched = ScenarioSpec {
            operations: vec![OperationSpec::InstrumentPricePctByAttr {
                attrs: IndexMap::from([(k.into(), v.into()), ("rating".into(), rating.into())]),
                pct: 0.0,
            }],
            ..scenario.clone()
        };
        assert!(matches!(
            engine.apply(&mismatched, &mut ctx),
            Err(finstack_quant_scenarios::Error::NoInstrumentMatch { .. })
        ));
    }
    let exact = ScenarioSpec {
        operations: vec![OperationSpec::InstrumentPricePctByAttr {
            attrs: IndexMap::from([
                ("sector".into(), "Energy".into()),
                ("rating".into(), "BBB".into()),
            ]),
            pct: -4.0,
        }],
        ..scenario
    };
    let report = engine.apply(&exact, &mut ctx).expect("exact pair match");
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
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();

    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(test_bond(
        "ENERGY_BBB",
        base_date,
        100.0,
        365,
        0.05,
        Attributes::new().with_meta("sector", "Energy"),
    ))];

    let mut attrs = IndexMap::new();
    attrs.insert("sector".into(), "Utilities".into());

    let scenario = ScenarioSpec {
        id: "attr_price_shock_none".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::InstrumentPricePctByAttr { attrs, pct: -4.0 }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
        as_of: base_date,
    };

    let err = engine
        .apply(&scenario, &mut ctx)
        .expect_err("unresolved instrument target");
    assert!(matches!(
        err,
        finstack_quant_scenarios::Error::NoInstrumentMatch { .. }
    ));
    assert!(
        err.to_string()
            .contains("No instruments matched attribute filter"),
        "{err}"
    );
    assert!(
        instruments[0]
            .get_scenario_pricing_overrides()
            .expect("overrides")
            .is_empty()
    );
}

#[test]
fn test_instrument_shock_empty_list() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();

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
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
        as_of: base_date,
    };

    let err = engine
        .apply(&scenario, &mut ctx)
        .expect_err("unresolved instrument target");
    assert!(matches!(
        err,
        finstack_quant_scenarios::Error::NoInstrumentMatch { .. }
    ));
    assert!(
        err.to_string()
            .contains("No instruments matched instrument types"),
        "{err}"
    );
    assert!(instruments.is_empty());
}

#[test]
fn test_instrument_shock_no_matching_types() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();

    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(test_bond(
        "BOND1",
        base_date,
        100.0,
        365,
        0.05,
        Attributes::new(),
    ))];

    let scenario = ScenarioSpec {
        id: "no_match_shock".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::InstrumentPricePctByType {
            instrument_types: vec![InstrumentType::Cds], // Looking for CDS, have Bond
            pct: -5.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
        as_of: base_date,
    };

    let err = engine
        .apply(&scenario, &mut ctx)
        .expect_err("unresolved instrument target");
    assert!(matches!(
        err,
        finstack_quant_scenarios::Error::NoInstrumentMatch { .. }
    ));
    assert!(
        err.to_string()
            .contains("No instruments matched instrument types"),
        "{err}"
    );
    assert!(
        instruments[0]
            .get_scenario_pricing_overrides()
            .expect("overrides")
            .is_empty()
    );
}

#[test]
fn test_instrument_shock_without_instruments_provided() {
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();

    let scenario = ScenarioSpec {
        id: "no_instruments".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::InstrumentPricePctByType {
            instrument_types: vec![InstrumentType::Bond],
            pct: -5.0,
        }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: None, // No instruments provided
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
    use finstack_quant_valuations::instruments::fixed_income::term_loan::TermLoan;
    use finstack_quant_valuations::instruments::rates::deposit::Deposit;

    let mut instruments: Vec<Box<dyn Instrument>> = vec![
        Box::new(Bond::example().expect("bond")),
        Box::new(Deposit::example().expect("unmatched deposit")),
        Box::new(TermLoan::example().expect("term loan")),
    ];
    let scenario = ScenarioSpec {
        id: "multi_type_shock".into(),
        operations: vec![OperationSpec::InstrumentPricePctByType {
            instrument_types: vec![InstrumentType::Bond, InstrumentType::TermLoan],
            pct: -10.0,
        }],
        ..Default::default()
    };
    let mut market = MarketContext::new();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
        as_of: Date::from_calendar_date(2025, Month::January, 1).unwrap(),
    };

    let report = ScenarioEngine::default()
        .apply(&scenario, &mut ctx)
        .unwrap();
    assert_eq!(report.operations_applied, 2);
    assert_eq!(report.changes.changed_instrument_indices, [0, 2]);
    assert!(report.warnings.is_empty());
    for (i, instrument) in instruments.iter().enumerate() {
        let shock = instrument
            .get_scenario_pricing_overrides()
            .expect("instrument supports price shocks")
            .scenario_price_shock_decimal;
        if i == 1 {
            assert_eq!(shock, None, "unmatched deposit changed");
        } else {
            assert!(
                (shock.expect("matched price shock") + 0.10).abs() < 1e-12,
                "expected a 10% price reduction for {}",
                instrument.id()
            );
        }
    }
}

#[test]
fn test_empty_attr_filter_is_rejected() {
    // Empty `attrs` would silently match every instrument, hiding user intent.
    // Validation now rejects it at engine entry; callers should use
    // `InstrumentPricePctByType` when they mean "all instruments of type T".
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();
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
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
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
    let base_date = Date::from_calendar_date(2025, Month::January, 1).unwrap();
    let mut market = MarketContext::new();

    let mut instruments: Vec<Box<dyn Instrument>> = vec![Box::new(test_bond(
        "TAGONLY",
        base_date,
        100.0,
        365,
        0.05,
        Attributes::new().with_tag("Energy"),
    ))];

    let mut attrs = IndexMap::new();
    attrs.insert("sector".into(), "Energy".into());

    let scenario = ScenarioSpec {
        id: "meta_only".into(),
        name: None,
        description: None,
        operations: vec![OperationSpec::InstrumentPricePctByAttr { attrs, pct: -3.0 }],
        priority: 0,
        template_lineage: Vec::new(),
        resolution_mode: Default::default(),
    };

    let engine = ScenarioEngine::default();
    let mut ctx = ExecutionContext {
        market: &mut market,
        model: None,
        instruments: Some(&mut instruments),
        calendar: None,
        as_of: base_date,
    };

    let err = engine
        .apply(&scenario, &mut ctx)
        .expect_err("unresolved instrument target");
    assert!(matches!(
        err,
        finstack_quant_scenarios::Error::NoInstrumentMatch { .. }
    ));
    assert!(
        err.to_string()
            .contains("No instruments matched attribute filter"),
        "{err}"
    );
    assert!(
        instruments[0]
            .get_scenario_pricing_overrides()
            .expect("overrides")
            .is_empty()
    );
}

/// A selected CDS cannot consume a settlement Z-spread. Reject the entire request.
#[test]
fn spread_shock_on_cds_is_reported_not_applied() {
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
        calendar: None,
        as_of: base_date,
    };
    let error = ScenarioEngine::default()
        .apply(&scenario, &mut ctx)
        .expect_err("unsupported CDS spread");
    assert_eq!(
        error,
        finstack_quant_scenarios::Error::UnsupportedInstrumentShock {
            shock_kind: "spread".into(),
            inst_type: InstrumentType::Cds,
            instrument_id: cds_id,
        }
    );
    assert!(
        instruments[0]
            .get_scenario_pricing_overrides()
            .expect("CDS overrides")
            .is_empty()
    );
    assert!(
        !instruments[0]
            .attributes()
            .meta
            .contains_key("scenario_spread_shock_bp"),
        "no inert metadata may be written"
    );
}

/// Matching a regional-bank CDS is distinct from matching no inventory.
#[test]
fn attr_spread_shock_matching_only_a_cds_rejects_unsupported_route() {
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
        calendar: None,
        as_of: base_date,
    };
    let error = ScenarioEngine::default()
        .apply(&scenario, &mut ctx)
        .expect_err("unsupported CDS spread");
    assert_eq!(
        error,
        finstack_quant_scenarios::Error::UnsupportedInstrumentShock {
            shock_kind: "spread".into(),
            inst_type: InstrumentType::Cds,
            instrument_id: cds_id,
        }
    );
    assert!(
        instruments[0]
            .get_scenario_pricing_overrides()
            .expect("CDS overrides")
            .is_empty()
    );
}

#[test]
fn explicit_settlement_z_center_is_shifted_once_in_the_signed_mark() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_scenarios::{AppliedShockTarget, InstrumentParameter};
    let as_of = time::macros::date!(2025 - 01 - 01);
    // SCENARIOS-011. One USD 105 payment at ACT/365F time 1, no settlement lag.
    // Offline Decimal (45 digits): D(1)=exp(-.03), quoted Z=.01.
    // Two 25 bp moves give 105 exp(-.045); a -5% mark shock then gives
    // 95.3607488128517157. A tolerance of 1e-11 USD allows binary64
    // exponent evaluation and rounding at the signed-mark boundary.
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots(vec![(0.0, 1.0), (1.0, 0.9704455335485082)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let mut market = MarketContext::new().insert(curve).expect("discount market");
    let mut bond = test_bond("BOND-Z", as_of, 100.0, 365, 0.05, Attributes::new());
    bond.quote_compounding = finstack_quant_core::math::Compounding::Continuous;
    bond.instrument_pricing_overrides
        .market_quotes
        .quoted_z_spread = Some(0.01);
    assert!(
        (bond.value(&market, as_of).expect("opening mark").amount() - 100.88289111099394).abs()
            < 1e-11
    );
    let mut inventory: Vec<Box<dyn Instrument>> = vec![Box::new(bond.clone())];
    let spread = OperationSpec::InstrumentSpreadBpByType {
        instrument_types: vec![InstrumentType::Bond],
        bp: 25.0,
    };
    let spec = ScenarioSpec {
        id: "shift-z".into(),
        operations: vec![
            spread.clone(),
            spread,
            OperationSpec::InstrumentPricePctByType {
                instrument_types: vec![InstrumentType::Bond],
                pct: -5.0,
            },
        ],
        ..Default::default()
    };
    let report = ScenarioEngine::default()
        .apply(
            &spec,
            &mut ExecutionContext {
                market: &mut market,
                model: None,
                instruments: Some(&mut inventory),
                calendar: None,
                as_of,
            },
        )
        .expect("admitted");
    let AppliedShockTarget::Instruments { indices, overrides } =
        &report.applied_shocks[1].applies_to
    else {
        panic!("missing instrument effect");
    };
    assert_eq!(indices, &[0]);
    assert_eq!(overrides.len(), 1);
    assert_eq!(overrides[0].root_id, "BOND-Z");
    assert_eq!(overrides[0].parameter, InstrumentParameter::SpreadBp);
    assert_eq!(overrides[0].before, Some(25.0));
    assert_eq!(overrides[0].after, Some(50.0));
    let result = inventory[0]
        .value(&market, as_of)
        .expect("selected bond model");
    assert!((result.amount() - 95.36074881285172).abs() < 1e-11);

    // Separate held-book request on the original inputs. Two such bonds and
    // a +10% aggregate price adjustment give 2.2 times the analytic mark.
    use finstack_quant_valuations::instruments::{
        composite::{CompositeLegSpec, CompositeSpec, RebalanceRule, WeightingMethod},
        json_loader::InstrumentJson,
    };
    let mut second = bond.clone();
    second.id = "BOND-Y".into();
    let book = CompositeSpec::new(
        "BONDS",
        Currency::USD,
        finstack_quant_core::money::Money::from((200_i64, Currency::USD)),
        vec![
            CompositeLegSpec::new("BOND-Z", InstrumentJson::Bond(bond), 1.0),
            CompositeLegSpec::new("BOND-Y", InstrumentJson::Bond(second), 1.0),
        ],
        WeightingMethod::FixedQuantity,
        RebalanceRule::Manual,
    )
    .initialize_fixed(as_of)
    .expect("held bonds")
    .instrument;
    let mut books: Vec<Box<dyn Instrument>> = vec![Box::new(book)];
    let mut book_spec = spec;
    book_spec
        .operations
        .push(OperationSpec::InstrumentPricePctByType {
            instrument_types: vec![InstrumentType::Composite],
            pct: 10.0,
        });
    ScenarioEngine::default()
        .apply(
            &book_spec,
            &mut ExecutionContext {
                market: &mut market,
                model: None,
                instruments: Some(&mut books),
                calendar: None,
                as_of,
            },
        )
        .expect("nested repricing");
    let held = books[0].value(&market, as_of).expect("held bond mark");
    assert!((held.amount() - 209.79364738827377).abs() < 1e-11);
}

#[test]
fn full_wipeout_requires_successful_base_pricing() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    let as_of = time::macros::date!(2025 - 01 - 01);
    let bond = test_bond("WIPEOUT", as_of, 100.0, 365, 0.05, Attributes::new());
    let mut inventory: Vec<Box<dyn Instrument>> = vec![Box::new(bond)];
    let mut market = MarketContext::new();
    let spec = ScenarioSpec {
        id: "wipeout".into(),
        operations: vec![OperationSpec::InstrumentPricePctByType {
            instrument_types: vec![InstrumentType::Bond],
            pct: -100.0,
        }],
        ..Default::default()
    };
    ScenarioEngine::default()
        .apply(
            &spec,
            &mut ExecutionContext {
                market: &mut market,
                model: None,
                instruments: Some(&mut inventory),
                calendar: None,
                as_of,
            },
        )
        .expect("price override");
    assert!(
        inventory[0].value(&market, as_of).is_err(),
        "missing discount curve must still fail"
    );
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots(vec![(0.0, 1.0), (1.0, 0.95)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("discount curve");
    let market = market.insert(curve).expect("priced market");
    let mark = inventory[0]
        .value(&market, as_of)
        .expect("admitted base pricing");
    assert_eq!(mark.amount(), 0.0);
}

#[test]
fn blank_and_duplicate_predicates_are_invalid() {
    let spec = r#"{"id":"blank","operations":[{"kind":"instrument_price_pct_by_attr","attrs":{" ":"x"},"pct":0}]}"#;
    assert!(ScenarioSpec::from_json(spec).is_err());
    let op = r#"{"kind":"instrument_spread_bp_by_attr","attrs":{"a":"","a":""},"bp":0}"#;
    assert!(serde_json::from_str::<OperationSpec>(op).is_err());
}

#[test]
fn zero_spread_requires_explicit_center_and_failure_is_atomic() {
    let as_of = time::macros::date!(2025 - 01 - 01);
    let mut market = MarketContext::new();
    let mut quoted = test_bond("QUOTED", as_of, 100.0, 365, 0.05, Attributes::new());
    quoted
        .instrument_pricing_overrides
        .market_quotes
        .quoted_z_spread = Some(0.0);
    let unquoted = test_bond("UNQUOTED", as_of, 100.0, 365, 0.05, Attributes::new());
    let mut inventory: Vec<Box<dyn Instrument>> = vec![Box::new(quoted), Box::new(unquoted)];
    for bp in [0.0, 100.0] {
        let spec = ScenarioSpec {
            id: "strict-spread".into(),
            operations: vec![OperationSpec::InstrumentSpreadBpByType {
                instrument_types: vec![InstrumentType::Bond],
                bp,
            }],
            ..Default::default()
        };
        let err = ScenarioEngine::default()
            .apply(
                &spec,
                &mut ExecutionContext {
                    market: &mut market,
                    model: None,
                    instruments: Some(&mut inventory),
                    calendar: None,
                    as_of,
                },
            )
            .expect_err("unset center");
        assert!(err.to_string().contains("UNQUOTED"));
        assert!(
            inventory[0]
                .get_scenario_pricing_overrides()
                .expect("overrides")
                .is_empty()
        );
    }
}

#[test]
fn valid_spread_selection_cannot_mask_a_negative_stored_price_factor() {
    let as_of = time::macros::date!(2025 - 01 - 01);
    let mut market = MarketContext::new();
    let mut bond = test_bond("INVALID-PRICE", as_of, 100.0, 365, 0.05, Attributes::new());
    bond.instrument_pricing_overrides
        .market_quotes
        .quoted_z_spread = Some(0.0);
    bond.scenario_pricing_overrides = bond
        .scenario_pricing_overrides
        .with_scenario_price_shock_decimal(-1.01);
    let mut inventory: Vec<Box<dyn Instrument>> = vec![Box::new(bond)];
    let spec = ScenarioSpec {
        id: "invalid-opening-factor".into(),
        operations: vec![OperationSpec::InstrumentSpreadBpByType {
            instrument_types: vec![InstrumentType::Bond],
            bp: 25.0,
        }],
        ..Default::default()
    };
    let err = ScenarioEngine::default()
        .apply(
            &spec,
            &mut ExecutionContext {
                market: &mut market,
                model: None,
                instruments: Some(&mut inventory),
                calendar: None,
                as_of,
            },
        )
        .expect_err("a price loss beyond 100% must fail even on a spread action");
    assert!(err.to_string().contains("scenario_price_shock_decimal"));
    let opening = inventory[0]
        .get_scenario_pricing_overrides()
        .expect("quoted bond");
    assert_eq!(opening.scenario_price_shock_decimal, Some(-1.01));
    assert_eq!(opening.scenario_spread_shock_bp, None);
}

#[test]
fn sequential_gain_and_loss_use_the_canonical_decimal_change() {
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations::instruments::{
        PricingOptions, equity::spot::Equity, rates::deposit::Deposit,
    };

    let as_of = time::macros::date!(2024 - 01 - 03);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots([(0.0, 1.0), (1.0, 1.0)])
        .day_count(finstack_quant_core::dates::DayCount::Act365F)
        .interp(finstack_quant_core::math::interp::InterpStyle::Linear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Error)
        .build()
        .expect("zero curve");
    let mut market = MarketContext::new().insert(curve).expect("market");
    let mut deposit = Deposit::example().expect("USD deposit");
    deposit.fixed_rate = Some(0_i64.into());
    deposit.notional = Money::from((10_000_000_000_000_000_i64, Currency::USD));
    let equity = Equity::new("LARGE", "LARGE", Currency::USD, 1e8, "USD").with_quoted_spot(1e8);
    let mut inventory: Vec<Box<dyn Instrument>> = vec![Box::new(deposit), Box::new(equity)];
    let action = |pct| OperationSpec::InstrumentPricePctByType {
        instrument_types: vec![InstrumentType::Deposit, InstrumentType::Equity],
        pct,
    };
    let spec = ScenarioSpec {
        id: "gain_then_loss".into(),
        operations: vec![action(10.0), action(-10.0)],
        ..Default::default()
    };
    ScenarioEngine::default()
        .apply(
            &spec,
            &mut ExecutionContext {
                market: &mut market,
                model: None,
                instruments: Some(&mut inventory),
                calendar: None,
                as_of,
            },
        )
        .expect("ordered gain and loss");
    // On the start date the deposit holder receives par at maturity.
    // Each base is USD 10^16. The exact factors 11/10 and 9/10 leave
    // 99/100 of each mark, with a canonical decimal change of −0.01.
    let expected = Money::from((9_900_000_000_000_000_i64, Currency::USD));
    for instrument in inventory {
        assert_eq!(
            instrument
                .get_scenario_pricing_overrides()
                .expect("selected")
                .scenario_price_shock_decimal,
            Some(-0.01)
        );
        assert_eq!(instrument.value(&market, as_of).expect("direct"), expected);
        assert_eq!(
            instrument.value_raw(&market, as_of).expect("raw"),
            9_900_000_000_000_000.0
        );
        assert_eq!(
            instrument
                .price_with_metrics(&market, as_of, &[], PricingOptions::default())
                .expect("registry")
                .value,
            expected
        );
    }
}

#[test]
fn repeated_signed_mark_losses_and_zero_preserve_their_actual_transitions() {
    use finstack_quant_valuations::instruments::equity::spot::Equity;
    let short = Equity::new("SHORT", "SHORT", Currency::USD, -1.0, "USD").with_quoted_spot(100.0);
    let mut inventory: Vec<Box<dyn Instrument>> = vec![Box::new(short)];
    let mut market = MarketContext::new();
    let as_of = time::macros::date!(2025 - 01 - 01);
    let action = |pct| OperationSpec::InstrumentPricePctByType {
        instrument_types: vec![InstrumentType::Equity],
        pct,
    };
    let spec = ScenarioSpec {
        id: "losses".into(),
        operations: vec![action(0.0), action(-60.0), action(-60.0)],
        ..Default::default()
    };
    let report = ScenarioEngine::default()
        .apply(
            &spec,
            &mut ExecutionContext {
                market: &mut market,
                model: None,
                instruments: Some(&mut inventory),
                calendar: None,
                as_of,
            },
        )
        .expect("losses");
    let finstack_quant_scenarios::AppliedShockTarget::Instruments { indices, overrides } =
        &report.applied_shocks[0].applies_to
    else {
        panic!("missing instrument effect");
    };
    assert!(indices.is_empty());
    assert_eq!(overrides.len(), 1);
    assert_eq!(overrides[0].before, None);
    assert_eq!(overrides[0].after, None);
    // SCENARIOS-011: two consecutive -60% losses leave 16% of the signed mark.
    // USD 1e-12 covers the decimal shock's binary64 factor reconstruction.
    assert!(
        (inventory[0]
            .value(&market, as_of)
            .expect("signed mark")
            .amount()
            - (-16.0))
            .abs()
            < 1e-12
    );

    // A single inventory replacement cannot apply two sequential discounts,
    // even when all the aggregate counters and individual marks agree.
    let mut collapsed = report;
    collapsed.actions.pop();
    collapsed.actions[1].shock_count = 2;
    collapsed.actions[1].changed_effects = 2;
    collapsed.user_operations = 2;
    collapsed.expanded_operations = 2;
    collapsed.changed_actions = 1;
    let error = collapsed.validate_evidence().expect_err("merged actions");
    assert!(
        error.to_string().contains("action or effect evidence"),
        "{error}"
    );
}

/// Full SCENARIOS-016 SVB stress. The first USD-SOFR shape point is
/// 2Y -50 bp, so its flat front and the -100 bp parallel move put the 1Y
/// continuous rate at 1.5%. A 100 bp explicit settlement Z plus 150 bp
/// puts total discounting at 4%. One USD 105 payment at ACT/365F time 1.
/// Offline Decimal (50 digits): exp(-.015) and 105 exp(-.04). Allow
/// 1e-14 on discount/FX and 1e-11 USD on revaluation for binary64 logs,
/// exponentials and coupon arithmetic. Native integer marks are exact.
#[test]
fn svb_template_delivers_every_leg_and_reprices_a_regional_bank() {
    use finstack_quant_core::dates::{DayCount, DayCountContextState, VolatilityClock};
    use finstack_quant_core::market_data::scalars::MarketScalar;
    use finstack_quant_core::market_data::surfaces::{
        VolInterpolationMode, VolQuoteType, VolSurface, VolSurfaceAxis,
    };
    use finstack_quant_core::market_data::term_structures::DiscountCurve;
    use finstack_quant_core::math::Compounding;
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_core::money::{
        Money,
        fx::{FxConversionPolicy, FxMatrix, FxQuery, SimpleFxProvider},
    };
    use std::sync::Arc;
    let as_of = time::macros::date!(2025 - 01 - 01);
    let curve = DiscountCurve::builder("USD-OIS")
        .base_date(as_of)
        .knots(vec![
            (0.0, 1.0),
            (1.0, 0.9704455335485082),
            (11.0, 0.7189237334319262),
        ])
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Extend)
        .build()
        .expect("3% discount curve");
    let surface = VolSurface::builder("SPX_VOL")
        .expiries(&[0.5, 1.0])
        .secondary_values(&[95.0, 100.0])
        .secondary_axis(VolSurfaceAxis::Strike)
        .quote_type(VolQuoteType::BlackLognormal)
        .interpolation_mode(VolInterpolationMode::Vol)
        .expiry_clock(
            VolatilityClock::new(as_of, DayCount::Act365F, DayCountContextState::default())
                .expect("ACT/365F"),
        )
        .row(&[0.2, 0.2])
        .row(&[0.2, 0.2])
        .build()
        .expect("vol surface");
    let provider = Arc::new(SimpleFxProvider::new());
    provider
        .set_quotes(&[(Currency::EUR, Currency::USD, 1.10)])
        .expect("EUR/USD");
    let mut market = MarketContext::new()
        .insert(curve)
        .expect("market")
        .insert_price(
            "SPX",
            MarketScalar::price(Money::from((100_i64, Currency::USD))),
        )
        .insert_price(
            "KRE",
            MarketScalar::price(Money::from((50_i64, Currency::USD))),
        )
        .insert_surface(surface)
        .insert_fx(FxMatrix::new(provider, None));
    let mut bond = test_bond(
        "REGIONAL-Z",
        as_of,
        100.0,
        365,
        0.05,
        Attributes::new().with_meta("sector", "regional_banks"),
    );
    bond.quote_compounding = Compounding::Continuous;
    bond.instrument_pricing_overrides
        .market_quotes
        .quoted_z_spread = Some(0.01);
    let mut inventory: Vec<Box<dyn Instrument>> = vec![Box::new(bond)];
    let spec = finstack_quant_scenarios::build_from_template("svb_2023")
        .expect("SVB")
        .retarget(&IndexMap::from([("USD-SOFR".into(), "USD-OIS".into())]))
        .expect("bind");
    let report = ScenarioEngine::default()
        .apply(
            &spec,
            &mut ExecutionContext {
                market: &mut market,
                model: None,
                instruments: Some(&mut inventory),
                calendar: None,
                as_of,
            },
        )
        .expect("fully bound template");
    assert_eq!(report.changed_actions, 7);
    assert_eq!(
        report.template_lineage[0].components,
        [
            "svb_2023_rates",
            "svb_2023_credit",
            "svb_2023_equity",
            "svb_2023_vol",
            "svb_2023_fx"
        ]
    );
    assert!(
        (market
            .get_discount("USD-OIS")
            .expect("curve")
            .df(1.0)
            .expect("1Y")
            - 0.9851119396030627)
            .abs()
            < 1e-14
    );
    assert_eq!(
        inventory[0]
            .get_scenario_pricing_overrides()
            .expect("override")
            .scenario_spread_shock_bp,
        Some(150.0)
    );
    assert!(
        (inventory[0]
            .value(&market, as_of)
            .expect("bank bond")
            .amount()
            - 100.88289111099394)
            .abs()
            < 1e-11
    );
    assert_eq!(
        market.get_price("KRE").expect("KRE").get_price(),
        Some(Money::from((40_i64, Currency::USD)))
    );
    assert_eq!(
        market.get_price("SPX").expect("SPX").get_price(),
        Some(Money::from((95_i64, Currency::USD)))
    );
    assert!((market.get_surface("SPX_VOL").expect("vol").vols()[0] - 0.35).abs() <= f64::EPSILON);
    let query = FxQuery::new(
        Currency::EUR,
        Currency::USD,
        as_of,
        FxConversionPolicy::CashflowDate,
    );
    assert!((market.fx().expect("FX").rate(query).expect("EUR/USD").rate - 1.089).abs() < 1e-14);
}
