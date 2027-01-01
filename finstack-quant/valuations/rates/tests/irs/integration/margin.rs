//! IRS margin integration tests
//!
//! Tests for margin-related functionality on interest rate swaps including:
//! - OtcMarginSpec integration
//! - DV01-based SIMM calculations
//! - CSA bilateral vs cleared margin requirements

use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::{currency::Currency, dates::Date, money::Money};
use finstack_quant_margin::Marginable;
use finstack_quant_margin::calculators::VmCalculator;
use finstack_quant_margin::calculators::im::{ScheduleImCalculator, SimmCalculator};
use finstack_quant_margin::types::{
    ClearingStatus, CsaSpec, ImMethodology, ImParameters, MarginTenor, OtcMarginSpec, VmParameters,
};
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_rates::irs::InterestRateSwap;
use finstack_quant_valuations_test_support::discount_forward_curves as discount_forward_curve_support;
use time::Month;

fn test_date() -> Date {
    Date::from_calendar_date(2024, Month::June, 15).expect("valid date")
}

/// USD-OIS discount and USD-SOFR-3M forward curves, both flat at 3%.
fn flat_usd_market(start: Date) -> MarketContext {
    MarketContext::new()
        .insert(discount_forward_curve_support::flat_discount_with_tenor(
            "USD-OIS", start, 0.03, 30.0,
        ))
        .expect("insert market curve")
        .insert(discount_forward_curve_support::flat_forward_with_tenor(
            "USD-SOFR-3M",
            start,
            0.03,
            30.0,
        ))
        .expect("insert market curve")
}

fn usd_swap(id: &str, end: Date) -> InterestRateSwap {
    crate::support::rates::usd_irs_swap(
        id,
        Money::from((100_000_000_i64, Currency::USD)),
        0.035,
        test_date(),
        end,
        PayReceive::Pay,
    )
    .expect("swap creation")
}

fn create_test_swap() -> InterestRateSwap {
    usd_swap(
        "TEST_IRS",
        Date::from_calendar_date(2029, Month::June, 15).expect("valid date"),
    )
}

fn create_bilateral_margin_spec() -> OtcMarginSpec {
    let vm_params = VmParameters {
        threshold: Money::new(500_000.0, Currency::USD).expect("valid money fixture"),
        mta: Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
        rounding: Money::new(10_000.0, Currency::USD).expect("valid money fixture"),
        independent_amount: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        frequency: MarginTenor::Daily,
        settlement_lag: 1,
    };

    let im_params = ImParameters {
        methodology: ImMethodology::Simm,
        mpor_days: 10, // Standard bilateral MPOR
        threshold: Money::new(50_000_000.0, Currency::USD).expect("valid money fixture"),
        mta: Money::new(500_000.0, Currency::USD).expect("valid money fixture"),
        segregated: true,
    };

    let csa = CsaSpec {
        id: "TEST_CSA".to_string(),
        base_currency: Currency::USD,
        calendar_id: "usny".to_string(),
        vm_params,
        im_params: Some(im_params),
        eligible_collateral: Default::default(),
        collateral_curve_id: "USD-OIS".into(),
    };

    OtcMarginSpec {
        csa,
        clearing_status: ClearingStatus::Bilateral,
        counterparty_id: Some("TEST_COUNTERPARTY".to_string()),
        simm_credit_classification: None,
    }
}

fn create_cleared_margin_spec() -> OtcMarginSpec {
    let vm_params = VmParameters {
        threshold: Money::new(0.0, Currency::USD).expect("valid money fixture"), // CCPs have zero threshold
        mta: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        rounding: Money::new(1.0, Currency::USD).expect("valid money fixture"),
        independent_amount: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        frequency: MarginTenor::Daily,
        settlement_lag: 0, // Same-day settlement at CCPs
    };

    let im_params = ImParameters {
        methodology: ImMethodology::ClearingHouse,
        mpor_days: 5, // Typically shorter for cleared
        threshold: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        mta: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        segregated: true,
    };

    let csa = CsaSpec {
        id: "LCH_CSA".to_string(),
        base_currency: Currency::USD,
        calendar_id: "usny".to_string(),
        vm_params,
        im_params: Some(im_params),
        eligible_collateral: Default::default(),
        collateral_curve_id: "USD-OIS".into(),
    };

    OtcMarginSpec {
        csa,
        clearing_status: ClearingStatus::cleared("LCH"),
        counterparty_id: None,
        simm_credit_classification: None,
    }
}

