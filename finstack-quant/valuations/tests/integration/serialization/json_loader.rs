//! Instrument JSON contracts, defaults, schema checks and strict loading limits.

use finstack_quant_core::Result;
use finstack_quant_core::contract::{ContractError, LoadLimits};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::{Attributes, CurveId, InstrumentId};
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::credit_derivatives::{
    cds::CreditDefaultSwap, cds_option::CdsOption, cds_tranche::CdsTranche,
};
use finstack_quant_valuations::instruments::envelope::{
    InstrumentSchema, MAX_JSON_BYTES, instrument_load_error,
};
use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
use finstack_quant_valuations::instruments::fixed_income::{
    inflation_linked_bond::InflationLinkedBond, revolving_credit::RevolvingCredit,
    structured_credit::StructuredCredit,
};
use finstack_quant_valuations::instruments::fx::{fx_spot::FxSpot, fx_swap::FxSwap};
use finstack_quant_valuations::instruments::json_loader::{
    InstrumentEnvelope, InstrumentJson, instrument_registry,
};
use finstack_quant_valuations::instruments::rates::{
    FloatLegSpec,
    basis_swap::BasisSwap,
    cap_floor::{CapFloor, CapFloorParams, RateOptionType},
    repo::{CollateralSpec, Repo},
};
use finstack_quant_valuations::schema;
use rust_decimal::Decimal;
use time::Month;

fn load(json: &str) -> Result<Box<dyn Instrument>> {
    let limits = LoadLimits::default().with_max_bytes(MAX_JSON_BYTES);
    InstrumentEnvelope::from_slice_strict(json.as_bytes(), &limits)
        .map(|(instrument, _)| instrument)
        .map_err(instrument_load_error)
}

#[test]
fn nested_instrument_input_objects_are_closed() {
    let schema = serde_json::to_value(schemars::schema_for!(InstrumentEnvelope))
        .expect("instrument envelope schema");
    // The transparent wrapper delegates validation to the closed cube node.
    assert_eq!(
        schema["$defs"]["SabrParameters"]["$ref"],
        "#/$defs/SabrParameterData"
    );
    for definition in [
        "CallPut",
        "CallPutSchedule",
        "CmoTranche",
        "CmoWaterfall",
        "DeliverableBond",
        "DilutionEvent",
        "DilutionSecurity",
        "DrawRepayEvent",
        "EquityBridge",
        "FutureContractSpecs",
        "PacCollar",
        "RevolvingCreditFees",
        "SabrParameterData",
        "PriceTrigger",
        "TrancheStructure",
        "ValuationDiscounts",
    ] {
        assert_eq!(
            schema["$defs"][definition]["additionalProperties"], false,
            "{definition} must reject unknown fields"
        );
    }
}

