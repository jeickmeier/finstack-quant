//! Repo variation-margin integration tests: VM calculations on repo-sized
//! exposures under a CSA.

use finstack_quant_core::{currency::Currency, dates::Date, money::Money, types::CurveId};
use finstack_quant_margin::calculators::VmCalculator;
use finstack_quant_margin::types::{CsaSpec, MarginTenor, VmParameters};
use time::Month;

fn test_date() -> Date {
    Date::from_calendar_date(2024, Month::January, 15).expect("valid date")
}

#[test]
fn test_vm_calculator_with_repo_exposure() {
    // Create a CSA spec for testing VM calculations
    let csa = CsaSpec::usd_regulatory("USD-OIS").expect("registry should load");
    let vm_calc = VmCalculator::new(csa);

    // Simulate repo exposure (positive = we are owed money)
    let exposure = Money::new(500_000.0, Currency::USD).expect("valid money fixture");
    let posted = Money::new(480_000.0, Currency::USD).expect("valid money fixture");
    let as_of = test_date();

    let result = vm_calc
        .calculate(exposure, posted, as_of)
        .expect("VM calculation succeeds");

    // Should have net exposure
    assert!(
        result.net_exposure.amount().abs() > 0.0,
        "Should have non-zero net exposure"
    );
}

#[test]
fn test_margin_call_with_threshold() {
    // Create VM params with meaningful threshold
    let vm_params = VmParameters {
        threshold: Money::new(50_000.0, Currency::USD).expect("valid money fixture"),
        mta: Money::new(10_000.0, Currency::USD).expect("valid money fixture"),
        rounding: Money::new(1_000.0, Currency::USD).expect("valid money fixture"),
        independent_amount: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        frequency: MarginTenor::Daily,
        settlement_lag: 1,
    };

    let csa = CsaSpec {
        id: "TEST_CSA".to_string(),
        base_currency: Currency::USD,
        calendar_id: "usny".to_string(),
        vm_params,
        im_params: None,
        eligible_collateral: Default::default(),
        collateral_curve_id: CurveId::new("USD-OIS"),
    };

    let vm_calc = VmCalculator::new(csa);

    // Small exposure change within threshold
    let exposure = Money::new(30_000.0, Currency::USD).expect("valid money fixture");
    let posted = Money::new(0.0, Currency::USD).expect("valid money fixture");
    let as_of = test_date();

    let result = vm_calc
        .calculate(exposure, posted, as_of)
        .expect("VM calculation succeeds");

    // Should be within threshold so no delivery amount
    assert_eq!(
        result.post_amount.amount(),
        0.0,
        "Exposure within threshold should not trigger delivery"
    );
}

#[test]
fn test_margin_call_exceeds_threshold() {
    // Create VM params with meaningful threshold
    let vm_params = VmParameters {
        threshold: Money::new(50_000.0, Currency::USD).expect("valid money fixture"),
        mta: Money::new(10_000.0, Currency::USD).expect("valid money fixture"),
        rounding: Money::new(1_000.0, Currency::USD).expect("valid money fixture"),
        independent_amount: Money::new(0.0, Currency::USD).expect("valid money fixture"),
        frequency: MarginTenor::Daily,
        settlement_lag: 1,
    };

    let csa = CsaSpec {
        id: "TEST_CSA".to_string(),
        base_currency: Currency::USD,
        calendar_id: "usny".to_string(),
        vm_params,
        im_params: None,
        eligible_collateral: Default::default(),
        collateral_curve_id: CurveId::new("USD-OIS"),
    };

    let vm_calc = VmCalculator::new(csa);

    // Large exposure that exceeds threshold
    let exposure = Money::new(100_000.0, Currency::USD).expect("valid money fixture");
    let posted = Money::new(0.0, Currency::USD).expect("valid money fixture");
    let as_of = test_date();

    let result = vm_calc
        .calculate(exposure, posted, as_of)
        .expect("VM calculation succeeds");

    // Should have delivery amount when above threshold
    assert!(
        result.collect_amount.amount() > 0.0,
        "Should generate positive delivery amount"
    );
}
