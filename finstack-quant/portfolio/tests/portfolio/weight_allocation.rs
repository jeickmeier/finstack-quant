//! Strategy-level allocation, cyclic coordinate descent risk budgeting, and
//! exact capital apportionment tests (Records 001–003, Slice 32).

use finstack_quant_portfolio::Error;
use finstack_quant_portfolio::allocation::{
    CAPITAL_ROUNDING_RULE, WeightAllocationResult, WeightAllocationSpec, allocate_weights,
};
use serde_json::{Value, json};

fn allocate_json(spec: &Value) -> finstack_quant_portfolio::Result<WeightAllocationResult> {
    let spec: WeightAllocationSpec =
        serde_json::from_value(spec.clone()).expect("spec matches WeightAllocationSpec");
    allocate_weights(&spec)
}

fn sample_meta(num_dates: usize) -> Value {
    let dates: Vec<String> = (1..=num_dates)
        .map(|day| format!("2025-01-{day:02}"))
        .collect();
    json!({
        "dates": dates,
        "return_basis": "daily_simple_total_return",
        "currency": "USD"
    })
}

fn rb_controls(tolerance: f64, max_sweeps: usize) -> Value {
    json!({
        "tolerance": tolerance,
        "max_sweeps": max_sweeps
    })
}

#[test]
fn allocate_weights_supports_equal_fixed_and_inverse_volatility() {
    let equal = json!({
        "scheme": "equal",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [{"id": "value:1"}, {"id": "carry:1"}]
    });
    let res = allocate_json(&equal).expect("equal allocation");
    assert!((res.allocations[0].weight - 0.5).abs() < 1e-12);
    assert_eq!(res.allocations[0].capital.0.to_string(), "500");
    assert_eq!(res.allocations[0].capital_f64, 500.0);

    let fixed = json!({
        "scheme": "fixed",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [
            {"id": "value:1", "fixed_weight": "0.25"},
            {"id": "carry:1", "fixed_weight": "0.75"}
        ]
    });
    let res = allocate_json(&fixed).expect("fixed allocation");
    assert_eq!(res.allocations[1].weight, 0.75);
    assert_eq!(
        res.allocations[1]
            .exact_weight
            .expect("fixed exact_weight")
            .0
            .to_string(),
        "0.75"
    );
    assert_eq!(res.allocations[1].capital.0.to_string(), "750");

    let inverse_vol = json!({
        "scheme": "inverse_volatility",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [
            {"id": "low_vol", "returns": [0.01, 0.02, 0.01, 0.02]},
            {"id": "high_vol", "returns": [0.05, -0.05, 0.05, -0.05]}
        ],
        "sample": sample_meta(5)
    });
    let res = allocate_json(&inverse_vol).expect("inverse vol allocation");
    let low_weight = res.allocations[0].weight;
    let high_weight = res.allocations[1].weight;
    assert!(low_weight > high_weight);
    assert!((low_weight + high_weight - 1.0).abs() < 1e-12);
    assert!(res.diagnostics.sample.is_some());
}

#[test]
fn fixed_weights_reject_inexact_sum_and_accept_28_digit_apportionment() {
    // 0.5000000004 + 0.5 != 1 exactly and must fail under Record 001.
    let bad = json!({
        "scheme": "fixed",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [
            {"id": "a", "fixed_weight": "0.5000000004"},
            {"id": "b", "fixed_weight": "0.5"}
        ]
    });
    let err = allocate_json(&bad).expect_err("non-exact fixed sum must fail");
    assert!(matches!(err, Error::InvalidInput(_)), "got {err:?}");

    // Two 28-digit fixed weights summing to 1: the second sleeve holds the larger remainder.
    let exact = json!({
        "scheme": "fixed",
        "total_capital": "1",
        "capital_decimal_places": 0,
        "strategies": [
            {"id": "a", "fixed_weight": "0.4999999999999999999999999999"},
            {"id": "b", "fixed_weight": "0.5000000000000000000000000001"}
        ]
    });
    let res = allocate_json(&exact).expect("28-digit fixed sum equals 1");
    assert_eq!(res.allocations[0].capital.0.to_string(), "0");
    assert_eq!(res.allocations[1].capital.0.to_string(), "1");
}