#[test]
fn test_bond_json_roundtrip() {
    let bond = {
    let __issue = Date::from_calendar_date(2024, Month::January, 1).expect("Valid test date");
    let __maturity = Date::from_calendar_date(2034, Month::January, 1).expect("Valid test date");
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
            .notional(Money::from((1_000_000_i64, Currency::USD)))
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
    .expect("Bond::fixed should succeed with valid parameters");

    let json = InstrumentJson::Bond(bond.clone());
    let serialized =
        serde_json::to_string(&json).expect("JSON serialization should succeed in test");
    let deserialized: InstrumentJson =
        serde_json::from_str(&serialized).expect("JSON deserialization should succeed in test");

    match deserialized {
        InstrumentJson::Bond(b) => {
            assert_eq!(b.id, bond.id);
            assert_eq!(b.notional, bond.notional);
        }
        _ => panic!("Expected Bond variant"),
    }
}

#[test]
fn test_envelope_roundtrip() {
    let bond = {
    let __issue = Date::from_calendar_date(2024, Month::January, 1).expect("Valid test date");
    let __maturity = Date::from_calendar_date(2034, Month::January, 1).expect("Valid test date");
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
            .notional(Money::from((1_000_000_i64, Currency::USD)))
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
    .expect("Bond::fixed should succeed with valid parameters");

    let envelope = InstrumentEnvelope {
        schema: InstrumentSchema::CURRENT,
        instrument: InstrumentJson::Bond(bond.clone()),
    };

    let serialized =
        serde_json::to_string_pretty(&envelope).expect("JSON serialization should succeed in test");
    let deserialized: InstrumentEnvelope =
        serde_json::from_str(&serialized).expect("JSON deserialization should succeed in test");

    assert_eq!(deserialized.schema, envelope.schema);
    match deserialized.instrument {
        InstrumentJson::Bond(b) => {
            assert_eq!(b.id, bond.id);
        }
        _ => panic!("Expected Bond variant"),
    }
}

#[test]
fn test_envelope_from_str() {
    // Use Bond which is simpler and fully tested
    let json = r#"{
        "schema": "finstack_quant.instrument/1",
        "instrument": {
            "type": "bond",
            "spec": {
                "id": "BOND-FROM-STR",
                "notional": { "amount": "1000000", "currency": "USD" },
                "issue_date": "2024-01-01",
                "maturity": "2034-01-01",
                "cashflow_spec": {
                    "fixed": {
                        "coupon_type": "cash",
                        "rate": "0.05",
                        "schedule": {
                          "frequency": { "count": 6, "unit": "months" },
                          "day_count": "30_360",
                          "business_day_convention": "following",
                          "calendar_id": "weekends_only",
                          "stub": "none",
                          "grid": "natural",
                          "payment_lag_days": 0,
                          "adjust_accrual_dates": false
                        }
                    }
                },
                "quote_compounding": {"periodic": 2},
                "discount_curve_id": "USD-OIS",
                "credit_curve_id": null,
                "call_put": null,

                "attributes": { "tags": [], "meta": {} },
                "settlement_days": null,
                "ex_coupon_days": null
            }
        }
    }"#;

    let instrument = load(json).expect("Instrument envelope parsing should succeed in test");
    assert_eq!(instrument.id(), "BOND-FROM-STR");
}

#[test]
fn test_envelope_from_value_rejects_bare_tagged_instrument() {
    let bond = {
    let __issue = Date::from_calendar_date(2024, Month::January, 1).expect("Valid test date");
    let __maturity = Date::from_calendar_date(2034, Month::January, 1).expect("Valid test date");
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
            .id("TEST-BARE".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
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
    .expect("Bond::fixed should succeed with valid parameters");

    let value =
        serde_json::to_value(InstrumentJson::Bond(bond)).expect("serialize tagged instrument");
    let error = load(&value.to_string())
        .err()
        .expect("tagged instrument payload must include the v1 envelope");
    assert!(error.to_string().contains("envelope"), "{error}");
}

#[test]
fn strict_instrument_loader_requires_envelope_and_reports_schema_failures() {
    let bond = {
    let __issue = Date::from_calendar_date(2024, Month::January, 1).expect("valid date");
    let __maturity = Date::from_calendar_date(2034, Month::January, 1).expect("valid date");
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
            .id("STRICT-BOND".into())
            .notional(Money::from((1_000_000_i64, Currency::USD)))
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
    .expect("valid bond");
    let tagged = InstrumentJson::Bond(bond);
    let bare = serde_json::to_vec(&tagged).expect("serialize tagged instrument");
    let error = InstrumentEnvelope::from_slice_strict(&bare, &LoadLimits::default())
        .err()
        .expect("strict loading rejects bare instrument payloads");
    let ContractError::Report(report) = error else {
        panic!("expected structured report");
    };
    assert_eq!(
        report.get_diagnostics()[0].code,
        "contract/structure-invalid"
    );

    for schema in [
        "finstack_quant.instrument/0",
        "finstack_quant.instrument/2",
        "finstack_quant.instrument/not-a-version",
    ] {
        let envelope = serde_json::json!({"schema": schema, "instrument": tagged});
        let error = InstrumentEnvelope::from_slice_strict(
            &serde_json::to_vec(&envelope).expect("serialize envelope"),
            &LoadLimits::default(),
        )
        .err()
        .expect("invalid schema must fail");
        let ContractError::Report(report) = error else {
            panic!("expected structured schema report");
        };
        assert!(
            matches!(
                report.get_diagnostics()[0].code.as_str(),
                "contract/version-unsupported"
                    | "contract/schema-malformed"
                    | "contract/structure-invalid"
            ),
            "precise schema diagnostic expected: {:?}",
            report.get_diagnostics()[0]
        );
    }
}

#[test]
fn test_unknown_fields_rejected() {
    // Test with Bond and an extra unknown field
    let json = r#"{
        "schema": "finstack_quant.instrument/1",
        "instrument": {
            "type": "bond",
            "spec": {
                "id": "BOND-001",
                "notional": { "amount": "1000000", "currency": "USD" },
                "issue_date": "2024-01-01",
                "maturity": "2034-01-01",
                "cashflow_spec": {
                    "fixed": {
                        "coupon_type": "cash",
                        "rate": "0.05",
                        "schedule": {
                          "frequency": { "count": 6, "unit": "months" },
                          "day_count": "30_360",
                          "business_day_convention": "following",
                          "calendar_id": "weekends_only",
                          "stub": "none",
                          "grid": "natural",
                          "payment_lag_days": 0,
                          "adjust_accrual_dates": false
                        }
                    }
                },
                "quote_compounding": {"periodic": 2},
                "discount_curve_id": "USD-OIS",
                "credit_curve_id": null,
                "call_put": null,
                "attributes": { "tags": [], "meta": {} },
                "settlement_days": null,
                "ex_coupon_days": null,
                "unknown_field": "should_fail"
            }
        }
    }"#;

    let result = load(json);
    assert!(result.is_err());
}

#[test]
fn test_unsupported_schema_version() {
    let json = r#"{
        "schema": "finstack_quant.instrument/999",
        "instrument": {
            "type": "bond",
            "spec": {
                "id": "BOND-001",
                "notional": { "amount": "1000000", "currency": "USD" },
                "issue_date": "2024-01-01",
                "maturity": "2034-01-01",
                "cashflow_spec": {
                    "fixed": {
                        "coupon_type": "cash",
                        "rate": "0.05",
                        "schedule": {
                          "frequency": { "count": 6, "unit": "months" },
                          "day_count": "30_360",
                          "business_day_convention": "following",
                          "calendar_id": "weekends_only",
                          "stub": "none",
                          "grid": "natural",
                          "payment_lag_days": 0,
                          "adjust_accrual_dates": false
                        }
                    }
                },
                "quote_compounding": {"periodic": 2},
                "discount_curve_id": "USD-OIS",
                "credit_curve_id": null,
                "call_put": null,
                "attributes": { "tags": [], "meta": {} },
                "settlement_days": null,
                "ex_coupon_days": null
            }
        }
    }"#;

    let result = load(json);
    assert!(result.is_err());
}

#[test]
fn test_unknown_type_rejected() {
    let json = r#"{
        "schema": "finstack_quant.instrument/1",
        "instrument": {
            "type": "totally_unknown_instrument",
            "spec": {}
        }
    }"#;

    let result = load(json);
    assert!(result.is_err());
}

#[test]
fn unknown_variant_error_lists_canonical_dispatch_tags() {
    let error = serde_json::from_value::<InstrumentJson>(serde_json::json!({
        "type": "totally_unknown_instrument",
        "spec": {}
    }))
    .expect_err("unknown type should fail");
    let message = error.to_string();

    for tag in [
        "commodity_swaption",
        "commodity_spread_option",
        "trs_equity",
        "trs_fixed_income_index",
    ] {
        assert!(
            message.contains(tag),
            "unknown variant message should list {tag}, got: {message}"
        );
    }
}

#[test]
fn test_structured_credit_deserializes_into_boxed_variant() {
    let structured_credit = StructuredCredit::example().expect("example");
    let structured_credit_id = structured_credit.id.clone();
    let json = serde_json::to_value(InstrumentJson::StructuredCredit(Box::new(
        structured_credit,
    )))
    .expect("StructuredCredit JSON serialization should succeed");

    match serde_json::from_value::<InstrumentJson>(json)
        .expect("StructuredCredit JSON deserialization should succeed")
    {
        InstrumentJson::StructuredCredit(instrument) => {
            assert_eq!(instrument.id, structured_credit_id)
        }
        _ => panic!("Expected StructuredCredit variant"),
    }
}

#[test]
fn test_cds_roundtrip() {
    let cds = CreditDefaultSwap::example().expect("example");

    let json = InstrumentJson::CreditDefaultSwap(cds.clone());
    let serialized =
        serde_json::to_string(&json).expect("JSON serialization should succeed in test");
    let deserialized: InstrumentJson =
        serde_json::from_str(&serialized).expect("JSON deserialization should succeed in test");

    match deserialized {
        InstrumentJson::CreditDefaultSwap(i) => {
            assert_eq!(i.id, cds.id);
            assert_eq!(i.notional, cds.notional);
        }
        _ => panic!("Expected CreditDefaultSwap variant"),
    }
}

#[test]
fn test_fx_swap_roundtrip() {
    let fx_swap = FxSwap::builder()
        .id(InstrumentId::new("FXSWAP-TEST"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .near_date(Date::from_calendar_date(2024, Month::January, 3).expect("Valid test date"))
        .far_date(Date::from_calendar_date(2024, Month::July, 3).expect("Valid test date"))
        .notional(Money::from((1_000_000_i64, Currency::EUR)))
        .domestic_discount_curve_id("USD-OIS".into())
        .foreign_discount_curve_id("EUR-OIS".into())
        .near_rate(1.10)
        .far_rate(1.12)
        .attributes(Attributes::new())
        .build()
        .expect("FxSwap builder should succeed with valid test data");

    let json = InstrumentJson::FxSwap(fx_swap.clone());
    let serialized =
        serde_json::to_string(&json).expect("JSON serialization should succeed in test");
    let deserialized: InstrumentJson =
        serde_json::from_str(&serialized).expect("JSON deserialization should succeed in test");

    match deserialized {
        InstrumentJson::FxSwap(i) => {
            assert_eq!(i.id, fx_swap.id);
            assert_eq!(i.base_currency, fx_swap.base_currency);
        }
        _ => panic!("Expected FxSwap variant"),
    }
}

#[test]
fn test_basis_swap_roundtrip() {
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};

    let start = Date::from_calendar_date(2024, Month::January, 1).expect("Valid test date");
    let end = Date::from_calendar_date(2025, Month::January, 1).expect("Valid test date");

    let primary_leg = FloatLegSpec {
        end_of_month: false,
        fixing_calendar_id: None,
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: CurveId::new("USD-SOFR-3M"),
        discount_curve_id: CurveId::new("USD-OIS"),
        start,
        end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("usny".into()),
        stub: StubKind::ShortFront,
        spread_bp: Decimal::from(5),
        payment_lag_days: 0,
        reset_lag_days: 0,
        compounding: Default::default(),
    };

    let reference_leg = FloatLegSpec {
        end_of_month: false,
        fixing_calendar_id: None,
        index_id: "USD-SOFR-1M".into(),
        forward_curve_id: CurveId::new("USD-SOFR-1M"),
        discount_curve_id: CurveId::new("USD-OIS"),
        start,
        end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("usny".into()),
        stub: StubKind::ShortFront,
        spread_bp: Decimal::ZERO,
        payment_lag_days: 0,
        reset_lag_days: 0,
        compounding: Default::default(),
    };

    let swap = BasisSwap::new(
        "BASIS-TEST",
        Money::from((10_000_000_i64, Currency::USD)),
        primary_leg,
        reference_leg,
    )
    .expect("BasisSwap construction should succeed in test");

    let json = InstrumentJson::BasisSwap(swap.clone());
    let serialized =
        serde_json::to_string(&json).expect("JSON serialization should succeed in test");
    let deserialized: InstrumentJson =
        serde_json::from_str(&serialized).expect("JSON deserialization should succeed in test");

    match deserialized {
        InstrumentJson::BasisSwap(i) => {
            assert_eq!(i.id, swap.id);
            assert_eq!(
                i.primary_leg.discount_curve_id,
                swap.primary_leg.discount_curve_id
            );
            assert_eq!(i.primary_leg.calendar_id.as_deref(), Some("usny"));
        }
        _ => panic!("Expected BasisSwap variant"),
    }
}

#[test]
fn test_fx_spot_roundtrip() {
    let fx_spot = FxSpot::builder()
        .id(InstrumentId::new("EURUSD"))
        .base_currency(Currency::EUR)
        .quote_currency(Currency::USD)
        .notional(Money::from((1_000_000_i64, Currency::EUR)))
        .contract_rate(1.10)
        .quoted_spot(1.10)
        .settlement_date(
            Date::from_calendar_date(2024, Month::January, 15).expect("Valid test date"),
        )
        .base_calendar_id("TARGET".into())
        .quote_calendar_id("USNY".into())
        .build()
        .expect("valid FX spot");

    let json = InstrumentJson::FxSpot(fx_spot.clone());
    let serialized =
        serde_json::to_string(&json).expect("JSON serialization should succeed in test");
    let deserialized: InstrumentJson =
        serde_json::from_str(&serialized).expect("JSON deserialization should succeed in test");

    match deserialized {
        InstrumentJson::FxSpot(i) => {
            assert_eq!(i.id, fx_spot.id);
            assert_eq!(i.base_currency, fx_spot.base_currency);
            assert_eq!(i.quote_currency, fx_spot.quote_currency);
            assert_eq!(i.base_calendar_id.as_deref(), Some("TARGET"));
            assert_eq!(i.quote_calendar_id.as_deref(), Some("USNY"));
        }
        _ => panic!("Expected FxSpot variant"),
    }
}

fn remove_spec_key(value: &mut serde_json::Value, key: &str) {
    value
        .get_mut("spec")
        .and_then(serde_json::Value::as_object_mut)
        .expect("InstrumentJson should serialize with an object spec")
        .remove(key);
}

#[test]
fn legacy_instrument_tags_are_rejected() {
    // schema-rejection-test
    for tag in [
        "yo_y_inflation_swap",
        "target_redemption_note",
        "inverse_floater",
        "equity_trs",
        "fi_trs",
        "fixed_income_trs",
    ] {
        let error = serde_json::from_value::<InstrumentJson>(serde_json::json!({
            "type": tag,
            "spec": {}
        }))
        .expect_err("legacy instrument tags must be rejected");
        assert!(
            error.to_string().contains("unknown variant")
                || error.to_string().contains("did not match any variant"),
            "unexpected error for {tag}: {error}"
        );
    }
}

#[test]
fn test_basis_swap_defaults_when_optional_fields_omitted() {
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};

    let start = Date::from_calendar_date(2026, Month::January, 1).expect("Valid test date");
    let end = Date::from_calendar_date(2027, Month::January, 1).expect("Valid test date");

    let primary_leg = FloatLegSpec {
        end_of_month: false,
        fixing_calendar_id: None,
        index_id: "USD-SOFR-3M".into(),
        forward_curve_id: CurveId::new("USD-SOFR-3M"),
        discount_curve_id: CurveId::new("USD-OIS"),
        start,
        end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("usny".into()),
        stub: StubKind::ShortFront,
        spread_bp: Decimal::from(5),
        payment_lag_days: 0,
        reset_lag_days: 0,
        compounding: Default::default(),
    };
    let reference_leg = FloatLegSpec {
        end_of_month: false,
        fixing_calendar_id: None,
        index_id: "USD-SOFR-1M".into(),
        forward_curve_id: CurveId::new("USD-SOFR-1M"),
        discount_curve_id: CurveId::new("USD-OIS"),
        start,
        end,
        frequency: Tenor::quarterly(),
        day_count: DayCount::Act360,
        business_day_convention: BusinessDayConvention::ModifiedFollowing,
        calendar_id: Some("usny".into()),
        stub: StubKind::ShortFront,
        spread_bp: Decimal::ZERO,
        payment_lag_days: 0,
        reset_lag_days: 0,
        compounding: Default::default(),
    };
    let swap = BasisSwap::new(
        "BASIS-DEFAULTS",
        Money::from((10_000_000_i64, Currency::USD)),
        primary_leg,
        reference_leg,
    )
    .expect("BasisSwap construction should succeed in test");
    let mut json = serde_json::to_value(InstrumentJson::BasisSwap(swap))
        .expect("BasisSwap JSON serialization should succeed");
    remove_spec_key(&mut json, "allow_same_curve");

    let deserialized: InstrumentJson =
        serde_json::from_value(json).expect("BasisSwap JSON deserialization should succeed");
    match deserialized {
        InstrumentJson::BasisSwap(i) => {
            assert!(!i.allow_same_curve);
            assert_eq!(
                i.primary_leg.business_day_convention,
                BusinessDayConvention::ModifiedFollowing
            );
            assert_eq!(i.primary_leg.stub, StubKind::ShortFront);
        }
        _ => panic!("Expected BasisSwap variant"),
    }
}

#[test]
fn test_cap_floor_defaults_when_optional_fields_omitted() {
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, StubKind, Tenor};

    let option = CapFloor::new(CapFloorParams {
        id: InstrumentId::new("IROPT-DEFAULTS"),
        rate_option_type: RateOptionType::Cap,
        notional: Money::from((1_000_000_i64, Currency::USD)),
        strike: 0.03,
        start_date: Date::from_calendar_date(2026, Month::January, 1).expect("Valid test date"),
        maturity: Date::from_calendar_date(2028, Month::January, 1).expect("Valid test date"),
        frequency: Some(Tenor::quarterly()),
        day_count: DayCount::Act360,
        discount_curve_id: CurveId::new("USD-OIS"),
        index_id: None,
        forward_curve_id: CurveId::new("USD-SOFR-3M"),
        vol_surface_id: CurveId::new("USD-CAPFLOOR-VOL"),
    })
    .expect("valid strike");
    let mut json = serde_json::to_value(InstrumentJson::CapFloor(option))
        .expect("CapFloor JSON serialization should succeed");
    assert_eq!(
        json.pointer("/type").and_then(serde_json::Value::as_str),
        Some("cap_floor")
    );
    remove_spec_key(&mut json, "stub");

    let mut missing_bdc = json.clone();
    remove_spec_key(&mut missing_bdc, "business_day_convention");
    serde_json::from_value::<InstrumentJson>(missing_bdc)
        .expect_err("CapFloor must require explicit business_day_convention");

    let deserialized: InstrumentJson =
        serde_json::from_value(json.clone()).expect("CapFloor JSON deserialization should succeed");
    match deserialized {
        InstrumentJson::CapFloor(i) => {
            assert_eq!(i.stub, StubKind::ShortFront);
            assert_eq!(
                i.business_day_convention,
                BusinessDayConvention::ModifiedFollowing
            );
        }
        _ => panic!("Expected CapFloor variant"),
    }

    let mut rejected_json = json;
    rejected_json["type"] = serde_json::Value::String("interest_rate_option".into());
    serde_json::from_value::<InstrumentJson>(rejected_json)
        .expect_err("retired interest_rate_option tag must be rejected");
}

