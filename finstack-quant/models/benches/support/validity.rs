//! Untimed checks for the selected Monte Carlo benchmark case.

use finstack_quant_core::currency::Currency;
use finstack_quant_models::monte_carlo::results::MoneyEstimate;

pub fn check_estimate(estimate: &MoneyEstimate, estimators: usize, physical: usize) {
    let ci = estimate.ci_95.expect("95% confidence interval");
    let stderr = estimate.stderr.expect("standard error");
    assert_eq!(estimate.num_paths, estimators);
    assert_eq!(estimate.num_simulated_paths, physical);
    assert_eq!(estimate.mean.currency(), Currency::USD);
    assert_eq!(ci.0.currency(), Currency::USD);
    assert_eq!(ci.1.currency(), Currency::USD);
    assert!(estimate.mean.amount().is_finite() && estimate.mean.amount() >= 0.0);
    assert!(stderr.is_finite() && stderr >= 0.0);
    assert!(ci.0.amount().is_finite());
    assert!(ci.1.amount().is_finite());
    assert!(ci.0.amount() <= estimate.mean.amount());
    assert!(estimate.mean.amount() <= ci.1.amount());
    let std_dev = estimate.std_dev.expect("sample standard deviation");
    assert!(std_dev.is_finite() && std_dev >= 0.0);
}

// QuantLib 1.43 Black and analytic Heston calls. The fixed budgets use
// approximately five sampling errors for the specified estimator counts
// (payoff deviations near $14 and $12). Check uncertainty independently.
pub fn check_against_reference(
    estimate: &MoneyEstimate,
    expected: f64,
    tolerance: f64,
    max_se: f64,
) {
    assert!(estimate.stderr.expect("standard error") <= max_se);
    assert!(
        (estimate.mean.amount() - expected).abs() <= tolerance,
        "{} vs {expected}",
        estimate.mean.amount()
    );
}

pub fn check_gbm(estimate: &MoneyEstimate) {
    let (tol, se) = match estimate.num_paths {
        2000 => (1.54, 0.38),
        2500 => (1.38, 0.34),
        10000 => (0.69, 0.17),
        40000 => (0.345, 0.085),
        _ => unreachable!("GBM estimator count"),
    };
    check_against_reference(estimate, 9.227_005_508_154_061, tol, se);
}

pub fn check_heston(estimate: &MoneyEstimate) {
    // Includes five cents for QE time discretization.
    let (tol, se) = match estimate.num_paths {
        1000 => (1.94, 0.50),
        4000 => (0.99, 0.25),
        5000 => (0.89, 0.22),
        8000 => (0.72, 0.18),
        _ => unreachable!("Heston estimator count"),
    };
    check_against_reference(estimate, 9.242_521_073_959_066, tol, se);
}

pub fn check_bermudan(estimate: &MoneyEstimate) {
    // Independent NumPy 1,200-step CRR rollback at twelve exercise
    // dates. Sampling budget for antithetic pairs plus $0.05 policy error.
    let (tol, se) = match estimate.num_paths {
        1000 => (0.55, 0.19),
        2500 => (0.37, 0.12),
        5000 => (0.27, 0.09),
        _ => unreachable!("LSMC estimator count"),
    };
    check_against_reference(estimate, 6.627_056_5, tol, se);
}

pub fn check_repeat(first: &MoneyEstimate, second: &MoneyEstimate) {
    assert_eq!(
        first.mean.amount().to_bits(),
        second.mean.amount().to_bits()
    );
    assert_eq!(
        first.stderr.map(f64::to_bits),
        second.stderr.map(f64::to_bits)
    );
    assert_eq!(
        first
            .ci_95
            .expect("confidence interval")
            .0
            .amount()
            .to_bits(),
        second
            .ci_95
            .expect("confidence interval")
            .0
            .amount()
            .to_bits(),
    );
    assert_eq!(
        first
            .ci_95
            .expect("confidence interval")
            .1
            .amount()
            .to_bits(),
        second
            .ci_95
            .expect("confidence interval")
            .1
            .amount()
            .to_bits(),
    );
    assert_eq!(
        first.std_dev.map(f64::to_bits),
        second.std_dev.map(f64::to_bits)
    );
    assert_eq!(first.num_paths, second.num_paths);
    assert_eq!(first.num_simulated_paths, second.num_simulated_paths);
}

pub fn check_lsq(beta: &[f64], expected: &[f64], design: &[f64], y: &[f64]) {
    assert_eq!(beta.len(), expected.len());
    assert_eq!(design.len(), y.len() * beta.len());
    for (&actual, &target) in beta.iter().zip(expected) {
        assert!(actual.is_finite());
        assert!((actual - target).abs() < 1e-9);
    }
}

// Offline fractional-kernel integrals and Python math.gamma at H=0.1,
// with the fixed [0.5, -0.3, 0.2] shock. Only f64 rounding is allowed.
pub fn check_rough_first_step(actual: &[f64], steps: usize) {
    let (spot, variance) = match steps {
        50 => (101.898_962_491_845_35, 0.008_523_033_156_832_16),
        100 => (101.338_934_082_888_16, 0.008_841_606_921_972_726),
        200 => (100.959_663_083_905_94, 0.009_894_640_603_781_587),
        252 => (100.861_123_520_085_12, 0.010_340_258_675_853_661),
        _ => unreachable!("rough step count"),
    };
    assert_eq!(actual.len(), 2);
    assert!((actual[0] - spot).abs() < 1e-12 * spot);
    assert!((actual[1] - variance).abs() < 1e-12);
}
