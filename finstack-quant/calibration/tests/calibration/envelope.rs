//! Public calibration envelope validation, strict loading and dry-run diagnostics.

use finstack_quant_calibration::api::engine::{ExecuteError, calibrate};
use finstack_quant_calibration::api::errors::EnvelopeError;
use finstack_quant_calibration::api::market_datum::{FxSpotDatum, MarketDatum, PriceDatum};
use finstack_quant_calibration::api::schema::{
    CalibrationEnvelope, CalibrationPlan, CalibrationResultEnvelope, CalibrationSchema,
    CalibrationStep, DiscountCurveParams, ForwardCurveParams, StepParams,
};
use finstack_quant_calibration::api::validate::{
    dry_run, parse_envelope, validate, validate_calibration,
};
use finstack_quant_calibration::quotes::{CdsQuote, Pillar, QuoteId, RateQuote};
use finstack_quant_core::contract::{ContractError, LoadLimits};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::market_data::scalars::MarketScalar;
use finstack_quant_core::types::IndexId;
use finstack_quant_valuations_core::market::conventions::ids::{
    CdsConventionKey, CdsDocClause, IrFutureContractId,
};

pub(super) fn empty_envelope(id: &str) -> CalibrationEnvelope {
    CalibrationEnvelope {
        schema_url: None,
        schema: CalibrationSchema::CURRENT,
        plan: CalibrationPlan {
            id: id.to_string(),
            description: None,
            quote_sets: Default::default(),
            steps: Vec::new(),
            settings: Default::default(),
        },
        market_data: Vec::new(),
        prior_market: Vec::new(),
    }
}

pub(super) fn discount_step(id: &str, quote_set: &str, curve_id: &str) -> CalibrationStep {
    // Use serde to construct DiscountCurveParams since several fields rely
    // on serde defaults (interpolation, conventions, etc.).
    let params: DiscountCurveParams = serde_json::from_value(serde_json::json!({
        "curve_id": curve_id,
        "currency": "USD",
        "base_date": "2026-05-08",
    }))
    .expect("default discount params deserialize");
    CalibrationStep {
        id: id.to_string(),
        quote_set: quote_set.to_string(),
        params: StepParams::Discount(params),
    }
}

fn semantically_invalid_envelope() -> CalibrationEnvelope {
    let mut envelope = empty_envelope("invalid");
    envelope
        .plan
        .steps
        .push(discount_step("first", "missing-first", "USD-OIS"));
    envelope
        .plan
        .steps
        .push(discount_step("second", "missing-second", "USD-SOFR"));
    envelope
}

fn duplicate_price_envelope(id: &str, prices: [f64; 2]) -> CalibrationEnvelope {
    let mut envelope = empty_envelope("duplicate-market-data");
    envelope.market_data = vec![
        MarketDatum::Price(PriceDatum {
            id: id.into(),
            scalar: MarketScalar::unitless(prices[0]).expect("valid scalar"),
        }),
        MarketDatum::Price(PriceDatum {
            id: id.into(),
            scalar: MarketScalar::unitless(prices[1]).expect("valid scalar"),
        }),
    ];
    envelope
}

fn nested_json(depth: usize) -> serde_json::Value {
    (0..depth).fold(
        serde_json::json!("leaf"),
        |value, _| serde_json::json!({"nested": value}),
    )
}

#[test]
fn empty_envelope_validates_clean() {
    let env = empty_envelope("smoke");
    let report = validate(&env);
    assert!(report.errors.is_empty());
    assert!(report.dependency_graph.nodes.is_empty());
}

#[test]
fn invalid_fx_spot_is_rejected_before_execution() {
    let mut envelope = empty_envelope("invalid-fx");
    envelope.market_data.push(MarketDatum::FxSpot(FxSpotDatum {
        id: "EURUSD".into(),
        from: Currency::EUR,
        to: Currency::USD,
        rate: 0.0,
    }));

    let errors = validate(&envelope).errors;
    assert!(matches!(
        errors.as_slice(),
        [EnvelopeError::InvalidFxSpotDatum { datum_index: 0, .. }]
    ));
    assert!(matches!(
        validate_calibration(&envelope),
        Err(EnvelopeError::InvalidFxSpotDatum { .. })
    ));
    let error = calibrate(&envelope).expect_err("invalid FX spot");
    assert_eq!(error.details().category, "invalid_fx_spot_datum");

    let json = serde_json::to_string(&envelope).expect("serialize invalid FX fixture");
    assert!(dry_run(&json).is_err());
}