#[test]
// schema-rejection-test
fn test_repo_requires_explicit_business_day_convention() {
    let repo = Repo::term(
        finstack_quant_valuations::instruments::rates::repo::TermRepoParams {
            id: "REPO-DEFAULTS".into(),
            cash_amount: Money::from((10_000_000_i64, Currency::USD)),
            collateral: CollateralSpec::new("UST-10Y", 1000.0, "UST_10Y_PRICE"),
            repo_rate: 0.0525,
            start_date: Date::from_calendar_date(2025, Month::January, 2).expect("Valid test date"),
            maturity: Date::from_calendar_date(2025, Month::January, 9).expect("Valid test date"),
            haircut: 0.02,
            day_count: finstack_quant_core::dates::DayCount::Act360,
            business_day_convention: finstack_quant_core::dates::BusinessDayConvention::Following,
            calendar_id: "usny".into(),
            discount_curve_id: CurveId::new("USD-OIS"),
        },
    )
    .expect("Repo::term should succeed for test setup");
    let mut json = serde_json::to_value(InstrumentJson::Repo(repo))
        .expect("Repo JSON serialization should succeed");
    remove_spec_key(&mut json, "business_day_convention");

    serde_json::from_value::<InstrumentJson>(json)
        .expect_err("Repo must require explicit business_day_convention");
}

