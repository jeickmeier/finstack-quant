//! Cashflow schema and example parity tests.
//!
//! Validates cashflow JSON examples and the crate-owned schemas under
//! `schemas/cashflow/1/`.
//! can be deserialized into the corresponding Rust types and re-serialized
//! back to equivalent JSON.
//!
//! Also verifies that deserialized values match expected market-standard conventions.

use finstack_quant_cashflows::builder::{
    AmortizationSpec, CouponType, DefaultModelSpec, FeeSpec, FeeTier, FixedCouponSpec,
    FloatingCouponSpec, FloatingRateSpec, Notional, PrepaymentModelSpec, RecoveryModelSpec,
    ScheduleParams, StepUpCouponSpec,
};
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use serde_json::json;

/// Generic envelope for cashflow specs with schema version.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct CashflowEnvelope<T> {
    schema: String,
    #[serde(flatten)]
    payload: T,
}

#[test]
fn every_registered_cashflow_schema_renders_with_its_published_id() {
    for artifact in finstack_quant_cashflows::schema::ARTIFACTS {
        let schema = artifact
            .generate()
            .expect("registered cashflow schema renders");
        assert!(
            artifact
                .id
                .starts_with("https://finstack_quant.dev/schemas/cashflow/1/")
        );
        assert_eq!(
            schema.get("$id").and_then(serde_json::Value::as_str),
            Some(artifact.id)
        );
    }
}