#[test]
fn test_irs_with_bilateral_margin() {
    let mut swap = create_test_swap();
    swap.margin_spec = Some(create_bilateral_margin_spec());

    assert!(swap.margin_spec.is_some());
    let spec = swap.margin_spec.as_ref().expect("margin spec exists");

    assert!(matches!(spec.clearing_status, ClearingStatus::Bilateral));
    assert!(matches!(
        spec.get_im_methodology(),
        Some(ImMethodology::Simm)
    ));
    assert_eq!(spec.csa.vm_params.threshold.amount(), 500_000.0);
}

#[test]
fn test_irs_with_cleared_margin() {
    let mut swap = create_test_swap();
    swap.margin_spec = Some(create_cleared_margin_spec());

    let spec = swap.margin_spec.as_ref().expect("margin spec exists");

    assert!(matches!(
        spec.clearing_status,
        ClearingStatus::Cleared { .. }
    ));
    if let ClearingStatus::Cleared { ccp, .. } = &spec.clearing_status {
        assert_eq!(ccp, "LCH");
    }
    // CCPs have zero threshold
    assert_eq!(spec.csa.vm_params.threshold.amount(), 0.0);
}

#[test]
fn test_vm_calculation_for_irs() {
    let _swap = create_test_swap();
    let margin_spec = create_bilateral_margin_spec();

    let vm_calc = VmCalculator::new(margin_spec.csa);

    // Simulate MTM exposure
    let exposure = Money::new(2_000_000.0, Currency::USD).expect("valid money fixture");
    let posted = Money::new(1_500_000.0, Currency::USD).expect("valid money fixture");
    let as_of = test_date();

    let result = vm_calc
        .calculate(exposure, posted, as_of)
        .expect("VM calculation succeeds");

    // Should require additional margin (exposure > posted + threshold)
    // Net exposure should reflect the difference
    assert!(
        result.net_exposure.amount().abs() > 0.0,
        "Should have non-zero net exposure"
    );
}

#[test]
fn test_simm_calculator_exists() {
    // Verify SIMM calculator can be created
    let simm = SimmCalculator::new(finstack_quant_margin::SimmVersion::default())
        .expect("embedded registry");

    // Test IR delta calculation with empty sensitivities (edge case)
    let empty = finstack_quant_margin::types::SimmSensitivities::new(Currency::USD);
    let as_of = Date::from_calendar_date(2025, time::Month::January, 15).expect("valid date");
    let ir_margin = simm
        .calculate_from_sensitivities(&empty, Currency::USD, as_of)
        .expect("empty sensitivities")
        .amount
        .amount();

    // Empty sensitivities should produce zero margin
    assert_eq!(
        ir_margin, 0.0,
        "Empty sensitivities should produce zero margin"
    );
}

#[test]
fn test_schedule_calculator_exists() {
    // Verify schedule IM calculator can be created
    let schedule_calc = ScheduleImCalculator::from_registry_id("bcbs_iosco")
        .expect("bcbs_standard should load from embedded registry");

    // Just verify it was created successfully
    // Full integration test would require setting up market context
    assert!(schedule_calc.default_maturity_years > 0.0);
}