#[test]
// schema-rejection-test
fn test_inflation_linked_bond_requires_explicit_business_day_convention_and_defaults_stub() {
    use finstack_quant_core::dates::{BusinessDayConvention, StubKind};

    let bond = InflationLinkedBond::example().expect("example");
    let mut json = serde_json::to_value(InstrumentJson::InflationLinkedBond(bond))
        .expect("InflationLinkedBond JSON serialization should succeed");
    remove_spec_key(&mut json, "stub");

    let mut missing_bdc = json.clone();
    remove_spec_key(&mut missing_bdc, "business_day_convention");
    serde_json::from_value::<InstrumentJson>(missing_bdc)
        .expect_err("InflationLinkedBond must require explicit business_day_convention");

    let deserialized: InstrumentJson = serde_json::from_value(json)
        .expect("InflationLinkedBond JSON deserialization should succeed");
    match deserialized {
        InstrumentJson::InflationLinkedBond(i) => {
            assert_eq!(i.business_day_convention, BusinessDayConvention::Unadjusted);
            assert_eq!(i.stub, StubKind::ShortFront);
        }
        _ => panic!("Expected InflationLinkedBond variant"),
    }
}

#[test]
fn test_cds_tranche_requires_explicit_schedule_coverage_and_settlement() {
    let tranche = CdsTranche::example().expect("example");
    let json = serde_json::to_value(InstrumentJson::CdsTranche(tranche))
        .expect("CdsTranche JSON serialization should succeed");
    for key in ["schedule", "first_covered_day", "settlement"] {
        let mut missing = json.clone();
        remove_spec_key(&mut missing, key);
        assert!(
            serde_json::from_value::<InstrumentJson>(missing).is_err(),
            "missing {key}"
        );
    }
}

