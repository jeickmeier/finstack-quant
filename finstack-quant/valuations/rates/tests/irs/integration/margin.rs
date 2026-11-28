//! IRS margin integration tests
//!
//! Tests for margin-related functionality on interest rate swaps including:
//! - OtcMarginSpec integration
//! - DV01-based SIMM calculations
//! - CSA bilateral vs cleared margin requirements

use finstack_quant_core::{currency::Currency, dates::Date, money::Money, types::InstrumentId};
use finstack_quant_margin::calculators::VmCalculator;
use finstack_quant_margin::calculators::im::SimmCalculator;
use finstack_quant_margin::calculators::im::schedule::ScheduleImCalculator;
use finstack_quant_margin::types::{
    ClearingStatus, CsaSpec, ImMethodology, ImParameters, MarginCallTiming, MarginTenor,
    OtcMarginSpec, VmParameters,
};
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_rates::irs::InterestRateSwap;
use time::Month;

fn test_date() -> Date {
    Date::from_calendar_date(2024, Month::June, 15).expect("valid date")
}

fn create_test_swap() -> InterestRateSwap {
    let start = Date::from_calendar_date(2024, Month::June, 15).expect("valid date");
    let end = Date::from_calendar_date(2029, Month::June, 15).expect("valid date");

    crate::support::rates::usd_irs_swap(
        InstrumentId::new("TEST_IRS"),
        Money::new(100_000_000.0, Currency::USD).expect("valid money fixture"), // 100MM notional
        0.035,                                                                  // 3.5% fixed rate
        start,
        end,
        PayReceive::Pay,
    )
    .expect("swap creation succeeds")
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
        call_timing: MarginCallTiming::regulatory_standard().expect("registry should load"),
        collateral_curve_id: "USD-OIS".into(),
    };

    OtcMarginSpec {
        csa,
        clearing_status: ClearingStatus::Bilateral,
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
        call_timing: MarginCallTiming::regulatory_standard().expect("registry should load"),
        collateral_curve_id: "USD-OIS".into(),
    };

    OtcMarginSpec {
        csa,
        clearing_status: ClearingStatus::Cleared {
            ccp: "LCH".to_string(),
        },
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
    if let ClearingStatus::Cleared { ccp } = &spec.clearing_status {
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