#[test]
fn request_strict_loader_aggregates_bounded_semantic_diagnostics() {
    let envelope = semantically_invalid_envelope();
    let bytes = serde_json::to_vec(&envelope).expect("serialize invalid request");
    let (_loaded, report) = CalibrationEnvelope::from_slice_strict(
        &bytes,
        &LoadLimits::default().with_max_diagnostics(1),
    )
    .expect("bounded strict loading returns semantic diagnostics");
    assert!(report.truncated);
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(
        report.diagnostics[0].code,
        "calibration/undefined-quote-set"
    );
    assert_eq!(
        report.diagnostics[0].pointer.as_deref(),
        Some("/plan/steps/0/quote_set")
    );
}

#[test]
fn validate_and_execute_reject_semantically_invalid_envelopes() {
    let semantic = semantically_invalid_envelope();
    let json = serde_json::to_string(&semantic).expect("serialize semantic fixture");
    let parsed = parse_envelope(&json).expect("strict parse");
    let error =
        validate_calibration(&parsed).expect_err("validation must enforce semantic validation");
    assert!(matches!(error, EnvelopeError::UndefinedQuoteSet { .. }));

    let duplicate = duplicate_price_envelope("SPX", [5_000.0, 5_001.0]);
    let error =
        calibrate(&duplicate).expect_err("execute path must not bypass envelope validation");
    assert!(matches!(
        error,
        ExecuteError::Envelope {
            error: EnvelopeError::DuplicateMarketDatumId { .. },
            ..
        }
    ));
}

#[test]
fn undefined_quote_set_is_caught_with_suggestion() {
    let mut env = empty_envelope("test");
    env.plan
        .quote_sets
        .insert("usd_quotes".to_string(), Vec::new());
    env.plan
        .steps
        .push(discount_step("d", "usd_quotess", "USD-OIS"));

    let report = validate(&env);
    let err = report
        .errors
        .iter()
        .find(|e| matches!(e, EnvelopeError::UndefinedQuoteSet { .. }))
        .expect("undefined quote_set error");
    match err {
        EnvelopeError::UndefinedQuoteSet {
            ref_name,
            suggestion,
            ..
        } => {
            assert_eq!(ref_name, "usd_quotess");
            assert_eq!(suggestion.as_deref(), Some("usd_quotes"));
        }
        _ => unreachable!(),
    }
}

#[test]
fn dry_run_returns_pretty_json() {
    let env = empty_envelope("smoke");
    let json = serde_json::to_string(&env).expect("serialize");
    let report_json = dry_run(&json)
        .expect("dry run")
        .to_json_pretty()
        .expect("serialize report");
    assert!(report_json.contains("\"errors\""));
    assert!(report_json.contains("\"dependency_graph\""));
    let report = dry_run(&json).expect("dry_run");
    assert!(report.errors.is_empty());
    assert_eq!(
        report.to_json_pretty().expect("pretty report"),
        report_json,
        "report serialization must be deterministic"
    );
}

#[test]
fn validate_calibration_returns_first_static_error() {
    let mut env = empty_envelope("fail-fast");
    env.plan
        .steps
        .push(discount_step("a", "missing_a", "USD-OIS"));
    env.plan
        .steps
        .push(discount_step("b", "missing_b", "EUR-OIS"));
    let first = validate(&env).errors.into_iter().next().expect("errors");
    assert_eq!(validate_calibration(&env), Err(first));
    assert_eq!(validate_calibration(&empty_envelope("ok")), Ok(()));
}