#[test]
fn test_cds_option_defaults_when_optional_fields_omitted() {
    let option = CdsOption::example().expect("CdsOption example is valid");
    let mut json = serde_json::to_value(InstrumentJson::CdsOption(option))
        .expect("CdsOption JSON serialization should succeed");
    remove_spec_key(&mut json, "underlying_is_index");
    remove_spec_key(&mut json, "coupon_bp");
    remove_spec_key(&mut json, "index_factor");
    remove_spec_key(&mut json, "realized_loss");

    let deserialized: InstrumentJson =
        serde_json::from_value(json).expect("CdsOption JSON deserialization should succeed");
    match deserialized {
        InstrumentJson::CdsOption(i) => {
            assert!(!i.underlying_is_index);
            assert!(i.coupon_bp.is_none());
            assert_eq!(i.index_factor, 1.0);
            assert_eq!(i.realized_loss, 0.0);
        }
        _ => panic!("Expected CdsOption variant"),
    }
}

#[test]
fn test_equity_option_default_discrete_dividends_when_omitted() {
    let option = EquityOption::example().expect("EquityOption example is valid");
    let mut json = serde_json::to_value(InstrumentJson::EquityOption(option))
        .expect("EquityOption JSON serialization should succeed");
    remove_spec_key(&mut json, "discrete_dividends");

    let deserialized: InstrumentJson =
        serde_json::from_value(json).expect("EquityOption JSON deserialization should succeed");
    match deserialized {
        InstrumentJson::EquityOption(i) => {
            assert!(i.discrete_dividends.is_empty());
        }
        _ => panic!("Expected EquityOption variant"),
    }
}