#[test]
fn inverse_volatility_scale_invariance_across_extreme_magnitudes() {
    // Pair [0, s] and [0, 2s]: sample SDs s/sqrt(2) and s*sqrt(2) always yield weights 2/3, 1/3.
    for scale in [1e-10_f64, 1e10, 1e160] {
        let spec = json!({
            "scheme": "inverse_volatility",
            "total_capital": "1000",
            "capital_decimal_places": 2,
            "strategies": [
                {"id": "a", "returns": [0.0, scale]},
                {"id": "b", "returns": [0.0, 2.0 * scale]}
            ],
            "sample": sample_meta(3)
        });
        let res = allocate_json(&spec).expect("scale-invariant inverse volatility");
        assert!(
            (res.allocations[0].weight - 2.0 / 3.0).abs() <= 1e-14,
            "scale={scale}: w0={}",
            res.allocations[0].weight
        );
        assert!(
            (res.allocations[1].weight - 1.0 / 3.0).abs() <= 1e-14,
            "scale={scale}: w1={}",
            res.allocations[1].weight
        );
    }

    // Symmetric subnormal returns near ±1e-310 also stay well-defined at ratio 2/3 and 1/3.
    let subnormal = json!({
        "scheme": "inverse_volatility",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [
            {"id": "a", "returns": [-1e-310, 1e-310]},
            {"id": "b", "returns": [-2e-310, 2e-310]}
        ],
        "sample": sample_meta(3)
    });
    let res = allocate_json(&subnormal).expect("subnormal inverse volatility");
    assert!((res.allocations[0].weight - 2.0 / 3.0).abs() <= 1e-13);
    assert!((res.allocations[1].weight - 1.0 / 3.0).abs() <= 1e-13);
}

#[test]
fn inverse_volatility_validates_singleton_dates_and_terminal_losses() {
    // Singleton with zero volatility must fail under Record 001.
    let zero_singleton = json!({
        "scheme": "inverse_volatility",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [{"id": "only", "returns": [0.01, 0.01]}],
        "sample": sample_meta(3)
    });
    let err = allocate_json(&zero_singleton).expect_err("zero-vol singleton must fail");
    assert!(matches!(err, Error::InvalidInput(_)));

    // Singleton with positive volatility succeeds and reports sample SD.
    let valid_singleton = json!({
        "scheme": "inverse_volatility",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [{"id": "only", "returns": [0.01, 0.03]}],
        "sample": sample_meta(3)
    });
    let res = allocate_json(&valid_singleton).expect("valid singleton");
    assert_eq!(res.allocations[0].weight, 1.0);
    assert!(res.allocations[0].volatility.expect("volatility") > 0.0);

    // Nonterminal total loss (-1.0) is rejected; terminal total loss is allowed.
    let nonterminal_loss = json!({
        "scheme": "inverse_volatility",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [
            {"id": "a", "returns": [-1.0, 0.02]},
            {"id": "b", "returns": [0.01, 0.03]}
        ],
        "sample": sample_meta(3)
    });
    assert!(matches!(
        allocate_json(&nonterminal_loss).expect_err("nonterminal total loss must fail"),
        Error::InvalidInput(_)
    ));

    let terminal_loss = json!({
        "scheme": "inverse_volatility",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [
            {"id": "a", "returns": [0.02, -1.0]},
            {"id": "b", "returns": [0.01, 0.03]}
        ],
        "sample": sample_meta(3)
    });
    assert!(allocate_json(&terminal_loss).is_ok());

    // Non-increasing dates rejected.
    let bad_dates = json!({
        "scheme": "inverse_volatility",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [{"id": "only", "returns": [0.01, 0.03]}],
        "sample": {
            "dates": ["2025-01-01", "2025-01-03", "2025-01-03"],
            "return_basis": "daily_simple_total_return",
            "currency": "USD"
        }
    });
    assert!(matches!(
        allocate_json(&bad_dates).expect_err("non-increasing dates must fail"),
        Error::InvalidInput(_)
    ));

    // Non-finite return rejected.
    let mut non_finite = valid_singleton;
    non_finite["strategies"][0]["returns"] = json!([0.01, 0.02]);
    let mut parsed: WeightAllocationSpec = serde_json::from_value(non_finite).unwrap();
    parsed.strategies[0].returns[1] = f64::NAN;
    let err = allocate_weights(&parsed).expect_err("NaN return must fail");
    assert!(matches!(err, Error::InvalidInput(_)));
}