#[test]
fn missing_dependency_for_forward_step_without_discount() {
    // Build a forward step that reads "USD-OIS" without a producing step
    // and without a prior discount curve — should surface MissingDependency.
    let mut env = empty_envelope("missing");
    env.plan
        .quote_sets
        .insert("fwd_quotes".to_string(), Vec::new());
    let params: ForwardCurveParams = serde_json::from_value(serde_json::json!({
        "curve_id": "USD-3M-LIBOR",
        "currency": "USD",
        "base_date": "2026-05-08",
        "index_tenor": {"count": 3, "unit": "months"},
        "discount_curve_id": "USD-OIS",
    }))
    .expect("forward params");
    env.plan.steps.push(CalibrationStep {
        id: "fwd".to_string(),
        quote_set: "fwd_quotes".to_string(),
        params: StepParams::Forward(params),
    });

    let report = validate(&env);
    let missing = report
        .errors
        .iter()
        .find(|e| matches!(e, EnvelopeError::MissingDependency { .. }))
        .expect("missing dependency error");
    if let EnvelopeError::MissingDependency { missing_id, .. } = missing {
        assert_eq!(missing_id, "USD-OIS");
    }
}

#[test]
fn validate_reports_non_finite_quote_payload() {
    let mut env = empty_envelope("bad-quote");
    env.plan
        .quote_sets
        .insert("rates".to_string(), vec![QuoteId::new("USD-DEP-1M")]);
    env.plan
        .steps
        .push(discount_step("discount", "rates", "USD-OIS"));
    env.market_data
        .push(MarketDatum::RateQuote(RateQuote::Deposit {
            id: QuoteId::new("USD-DEP-1M"),
            index: IndexId::new("USD-SOFR-1M"),
            pillar: Pillar::Tenor("1M".parse().expect("tenor")),
            rate: f64::NAN,
        }));

    let report = validate(&env);
    let err = report
        .errors
        .iter()
        .find(|e| matches!(e, EnvelopeError::QuoteDataInvalid { .. }))
        .expect("quote data error");
    if let EnvelopeError::QuoteDataInvalid {
        step_id,
        quote_id,
        reason,
    } = err
    {
        assert_eq!(step_id, "discount");
        assert_eq!(quote_id, "USD-DEP-1M");
        assert!(reason.contains("Invalid rate: must be finite"));
    }
}

#[test]
fn missing_or_non_finite_futures_convexity_is_envelope_error() {
    let expiry = finstack_quant_core::dates::Date::from_calendar_date(2026, time::Month::March, 17)
        .expect("valid expiry");
    let mut env = empty_envelope("bad-convexity");
    env.plan
        .quote_sets
        .insert("rates".to_string(), vec![QuoteId::new("USD-FUT")]);
    env.plan
        .steps
        .push(discount_step("discount", "rates", "USD-OIS"));
    env.market_data
        .push(MarketDatum::RateQuote(RateQuote::Futures {
            id: QuoteId::new("USD-FUT"),
            contract: IrFutureContractId::new("CME:SR3"),
            expiry,
            price: 96.50,
            convexity_adjustment: f64::NAN,
        }));

    let report = validate(&env);
    let err = report
        .errors
        .iter()
        .find(|e| matches!(e, EnvelopeError::QuoteDataInvalid { .. }))
        .expect("non-finite convexity must be QuoteDataInvalid");
    if let EnvelopeError::QuoteDataInvalid {
        step_id,
        quote_id,
        reason,
    } = err
    {
        assert_eq!(step_id, "discount");
        assert_eq!(quote_id, "USD-FUT");
        assert!(reason.contains("Invalid convexity_adjustment: must be finite"));
    }

    env.market_data.clear();
    env.market_data
        .push(MarketDatum::RateQuote(RateQuote::Futures {
            id: QuoteId::new("USD-FUT"),
            contract: IrFutureContractId::new("CME:SR3"),
            expiry,
            price: 96.50,
            convexity_adjustment: 0.0,
        }));
    let mut value = serde_json::to_value(&env).expect("serialize envelope");
    let quote = value["market_data"]
        .as_array_mut()
        .expect("market_data array")
        .iter_mut()
        .find(|datum| datum.get("id").and_then(|id| id.as_str()) == Some("USD-FUT"))
        .expect("futures quote");
    quote
        .as_object_mut()
        .expect("quote object")
        .remove("convexity_adjustment");
    let error = parse_envelope(&value.to_string())
        .expect_err("missing convexity_adjustment must fail parse");
    assert!(
        matches!(error, EnvelopeError::StrictLoad { .. }),
        "missing convexity must be a strict load error, got {error}"
    );
}