/// Verifies that every registry example validates against the generated root schema.
#[test]
fn test_instrument_schema_union_parity() {
    let entries = instrument_registry();
    assert_eq!(entries.len(), schema::instrument_types().len());
    for entry in entries {
        for envelope in entry.examples().expect("registry example builds") {
            let type_schema = format!("{}.schema.json", entry.tag);
            for selector in ["instrument.schema.json", &type_schema] {
                let failures = schema::validate(selector, &envelope)
                    .unwrap_or_else(|err| panic!("{} schema {selector}: {err}", entry.tag));
                assert!(
                    !failures.has_errors(),
                    "{} schema {selector}: {failures:?}",
                    entry.tag
                );
            }
        }
    }
}

#[test]
fn test_loader_builds_non_legacy_type() {
    // RevolvingCredit is in the registry but was absent from the old statements
    // `Generic` brute-force list (Bond/IRS/TermLoan/Deposit/FRA/Repo). It must
    // build through the canonical registry.
    let rcf = RevolvingCredit::example().expect("example RevolvingCredit should construct");
    let tagged = serde_json::to_value(InstrumentEnvelope::new(InstrumentJson::RevolvingCredit(
        rcf,
    )))
    .expect("InstrumentJson serialization should succeed in test");

    let provider = load(&tagged.to_string());
    assert!(
        provider.is_ok(),
        "revolving_credit must build via the canonical registry"
    );
}

