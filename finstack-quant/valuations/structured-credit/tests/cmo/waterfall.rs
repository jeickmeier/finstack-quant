//! Sequential CMO principal allocation and interest shortfalls.
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_structured_credit::cmo::waterfall::execute_waterfall_with_principal_breakdown;
use finstack_quant_valuations_structured_credit::cmo::{CmoTranche, CmoWaterfall};

const MONTH: f64 = 0.083_333_333_333_333_33;
const PAYMENT: Date = time::macros::date!(2024 - 02 - 25);

fn create_test_waterfall() -> CmoWaterfall {
    let tranches = vec![
        CmoTranche::sequential("A", Money::from((40_000_i64, Currency::USD)), 0.04, 1),
        CmoTranche::sequential("B", Money::from((30_000_i64, Currency::USD)), 0.05, 2),
        CmoTranche::sequential("C", Money::from((30_000_i64, Currency::USD)), 0.06, 3),
    ];

    CmoWaterfall::new(tranches)
}

#[test]
fn test_sequential_waterfall() {
    let mut waterfall = create_test_waterfall();

    // Distribute 10,000 principal, enough interest
    let result = execute_waterfall_with_principal_breakdown(
        &mut waterfall,
        10_000.0,
        0.0,
        500.0,
        1.0,
        MONTH,
        PAYMENT,
    )
    .expect("valid waterfall fixture");

    // A should get all principal (it's first priority)
    let a_alloc = result
        .allocations
        .iter()
        .find(|a| a.tranche_id == "A")
        .expect("A tranche allocation not found");
    assert!((a_alloc.principal - 10_000.0).abs() < 1.0);

    // B and C should get nothing yet
    let b_alloc = result
        .allocations
        .iter()
        .find(|a| a.tranche_id == "B")
        .expect("B tranche allocation not found");
    assert!(b_alloc.principal < 1.0);
}

#[test]
fn test_waterfall_payoff_a() {
    let mut waterfall = create_test_waterfall();

    // Distribute enough to pay off A completely plus some to B
    let result = execute_waterfall_with_principal_breakdown(
        &mut waterfall,
        50_000.0,
        0.0,
        500.0,
        1.0,
        MONTH,
        PAYMENT,
    )
    .expect("valid waterfall fixture");

    // A should be paid off
    let a_alloc = result
        .allocations
        .iter()
        .find(|a| a.tranche_id == "A")
        .expect("A tranche allocation not found");
    assert!((a_alloc.principal - 40_000.0).abs() < 1.0);
    assert!(a_alloc.ending_balance < 1.0);

    // B should get remaining
    let b_alloc = result
        .allocations
        .iter()
        .find(|a| a.tranche_id == "B")
        .expect("B tranche allocation not found");
    assert!((b_alloc.principal - 10_000.0).abs() < 1.0);
}

#[test]
fn test_interest_allocation() {
    let mut waterfall = create_test_waterfall();

    // Run waterfall with interest
    let result = execute_waterfall_with_principal_breakdown(
        &mut waterfall,
        1_000.0,
        0.0,
        500.0,
        1.0,
        MONTH,
        PAYMENT,
    )
    .expect("valid waterfall fixture");

    // Each tranche should get monthly interest based on balance × coupon / 12
    let a_alloc = result
        .allocations
        .iter()
        .find(|a| a.tranche_id == "A")
        .expect("A tranche allocation not found");

    // A: 40,000 × 0.04 / 12 = 133.33
    assert!((a_alloc.interest - 133.333_333_333_333_34).abs() < 1e-9);
}

/// Finding 17: when collateral interest cannot cover the tranche coupons,
/// the unmet demand is reported per tranche as `interest_shortfall`
/// (juniors short first, matching the priority-ordered interest pass).
#[test]
fn interest_shortfall_reported_per_tranche() {
    let mut waterfall = create_test_waterfall();

    // Coupon demand: A 40,000×4% + B 30,000×5% + C 30,000×6% = 4,900/yr
    // ≈ 408.33/mo. Deliver only 200 of interest.
    let result = execute_waterfall_with_principal_breakdown(
        &mut waterfall,
        0.0,
        0.0,
        200.0,
        1.0,
        MONTH,
        PAYMENT,
    )
    .expect("valid waterfall fixture");

    // The monthly coupon schedule pays A in full, then B before C.
    assert_eq!(result.allocations.len(), 3);
    for (id, paid, shortfall) in [
        ("A", 133.333_333_333_333_34, 0.0),
        ("B", 66.666_666_666_666_67, 58.333_333_333_333_33),
        ("C", 0.0, 150.0),
    ] {
        let allocation = result
            .allocations
            .iter()
            .find(|a| a.tranche_id == id)
            .expect("allocation");
        assert!((allocation.interest - paid).abs() < 1e-9, "{id}");
        assert!(
            (allocation.interest_shortfall - shortfall).abs() < 1e-9,
            "{id}"
        );
    }
}