#[test]
fn risk_budget_solves_equal_two_asset_scale_invariantly_at_sweep_zero() {
    // Analytic 2-asset ERC weights for [[1, -1.5], [-1.5, 4]] are w = [2/3, 1/3] regardless of scalar factor.
    // Moreover y_0 = y_1 = sqrt(0.5) already satisfies R*y equality for equal correlation diagonal (1.0),
    // so initial convergence at sweeps == 0 must succeed for both unit scale and 1e-20 scale.
    for factor in [1.0_f64, 1e-20] {
        let spec = json!({
            "scheme": "risk_budget",
            "total_capital": "1000",
            "capital_decimal_places": 2,
            "strategies": [
                {"id": "a", "risk_budget": "0.5"},
                {"id": "b", "risk_budget": "0.5"}
            ],
            "covariance": {
                "strategy_ids": ["a", "b"],
                "values": [[1.0 * factor, -1.5 * factor], [-1.5 * factor, 4.0 * factor]],
                "horizon": "annual",
                "source": "sample"
            },
            "risk_budget_controls": rb_controls(1e-10, 1000)
        });
        let res = allocate_json(&spec).expect("2-asset ERC solves across scales");
        assert!((res.allocations[0].weight - 2.0 / 3.0).abs() <= 1e-12);
        assert!((res.allocations[1].weight - 1.0 / 3.0).abs() <= 1e-12);
        let rb = res
            .diagnostics
            .risk_budget
            .as_ref()
            .expect("rb diagnostics");
        assert_eq!(rb.sweeps, 0);
        assert!(rb.max_relative_error <= 1e-10);
    }
}

#[test]
fn risk_budget_solves_diagonal_and_correlated_three_asset_books() {
    let diag = json!({
        "scheme": "risk_budget",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [
            {"id": "value:1", "risk_budget": "0.25"},
            {"id": "carry:1", "risk_budget": "0.75"}
        ],
        "covariance": {
            "strategy_ids": ["value:1", "carry:1"],
            "values": [[0.04, 0.0], [0.0, 0.01]],
            "horizon": "annual",
            "source": "sample"
        },
        "risk_budget_controls": rb_controls(1e-10, 1000)
    });
    let res = allocate_json(&diag).expect("diagonal risk budget");
    let expected_first = 2.5 / (2.5 + 0.75_f64.sqrt() / 0.1);
    assert!((res.allocations[0].weight - expected_first).abs() < 1e-12);
    assert!((res.allocations[1].weight - (1.0 - expected_first)).abs() < 1e-12);

    // Three correlated asymmetric sleeves force multiple cyclic coordinate descent sweeps.
    let correlated = json!({
        "scheme": "risk_budget",
        "total_capital": "1000000",
        "capital_decimal_places": 2,
        "strategies": [
            {"id": "eq", "risk_budget": "0.5"},
            {"id": "cr", "risk_budget": "0.3"},
            {"id": "rt", "risk_budget": "0.2"}
        ],
        "covariance": {
            "strategy_ids": ["eq", "cr", "rt"],
            "values": [
                [0.0400, 0.0120, -0.0040],
                [0.0120, 0.0225, 0.0030],
                [-0.0040, 0.0030, 0.0100]
            ],
            "horizon": "annual",
            "source": "sample"
        },
        "risk_budget_controls": rb_controls(1e-12, 1000)
    });
    let res = allocate_json(&correlated).expect("3-asset correlated risk budget");
    let rb = res.diagnostics.risk_budget.as_ref().unwrap();
    assert!(rb.sweeps > 0);
    assert!(rb.max_relative_error <= 1e-12);
    assert_eq!(rb.active_count, 3);
}