#[test]
fn test_loader_rejects_unknown_type() {
    let provider = load(
        &serde_json::json!({
            "schema": "finstack_quant.instrument/1",
            "instrument": {"type": "not_a_real_instrument", "spec": {}}
        })
        .to_string(),
    );
    assert!(provider.is_err(), "unknown type tag must error");
}

// ── W48: input-size cap regression tests ────────────────────────────────

/// The strict loader must return a clear `Err` (not panic / OOM) when the
/// input stream exceeds `MAX_JSON_BYTES`.
#[test]
fn test_loader_rejects_oversized_input() {
    let oversized = " ".repeat(MAX_JSON_BYTES + 1);

    let result = load(&oversized);
    assert!(
        result.is_err(),
        "the loader must reject input larger than MAX_JSON_BYTES"
    );

    let err_msg = result.err().unwrap().to_string();
    assert!(
        err_msg.contains("exceeds limit"),
        "error message should name the size limit, got: {err_msg}"
    );
}

/// A valid, normal-sized instrument JSON must still load successfully after
/// the byte-cap guard is in place.
#[test]
fn test_loader_accepts_normal_sized_input() {
    let json = r#"{
        "schema": "finstack_quant.instrument/1",
        "instrument": {
            "type": "bond",
            "spec": {
                "id": "BOND-SIZE-OK",
                "notional": { "amount": "1000000", "currency": "USD" },
                "issue_date": "2024-01-01",
                "maturity": "2034-01-01",
                "cashflow_spec": {
                    "fixed": {
                        "coupon_type": "cash",
                        "rate": "0.05",
                        "schedule": {
                          "frequency": { "count": 6, "unit": "months" },
                          "day_count": "30_360",
                          "business_day_convention": "following",
                          "calendar_id": "weekends_only",
                          "stub": "none",
                          "grid": "natural",
                          "payment_lag_days": 0,
                          "adjust_accrual_dates": false
                        }
                    }
                },
                "quote_compounding": {"periodic": 2},
                "discount_curve_id": "USD-OIS",
                "credit_curve_id": null,
                "call_put": null,

                "attributes": { "tags": [], "meta": {} },
                "settlement_days": null,
                "ex_coupon_days": null
            }
        }
    }"#;

    let result = load(json);
    assert!(
        result.is_ok(),
        "the loader must accept valid normal-sized input"
    );
    assert_eq!(result.unwrap().id(), "BOND-SIZE-OK");
}