#[test]
fn dry_run_reports_invalid_quote_payload() {
    let mut env = empty_envelope("bad-quote-json");
    env.plan
        .quote_sets
        .insert("cds".to_string(), vec![QuoteId::new("CDS-ACME-5Y")]);
    env.plan
        .steps
        .push(discount_step("discount", "cds", "USD-OIS"));
    env.market_data
        .push(MarketDatum::CdsQuote(CdsQuote::CdsParSpread {
            id: QuoteId::new("CDS-ACME-5Y"),
            entity: "ACME".to_string(),
            convention: CdsConventionKey {
                currency: Currency::USD,
                doc_clause: CdsDocClause::Cr14,
            },
            pillar: Pillar::Tenor("5Y".parse().expect("tenor")),
            spread_bp: -1.0,
            recovery_rate: 0.40,
        }));

    let json = serde_json::to_string(&env).expect("serialize");
    let report_json = dry_run(&json)
        .expect("dry run")
        .to_json_pretty()
        .expect("serialize report");
    assert!(report_json.contains("\"kind\": \"quote_data_invalid\""));
    assert!(report_json.contains("\"quote_id\": \"CDS-ACME-5Y\""));
}

#[test]
fn json_parse_error_surfaces_as_strict_load_diagnostic() {
    let error = dry_run("not json").expect_err("malformed JSON");
    let EnvelopeError::StrictLoad { message, .. } = error else {
        unreachable!("malformed JSON should produce a strict load error");
    };
    assert!(!message.is_empty());
}

#[test]
fn calibration_schema_accepts_only_the_exact_v1_marker() {
    // schema-rejection-test
    let current = serde_json::to_string(&empty_envelope("current")).expect("serialize");
    let (parsed, report) =
        CalibrationEnvelope::from_slice_strict(current.as_bytes(), &LoadLimits::default())
            .expect("current schema is supported");
    assert_eq!(parsed.schema, CalibrationSchema::Calibration);
    assert!(report.diagnostics.is_empty());

    for rejected in [
        "finstack_quant.calibration/0",
        "finstack_quant.calibration/2",
    ] {
        let mut value = serde_json::to_value(empty_envelope("rejected")).expect("serialize");
        value["schema"] = serde_json::json!(rejected);
        assert!(
            CalibrationEnvelope::from_slice_strict(
                value.to_string().as_bytes(),
                &LoadLimits::default()
            )
            .is_err()
        );
    }
}

#[test]
fn calibration_schema_rejects_missing_zero_future_and_malformed_values() {
    // schema-rejection-test
    let base = serde_json::to_value(empty_envelope("invalid")).expect("serialize");
    let cases = [
        None,
        Some("finstack_quant.calibration/0"),
        Some("finstack_quant.calibration/2"),
        Some("finstack_quant.calibration/not-a-version"),
        Some("other.calibration/1"),
    ];
    for schema in cases {
        let mut value = base.clone();
        match schema {
            Some(schema) => value["schema"] = serde_json::json!(schema),
            None => {
                value
                    .as_object_mut()
                    .expect("envelope object")
                    .remove("schema");
            }
        }
        assert!(matches!(
            parse_envelope(&value.to_string()).expect_err("schema must fail"),
            EnvelopeError::StrictLoad { .. }
        ));
    }
}