#[test]
fn risk_budget_rejects_singular_active_and_accepts_singular_inactive() {
    // Singular active block [[1, 1], [1, 1]] must be rejected under Record 002.
    let singular_active = json!({
        "scheme": "risk_budget",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [
            {"id": "a", "risk_budget": "0.5"},
            {"id": "b", "risk_budget": "0.5"}
        ],
        "covariance": {
            "strategy_ids": ["a", "b"],
            "values": [[1.0, 1.0], [1.0, 1.0]],
            "horizon": "annual",
            "source": "sample"
        },
        "risk_budget_controls": rb_controls(1e-10, 1000)
    });
    let err = allocate_json(&singular_active).expect_err("singular active block must fail");
    assert!(matches!(err, Error::InvalidInput(_)), "got {err:?}");

    // Singular inactive block: c duplicates a perfectly (rank-2 3x3) while carrying zero budget.
    let singular_inactive = json!({
        "scheme": "risk_budget",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [
            {"id": "a", "risk_budget": "0.5"},
            {"id": "b", "risk_budget": "0.5"},
            {"id": "c", "risk_budget": "0"}
        ],
        "covariance": {
            "strategy_ids": ["a", "b", "c"],
            "values": [
                [0.04, 0.0, 0.04],
                [0.0, 0.09, 0.0],
                [0.04, 0.0, 0.04]
            ],
            "horizon": "annual",
            "source": "sample"
        },
        "risk_budget_controls": rb_controls(1e-10, 1000)
    });
    let res = allocate_json(&singular_inactive).expect("singular inactive block is valid");
    assert_eq!(res.allocations[2].weight, 0.0);
    assert_eq!(res.allocations[2].capital.0.to_string(), "0");
    assert_eq!(res.allocations[2].is_active, Some(false));
    assert_eq!(res.allocations[2].risk_contribution, Some(0.0));
    assert_eq!(res.allocations[2].relative_risk_error, None);
    assert!((res.allocations[0].weight - 0.6).abs() <= 1e-12);
    assert!((res.allocations[1].weight - 0.4).abs() <= 1e-12);
}

#[test]
fn risk_budget_reports_solver_exhaustion_on_near_singular_tight_budget() {
    let spec = json!({
        "scheme": "risk_budget",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [
            {"id": "a", "risk_budget": "0.1"},
            {"id": "b", "risk_budget": "0.9"}
        ],
        "covariance": {
            "strategy_ids": ["a", "b"],
            "values": [[1.0, -0.999999], [-0.999999, 1.0]],
            "horizon": "annual",
            "source": "sample"
        },
        "risk_budget_controls": rb_controls(1e-12, 2)
    });
    let err = allocate_json(&spec).expect_err("2 sweeps cannot solve ill-conditioned book");
    assert!(
        matches!(err, Error::SolverExhausted { max_sweeps: 2, .. }),
        "got {err:?}"
    );
}

#[test]
fn risk_budget_validates_axes_symmetry_indefinite_and_controls() {
    // Indefinite mixed-unit covariance rejected.
    let indefinite = json!({
        "scheme": "risk_budget",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [
            {"id": "index", "risk_budget": "0.5"},
            {"id": "rate", "risk_budget": "0.5"}
        ],
        "covariance": {
            "strategy_ids": ["index", "rate"],
            "values": [[10_000.0, 0.02], [0.02, 1e-8]],
            "horizon": "annual",
            "source": "sample"
        },
        "risk_budget_controls": rb_controls(1e-10, 1000)
    });
    assert_eq!(
        allocate_json(&indefinite)
            .expect_err("indefinite rejected")
            .kind(),
        finstack_quant_core::ErrorKind::Validation
    );

    // Reordered covariance strategy_ids rejected.
    let reordered = json!({
        "scheme": "risk_budget",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [
            {"id": "a", "risk_budget": "0.5"},
            {"id": "b", "risk_budget": "0.5"}
        ],
        "covariance": {
            "strategy_ids": ["b", "a"],
            "values": [[1.0, 0.0], [0.0, 1.0]],
            "horizon": "annual",
            "source": "sample"
        },
        "risk_budget_controls": rb_controls(1e-10, 1000)
    });
    assert!(matches!(
        allocate_json(&reordered).expect_err("axis mismatch rejected"),
        Error::InvalidInput(_)
    ));

    // Cross-scheme extraneous field rejected.
    let cross_scheme = json!({
        "scheme": "equal",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [{"id": "a", "fixed_weight": "1"}]
    });
    assert!(matches!(
        allocate_json(&cross_scheme).expect_err("cross-scheme field rejected"),
        Error::InvalidInput(_)
    ));
}