/// Loading exactly `MAX_JSON_BYTES` of whitespace (invalid JSON
/// but within the size limit) must fail with a parse error, not a size
/// error.  This confirms the boundary condition is `> MAX_JSON_BYTES`,
/// not `>= MAX_JSON_BYTES`.
#[test]
fn test_loader_at_exact_limit_gives_parse_error_not_size_error() {
    let exactly_at_limit = " ".repeat(MAX_JSON_BYTES);
    let result = load(&exactly_at_limit);
    // Must fail (all spaces is not valid JSON), but the error must NOT
    // mention the size limit — it should be a JSON parse error.
    assert!(result.is_err());
    let err_msg = result.err().unwrap().to_string();
    assert!(
        !err_msg.contains("exceeds limit"),
        "at exact limit the error should be a parse error, not a size-limit error, got: {err_msg}"
    );
}

#[test]
fn every_registered_instrument_has_a_distinct_index_summary() {
    let mut seen: std::collections::BTreeMap<&str, &str> = std::collections::BTreeMap::new();
    for entry in instrument_registry() {
        let summary = entry.artifact.summary;
        assert!(
            !summary.is_empty(),
            "instrument {} has no index summary",
            entry.tag
        );
        if let Some(other) = seen.insert(summary, entry.tag) {
            panic!("{} and {} share an index summary", other, entry.tag);
        }
    }
}