#[test]
fn test_vm_threshold_behavior() {
    let margin_spec = create_bilateral_margin_spec();
    let vm_calc = VmCalculator::new(margin_spec.csa);
    let as_of = test_date();

    // Exposure below threshold (500k)
    let small_exposure = Money::new(200_000.0, Currency::USD).expect("valid money fixture");
    let no_posted = Money::new(0.0, Currency::USD).expect("valid money fixture");

    let result = vm_calc
        .calculate(small_exposure, no_posted, as_of)
        .expect("VM calculation succeeds");

    // Net exposure within threshold means post_amount should be zero
    assert_eq!(
        result.post_amount.amount(),
        0.0,
        "Small exposure within threshold should not require delivery"
    );

    // Exposure above threshold
    let large_exposure = Money::new(1_000_000.0, Currency::USD).expect("valid money fixture");

    let result = vm_calc
        .calculate(large_exposure, no_posted, as_of)
        .expect("VM calculation succeeds");

    // Should have delivery amount
    assert!(
        result.collect_amount.amount() > 0.0,
        "Large exposure should require delivery"
    );
}

#[test]
fn test_margin_call_series_generation() {
    let margin_spec = create_bilateral_margin_spec();
    let vm_calc = VmCalculator::new(margin_spec.csa);

    // Simulate daily MTM exposures over a week
    let exposures: Vec<(Date, Money)> = vec![
        (
            Date::from_calendar_date(2024, Month::June, 10).expect("valid"),
            Money::new(100_000.0, Currency::USD).expect("valid money fixture"),
        ),
        (
            Date::from_calendar_date(2024, Month::June, 11).expect("valid"),
            Money::new(300_000.0, Currency::USD).expect("valid money fixture"),
        ),
        (
            Date::from_calendar_date(2024, Month::June, 12).expect("valid"),
            Money::new(800_000.0, Currency::USD).expect("valid money fixture"),
        ),
        (
            Date::from_calendar_date(2024, Month::June, 13).expect("valid"),
            Money::new(1_200_000.0, Currency::USD).expect("valid money fixture"),
        ),
        (
            Date::from_calendar_date(2024, Month::June, 14).expect("valid"),
            Money::new(600_000.0, Currency::USD).expect("valid money fixture"),
        ),
    ];

    let initial_collateral = Money::new(0.0, Currency::USD).expect("valid money fixture");

    let margin_calls = vm_calc
        .generate_margin_calls(&exposures, initial_collateral)
        .expect("margin call generation succeeds");

    // Should generate calls when exposure exceeds threshold
    // With threshold of 500k, we should see calls on days 3-5
    assert!(!margin_calls.is_empty(), "Should generate margin calls");
}

#[test]
fn test_irs_marginable() {
    let start = test_date();
    let swap = create_test_swap();
    assert!(swap.margin_spec().is_none());

    let sens = swap
        .simm_sensitivities(&flat_usd_market(start), start)
        .expect("sensitivities");
    assert!(!sens.ir_subcurve_delta.is_empty());
    assert!(sens.total_ir_delta().abs() > 0.0);
}

/// S7 (audit F3-4): without its curves a swap has no SIMM IR delta. It
/// used to return a `duration ≈ maturity` proxy behind a log warning, so
/// portfolio margin reported an estimate as SIMM; it must fail so the
/// position is degraded instead.
#[test]
fn missing_curves_are_an_error_not_a_proxy() {
    let start = test_date();
    let swap = usd_swap(
        "TEST_IRS_NO_CURVES",
        Date::from_calendar_date(2034, Month::June, 15).expect("valid date"),
    );
    let error = swap
        .simm_sensitivities(&MarketContext::new(), start)
        .expect_err("no curves, no SIMM delta");
    assert!(error.to_string().contains("USD-OIS"), "{error}");
}

#[test]
fn test_irs_multi_tenor_decomposition() {
    let start = test_date();
    let swap = usd_swap(
        "TEST_IRS_10Y",
        Date::from_calendar_date(2034, Month::June, 15).expect("valid date"),
    );
    let sens = swap
        .simm_sensitivities(&flat_usd_market(start), start)
        .expect("sensitivities");
    assert!(
        sens.ir_subcurve_delta.len() > 1,
        "Expected multi-tenor decomposition"
    );
    assert!(
        sens.total_ir_delta() > 0.0,
        "Pay fixed gains when floating rates rise"
    );
}

