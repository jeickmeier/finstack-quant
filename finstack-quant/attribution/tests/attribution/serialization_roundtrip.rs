//! Attribution JSON serialization roundtrip tests.
//!
//! Ensures attribution envelopes, configuration types, and model parameters
//! can be serialized to JSON and deserialized back without loss.

use finstack_quant_attribution::{
    AttributionEnvelope, AttributionFactor, AttributionMethod, AttributionOptions,
    AttributionSchema, AttributionSpec, ExecutionPolicy, ModelParamsSnapshot,
};
use finstack_quant_cashflows::builder::{DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::create_date;
use finstack_quant_core::market_data::context::MarketContextState;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::fixed_income::{
    AntiDilutionPolicy, ConversionPolicy, ConversionSpec, DividendAdjustment,
};
use finstack_quant_valuations::instruments::json_loader::InstrumentJson;
use time::Month;

#[test]
fn test_attribution_envelope_json_roundtrip() {
    let bond = {
    let __issue = create_date(2024, Month::January, 1).unwrap();
    let __maturity = create_date(2034, Month::January, 1).unwrap();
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
            .id("TEST-BOND".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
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

    let spec = AttributionSpec {
        instrument: InstrumentJson::Bond(bond),
        inputs: finstack_quant_attribution::AttributionInputs {
            market_t0: MarketContextState {
                fixing_cutoff: None,
                fixings_known_through: None,
                published_fixings: Default::default(),
                schema_version: finstack_quant_core::wire::SchemaVersion::CURRENT,
                curves: vec![],
                fx: None,
                surfaces: vec![],
                prices: std::collections::BTreeMap::new(),
                series: vec![],
                inflation_indices: vec![],
                dividends: vec![],
                credit_indices: vec![],
                fx_delta_vol_surfaces: vec![],
                hierarchy: None,
                overnight_projections: Default::default(),
                student_t_fits: Vec::new(),
                cap_floor_hw1f_models: Vec::new(),
                swaption_hw1f_models: Vec::new(),
                stochastic_vol_models: Vec::new(),
                vol_cubes: vec![],
            },
            market_t1: MarketContextState {
                fixing_cutoff: None,
                fixings_known_through: None,
                published_fixings: Default::default(),
                schema_version: finstack_quant_core::wire::SchemaVersion::CURRENT,
                curves: vec![],
                fx: None,
                surfaces: vec![],
                prices: std::collections::BTreeMap::new(),
                series: vec![],
                inflation_indices: vec![],
                dividends: vec![],
                credit_indices: vec![],
                fx_delta_vol_surfaces: vec![],
                hierarchy: None,
                overnight_projections: Default::default(),
                student_t_fits: Vec::new(),
                cap_floor_hw1f_models: Vec::new(),
                swaption_hw1f_models: Vec::new(),
                stochastic_vol_models: Vec::new(),
                vol_cubes: vec![],
            },
            options: AttributionOptions::new(
                create_date(2025, Month::January, 1).unwrap(),
                create_date(2025, Month::January, 2).unwrap(),
                AttributionMethod::Parallel,
            ),
        },
    };

    let envelope = AttributionEnvelope::new(spec);

    // Serialize to JSON
    let json = serde_json::to_string_pretty(&envelope).unwrap();

    // Deserialize back
    let parsed: AttributionEnvelope = serde_json::from_str(&json).unwrap();

    // Verify schema version
    assert_eq!(parsed.schema, AttributionSchema::Attribution);

    // Verify dates
    assert_eq!(
        parsed.attribution.inputs.options.as_of_t0,
        envelope.attribution.inputs.options.as_of_t0
    );
    assert_eq!(
        parsed.attribution.inputs.options.as_of_t1,
        envelope.attribution.inputs.options.as_of_t1
    );

    // Verify method
    assert!(matches!(
        parsed.attribution.inputs.options.method,
        AttributionMethod::Parallel
    ));
}

#[test]
fn test_attribution_envelope_deserialization_rejects_unknown_schema() {
    let bond = {
    let __issue = create_date(2024, Month::January, 1).unwrap();
    let __maturity = create_date(2034, Month::January, 1).unwrap();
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
            .id("TEST-BOND".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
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

    let spec = AttributionSpec {
        instrument: InstrumentJson::Bond(bond),
        inputs: finstack_quant_attribution::AttributionInputs {
            market_t0: MarketContextState {
                fixing_cutoff: None,
                fixings_known_through: None,
                published_fixings: Default::default(),
                schema_version: finstack_quant_core::wire::SchemaVersion::CURRENT,
                curves: vec![],
                fx: None,
                surfaces: vec![],
                prices: std::collections::BTreeMap::new(),
                series: vec![],
                inflation_indices: vec![],
                dividends: vec![],
                credit_indices: vec![],
                fx_delta_vol_surfaces: vec![],
                hierarchy: None,
                overnight_projections: Default::default(),
                student_t_fits: Vec::new(),
                cap_floor_hw1f_models: Vec::new(),
                swaption_hw1f_models: Vec::new(),
                stochastic_vol_models: Vec::new(),
                vol_cubes: vec![],
            },
            market_t1: MarketContextState {
                fixing_cutoff: None,
                fixings_known_through: None,
                published_fixings: Default::default(),
                schema_version: finstack_quant_core::wire::SchemaVersion::CURRENT,
                curves: vec![],
                fx: None,
                surfaces: vec![],
                prices: std::collections::BTreeMap::new(),
                series: vec![],
                inflation_indices: vec![],
                dividends: vec![],
                credit_indices: vec![],
                fx_delta_vol_surfaces: vec![],
                hierarchy: None,
                overnight_projections: Default::default(),
                student_t_fits: Vec::new(),
                cap_floor_hw1f_models: Vec::new(),
                swaption_hw1f_models: Vec::new(),
                stochastic_vol_models: Vec::new(),
                vol_cubes: vec![],
            },
            options: AttributionOptions::new(
                create_date(2025, Month::January, 1).unwrap(),
                create_date(2025, Month::January, 2).unwrap(),
                AttributionMethod::Parallel,
            ),
        },
    };

    let envelope = AttributionEnvelope::new(spec);
    let mut value = serde_json::to_value(envelope).expect("serialize attribution envelope");
    value["schema"] = serde_json::Value::String("finstack_quant.attribution/2".to_string());

    let error = serde_json::from_value::<AttributionEnvelope>(value)
        .expect_err("unknown schema must fail during deserialization");
    assert!(
        error.to_string().contains("unknown variant"),
        "schema error should be explicit, got: {error}"
    );
}

#[test]
fn test_attribution_envelope_waterfall_roundtrip() {
    use finstack_quant_attribution::AttributionFactor;

    let bond = {
    let __issue = create_date(2024, Month::January, 1).unwrap();
    let __maturity = create_date(2034, Month::January, 1).unwrap();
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
            .id("TEST-BOND".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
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

    let spec = AttributionSpec {
        instrument: InstrumentJson::Bond(bond),
        inputs: finstack_quant_attribution::AttributionInputs {
            market_t0: MarketContextState {
                fixing_cutoff: None,
                fixings_known_through: None,
                published_fixings: Default::default(),
                schema_version: finstack_quant_core::wire::SchemaVersion::CURRENT,
                curves: vec![],
                fx: None,
                surfaces: vec![],
                prices: std::collections::BTreeMap::new(),
                series: vec![],
                inflation_indices: vec![],
                dividends: vec![],
                credit_indices: vec![],
                fx_delta_vol_surfaces: vec![],
                hierarchy: None,
                overnight_projections: Default::default(),
                student_t_fits: Vec::new(),
                cap_floor_hw1f_models: Vec::new(),
                swaption_hw1f_models: Vec::new(),
                stochastic_vol_models: Vec::new(),
                vol_cubes: vec![],
            },
            market_t1: MarketContextState {
                fixing_cutoff: None,
                fixings_known_through: None,
                published_fixings: Default::default(),
                schema_version: finstack_quant_core::wire::SchemaVersion::CURRENT,
                curves: vec![],
                fx: None,
                surfaces: vec![],
                prices: std::collections::BTreeMap::new(),
                series: vec![],
                inflation_indices: vec![],
                dividends: vec![],
                credit_indices: vec![],
                fx_delta_vol_surfaces: vec![],
                hierarchy: None,
                overnight_projections: Default::default(),
                student_t_fits: Vec::new(),
                cap_floor_hw1f_models: Vec::new(),
                swaption_hw1f_models: Vec::new(),
                stochastic_vol_models: Vec::new(),
                vol_cubes: vec![],
            },
            options: AttributionOptions::new(
                create_date(2025, Month::January, 1).unwrap(),
                create_date(2025, Month::January, 2).unwrap(),
                AttributionMethod::Waterfall(vec![
                    AttributionFactor::Carry,
                    AttributionFactor::RatesCurves,
                    AttributionFactor::CreditCurves,
                ]),
            ),
        },
    };

    let envelope = AttributionEnvelope::new(spec);
    let json = serde_json::to_string_pretty(&envelope).unwrap();
    let parsed: AttributionEnvelope = serde_json::from_str(&json).unwrap();

    // Verify waterfall method with correct order
    if let AttributionMethod::Waterfall(factors) = parsed.attribution.inputs.options.method {
        assert_eq!(factors.len(), 3);
        assert_eq!(factors[0], AttributionFactor::Carry);
        assert_eq!(factors[1], AttributionFactor::RatesCurves);
        assert_eq!(factors[2], AttributionFactor::CreditCurves);
    } else {
        panic!("Expected Waterfall method");
    }
}

#[test]
fn test_attribution_options_roundtrip() {
    let options = AttributionOptions {
        tolerance_abs: Some(0.01),
        tolerance_pct: Some(0.001),
        metrics: Some(vec!["theta".to_string(), "dv01".to_string()]),
        strict_validation: Some(false),
        execution_policy: Some(ExecutionPolicy::Serial),
        ..AttributionOptions::new(
            create_date(2025, Month::January, 1).unwrap(),
            create_date(2025, Month::January, 2).unwrap(),
            AttributionMethod::Parallel,
        )
    };

    let json = serde_json::to_string(&options).unwrap();
    let parsed: AttributionOptions = serde_json::from_str(&json).unwrap();

    assert_eq!(parsed.tolerance_abs, Some(0.01));
    assert_eq!(parsed.tolerance_pct, Some(0.001));
    assert_eq!(parsed.metrics.as_ref().unwrap().len(), 2);
    assert_eq!(parsed.execution_policy, Some(ExecutionPolicy::Serial));
}

#[test]
fn test_attribution_envelope_from_example_json() {
    // Load the example JSON file
    let json = include_str!("json_examples/bond_attribution_parallel.example.json");

    // Parse it
    let envelope: AttributionEnvelope = serde_json::from_str(json).unwrap();

    // Verify structure
    assert_eq!(envelope.schema, AttributionSchema::Attribution);
    assert!(matches!(
        envelope.attribution.inputs.options.method,
        AttributionMethod::Parallel
    ));

    // Verify instrument
    if let InstrumentJson::Bond(bond) = &envelope.attribution.instrument {
        assert_eq!(bond.id.as_str(), "CORP-BOND-001");
        assert_eq!(bond.notional.currency(), Currency::USD);
    } else {
        panic!("Expected Bond instrument");
    }
}

#[test]
fn test_attribution_envelope_to_from_json_helpers() {
    let bond = {
    let __issue = create_date(2024, Month::January, 1).unwrap();
    let __maturity = create_date(2034, Month::January, 1).unwrap();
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
            .id("TEST-BOND".into())
            .notional(Money::new(1_000_000.0, Currency::USD).expect("valid money fixture"))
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

    let spec = AttributionSpec {
        instrument: InstrumentJson::Bond(bond),
        inputs: finstack_quant_attribution::AttributionInputs {
            market_t0: MarketContextState {
                fixing_cutoff: None,
                fixings_known_through: None,
                published_fixings: Default::default(),
                schema_version: finstack_quant_core::wire::SchemaVersion::CURRENT,
                curves: vec![],
                fx: None,
                surfaces: vec![],
                prices: std::collections::BTreeMap::new(),
                series: vec![],
                inflation_indices: vec![],
                dividends: vec![],
                credit_indices: vec![],
                fx_delta_vol_surfaces: vec![],
                hierarchy: None,
                overnight_projections: Default::default(),
                student_t_fits: Vec::new(),
                cap_floor_hw1f_models: Vec::new(),
                swaption_hw1f_models: Vec::new(),
                stochastic_vol_models: Vec::new(),
                vol_cubes: vec![],
            },
            market_t1: MarketContextState {
                fixing_cutoff: None,
                fixings_known_through: None,
                published_fixings: Default::default(),
                schema_version: finstack_quant_core::wire::SchemaVersion::CURRENT,
                curves: vec![],
                fx: None,
                surfaces: vec![],
                prices: std::collections::BTreeMap::new(),
                series: vec![],
                inflation_indices: vec![],
                dividends: vec![],
                credit_indices: vec![],
                fx_delta_vol_surfaces: vec![],
                hierarchy: None,
                overnight_projections: Default::default(),
                student_t_fits: Vec::new(),
                cap_floor_hw1f_models: Vec::new(),
                swaption_hw1f_models: Vec::new(),
                stochastic_vol_models: Vec::new(),
                vol_cubes: vec![],
            },
            options: AttributionOptions::new(
                create_date(2025, Month::January, 1).unwrap(),
                create_date(2025, Month::January, 2).unwrap(),
                AttributionMethod::MetricsBased,
            ),
        },
    };

    let envelope = AttributionEnvelope::new(spec);

    let json_str = serde_json::to_string_pretty(&envelope).unwrap();
    let parsed = serde_json::from_str::<AttributionEnvelope>(&json_str).unwrap();

    assert_eq!(parsed.schema, envelope.schema);
    assert!(matches!(
        parsed.attribution.inputs.options.method,
        AttributionMethod::MetricsBased
    ));
}

#[test]
fn test_attribution_result_envelope_roundtrip() {
    use finstack_quant_attribution::{
        AttributionResult, AttributionResultEnvelope, PnlAttribution,
    };
    use finstack_quant_core::config::results_meta;

    let total = Money::new(1000.0, Currency::USD).expect("valid money fixture");
    let pnl_attr = PnlAttribution::new(
        total,
        "TEST-BOND",
        create_date(2025, Month::January, 1).unwrap(),
        create_date(2025, Month::January, 2).unwrap(),
        AttributionMethod::Parallel,
    );

    let result = AttributionResult {
        attribution: pnl_attr,
        results_meta: results_meta(),
    };

    let envelope = AttributionResultEnvelope::new(result);
    let json_str = serde_json::to_string_pretty(&envelope).unwrap();
    let parsed = serde_json::from_str::<AttributionResultEnvelope>(&json_str).unwrap();

    assert_eq!(parsed.schema, AttributionSchema::Attribution);
    assert_eq!(parsed.result.attribution.total_pnl, total);
}

// Attribution Type Serialization Tests

#[test]
fn attribution_method_rejects_pascal_case_wire() {
    assert!(serde_json::from_str::<AttributionMethod>("\"Parallel\"").is_err());
}

#[test]
fn execution_policy_default_is_serial() {
    assert_eq!(ExecutionPolicy::default(), ExecutionPolicy::Serial);
}

#[test]
fn test_attribution_factor_roundtrip() {
    let factors = vec![
        AttributionFactor::Carry,
        AttributionFactor::RatesCurves,
        AttributionFactor::CreditCurves,
        AttributionFactor::InflationCurves,
        AttributionFactor::Correlations,
        AttributionFactor::Fx,
        AttributionFactor::Volatility,
        AttributionFactor::ModelParameters,
        AttributionFactor::MarketScalars,
    ];

    for factor in factors {
        let json = serde_json::to_string(&factor).unwrap();
        let deserialized: AttributionFactor = serde_json::from_str(&json).unwrap();
        assert_eq!(deserialized, factor);
    }
}

#[test]
fn test_model_params_snapshot_structured_credit_roundtrip() {
    let snapshot = ModelParamsSnapshot::StructuredCredit {
        prepayment_spec: PrepaymentModelSpec::psa(1.5).expect("valid model"),
        default_spec: DefaultModelSpec::constant_cdr(0.02).expect("valid model"),
        recovery_spec: RecoveryModelSpec::constant(0.60, 12).expect("valid model"),
    };

    let json = serde_json::to_string(&snapshot).unwrap();
    let deserialized: ModelParamsSnapshot = serde_json::from_str(&json).unwrap();

    if let ModelParamsSnapshot::StructuredCredit {
        prepayment_spec,
        default_spec,
        recovery_spec,
    } = deserialized
    {
        // Verify prepayment
        assert_eq!(
            prepayment_spec,
            PrepaymentModelSpec::psa(1.5).expect("valid model")
        );

        // Verify default
        assert_eq!(
            default_spec,
            DefaultModelSpec::constant_cdr(0.02).expect("valid model")
        );

        // Verify recovery
        assert_eq!(recovery_spec.get_rate(1).unwrap(), 0.60);
        assert_eq!(recovery_spec.get_lag_months(), 12);
    } else {
        panic!("Expected StructuredCredit variant");
    }
}

#[test]
fn test_model_params_snapshot_convertible_roundtrip() {
    let conversion_spec = ConversionSpec {
        ratio: Some(25.0),
        price: None,
        policy: ConversionPolicy::Voluntary,
        anti_dilution: AntiDilutionPolicy::None,
        dividend_adjustment: DividendAdjustment::None,
        dilution_events: Vec::new(),
    };

    let snapshot = ModelParamsSnapshot::Convertible { conversion_spec };

    let json = serde_json::to_string(&snapshot).unwrap();
    let deserialized: ModelParamsSnapshot = serde_json::from_str(&json).unwrap();

    if let ModelParamsSnapshot::Convertible {
        conversion_spec: cs,
    } = deserialized
    {
        assert_eq!(cs.ratio, Some(25.0));
        assert_eq!(cs.price, None);
    } else {
        panic!("Expected Convertible variant");
    }
}

#[test]
fn test_model_params_snapshot_none_roundtrip() {
    let snapshot = ModelParamsSnapshot::None;

    let json = serde_json::to_string(&snapshot).unwrap();
    let deserialized: ModelParamsSnapshot = serde_json::from_str(&json).unwrap();

    assert!(matches!(deserialized, ModelParamsSnapshot::None));
}

#[test]
fn test_attribution_method_json_structure() {
    // Verify the JSON structure for waterfall matches expected shape
    let method = AttributionMethod::Waterfall(vec![
        AttributionFactor::Carry,
        AttributionFactor::RatesCurves,
    ]);

    let json = serde_json::to_value(&method).unwrap();

    // Should be a tagged enum with the canonical "waterfall" key.
    assert!(json.is_object());
    assert!(json.get("waterfall").is_some());
    assert_eq!(json["waterfall"][0], "carry");
    assert_eq!(json["waterfall"][1], "rates_curves");

    // The waterfall value should be an array of factors
    let factors = json.get("waterfall").unwrap();
    assert!(factors.is_array());
    assert_eq!(factors.as_array().unwrap().len(), 2);
}

#[test]
fn test_model_params_snapshot_json_structure() {
    let snapshot = ModelParamsSnapshot::StructuredCredit {
        prepayment_spec: PrepaymentModelSpec::psa(1.0).expect("valid model"),
        default_spec: DefaultModelSpec::constant_cdr(0.02).expect("valid model"),
        recovery_spec: RecoveryModelSpec::constant(0.60, 12).expect("valid model"),
    };

    let json = serde_json::to_value(&snapshot).unwrap();

    // Should be a tagged enum
    assert!(json.is_object());
    assert!(json.get("structured_credit").is_some());

    // Should contain the three spec fields
    let structured = json.get("structured_credit").unwrap();
    assert!(structured.get("prepayment_spec").is_some());
    assert!(structured.get("default_spec").is_some());
    assert!(structured.get("recovery_spec").is_some());
}

/// Serde roundtrip with the cross-factor detail populated.
#[test]
fn test_populated_detail_fields_roundtrip_through_json() {
    use finstack_quant_attribution::CrossFactorDetail;
    use indexmap::IndexMap;

    let usd = |v: f64| Money::new(v, Currency::USD).expect("valid money fixture");

    let mut attr = finstack_quant_attribution::PnlAttribution::new(
        usd(1000.0),
        "DETAIL-BOND",
        create_date(2025, Month::January, 1).unwrap(),
        create_date(2025, Month::January, 2).unwrap(),
        AttributionMethod::Parallel,
    );

    let mut cross_by_pair = IndexMap::new();
    cross_by_pair.insert("Rates×Credit".to_string(), usd(-2.0));
    attr.cross_factor_detail = Some(CrossFactorDetail {
        total: usd(-2.0),
        by_pair: cross_by_pair,
    });

    let json = serde_json::to_string(&attr).expect("populated detail must serialize to JSON");
    let parsed: finstack_quant_attribution::PnlAttribution =
        serde_json::from_str(&json).expect("roundtrip parse");
    let cross = parsed.cross_factor_detail.expect("cross-factor detail");
    assert_eq!(cross.total, usd(-2.0));
    assert_eq!(cross.by_pair["Rates×Credit"], usd(-2.0));
}
