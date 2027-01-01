//! Pricer registry tests.
//!
//! Tests for:
//! - `InstrumentType` parsing, display, and serialization
//! - `ModelKey` parsing and display
//! - `PricerKey` creation and equality
//! - `PricingError` variants and conversions
//! - `PricerRegistry` lookup and standard registry coverage

use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations::instruments::Instrument;
use finstack_quant_valuations::instruments::credit_derivatives::cds::CreditDefaultSwap;
use finstack_quant_valuations::instruments::fixed_income::bond::Bond;
use finstack_quant_valuations::pricer::STANDARD;
use finstack_quant_valuations::pricer::*;
use std::str::FromStr;
use time::macros::date;

#[test]
fn test_instrument_type_from_str_all_variants() {
    for instrument_type in InstrumentType::iter() {
        let canonical = instrument_type.as_str();
        assert_eq!(InstrumentType::from_str(canonical), Ok(instrument_type));
        assert_eq!(instrument_type.to_string(), canonical);

        let json = serde_json::to_string(&instrument_type).expect("serialize instrument type");
        assert_eq!(json, format!("\"{canonical}\""));
        assert_eq!(
            serde_json::from_str::<InstrumentType>(&json).expect("deserialize instrument type"),
            instrument_type
        );
    }

    for retired in [
        "cdsindex",
        "cdstranche",
        "cdsoption",
        "swap",
        "capfloor",
        "interest_rate_option",
        "basisswap",
        "equityoption",
        "fxoption",
        "fxspot",
        "fxswap",
        "ilb",
        "ir_future",
        "irfuture",
        "varianceswap",
        "clo",
        "abs",
        "rmbs",
        "cmbs",
        "pmf",
        "BOND",
        "Bond",
        "BaSKeT",
        "cds-index",
        "fx-option",
    ] {
        assert!(InstrumentType::from_str(retired).is_err());
    }
}

#[test]
fn test_instrument_type_from_str_errors() {
    assert!(InstrumentType::from_str("unknown").is_err());
    assert!(InstrumentType::from_str("").is_err());
    assert!(InstrumentType::from_str("invalid_type").is_err());

    let err = InstrumentType::from_str("foobar").unwrap_err();
    assert!(err.contains("Unknown instrument type"));
    assert!(err.contains("foobar"));
}

#[test]
fn test_instrument_type_display() {
    assert_eq!(InstrumentType::Bond.to_string(), "bond");
    assert_eq!(InstrumentType::Irs.to_string(), "interest_rate_swap");
    assert_eq!(InstrumentType::CapFloor.to_string(), "cap_floor");
    assert_eq!(InstrumentType::CdsIndex.to_string(), "cds_index");
    assert_eq!(InstrumentType::EquityOption.to_string(), "equity_option");
    assert_eq!(
        InstrumentType::InflationLinkedBond.to_string(),
        "inflation_linked_bond"
    );
    assert_eq!(
        InstrumentType::StructuredCredit.to_string(),
        "structured_credit"
    );
    assert_eq!(
        InstrumentType::PrivateMarketsFund.to_string(),
        "private_markets_fund"
    );
}

#[test]
fn test_model_key_from_str_all_variants() {
    for model in ModelKey::iter() {
        let canonical = model.as_str();
        assert_eq!(ModelKey::from_str(canonical), Ok(model));
        assert_eq!(parse_model_key(canonical).expect("model key"), model);
        assert_eq!(model.to_string(), canonical);

        let json = serde_json::to_string(&model).expect("serialize model key");
        assert_eq!(json, format!("\"{canonical}\""));
        assert_eq!(
            serde_json::from_str::<ModelKey>(&json).expect("deserialize model key"),
            model
        );
    }

    for retired in [
        "lattice",
        "black",
        "black_76",
        "hullwhite1f",
        "hw1f",
        "hazard",
        "DISCOUNTING",
        "Black76",
        "hull-white-1f",
        "hazard-rate",
    ] {
        assert!(ModelKey::from_str(retired).is_err());
    }
}

#[test]
fn test_model_key_from_str_errors() {
    assert!(ModelKey::from_str("unknown").is_err());
    assert!(ModelKey::from_str("").is_err());
    assert!(ModelKey::from_str("invalid_model").is_err());

    let err = ModelKey::from_str("bad_model").unwrap_err();
    assert!(err.contains("Unknown model key"));
    assert!(err.contains("bad_model"));
}