#[test]
fn capital_apportionment_handles_7e28_negative_zero_and_bankers_rounding() {
    // 7e28 across 3 equal sleeves at 0 decimals must apportion exactly with residual 1 on first sleeve.
    let huge = json!({
        "scheme": "equal",
        "total_capital": "70000000000000000000000000000",
        "capital_decimal_places": 0,
        "strategies": [{"id": "a"}, {"id": "b"}, {"id": "c"}]
    });
    let res = allocate_json(&huge).expect("7e28 exact rational apportionment");
    assert_eq!(
        res.allocations
            .iter()
            .map(|a| a.capital.0.to_string())
            .collect::<Vec<_>>(),
        vec![
            "23333333333333333333333333334",
            "23333333333333333333333333333",
            "23333333333333333333333333333",
        ]
    );
    assert_eq!(res.diagnostics.rounding_rule, CAPITAL_ROUNDING_RULE);

    // Negative capital preserves sign and distributes minor units symmetrically.
    let negative = json!({
        "scheme": "equal",
        "total_capital": "-100",
        "capital_decimal_places": 2,
        "strategies": [{"id": "a"}, {"id": "b"}, {"id": "c"}]
    });
    let res = allocate_json(&negative).expect("negative capital");
    assert_eq!(
        res.allocations
            .iter()
            .map(|a| a.capital.0.to_string())
            .collect::<Vec<_>>(),
        vec!["-33.34", "-33.33", "-33.33"]
    );

    // Zero capital gives exact zero for every sleeve.
    let zero_cap = json!({
        "scheme": "equal",
        "total_capital": "0",
        "capital_decimal_places": 2,
        "strategies": [{"id": "a"}, {"id": "b"}]
    });
    let res = allocate_json(&zero_cap).expect("zero capital");
    assert_eq!(res.allocations[0].capital.0.to_string(), "0");
    assert_eq!(res.allocations[1].capital.0.to_string(), "0");

    // Half-to-even (banker's rounding) of requested_total_capital 10.005 at dp=2 -> 10.00 -> 5 each.
    let half_even = json!({
        "scheme": "equal",
        "total_capital": "10.005",
        "capital_decimal_places": 2,
        "strategies": [{"id": "a"}, {"id": "b"}]
    });
    let res = allocate_json(&half_even).expect("bankers rounding");
    assert_eq!(
        res.diagnostics.requested_total_capital.0.to_string(),
        "10.005"
    );
    assert_eq!(res.diagnostics.rounded_total_capital.0.to_string(), "10");
    assert_eq!(res.allocations[0].capital.0.to_string(), "5");
    assert_eq!(res.allocations[1].capital.0.to_string(), "5");

    // Zero weights receive zero capital, largest remainders break ties by input order.
    let remainder = json!({
        "scheme": "fixed",
        "total_capital": "0.03",
        "capital_decimal_places": 2,
        "strategies": [
            {"id": "a", "fixed_weight": "0.6"},
            {"id": "b", "fixed_weight": "0.3"},
            {"id": "c", "fixed_weight": "0.1"},
            {"id": "zero", "fixed_weight": "0"}
        ]
    });
    let res = allocate_json(&remainder).expect("largest remainder with zero sleeve");
    assert_eq!(
        res.allocations
            .iter()
            .map(|a| a.capital.0.to_string())
            .collect::<Vec<_>>(),
        vec!["0.02", "0.01", "0", "0"]
    );
}

#[test]
fn result_wire_roundtrip_rejects_tampered_capitals_and_weights() {
    let spec = json!({
        "scheme": "equal",
        "total_capital": "100",
        "capital_decimal_places": 2,
        "strategies": [{"id": "a"}, {"id": "b"}, {"id": "c"}]
    });
    let res = allocate_json(&spec).expect("valid allocation");
    let wire = serde_json::to_string(&res).expect("serialize");
    let restored: WeightAllocationResult = serde_json::from_str(&wire).expect("valid round-trip");
    assert_eq!(restored, res);

    // Tamper with capital apportionment order while preserving sum = 100 -> rejected on deserialize.
    let mut tampered: Value = serde_json::from_str(&wire).unwrap();
    tampered["allocations"][0]["capital"] = json!("33.33");
    tampered["allocations"][1]["capital"] = json!("33.34");
    assert!(
        serde_json::from_value::<WeightAllocationResult>(tampered).is_err(),
        "tampered largest-remainder tie allocation must fail restoration"
    );
}