#[test]
fn calibration_result_strict_loader_enforces_current_missing_zero_future_and_malformed_schema() {
    // schema-rejection-test
    let envelope = calibrate(&empty_envelope("result")).expect("empty calibration executes");
    let base = serde_json::to_value(envelope).expect("result serializes");
    let cases = [
        (
            "current",
            Some(serde_json::json!("finstack_quant.calibration/1")),
            None,
        ),
        ("missing", None, Some("contract/version-missing")),
        (
            "zero",
            Some(serde_json::json!("finstack_quant.calibration/0")),
            Some("contract/version-unsupported"),
        ),
        (
            "future",
            Some(serde_json::json!("finstack_quant.calibration/2")),
            Some("contract/version-unsupported"),
        ),
        (
            "malformed",
            Some(serde_json::json!(
                "finstack_quant.calibration/not-a-version"
            )),
            Some("contract/schema-malformed"),
        ),
        (
            "wrong-type",
            Some(serde_json::json!(2)),
            Some("contract/schema-malformed"),
        ),
    ];

    for (name, schema, expected_code) in cases {
        let mut value = base.clone();
        match schema {
            Some(schema) => value["schema"] = schema,
            None => {
                value
                    .as_object_mut()
                    .expect("result envelope object")
                    .remove("schema");
            }
        }
        let bytes = serde_json::to_vec(&value).expect("case serializes");
        match expected_code {
            None => {
                let (loaded, report) =
                    CalibrationResultEnvelope::from_slice_strict(&bytes, &LoadLimits::default())
                        .expect("current calibration result schema should load");
                assert_eq!(loaded.schema, CalibrationSchema::Calibration);
                assert!(report.diagnostics.is_empty());
            }
            Some(expected_code) => {
                let error =
                    CalibrationResultEnvelope::from_slice_strict(&bytes, &LoadLimits::default())
                        .expect_err("invalid result schema must fail");
                let ContractError::Report(report) = error else {
                    unreachable!("{name} must return a structured report");
                };
                assert_eq!(report.diagnostics[0].code, expected_code, "{name}");
            }
        }
    }

    let bytes = serde_json::to_vec(&base).expect("result serializes");
    let limits = LoadLimits::default().with_max_bytes(bytes.len() - 1);
    let error = CalibrationResultEnvelope::from_slice_strict(&bytes, &limits)
        .expect_err("strict result loading enforces byte limits");
    assert!(matches!(
        error,
        ContractError::LimitExceeded { what: "bytes", .. }
    ));
}

#[test]
fn calibration_result_strict_loader_validates_nested_final_market() {
    let envelope = calibrate(&empty_envelope("result-market")).expect("empty calibration executes");
    let base = serde_json::to_value(envelope).expect("result serializes");

    for (name, version, expected_code) in [
        ("missing", None, "contract/version-missing"),
        (
            "future",
            Some(serde_json::json!(3)),
            "contract/version-unsupported",
        ),
        (
            "invalid",
            Some(serde_json::json!("two")),
            "contract/structure-invalid",
        ),
    ] {
        let mut value = base.clone();
        match version {
            Some(version) => value["result"]["final_market"]["schema_version"] = version,
            None => {
                value["result"]["final_market"]
                    .as_object_mut()
                    .expect("final_market object")
                    .remove("schema_version");
            }
        }
        let bytes = serde_json::to_vec(&value).expect("nested version case serializes");
        let error = CalibrationResultEnvelope::from_slice_strict(&bytes, &LoadLimits::default())
            .expect_err("nested final market version must fail");
        let ContractError::Report(report) = error else {
            unreachable!("{name} nested version must return diagnostics");
        };
        let diagnostic = report
            .diagnostics
            .iter()
            .find(|diagnostic| diagnostic.code == expected_code)
            .expect("nested version report should contain the expected diagnostic code");
        assert_eq!(
            diagnostic.pointer.as_deref(),
            Some("/result/final_market/schema_version"),
            "{name}: {diagnostic:?}"
        );
    }

    let mut restore_failure = base;
    restore_failure["result"]["final_market"]["credit_indices"] = serde_json::json!([{
        "id": "CDX-IG",
        "num_constituents": 125,
        "recovery_rate": 0.4,
        "index_credit_curve_id": "MISSING",
        "base_correlation_curve_id": "MISSING-BC",
        "issuer_credit_curve_ids": null,
        "issuer_recovery_rates": null,
        "issuer_weights": null
    }]);
    let bytes = serde_json::to_vec(&restore_failure).expect("restore case serializes");
    let error = CalibrationResultEnvelope::from_slice_strict(&bytes, &LoadLimits::default())
        .expect_err("invalid nested market references must fail");
    let ContractError::Report(report) = error else {
        unreachable!("restore failure must return diagnostics");
    };
    let diagnostic = report
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "market-context/missing-credit-index-reference")
        .expect("restore diagnostic");
    assert_eq!(
        diagnostic.pointer.as_deref(),
        Some("/result/final_market/credit_indices/0/index_credit_curve_id")
    );
}

