//! Historical-simulation VaR / Expected Shortfall estimator tests.
//!
//! These tests pin historical-simulation VaR to the R type-7 / numpy-default
//! linear-interpolated empirical quantile and Expected Shortfall to the mean
//! of exactly the lowest `p = 1 - alpha` empirical probability mass.
//!
//! Every reference value below is independently computed from fixed rational arithmetic.

use finstack_quant_valuations::metrics::risk::var_calculator::VarResult;

/// A uniform arithmetic progression of `n` losses with step `d` starting at
/// `start`, returned in DESCENDING order so `VarResult::from_distribution`
/// performs a genuine sort.
fn descending_progression(start: f64, step: f64, n: usize) -> Vec<f64> {
    (0..n)
        .rev()
        .map(|i| start + step * i as f64)
        .collect::<Vec<_>>()
}

/// Case 1 - single linear segment for VaR and fractional mass < 1 for ES.
///
/// `n = 90`, `alpha = 0.99` => `p = 0.01`, `m = n * p = 0.9 < 1`.
/// Sorted ascending P&L: `pnl[i] = -1000 + 10 * i`.
/// R-7: `h = 89 * 0.01 = 0.89`, `Q(p) = -1000 + 0.89 * 10 = -991.1`.
/// Empirical ES for `m < 1` is the worst observation `-1000.0`.
#[test]
fn historical_var_single_segment_linear_interpolation() {
    let pnls = descending_progression(-1000.0, 10.0, 90);
    let result = VarResult::from_distribution(pnls, 0.99).expect("finite P&L distribution");

    assert_eq!(result.num_scenarios, 90);
    assert!((result.tail_mass - 0.9).abs() < 1e-12);

    let var = result.var.expect("var present");
    let es = result.expected_shortfall.expect("es present");
    assert!((var - (-991.1)).abs() < 1e-9, "var={var}");
    assert!((es - (-1000.0)).abs() < 1e-12, "es={es}");
    assert!(es <= var);
}

/// Case 2 - fractional empirical ES across two tail points.
///
/// `n = 150`, `alpha = 0.99` => `p = 0.01`, `m = 1.5`.
/// Sorted ascending P&L: `-1000, -990, -980, ...`.
/// R-7: `h = 149 * 0.01 = 1.49`, `Q(p) = -990 + 0.49 * 10 = -985.1`.
/// Empirical ES: `(-1000 + 0.5 * (-990)) / 1.5 = -1495 / 1.5 = -2990 / 3`.
#[test]
fn historical_var_two_segment_interpolation_with_nonextreme_ceil_index() {
    let pnls = descending_progression(-1000.0, 10.0, 150);
    let result = VarResult::from_distribution(pnls, 0.99).expect("finite P&L distribution");

    assert_eq!(result.num_scenarios, 150);
    assert!((result.tail_mass - 1.5).abs() < 1e-12);

    let var = result.var.expect("var present");
    let es = result.expected_shortfall.expect("es present");
    assert!((var - (-985.1)).abs() < 1e-9, "var={var}");
    assert!((es - (-2990.0 / 3.0)).abs() < 1e-9, "es={es}");
    assert!(es <= var);
}

/// Case 3 - accepted independent reference from VALUATIONS-FRAMEWORK-14:
/// 30 scenarios with [-20, -10] and 28 zeros at 95% confidence give
/// R-7 VaR = -5.5 and empirical fractional ES = -50 / 3.
#[test]
fn historical_var_and_es_match_independent_fractional_mass_reference() {
    let mut pnls = vec![0.0; 28];
    pnls.extend([-10.0, -20.0]);
    let result = VarResult::from_distribution(pnls, 0.95).expect("finite distribution");

    let var = result.var.expect("var present");
    let es = result.expected_shortfall.expect("es present");
    assert!((var - (-5.5)).abs() < 1e-12, "var={var}");
    assert!((es - (-50.0 / 3.0)).abs() < 1e-12, "es={es}");
    assert!(es <= var);
}