#[test]
fn test_netting_set_from_cleared_spec() {
    let mut swap = create_test_swap();

    // Add cleared margin spec
    swap.margin_spec = Some(OtcMarginSpec {
        csa: CsaSpec::usd_regulatory("USD-OIS").expect("registry should load"),
        clearing_status: ClearingStatus::cleared("LCH"),
        counterparty_id: None,
        simm_credit_classification: None,
    });

    let netting_set = swap.netting_set_id().expect("netting set");
    assert!(netting_set.is_cleared());
    assert_eq!(netting_set.ccp_id(), Some("LCH"));
}

#[test]
fn same_curve_simm_matches_one_bucketed_risk_result() {
    let start = test_date();
    let end = Date::from_calendar_date(2034, Month::June, 15).expect("end");
    let mut swap = usd_swap("SHARED", end);
    swap.float_leg.forward_curve_id = swap.fixed_leg.discount_curve_id.clone();
    swap.float_leg.compounding =
        finstack_quant_cashflows::builder::FloatingLegCompounding::CompoundedInArrears {
            lookback_days: 0,
        };
    let market = MarketContext::new()
        .insert(discount_forward_curve_support::flat_discount_with_tenor(
            "USD-OIS", start, 0.03, 30.0,
        ))
        .expect("insert market curve");
    // Record 18 §3-4 / Decision #5 Option A: SIMM uses upward +1 bp shocks on
    // the exact 12 ISDA SIMM vertices (2W..30Y), preserving one subcurve entry
    // for a single-curve OIS swap.
    let sens = swap.simm_sensitivities(&market, start).expect("SIMM");
    let subcurves: std::collections::BTreeSet<&str> = sens
        .ir_subcurve_delta
        .keys()
        .map(|(_, sc, _)| sc.as_str())
        .collect();
    assert_eq!(subcurves, std::collections::BTreeSet::from(["USD-OIS"]));
    assert!(sens.ir_delta.is_empty());
    // Independent offline Python 12-vertex upward +1 bp triangular key-rate
    // sensitivity vector for 10Y USD 100M pay-fixed 3.5% SA 30/360 (unadjusted
    // accrual boundaries, ModFol USNY payment dates) vs compounded SOFR Q ACT/360
    // ModFol USNY (start 2024-06-15 -> 2024-06-17, end 2034-06-15) on flat 3%
    // continuous ACT/365F USD-OIS.
    let expected_vertices: [(&str, f64); 12] = [
        ("2W", -54.785_499),
        ("1M", 0.0),
        ("3M", 0.0),
        ("6M", 86.178_692),
        ("1Y", 295.753_795),
        ("2Y", 658.452_395),
        ("3Y", 1_577.083_146),
        ("5Y", 6_073.946_600),
        ("10Y", 80_314.531_064),
        ("15Y", 82.637_939),
        ("20Y", 0.0),
        ("30Y", 0.0),
    ];
    let mut expected_total = 0.0;
    for (tenor, expected) in expected_vertices {
        expected_total += expected;
        let key = (Currency::USD, "USD-OIS".to_string(), tenor.to_string());
        let actual = sens.ir_subcurve_delta.get(&key).copied().unwrap_or(0.0);
        // Absolute tolerance of 1e-4 USD per vertex (~1e-9 relative on 10Y).
        assert!(
            (actual - expected).abs() < 1e-4,
            "vertex {tenor}: actual={actual}, expected={expected}"
        );
    }
    let actual_total = sens.total_ir_delta();
    assert!(
        (actual_total - expected_total).abs() < 1e-3,
        "total: actual={actual_total}, expected={expected_total}"
    );
}