#[test]
fn test_model_key_display() {
    assert_eq!(ModelKey::Discounting.to_string(), "discounting");
    assert_eq!(ModelKey::Tree.to_string(), "tree");
    assert_eq!(ModelKey::Black76.to_string(), "black76");
    assert_eq!(ModelKey::HullWhite1F.to_string(), "hull_white_1f");
    assert_eq!(ModelKey::HazardRate.to_string(), "hazard_rate");
    assert_eq!(ModelKey::RatesCredit.to_string(), "rates_credit");
    assert_eq!(ModelKey::Normal.to_string(), "normal");
    assert_eq!(ModelKey::MonteCarloGBM.to_string(), "monte_carlo_gbm");
}

#[test]
fn return_floor_metrics_in_standard_metrics_list() {
    let ids = list_standard_metrics();
    for metric in ["moic", "moic_to_worst", "xirr", "xirr_to_worst"] {
        assert!(
            ids.iter().any(|id| id == metric),
            "'{metric}' missing from standard metrics"
        );
    }
}

#[test]
fn test_pricer_key_creation() {
    let key = PricerKey::new(InstrumentType::Bond, ModelKey::Discounting);
    assert_eq!(key.instrument, InstrumentType::Bond);
    assert_eq!(key.model, ModelKey::Discounting);

    let key2 = PricerKey::new(InstrumentType::Swaption, ModelKey::Black76);
    assert_eq!(key2.instrument, InstrumentType::Swaption);
    assert_eq!(key2.model, ModelKey::Black76);
}

#[test]
fn test_pricer_key_equality() {
    let key1 = PricerKey::new(InstrumentType::Bond, ModelKey::Discounting);
    let key2 = PricerKey::new(InstrumentType::Bond, ModelKey::Discounting);
    let key3 = PricerKey::new(InstrumentType::Bond, ModelKey::Tree);
    let key4 = PricerKey::new(InstrumentType::Irs, ModelKey::Discounting);

    assert_eq!(key1, key2);
    assert_ne!(key1, key3);
    assert_ne!(key1, key4);
}

#[test]
fn test_pricing_error_display() {
    let key = PricerKey::new(InstrumentType::Bond, ModelKey::HazardRate);
    let err = PricingError::UnknownPricer {
        key,
        available_models: Vec::new(),
    };
    let msg = err.to_string();
    assert!(msg.contains("No pricer found"));
    assert!(msg.contains("bond"));
    assert!(msg.contains("hazard_rate"));

    // With available models, the message should list them so an analyst can
    // pick a working alternative without consulting the source.
    let err_with_models = PricingError::UnknownPricer {
        key,
        available_models: vec![ModelKey::Discounting, ModelKey::Tree],
    };
    let msg_with_models = err_with_models.to_string();
    assert!(msg_with_models.contains("Available models"));
    assert!(msg_with_models.contains("discounting"));
    assert!(msg_with_models.contains("tree"));

    let err2 = PricingError::TypeMismatch {
        expected: InstrumentType::Bond,
        got: InstrumentType::Irs,
    };
    let msg2 = err2.to_string();
    assert!(msg2.contains("Type mismatch"));
    assert!(msg2.contains("bond"));
    assert!(msg2.contains("interest_rate_swap"));

    let err3 =
        PricingError::model_failure_with_context("test error", PricingErrorContext::default());
    assert!(err3.to_string().contains("Model failure: test error"));
}

#[test]
fn test_pricing_error_from_core_error() {
    // `from_core` replaces the former blanket `From<finstack_quant_core::Error>` impl;
    // a core `Validation` error maps to `InvalidInput`.
    let core_err = finstack_quant_core::Error::Validation("test error".to_string());
    let pricing_err = PricingError::from_core(core_err, PricingErrorContext::default());

    match pricing_err {
        PricingError::InvalidInput { message, .. } => {
            assert!(message.contains("test"));
        }
        other => panic!("Expected InvalidInput, got {other:?}"),
    }
}

#[test]
fn cds_adapter_preserves_missing_market_data_and_context() {
    let cds = CreditDefaultSwap::example().expect("CDS example");
    let registry = STANDARD.pricers();
    let key = PricerKey::new(InstrumentType::Cds, ModelKey::HazardRate);
    let pricer = registry.get_pricer(key).expect("CDS hazard pricer");
    let error = pricer
        .price_dyn(&cds, &MarketContext::new(), date!(2024 - 01 - 15))
        .expect_err("a CDS requires its discount curve");

    match error {
        PricingError::MissingMarketData {
            missing_id,
            context,
        } => {
            assert_eq!(missing_id, "USD-OIS");
            assert_eq!(context.instrument_id.as_deref(), Some(cds.id()));
            assert_eq!(context.instrument_type, Some(InstrumentType::Cds));
            assert_eq!(context.model, Some(ModelKey::HazardRate));
        }
        other => panic!("expected MissingMarketData from the CDS adapter, got {other:?}"),
    }
}