// Payload wrapper types for each spec
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct NotionalPayload {
    notional: Notional,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct AmortizationSpecPayload {
    amortization_spec: AmortizationSpec,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct CouponTypePayload {
    coupon_type: CouponType,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FixedCouponSpecPayload {
    fixed_coupon_spec: FixedCouponSpec,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FloatingRateSpecPayload {
    floating_rate_spec: FloatingRateSpec,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FloatingCouponSpecPayload {
    floating_coupon_spec: FloatingCouponSpec,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct PrepaymentModelSpecPayload {
    prepayment_model_spec: PrepaymentModelSpec,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct DefaultModelSpecPayload {
    default_model_spec: DefaultModelSpec,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct RecoveryModelSpecPayload {
    recovery_model_spec: RecoveryModelSpec,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FeeSpecPayload {
    fee_spec: FeeSpec,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct FeeTierPayload {
    fee_tier: FeeTier,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct ScheduleParamsPayload {
    schedule_params: ScheduleParams,
}

/// Helper to deserialize, re-serialize, and compare JSON for parity.
fn test_roundtrip<T>(json_str: &str)
where
    T: for<'de> Deserialize<'de> + Serialize,
{
    // Deserialize from example JSON
    let envelope: T = serde_json::from_str(json_str).expect("Failed to deserialize");

    // Re-serialize
    let reserialized = serde_json::to_string(&envelope).expect("Failed to serialize");

    // Parse both to Value for comparison (to ignore whitespace/ordering)
    let original_value: serde_json::Value =
        serde_json::from_str(json_str).expect("Failed to parse original JSON");
    let reserialized_value: serde_json::Value =
        serde_json::from_str(&reserialized).expect("Failed to parse reserialized JSON");

    assert_eq!(
        original_value, reserialized_value,
        "Roundtrip mismatch for envelope"
    );
}

fn fixed_schedule_build_spec() -> serde_json::Value {
    json!({
        "notional": {
            "opening_date": "2024-08-31",
            "initial": {"amount": "1000000", "currency": "USD"},
            "amort": "none"
        },
        "principal_exchange": "initial_and_final",
        "issue_date": "2024-08-31",
        "maturity": "2025-08-31",
        "coupon_program": [{
            "kind": "fixed",
            "spec": {
                "coupon_type": "cash",
                "rate": "0.06",
                "schedule": {
                  "frequency": {"count": 12, "unit": "months"},
                  "day_count": "30_360",
                  "business_day_convention": "following",
                  "calendar_id": "weekends_only",
                  "stub": "none",
                  "grid": "natural",
                  "payment_lag_days": 0,
                  "adjust_accrual_dates": false
                }
            }
        }]
    })
}

fn canonical_schedule_params() -> serde_json::Value {
    json!({
        "frequency": {"count": 3, "unit": "months"},
        "day_count": "act_360",
        "business_day_convention": "following",
        "calendar_id": "weekends_only",
        "stub": "none",
        "grid": "natural",
        "payment_lag_days": 0,
        "adjust_accrual_dates": false
    })
}

fn canonical_fixed_coupon(rate: &str) -> serde_json::Value {
    let mut spec = json!({"schedule": canonical_schedule_params()});
    spec["coupon_type"] = json!("cash");
    spec["rate"] = json!(rate);
    spec
}

fn canonical_floating_coupon(spread_bp: &str) -> serde_json::Value {
    let mut spec = json!({"schedule": canonical_schedule_params()});
    spec["coupon_type"] = json!("cash");
    spec["rate_spec"] = json!({
        "index_id": "TEST-INDEX", "forward_curve_id": "TEST-INDEX",
        "index_day_count": "act_360",
        "spread_bp": spread_bp,
        "compounding":"simple", "gearing":"1","gearing_includes_spread":true,
        "reset_lag_days": 0
    });
    spec
}

fn canonical_build_spec(
    coupon_program: Vec<serde_json::Value>,
    payment_program: Vec<serde_json::Value>,
) -> serde_json::Value {
    json!({
        "notional": {
            "opening_date": "2025-01-01",
            "initial": {"amount": "1000000", "currency": "USD"},
            "amort": "none"
        },
        "principal_exchange": "initial_and_final",
        "issue_date": "2025-01-01",
        "maturity": "2027-01-01",
        "coupon_program": coupon_program,
        "payment_program": payment_program
    })
}

#[test]
fn test_json_bridge_build_validate_flows_and_accrual() {
    let spec: finstack_quant_cashflows::CashflowScheduleBuildSpec =
        serde_json::from_value(fixed_schedule_build_spec()).expect("spec should deserialize");
    let schedule = spec
        .build(None, None)
        .expect("schedule should build from spec");

    let schedule_json = serde_json::to_string(&schedule).expect("schedule should serialize");
    let schedule: finstack_quant_cashflows::builder::CashFlowSchedule =
        serde_json::from_str(&schedule_json).expect("schedule JSON should deserialize");
    assert!(schedule.get_flows().iter().any(|flow| matches!(
        flow.get_kind(),
        finstack_quant_core::cashflow::CFKind::Fixed
            | finstack_quant_core::cashflow::CFKind::Floating
            | finstack_quant_core::cashflow::CFKind::Stub
            | finstack_quant_core::cashflow::CFKind::InflationCoupon
    )));
    assert_eq!(
        schedule.get_meta().issue_date,
        Some(time::macros::date!(2024 - 08 - 31))
    );

    schedule.validate().expect("schedule should validate");
    let dated_flows = schedule
        .get_settlements(finstack_quant_core::dates::Date::MIN, true)
        .expect("dated flows");
    assert_eq!(dated_flows.len(), schedule.get_flows().len());

    let accrued = finstack_quant_cashflows::accrual::accrued_interest(
        &schedule,
        finstack_quant_core::dates::parse_iso_date("2025-02-28").expect("date"),
        finstack_quant_core::currency::Currency::USD,
        &[],
    )
    .expect("accrued interest");
    assert!(accrued.amount() > 0.0, "expected positive accrued interest");
}

#[test]
fn a_built_schedule_reencodes_to_the_same_json() {
    let programs = [
        json!([{"kind": "fixed", "spec": canonical_fixed_coupon("0.0625")}]),
        json!([{"kind": "floating", "spec": canonical_floating_coupon("275")}]),
    ];
    let forward =
        finstack_quant_core::market_data::term_structures::ForwardCurve::builder("TEST-INDEX")
            .day_count(DayCount::Act360)
            .index_tenor(Tenor::quarterly())
            .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
            .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
            .base_date(time::macros::date!(2025 - 01 - 01))
            .knots([(0.0, 1.0), (1.0, 0.961), (3.0, 0.893)])
            .build()
            .expect("forward curve");
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(forward)
        .expect("market");
    for program in programs {
        let program = program.as_array().expect("coupon program").clone();
        let kind = program[0]["kind"].clone();
        let spec: finstack_quant_cashflows::CashflowScheduleBuildSpec =
            serde_json::from_value(canonical_build_spec(program, vec![])).expect("build spec");
        let schedule = spec
            .build(Some(&market), Some(time::macros::date!(2025 - 01 - 01)))
            .expect("schedule");
        let coupons = schedule.get_flows().iter().filter(|flow| {
            matches!(
                flow.get_kind(),
                finstack_quant_core::cashflow::CFKind::Fixed
                    | finstack_quant_core::cashflow::CFKind::Floating
            )
        });
        assert_eq!(coupons.count(), 8, "{kind}: two years of quarterly coupons");
        let encoded = serde_json::to_string(&schedule).expect("encode");
        let decoded: finstack_quant_cashflows::builder::CashFlowSchedule =
            serde_json::from_str(&encoded).expect("decode");
        assert_eq!(
            serde_json::to_string(&decoded).expect("re-encode"),
            encoded,
            "{kind}"
        );
    }
}

#[test]
fn test_dated_flows_validates_the_schedule() {
    let spec: finstack_quant_cashflows::CashflowScheduleBuildSpec =
        serde_json::from_value(fixed_schedule_build_spec()).expect("spec should deserialize");
    let schedule = spec.build(None, None).expect("schedule should build");
    let schedule_json = serde_json::to_string(&schedule).expect("serialize");
    let typed = schedule
        .get_settlements(finstack_quant_core::dates::Date::MIN, true)
        .expect("valid schedule");
    assert_eq!(typed.len(), schedule.get_flows().len());

    // An invalid issue date is rejected before publishing the schedule.
    let mut bad: serde_json::Value = serde_json::from_str(&schedule_json).expect("value");
    bad["meta"]["issue_date"] = json!("2099-12-01");
    let typed_error =
        serde_json::from_value::<finstack_quant_cashflows::builder::CashFlowSchedule>(bad)
            .expect_err("an invalid issue date must fail at ingestion");
    assert!(
        typed_error
            .to_string()
            .contains("issue date exceeds contractual maturity")
    );
}

#[test]
fn test_json_bridge_validates_pre_issue_principal_and_fee_flows() {
    use finstack_quant_cashflows::{CashflowScheduleBuildSpec, builder::CashFlowSchedule};
    // CASHFLOWS-003 and 012 use the declared balance interval for principal.
    // Fees retain independent settlement dates.
    let mut value = fixed_schedule_build_spec();
    value["notional"]["opening_date"] = json!("2024-08-15");
    value["principal_events"] = json!([{
        "date": "2024-08-15", "payment_date": "2024-08-15", "kind": "notional",
        "delta": {"amount": "100000", "currency": "USD"},
        "cash": {"amount": "-100000", "currency": "USD"}
    }]);
    value["fees"] = json!([{"fixed": {
        "date": "2024-08-14", "amount": {"amount": "5000", "currency": "USD"}
    }}]);
    let spec: CashflowScheduleBuildSpec =
        serde_json::from_value(value.clone()).expect("covered draw");
    let schedule = spec.build(None, None).expect("pre-issue funding and fee");
    let encoded = serde_json::to_string(&schedule).expect("serialize");
    let restored: CashFlowSchedule = serde_json::from_str(&encoded).expect("restore");
    restored.validate().expect("valid pre-issue rows");
    assert_eq!(
        restored.get_flows()[0].get_kind(),
        finstack_quant_core::cashflow::CFKind::Fee
    );
    assert_eq!(
        restored.get_flows()[1].get_kind(),
        finstack_quant_core::cashflow::CFKind::Notional
    );
    assert_eq!(serde_json::to_string(&restored).unwrap(), encoded);

    value["notional"]["opening_date"] = json!("2024-08-16");
    let err = serde_json::from_value::<CashflowScheduleBuildSpec>(value).unwrap_err();
    assert!(
        err.to_string()
            .contains("principal event on 2024-08-15 is before opening date 2024-08-16"),
        "{err}"
    );
}

#[test]
fn test_json_bridge_amortizing_schedule_build() {
    let mut spec = fixed_schedule_build_spec();
    spec["maturity"] = json!("2026-08-31");
    spec["notional"]["amort"] = json!({
        "linear_to": {"final_notional": {"amount": "0", "currency": "USD"}}
    });

    let build_spec: finstack_quant_cashflows::CashflowScheduleBuildSpec =
        serde_json::from_value(spec).expect("spec should deserialize");
    let schedule = build_spec
        .build(None, None)
        .expect("amortizing schedule should build");
    assert!(schedule.get_flows().iter().any(|flow| matches!(
        flow.get_kind(),
        finstack_quant_core::cashflow::CFKind::Amortization
    )));
}

#[test]
fn test_notional_par() {
    let json = include_str!("examples/notional_par.example.json");
    test_roundtrip::<CashflowEnvelope<NotionalPayload>>(json);
}

#[test]
fn test_notional_percent_per_period() {
    let json = include_str!("examples/notional_percent_per_period.example.json");
    test_roundtrip::<CashflowEnvelope<NotionalPayload>>(json);
}

#[test]
fn test_amortization_linear_to() {
    let json = include_str!("examples/amortization_linear_to.example.json");
    test_roundtrip::<CashflowEnvelope<AmortizationSpecPayload>>(json);
}

#[test]
fn test_amortization_step_remaining() {
    let json = include_str!("examples/amortization_step_remaining.example.json");
    test_roundtrip::<CashflowEnvelope<AmortizationSpecPayload>>(json);
}

#[test]
fn test_coupon_type_cash() {
    let json = include_str!("examples/coupon_type_cash.example.json");
    test_roundtrip::<CashflowEnvelope<CouponTypePayload>>(json);
}

#[test]
fn test_coupon_type_split() {
    let json = include_str!("examples/coupon_type_split.example.json");
    test_roundtrip::<CashflowEnvelope<CouponTypePayload>>(json);
}

#[test]
fn test_fixed_coupon_spec() {
    let json = include_str!("examples/fixed_coupon_spec.example.json");

    // Verify deserialized values match market-standard conventions
    let envelope: CashflowEnvelope<FixedCouponSpecPayload> =
        serde_json::from_str(json).expect("Failed to deserialize");
    let spec = &envelope.payload.fixed_coupon_spec;

    // Rate should be 4.25% (expressed as 0.0425)
    assert_eq!(spec.rate, Decimal::new(425, 4));

    // Day count should be 30/360 (standard for USD corporate bonds)
    assert_eq!(
        spec.schedule.get_day_count(),
        DayCount::Thirty360,
        "Fixed coupon day count should be 30/360"
    );

    // Business day convention should be Modified Following (market standard)
    assert_eq!(
        spec.schedule.get_business_day_convention(),
        BusinessDayConvention::ModifiedFollowing,
        "Fixed coupon BDC should be Modified Following"
    );

    // Coupon type should be Cash
    assert!(
        matches!(spec.coupon_type, CouponType::Cash),
        "Coupon type should be Cash"
    );

    test_roundtrip::<CashflowEnvelope<FixedCouponSpecPayload>>(json);

    let mut adjusted: serde_json::Value = serde_json::from_str(json).expect("valid example");
    adjusted["fixed_coupon_spec"]["schedule"]["adjust_accrual_dates"] = json!(true);
    let adjusted: CashflowEnvelope<FixedCouponSpecPayload> =
        serde_json::from_value(adjusted).expect("adjusted schedule deserializes");
    assert!(
        adjusted
            .payload
            .fixed_coupon_spec
            .schedule
            .get_adjust_accrual_dates()
    );
    assert_eq!(
        serde_json::to_value(adjusted).expect("adjusted schedule serializes")["fixed_coupon_spec"]
            ["schedule"]["adjust_accrual_dates"],
        json!(true)
    );
}

#[test]
fn test_floating_rate_spec() {
    let json = include_str!("examples/floating_rate_spec.example.json");
    test_roundtrip::<CashflowEnvelope<FloatingRateSpecPayload>>(json);
}

#[test]
fn test_floating_coupon_spec() {
    let json = include_str!("examples/floating_coupon_spec.example.json");

    // Verify deserialized values match market-standard conventions
    let envelope: CashflowEnvelope<FloatingCouponSpecPayload> =
        serde_json::from_str(json).expect("Failed to deserialize");
    let spec = &envelope.payload.floating_coupon_spec;

    // Spread should be 150 bp
    assert_eq!(spec.rate_spec.spread_bp, Decimal::from(150));

    // Day count should be Act/360 (standard for EUR EURIBOR)
    assert_eq!(
        spec.schedule.get_day_count(),
        DayCount::Act360,
        "Floating rate day count should be Act/360"
    );

    // Reset lag should be T-2 (standard for EURIBOR)
    assert_eq!(
        spec.rate_spec.reset_lag_days, 2,
        "Reset lag should be 2 days (T-2)"
    );

    // Gearing should be 1.0 (no leverage)
    assert_eq!(spec.rate_spec.gearing, Decimal::ONE);

    test_roundtrip::<CashflowEnvelope<FloatingCouponSpecPayload>>(json);

    let mut adjusted: serde_json::Value = serde_json::from_str(json).expect("valid example");
    adjusted["floating_coupon_spec"]["schedule"]["adjust_accrual_dates"] = json!(true);
    let adjusted: CashflowEnvelope<FloatingCouponSpecPayload> =
        serde_json::from_value(adjusted).expect("adjusted schedule deserializes");
    assert!(
        adjusted
            .payload
            .floating_coupon_spec
            .schedule
            .get_adjust_accrual_dates()
    );
    assert_eq!(
        serde_json::to_value(adjusted).expect("adjusted schedule serializes")["floating_coupon_spec"]
            ["schedule"]["adjust_accrual_dates"],
        json!(true)
    );
}

#[test]
fn test_step_up_coupon_preserves_adjusted_accruals() {
    let spec = StepUpCouponSpec {
        coupon_type: CouponType::Cash,
        initial_rate: Decimal::new(5, 2),
        step_schedule: Vec::<(Date, Decimal)>::new(),
        schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
            adjust_accrual_dates: true,
            frequency: Tenor::semi_annual(),
            day_count: DayCount::Thirty360,
            business_day_convention: BusinessDayConvention::ModifiedFollowing,
            calendar_id: Some("weekends_only".into()),
            stub: StubKind::ShortFront,
            grid: finstack_quant_core::dates::GridMode::Natural,
            payment_lag_days: 0,
        })
        .expect("valid schedule conventions"),
    };

    let encoded = serde_json::to_value(&spec).expect("step-up schedule serializes");
    assert_eq!(encoded["schedule"]["adjust_accrual_dates"], json!(true));
    let decoded: StepUpCouponSpec =
        serde_json::from_value(encoded).expect("step-up schedule deserializes");
    assert!(decoded.schedule.get_adjust_accrual_dates());
}

#[test]
fn test_prepayment_model_constant() {
    let json = include_str!("examples/prepayment_model_constant.example.json");
    test_roundtrip::<CashflowEnvelope<PrepaymentModelSpecPayload>>(json);
}

#[test]
fn test_prepayment_model_psa_100() {
    let json = include_str!("examples/prepayment_model_psa_100.example.json");

    // Verify deserialized values match PSA standard
    let envelope: CashflowEnvelope<PrepaymentModelSpecPayload> =
        serde_json::from_str(json).expect("Failed to deserialize");
    let spec = &envelope.payload.prepayment_model_spec;

    // At month 30 the PSA ramp reaches its 6% terminal CPR.
    assert!((spec.smm(30).unwrap() - 0.005143012831822946).abs() < 1e-10);

    // Should have PSA curve with 1.0 multiplier
    match spec.curve() {
        finstack_quant_cashflows::builder::PrepaymentCurve::Psa { speed_multiplier } => {
            assert!(
                (*speed_multiplier - 1.0).abs() < 1e-10,
                "PSA 100 speed multiplier should be 1.0, got {}",
                speed_multiplier
            );
        }
        _ => panic!("PSA 100 should have Psa curve variant"),
    }

    test_roundtrip::<CashflowEnvelope<PrepaymentModelSpecPayload>>(json);
}

#[test]
fn test_default_model_constant() {
    let json = include_str!("examples/default_model_constant.example.json");
    test_roundtrip::<CashflowEnvelope<DefaultModelSpecPayload>>(json);
}

#[test]
fn test_default_model_sda_100() {
    let json = include_str!("examples/default_model_sda_100.example.json");
    test_roundtrip::<CashflowEnvelope<DefaultModelSpecPayload>>(json);
}

#[test]
fn test_recovery_model_standard() {
    let json = include_str!("examples/recovery_model_standard.example.json");
    test_roundtrip::<CashflowEnvelope<RecoveryModelSpecPayload>>(json);
}

#[test]
fn test_fee_spec_fixed() {
    let json = include_str!("examples/fee_spec_fixed.example.json");
    test_roundtrip::<CashflowEnvelope<FeeSpecPayload>>(json);
}

#[test]
fn test_fee_spec_periodic_bp() {
    let json = include_str!("examples/fee_spec_periodic_bp.example.json");
    test_roundtrip::<CashflowEnvelope<FeeSpecPayload>>(json);
}

#[test]
fn test_fee_tier() {
    let json = include_str!("examples/fee_tier.example.json");
    test_roundtrip::<CashflowEnvelope<FeeTierPayload>>(json);
}

#[test]
fn test_schedule_params_usd_act360() {
    let json = include_str!("examples/schedule_params_usd_act360.example.json");

    // Verify deserialized values match USD market conventions
    let envelope: CashflowEnvelope<ScheduleParamsPayload> =
        serde_json::from_str(json).expect("Failed to deserialize");
    let spec = &envelope.payload.schedule_params;

    // Day count should be Act/360 (USD money market convention)
    assert_eq!(
        spec.get_day_count(),
        DayCount::Act360,
        "USD standard day count should be Act/360"
    );

    // Business day convention should be Modified Following
    assert_eq!(
        spec.get_business_day_convention(),
        BusinessDayConvention::ModifiedFollowing,
        "USD standard BDC should be Modified Following"
    );

    // New York settlement calendar
    assert_eq!(spec.get_calendar_id().map(|id| id.as_str()), Some("usny"));

    test_roundtrip::<CashflowEnvelope<ScheduleParamsPayload>>(json);
}

/// JSON bridge end-to-end with historical fixings: a `market_json` carrying a
/// `FIXING:{index}` ScalarTimeSeries lets a seasoned floating schedule build,
/// with the first (pre-curve-base) coupon priced off the realized fixing.
#[test]
fn test_json_bridge_seasoned_floating_schedule_with_fixing_series() {
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount as CoreDayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::scalars::ScalarTimeSeries;
    use finstack_quant_core::market_data::term_structures::ForwardCurve;
    use time::macros::date;

    // Curve based mid-life (2025-06-15); the Jan-15 and Apr-15 resets are
    // realized history carried by the FIXING:USD-SOFR-3M series.
    let fwd = ForwardCurve::builder("USD-SOFR-3M")
        .base_date(date!(2025 - 06 - 15))
        .day_count(CoreDayCount::Act360)
        .knots([(0.0, 1.0), (5.0, 0.8607079764250578)])
        .interp(finstack_quant_core::math::interp::InterpStyle::LogLinear)
        .extrapolation(finstack_quant_core::math::interp::ExtrapolationPolicy::Extend)
        .build()
        .expect("flat forward curve builds");
    let series = ScalarTimeSeries::new(
        "FIXING:USD-SOFR-3M",
        vec![
            (date!(2025 - 01 - 15), 0.040),
            (date!(2025 - 04 - 15), 0.042),
        ],
        None,
        finstack_quant_core::market_data::scalars::SeriesInterpolation::Step,
        finstack_quant_core::market_data::scalars::SeriesExtrapolation::Error,
    )
    .expect("fixing series builds");
    let market = MarketContext::new()
        .insert(fwd)
        .expect("insert market curve")
        .insert_series(series);
    let market_json = serde_json::to_string(&market).expect("market context serializes");
    assert!(
        market_json.contains("FIXING:USD-SOFR-3M"),
        "market JSON must carry the fixing series with no schema change"
    );

    let spec = json!({
        "notional": {
            "opening_date": "2025-01-15",
            "initial": {"amount": "1000000", "currency": "USD"},
            "amort": "none"
        },
        "principal_exchange": "initial_and_final",
        "issue_date": "2025-01-15",
        "maturity": "2026-01-15",
        "coupon_program": [{
            "kind": "floating",
            "spec": {
              "coupon_type": "cash",
              "rate_spec": {
                "index_id": "USD-SOFR-3M", "forward_curve_id": "USD-SOFR-3M",
                "spread_bp": "100",
                "compounding":"simple", "gearing":"1","gearing_includes_spread":true,
                "reset_lag_days": 0
              },
              "schedule": {
                "frequency": {"count": 3, "unit": "months"},
                "day_count": "act_360",
                "business_day_convention": "following",
                "calendar_id": "weekends_only",
                "stub": "none",
                "grid": "natural",
                "payment_lag_days": 0,
                "adjust_accrual_dates": false
              }
            }
        }]
    });

    let build_spec: finstack_quant_cashflows::CashflowScheduleBuildSpec =
        serde_json::from_value(spec).expect("spec deserializes");
    let market: finstack_quant_core::market_data::context::MarketContext =
        serde_json::from_str(&market_json).expect("market deserializes");
    let schedule = build_spec
        .build(Some(&market), Some(date!(2025 - 06 - 15)))
        .expect("seasoned floating schedule builds from JSON with fixing series");

    let first_coupon = schedule
        .get_flows()
        .iter()
        .find(|flow| {
            matches!(
                flow.get_kind(),
                finstack_quant_core::cashflow::CFKind::Floating
            )
        })
        .expect("schedule has a floating coupon");

    // First coupon (accrues 2025-01-15 -> 2025-04-15): 4.0% fixing + 100 bp
    // spread = 5.0% on $1M, Act/360 over 90 days.
    let rate = first_coupon
        .get_rate()
        .expect("floating coupon carries a rate");
    assert!(
        (rate - 0.05).abs() < 1e-10,
        "first coupon should price off the historical fixing + spread: {rate}"
    );
    let expected_amount = 12_500.0;
    assert!(
        (first_coupon.get_amount().amount() - expected_amount).abs() < 1e-6,
        "first coupon amount should be {expected_amount}, got {}",
        first_coupon.get_amount().amount()
    );
    assert_eq!(first_coupon.get_amount().currency(), Currency::USD);
}

#[test]
fn legacy_coupon_arrays_are_rejected() {
    let legacy = json!({
        "notional": {
            "opening_date": "2024-01-01",
            "initial": {"amount": "1000000", "currency": "USD"},
            "amort": "none"
        },
        "principal_exchange": "initial_and_final",
        "issue_date": "2024-01-01",
        "maturity": "2025-01-01",
        "fixed_coupons": [{
            "coupon_type": "cash",
            "rate": "0.06",
            "schedule": {
              "frequency": {"count": 12, "unit": "months"},
              "day_count": "30_360",
              "business_day_convention": "following",
              "calendar_id": "weekends_only",
              "stub": "none",
              "grid": "natural",
              "adjust_accrual_dates": false
            }
        }]
    });

    let error =
        serde_json::from_value::<finstack_quant_cashflows::CashflowScheduleBuildSpec>(legacy)
            .expect_err("legacy coupon arrays must fail");
    assert!(error.to_string().contains("unknown field"));
}

#[test]
fn legacy_fixed_rate_program_is_rejected() {
    let legacy = canonical_build_spec(
        vec![json!({
            "kind": "fixed_rate_program",
            "steps": [{"from_date": "2026-01-01", "rate": "0.04"}],
            "schedule": canonical_schedule_params(),
            "default_split": "cash"
        })],
        Vec::new(),
    );

    let error =
        serde_json::from_value::<finstack_quant_cashflows::CashflowScheduleBuildSpec>(legacy)
            .expect_err("legacy fixed-rate programs must fail");
    assert!(error.to_string().contains("unknown variant"));
}

#[test]
fn canonical_coupon_and_payment_programs_build_nontrivial_schedule() {
    let spec = json!({
        "notional": {
            "opening_date": "2024-01-01",
            "initial": {"amount": "1000000", "currency": "USD"},
            "amort": "none"
        },
        "principal_exchange": "initial_and_final",
        "issue_date": "2024-01-01",
        "maturity": "2026-01-01",
        "coupon_program": [{
            "kind": "step_up",
            "spec": {
                "coupon_type": "cash",
                "initial_rate": "0.06",
                "step_schedule": [["2025-01-01", "0.07"]],
                "schedule": {
                  "frequency": {"count": 12, "unit": "months"},
                  "day_count": "30_360",
                  "business_day_convention": "following",
                  "calendar_id": "weekends_only",
                  "stub": "none",
                  "grid": "natural",
                  "adjust_accrual_dates": false
                }
            }
        }],
        "payment_program": [{
            "kind": "program",
            "steps": [
                {"until": "2025-01-01", "split": "pik"},
                {"until": "2026-01-01", "split": "cash"}
            ]
        }]
    });

    let build_spec: finstack_quant_cashflows::CashflowScheduleBuildSpec =
        serde_json::from_value(spec).expect("spec deserializes");
    let schedule = build_spec
        .build(None, None)
        .expect("canonical programs build");
    assert!(
        schedule
            .get_flows()
            .iter()
            .any(|flow| flow.get_kind() == finstack_quant_core::cashflow::CFKind::Pik)
    );
}

#[test]
fn every_canonical_coupon_and_payment_variant_round_trips() {
    let fixed = canonical_fixed_coupon("0.04");
    let floating = canonical_floating_coupon("150");
    let coupon_variants = vec![
        json!({"kind": "fixed", "spec": fixed}),
        json!({"kind": "floating", "spec": floating}),
        json!({
            "kind": "step_up",
            "spec": {
                "coupon_type": "cash",
                "initial_rate": "0.04",
                "step_schedule": [["2026-01-01", "0.05"]],
                "schedule": {
                  "frequency": {"count": 3, "unit": "months"},
                  "day_count": "act_360",
                  "business_day_convention": "following",
                  "calendar_id": "weekends_only",
                  "stub": "none",
                  "grid": "natural",
                  "payment_lag_days": 0,
                  "adjust_accrual_dates": false
                }
            }
        }),
        json!({
            "kind": "fixed_window",
            "start": "2025-01-01",
            "end": "2026-01-01",
            "spec": canonical_fixed_coupon("0.04")
        }),
        json!({
            "kind": "floating_window",
            "start": "2026-01-01",
            "end": "2027-01-01",
            "spec": canonical_floating_coupon("150")
        }),
        json!({
            "kind": "fixed_to_float",
            "switch": "2026-01-01",
            "fixed": canonical_fixed_coupon("0.04"),
            "floating": canonical_floating_coupon("150"),
        }),
        json!({
            "kind": "floating_margin_program",
            "steps": [{"from_date": "2026-01-01", "spread_bp": "175"}],
            "base": canonical_floating_coupon("150")
        }),
    ];

    for value in coupon_variants {
        let kind = value["kind"].as_str().expect("variant kind").to_string();
        let parsed: finstack_quant_cashflows::CouponLegSpec =
            serde_json::from_value(value).unwrap_or_else(|err| panic!("parse {kind}: {err}"));
        let canonical =
            serde_json::to_value(&parsed).unwrap_or_else(|err| panic!("serialize {kind}: {err}"));
        assert_eq!(canonical["kind"], kind);
        assert!(canonical.get("fixed_coupons").is_none());
        assert!(canonical.get("floating_coupons").is_none());
        serde_json::from_value::<finstack_quant_cashflows::CouponLegSpec>(canonical)
            .unwrap_or_else(|err| panic!("round-trip {kind}: {err}"));
    }

    for value in [
        json!({
            "kind": "window",
            "start": "2025-01-01",
            "end": "2026-01-01",
            "split": "pik"
        }),
        json!({
            "kind": "program",
            "steps": [
                {"until": "2026-01-01", "split": "pik"},
                {"until": "2027-01-01", "split": "cash"}
            ]
        }),
    ] {
        let kind = value["kind"].as_str().expect("variant kind").to_string();
        let parsed: finstack_quant_cashflows::PaymentProgramSpec =
            serde_json::from_value(value).unwrap_or_else(|err| panic!("parse {kind}: {err}"));
        let canonical =
            serde_json::to_value(&parsed).unwrap_or_else(|err| panic!("serialize {kind}: {err}"));
        assert_eq!(canonical["kind"], kind);
        serde_json::from_value::<finstack_quant_cashflows::PaymentProgramSpec>(canonical)
            .unwrap_or_else(|err| panic!("round-trip {kind}: {err}"));
    }
}

#[test]
fn every_canonical_coupon_variant_dispatches_to_the_builder() {
    let programs = vec![
        (
            "fixed",
            vec![json!({"kind": "fixed", "spec": canonical_fixed_coupon("0.04")})],
        ),
        (
            "floating",
            vec![json!({
                "kind": "floating",
                "spec": canonical_floating_coupon("150")
            })],
        ),
        (
            "step_up",
            vec![json!({
                "kind": "step_up",
                "spec": {
                    "coupon_type": "cash",
                    "initial_rate": "0.04",
                    "step_schedule": [["2026-01-01", "0.05"]],
                    "schedule": {
                      "frequency": {"count": 3, "unit": "months"},
                      "day_count": "act_360",
                      "business_day_convention": "following",
                      "calendar_id": "weekends_only",
                      "stub": "none",
                      "grid": "natural",
                      "adjust_accrual_dates": false
                    }
                }
            })],
        ),
        (
            "explicit_windows",
            vec![
                json!({
                    "kind": "fixed_window",
                    "start": "2025-01-01",
                    "end": "2026-01-01",
                    "spec": canonical_fixed_coupon("0.04")
                }),
                json!({
                    "kind": "floating_window",
                    "start": "2026-01-01",
                    "end": "2027-01-01",
                    "spec": canonical_floating_coupon("150")
                }),
            ],
        ),
        (
            "fixed_to_float",
            vec![json!({
                "kind": "fixed_to_float",
                "switch": "2026-01-01",
                "fixed": canonical_fixed_coupon("0.04"),
                "floating": canonical_floating_coupon("150"),
            })],
        ),
        (
            "floating_margin_program",
            vec![json!({
                "kind": "floating_margin_program",
                "steps": [{"from_date": "2026-01-01", "spread_bp": "175"}],
                "base": canonical_floating_coupon("150")
            })],
        ),
    ];

    let projection = finstack_quant_core::market_data::term_structures::ForwardCurve::flat(
        "TEST-INDEX",
        time::macros::date!(2025 - 01 - 01),
        0.03,
        DayCount::Act360,
    )
    .unwrap();
    let market = finstack_quant_core::market_data::context::MarketContext::new()
        .insert(projection)
        .unwrap();
    for (name, coupon_program) in programs {
        let spec = canonical_build_spec(coupon_program, Vec::new());
        let build_spec: finstack_quant_cashflows::CashflowScheduleBuildSpec =
            serde_json::from_value(spec).unwrap_or_else(|err| panic!("parse spec {name}: {err}"));
        let schedule = build_spec
            .build(Some(&market), Some(time::macros::date!(2025 - 01 - 01)))
            .unwrap_or_else(|err| panic!("build {name}: {err}"));
        assert!(schedule.get_flows().len() > 2, "{name} emitted no coupons");
    }
}

#[test]
fn canonical_payment_window_dispatches_and_overlap_errors() {
    let fixed = vec![json!({
        "kind": "fixed",
        "spec": canonical_fixed_coupon("0.04")
    })];
    let valid = canonical_build_spec(
        fixed.clone(),
        vec![json!({
            "kind": "window",
            "start": "2025-01-01",
            "end": "2026-01-01",
            "split": "pik"
        })],
    );
    let valid_spec: finstack_quant_cashflows::CashflowScheduleBuildSpec =
        serde_json::from_value(valid).expect("valid spec");
    let schedule = valid_spec.build(None, None).expect("payment window builds");
    assert!(
        serde_json::to_string(&schedule)
            .expect("serialize")
            .contains("\"kind\":\"pik\"")
    );

    let overlapping = canonical_build_spec(
        fixed,
        vec![
            json!({
                "kind": "window",
                "start": "2025-01-01",
                "end": "2026-06-01",
                "split": "pik"
            }),
            json!({
                "kind": "window",
                "start": "2026-01-01",
                "end": "2027-01-01",
                "split": "cash"
            }),
        ],
    );
    let error =
        serde_json::from_value::<finstack_quant_cashflows::CashflowScheduleBuildSpec>(overlapping)
            .expect_err("overlapping payment windows fail");
    assert!(error.to_string().contains("overlapping payment windows"));
}

#[test]
// schema-rejection-test: floating_margin_program steps[].rate (now spread_bp)
fn floating_margin_program_step_rejects_retired_rate_key() {
    let err = serde_json::from_value::<finstack_quant_cashflows::CouponLegSpec>(json!({
        "kind": "floating_margin_program",
        "steps": [{"from_date": "2026-01-01", "rate": "175"}],
        "base": canonical_floating_coupon("150")
    }))
    .expect_err("retired steps[].rate key must be rejected");
    assert!(err.to_string().contains("unknown field `rate`"), "{err}");
}

#[test]
// schema-rejection-test: CashflowScheduleBuildSpec `issue` (now issue_date)
fn schedule_build_spec_rejects_retired_issue_key() {
    let mut spec = fixed_schedule_build_spec();
    let obj = spec.as_object_mut().expect("object");
    let issue_date = obj.remove("issue_date").expect("issue_date");
    obj.insert("issue".to_string(), issue_date);
    let err = serde_json::from_value::<finstack_quant_cashflows::CashflowScheduleBuildSpec>(spec)
        .expect_err("retired issue key must be rejected");
    assert!(err.to_string().contains("unknown field `issue`"), "{err}");
}

#[test]
// schema-rejection-test: CashFlowMeta `maturity_date` (now maturity)
fn cashflow_meta_rejects_retired_maturity_date_key() {
    let err = serde_json::from_value::<finstack_quant_cashflows::builder::CashFlowMeta>(json!({
        "representation": "contractual",
        "calendar_ids": [],
        "maturity_date": "2030-01-15"
    }))
    .expect_err("retired maturity_date key must be rejected");
    assert!(err.to_string().contains("maturity_date"), "{err}");
    let meta = serde_json::from_value::<finstack_quant_cashflows::builder::CashFlowMeta>(json!({
        "representation": "contractual",
        "calendar_ids": [],
        "maturity": "2030-01-15"
    }))
    .expect("canonical maturity key");
    assert!(meta.maturity.is_some());
}

#[test]
fn build_spec_requires_explicit_choices_and_canonical_dates() {
    use finstack_quant_cashflows::{CashflowScheduleBuildSpec, MarginStepSpec, PaymentStepSpec};
    let schema = schemars::schema_for!(CashflowScheduleBuildSpec);
    let schema = schema.as_value();
    assert_eq!(schema["title"], "CashflowScheduleBuildSpec");
    assert_eq!(schema["type"], "object");
    assert_eq!(schema["additionalProperties"], false);
    assert!(
        schema["required"]
            .as_array()
            .expect("required fields")
            .iter()
            .any(|field| field == "principal_exchange")
    );
    let published = finstack_quant_cashflows::schema::ARTIFACTS
        .iter()
        .find(|artifact| artifact.type_name() == "CashflowScheduleBuildSpec")
        .expect("registered build specification")
        .generate()
        .expect("schema and examples validate");
    assert_eq!(published["required"], schema["required"]);
    assert_eq!(published["additionalProperties"], false);
    let mut missing_exchange = fixed_schedule_build_spec();
    missing_exchange
        .as_object_mut()
        .unwrap()
        .remove("principal_exchange");
    let error = serde_json::from_value::<CashflowScheduleBuildSpec>(missing_exchange).unwrap_err();
    assert!(error.to_string().contains("principal_exchange"));
    let mut missing_split = fixed_schedule_build_spec();
    missing_split["coupon_program"][0]["spec"]
        .as_object_mut()
        .unwrap()
        .remove("coupon_type");
    let error = serde_json::from_value::<CashflowScheduleBuildSpec>(missing_split).unwrap_err();
    assert!(error.to_string().contains("coupon_type"));
    let mut noncanonical = fixed_schedule_build_spec();
    noncanonical["issue_date"] = json!([2024, 244]);
    assert!(serde_json::from_value::<CashflowScheduleBuildSpec>(noncanonical).is_err());
    assert!(
        serde_json::from_value::<PaymentStepSpec>(json!({"date": "2025-01-01", "split": "pik"}))
            .is_err()
    );
    assert!(
        serde_json::from_value::<MarginStepSpec>(json!({"date": "2025-01-01", "spread_bp": "135"}))
            .is_err()
    );

    let admitted: CashflowScheduleBuildSpec =
        serde_json::from_value(fixed_schedule_build_spec()).unwrap();
    let mut edited = admitted.get_input().clone();
    edited.maturity = edited.issue_date;
    assert!(CashflowScheduleBuildSpec::new(edited).is_err());
    serde_json::to_string(&admitted).expect("admitted schedule remains publishable");
    admitted
        .build(None, None)
        .expect("original program remains valid");
}