#[test]
fn calibration_result_nested_market_depth_is_bounded() {
    let envelope = calibrate(&empty_envelope("result-depth")).expect("empty calibration executes");
    let mut value = serde_json::to_value(envelope).expect("result serializes");
    value["result"]["final_market"]["hierarchy"] = nested_json(20);
    let bytes = serde_json::to_vec(&value).expect("nested result serializes");

    let error = CalibrationResultEnvelope::from_slice_strict(
        &bytes,
        &LoadLimits::default()
            .with_max_depth(16)
            .with_max_diagnostics(1),
    )
    .expect_err("nested final market depth must be enforced");
    let ContractError::Report(report) = error else {
        unreachable!("nested depth must return bounded structured diagnostics");
    };
    assert_eq!(report.diagnostics.len(), 1);
    let depth = report
        .diagnostics
        .iter()
        .find(|diagnostic| diagnostic.code == "contract/depth-limit")
        .expect("nested depth diagnostic");
    assert_eq!(depth.pointer.as_deref(), Some("/result/final_market"));
}

#[test]
fn duplicate_step_ids_are_structured_validation_errors() {
    let mut envelope = empty_envelope("duplicate-step");
    envelope
        .plan
        .steps
        .push(discount_step("duplicate", "quotes-a", "USD-OIS"));
    envelope
        .plan
        .steps
        .push(discount_step("duplicate", "quotes-b", "USD-SOFR"));

    let report = validate(&envelope);
    let duplicate = report
        .errors
        .iter()
        .find(|error| matches!(error, EnvelopeError::DuplicateStepId { .. }))
        .expect("duplicate step error");
    assert_eq!(duplicate.kind_str(), "duplicate_step_id");
    assert_eq!(duplicate.step_id(), Some("duplicate"));
    assert!(
        serde_json::to_string(&duplicate)
            .expect("error JSON")
            .contains("\"duplicate_index\":1")
    );
}

#[test]
fn duplicate_price_id_is_flagged() {
    let report = validate(&duplicate_price_envelope("AAPL", [100.0, 101.0]));
    assert!(
        report.errors.iter().any(|e| matches!(
            e,
            EnvelopeError::DuplicateMarketDatumId { datum_kind, id }
                if datum_kind == "price" && id == "AAPL"
        )),
        "expected DuplicateMarketDatumId, got: {:?}",
        report.errors
    );
}

#[test]
fn unresolved_quote_id_is_flagged() {
    let mut envelope = empty_envelope("missing-quote");
    envelope
        .plan
        .quote_sets
        .insert("usd".to_string(), vec![QuoteId::new("MISSING")]);
    let report = validate(&envelope);
    assert!(
        report.errors.iter().any(|e| matches!(
            e,
            EnvelopeError::QuoteIdNotInMarketData { quote_set, id }
                if quote_set == "usd" && id == "MISSING"
        )),
        "expected QuoteIdNotInMarketData, got: {:?}",
        report.errors
    );
}

#[test]
fn validated_envelope_round_trips() {
    let json = serde_json::to_string(&empty_envelope("canonical")).expect("serialize envelope");
    let parsed = parse_envelope(&json).expect("strict parse");
    validate_calibration(&parsed).expect("validate");
    let canonical = parsed.to_json_pretty().expect("serialize envelope");
    let reparsed: CalibrationEnvelope =
        serde_json::from_str(&canonical).expect("canonical JSON should parse");
    assert_eq!(reparsed.schema, CalibrationSchema::CURRENT);
    assert_eq!(reparsed.plan.id, "canonical");
}