#[test]
fn test_registry_get_unknown_pricer() {
    let registry = PricerRegistry::new();
    let key = PricerKey::new(InstrumentType::Bond, ModelKey::HazardRate);

    // Should return None for unregistered pricer
    assert!(registry.get_pricer(key).is_none());
}

#[test]
fn test_registry_price_with_unknown_pricer() {
    let registry = PricerRegistry::new();
    let market = MarketContext::new();

    // Create a simple bond
    let bond = {
    let __issue = date!(2024 - 01 - 01);
    let __maturity = date!(2029 - 01 - 01);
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
            .id("TEST_BOND".into())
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
            .discount_curve_id("USD-TREASURY".into())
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

    // Try to price with an unregistered model
    let as_of = finstack_quant_core::dates::Date::from_calendar_date(2024, time::Month::January, 1)
        .unwrap();
    let result = registry.price_with_metrics(
        &bond,
        ModelKey::HazardRate,
        &market,
        as_of,
        &[],
        Default::default(),
    );

    assert!(result.is_err());
    match result.unwrap_err() {
        PricingError::UnknownPricer {
            key,
            available_models,
        } => {
            assert_eq!(key.instrument, InstrumentType::Bond);
            assert_eq!(key.model, ModelKey::HazardRate);
            // Empty registry has no models for any instrument.
            assert!(available_models.is_empty());
        }
        _ => panic!("Expected UnknownPricer error"),
    }
}

#[test]
fn removed_option_discounting_aliases_return_unknown_pricer() {
    use finstack_quant_valuations::instruments::commodity::commodity_spot_option::CommoditySpotOption;
    use finstack_quant_valuations::instruments::equity::equity_option::EquityOption;
    use finstack_quant_valuations::instruments::rates::swaption::Swaption;

    let equity_option = EquityOption::example().expect("equity option example");
    let swaption = Swaption::example().expect("example");
    let commodity_spot_option = CommoditySpotOption::example().expect("example");
    let registry = STANDARD.pricers();
    let market = MarketContext::new();
    let as_of = date!(2025 - 01 - 01);

    for (instrument, expected_type, expected_model) in [
        (
            &equity_option as &dyn Instrument,
            InstrumentType::EquityOption,
            ModelKey::BlackScholes,
        ),
        (
            &swaption as &dyn Instrument,
            InstrumentType::Swaption,
            ModelKey::Black76,
        ),
        (
            &commodity_spot_option as &dyn Instrument,
            InstrumentType::CommoditySpotOption,
            ModelKey::Black76,
        ),
    ] {
        let error = registry
            .price_with_metrics(
                instrument,
                ModelKey::Discounting,
                &market,
                as_of,
                &[],
                Default::default(),
            )
            .expect_err("removed Discounting alias must not route to a vanilla option kernel");

        match error {
            PricingError::UnknownPricer {
                key,
                available_models,
            } => {
                assert_eq!(key, PricerKey::new(expected_type, ModelKey::Discounting));
                assert!(available_models.contains(&expected_model));
                assert!(!available_models.contains(&ModelKey::Discounting));
            }
            other => panic!("Expected UnknownPricer, got {other:?}"),
        }
    }
}

#[test]
fn test_expect_inst_type_mismatch() {
    // Create a bond but try to expect it as IRS
    let bond = {
    let __issue = date!(2024 - 01 - 01);
    let __maturity = date!(2029 - 01 - 01);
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
            .id("TEST_BOND".into())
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
            .discount_curve_id("USD-TREASURY".into())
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

    let instrument: &dyn Instrument = &bond;

    // This should fail with TypeMismatch
    let result = expect_inst::<Bond>(instrument, InstrumentType::Irs);

    assert!(result.is_err());
    match result.unwrap_err() {
        PricingError::TypeMismatch { expected, got } => {
            assert_eq!(expected, InstrumentType::Irs);
            assert_eq!(got, InstrumentType::Bond);
        }
        _ => panic!("Expected TypeMismatch error"),
    }
}

#[test]
fn test_expect_inst_success() {
    let bond = {
    let __issue = date!(2024 - 01 - 01);
    let __maturity = date!(2029 - 01 - 01);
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
            .id("TEST_BOND".into())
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
            .discount_curve_id("USD-TREASURY".into())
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

    let instrument: &dyn Instrument = &bond;

    // This should succeed
    let result = expect_inst::<Bond>(instrument, InstrumentType::Bond);
    assert!(result.is_ok());

    let bond_ref = result.unwrap();
    assert_eq!(bond_ref.notional.amount(), bond.notional.amount());
}

#[test]
fn test_instrument_type_serde_roundtrip() {
    let original = InstrumentType::StructuredCredit;
    let json = serde_json::to_string(&original).unwrap();
    let deserialized: InstrumentType = serde_json::from_str(&json).unwrap();
    assert_eq!(original, deserialized);
}

#[test]
fn test_instrument_type_repr_values() {
    // Verify repr values for ABI stability
    assert_eq!(InstrumentType::Bond as u16, 1);
    assert_eq!(InstrumentType::TermLoan as u16, 41);
    assert_eq!(InstrumentType::Cds as u16, 3);
    assert_eq!(InstrumentType::StructuredCredit as u16, 26);
    assert_eq!(InstrumentType::PrivateMarketsFund as u16, 30);
}

#[test]
fn test_model_key_repr_values() {
    // Verify repr values for ABI stability
    assert_eq!(ModelKey::Discounting as u16, 1);
    assert_eq!(ModelKey::Tree as u16, 2);
    assert_eq!(ModelKey::Black76 as u16, 3);
    assert_eq!(ModelKey::HullWhite1F as u16, 4);
    assert_eq!(ModelKey::HazardRate as u16, 5);
    assert_eq!(ModelKey::RatesCredit as u16, 7);
}

#[test]
fn test_all_models_is_sorted_deduplicated_and_registry_derived() {
    let registry = STANDARD.pricers();
    let models = registry.all_models();

    assert!(!models.is_empty());
    let mut sorted = models.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(models, sorted, "all_models must be sorted and deduplicated");

    // Registry-derived: every reported model must actually price something.
    for model in &models {
        assert!(
            registry
                .all_models_grouped()
                .values()
                .any(|instrument_models| instrument_models.contains(model)),
            "model {model} has no registered pricer"
        );
    }
}

#[test]
fn test_all_models_grouped_agrees_with_available_models_for_instrument() {
    let registry = STANDARD.pricers();
    let grouped = registry.all_models_grouped();
    assert!(!grouped.is_empty());

    for (instrument, models) in &grouped {
        let mut available = registry.available_models_for_instrument(*instrument);
        available.sort_unstable();
        available.dedup();
        assert_eq!(&available, models);
        assert!(!models.is_empty());
    }

    let mut flattened: Vec<ModelKey> = grouped.values().flatten().copied().collect();
    flattened.sort_unstable();
    flattened.dedup();
    assert_eq!(flattened, registry.all_models());
}

#[test]
fn test_list_models_mirrors_the_standard_pricer_registry_and_is_deterministic() {
    let expected: Vec<String> = finstack_quant_valuations::pricer::STANDARD
        .pricers()
        .all_models()
        .into_iter()
        .map(|model| model.to_string())
        .collect();

    assert_eq!(list_models(), expected);
    assert_eq!(list_models(), list_models());
    assert!(list_models().contains(&"discounting".to_string()));
    assert!(list_models().contains(&"rates_credit".to_string()));

    // Every advertised name must round-trip through the canonical parser.
    for name in list_models() {
        let parsed = parse_model_key(&name).expect("listed model must parse");
        assert_eq!(parsed.to_string(), name);
    }
}

#[test]
fn test_list_models_grouped_covers_the_same_models_as_list_models() {
    let grouped = list_models_grouped();
    assert!(!grouped.is_empty());

    let mut flattened: Vec<String> = grouped.values().flatten().cloned().collect();
    flattened.sort();
    flattened.dedup();
    let mut flat = list_models();
    flat.sort();
    assert_eq!(flattened, flat);

    // Keys are canonical instrument-type names in ascending order.
    let keys: Vec<&String> = grouped.keys().collect();
    let mut sorted_keys = keys.clone();
    sorted_keys.sort();
    assert_eq!(keys, sorted_keys);
    assert!(grouped.contains_key(&InstrumentType::Bond.to_string()));
    assert_eq!(
        grouped
            .get(&InstrumentType::Bond.to_string())
            .expect("bond models"),
        &finstack_quant_valuations::pricer::STANDARD
            .pricers()
            .available_models_for_instrument(InstrumentType::Bond)
            .into_iter()
            .map(|model| model.to_string())
            .collect::<Vec<_>>()
    );
}
