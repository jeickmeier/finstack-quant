//! Strategy-level allocation, cyclic coordinate descent risk budgeting, and
//! exact capital apportionment tests (Records 001–003, Slice 32).

use finstack_quant_portfolio::Error;
use finstack_quant_portfolio::allocation::{
    AllocationCovarianceProvenance, CAPITAL_ROUNDING_RULE, WeightAllocationResult,
    WeightAllocationSpec, allocate_weights,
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
        "sampling": "daily",
        "fees": "net",
        "flows": "external flows removed",
        "cutoff": "2025-01-05",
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
    assert!((low_weight - 0.9090909090909091).abs() < 1e-12);
    assert!((high_weight - 0.09090909090909091).abs() < 1e-12);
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
    for (scale, larger) in [(1e-10_f64, 2e-10), (1e10, 2e10), (1e160, 2e160)] {
        let spec = json!({
            "scheme": "inverse_volatility",
            "total_capital": "1000",
            "capital_decimal_places": 2,
            "strategies": [
                {"id": "a", "returns": [0.0, scale]},
                {"id": "b", "returns": [0.0, larger]}
            ],
            "sample": sample_meta(3)
        });
        let res = allocate_json(&spec).expect("scale-invariant inverse volatility");
        assert!(
            (res.allocations[0].weight - 0.6666666666666666).abs() <= 1e-14,
            "scale={scale}: w0={}",
            res.allocations[0].weight
        );
        assert!(
            (res.allocations[1].weight - 0.3333333333333333).abs() <= 1e-14,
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
    assert!((res.allocations[0].weight - 0.6666666666666666).abs() <= 1e-13);
    assert!((res.allocations[1].weight - 0.3333333333333333).abs() <= 1e-13);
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
            "sampling": "daily",
            "fees": "net",
            "flows": "external flows removed",
            "cutoff": "2025-01-05",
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
    for matrix in [
        [[1.0, -1.5], [-1.5, 4.0]],
        [[1e-20, -1.5e-20], [-1.5e-20, 4e-20]],
    ] {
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
                "column_ids": ["a", "b"],
                "cutoff": "2025-01-05", "return_basis": "simple total", "currency": "USD",
                "values": matrix,
                "horizon": "annual",
                "source": "sample"
            },
            "risk_budget_controls": rb_controls(1e-10, 1000)
        });
        let res = allocate_json(&spec).expect("2-asset ERC solves across scales");
        assert!((res.allocations[0].weight - 0.6666666666666666).abs() <= 1e-12);
        assert!((res.allocations[1].weight - 0.3333333333333333).abs() <= 1e-12);
        let rb = res
            .diagnostics
            .risk_budget
            .as_ref()
            .expect("rb diagnostics");
        assert_eq!(rb.sweeps, 0);
        assert_eq!(res.allocations[0].risk_contribution, Some(0.5));
        assert_eq!(res.allocations[1].risk_contribution, Some(0.5));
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
            "column_ids": ["value:1", "carry:1"],
            "cutoff": "2025-01-05", "return_basis": "simple total", "currency": "USD",
            "values": [[0.04, 0.0], [0.0, 0.01]],
            "horizon": "annual",
            "source": "sample"
        },
        "risk_budget_controls": rb_controls(1e-10, 1000)
    });
    let res = allocate_json(&diag).expect("diagonal risk budget");
    // Closed-form diagonal solution, scores proportional to sqrt(target) / SD.
    assert!((res.allocations[0].weight - 0.22400923773979587).abs() < 1e-12);
    assert!((res.allocations[1].weight - (1.0 - 0.22400923773979587)).abs() < 1e-12);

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
            "column_ids": ["eq", "cr", "rt"],
            "cutoff": "2025-01-05", "return_basis": "simple total", "currency": "USD",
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
            "column_ids": ["a", "b"],
            "cutoff": "2025-01-05", "return_basis": "simple total", "currency": "USD",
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
            "column_ids": ["a", "b", "c"],
            "cutoff": "2025-01-05", "return_basis": "simple total", "currency": "USD",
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
            "column_ids": ["a", "b"],
            "cutoff": "2025-01-05", "return_basis": "simple total", "currency": "USD",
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
            "column_ids": ["index", "rate"],
            "cutoff": "2025-01-05", "return_basis": "simple total", "currency": "USD",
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
            "column_ids": ["b", "a"],
            "cutoff": "2025-01-05", "return_basis": "simple total", "currency": "USD",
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

    let mut legacy: Value = serde_json::from_str(&wire).expect("report");
    legacy.as_object_mut().expect("object").remove("source");
    assert!(WeightAllocationResult::from_json(&legacy.to_string()).is_err());

    // Tamper with capital apportionment order while preserving sum = 100 -> rejected on deserialize.
    let mut tampered: Value = serde_json::from_str(&wire).unwrap();
    tampered["allocations"][0]["capital"] = json!("33.33");
    tampered["allocations"][1]["capital"] = json!("33.34");
    assert!(
        serde_json::from_value::<WeightAllocationResult>(tampered).is_err(),
        "tampered largest-remainder tie allocation must fail restoration"
    );
}

fn allocation_cases() -> Value {
    serde_json::from_str(include_str!("../fixtures/allocation_cases.json"))
        .expect("allocation cases")
}

#[test]
fn independent_schemes_match_fixed_references_and_restore() {
    // The shared fixture documents closed-form solutions, decimal remainders
    // and Record 002's slow convergence example, independently of Rust.
    let cases = allocation_cases();
    for (name, case) in cases.as_object().expect("case map") {
        let result = allocate_json(&case["request"]).expect("valid allocation");
        let weights = case["weights"].as_array().expect("weights");
        let tol = case["weight_tolerance"].as_f64().expect("tolerance");
        assert_eq!(result.allocations.len(), weights.len());
        for (index, row) in result.allocations.iter().enumerate() {
            assert!(
                (row.weight - weights[index].as_f64().expect("weight")).abs() <= tol,
                "{name}"
            );
            assert_eq!(row.capital.0.to_string(), case["capital"][index], "{name}");
            assert_eq!(row.volatility, case["volatility"][index].as_f64(), "{name}");
            if case.get("residuals").is_some() {
                assert_eq!(row.risk_contribution, Some(0.5));
                assert_eq!(
                    row.risk_contribution_residual,
                    case["residuals"][index].as_f64()
                );
            }
        }
        if let Some(sweeps) = case["sweeps"].as_u64() {
            let rb = result.diagnostics.risk_budget.as_ref().expect("risk");
            assert_eq!(rb.sweeps as u64, sweeps, "{name}");
            if let Some(error) = case["max_relative_error"].as_f64() {
                assert_eq!(rb.max_relative_error, error);
            }
            if name == "dense_active" {
                assert_eq!(rb.active_count, 8);
                assert_eq!(rb.portfolio_volatility, Some(0.5863019699779287));
                for row in &result.allocations {
                    assert_eq!(row.risk_contribution, Some(0.125));
                    assert_eq!(row.risk_contribution_residual, Some(0.0));
                }
            }
            if name == "risk_initial" {
                assert_eq!(result.allocations[0].relative_risk_error, Some(2e-28));
                assert_eq!(result.allocations[1].relative_risk_error, Some(-2e-28));
                assert_eq!(
                    rb.portfolio_volatility,
                    Some(std::f64::consts::FRAC_1_SQRT_2)
                );
            }
        }
        let wire = serde_json::to_string(&result).expect("serialize");
        let restored = WeightAllocationResult::from_json(&wire).expect("restore");
        assert_eq!(restored, result);
        restored.validate().expect("consistent replay");
    }
}

#[test]
fn restoration_requires_the_full_source_and_matching_reports() {
    let cases = allocation_cases();
    let mut report = allocate_json(&cases["fixed_ordinary"]["request"]).expect("fixed");
    assert_eq!(report.allocations[0].capital.0.to_string(), "50");
    assert_eq!(report.allocations[1].capital.0.to_string(), "50");
    report.allocations[0].weight = 0.99;
    report.allocations[1].weight = 0.01;
    assert!(report.validate().is_err());
    let wire = serde_json::to_value(report).expect("serialize");
    assert!(serde_json::from_value::<WeightAllocationResult>(wire).is_err());

    let mut equal_risk = cases["risk_initial"]["request"].clone();
    equal_risk["strategies"][0]["risk_budget"] = json!("0.5");
    equal_risk["strategies"][1]["risk_budget"] = json!("0.5");
    equal_risk["risk_budget_controls"]["tolerance"] = json!(1e-10);
    let mut risk = allocate_json(&equal_risk).expect("equal risk");
    assert_eq!(risk.allocations[0].risk_contribution_residual, Some(0.0));
    assert_eq!(
        risk.diagnostics
            .risk_budget
            .as_ref()
            .expect("risk")
            .max_relative_error,
        0.0
    );
    risk.allocations[0].risk_contribution = Some(0.95);
    risk.allocations[1].risk_contribution = Some(0.05);
    assert!(risk.validate().is_err());
    let wire = serde_json::to_value(risk).expect("serialize");
    assert!(serde_json::from_value::<WeightAllocationResult>(wire).is_err());

    for (case, path, replacement) in [
        ("equal_large", "/source", Value::Null),
        ("fixed_sub_ulp", "/allocations/0/capital", json!("1")),
        ("fixed_sub_ulp", "/allocations/0/exact_weight", json!("0.5")),
        (
            "fixed_sub_ulp",
            "/diagnostics/rounded_total_capital",
            json!("2"),
        ),
        ("fixed_sub_ulp", "/source/capital_decimal_places", json!(2)),
        (
            "inverse_subnormal",
            "/source/strategies/0/returns/1",
            json!(0.02),
        ),
        (
            "inverse_subnormal",
            "/source/sample/dates/1",
            json!("2025-01-04"),
        ),
        (
            "inverse_subnormal",
            "/source/sample/cutoff",
            json!("2025-01-02"),
        ),
        ("inverse_subnormal", "/source/sample/flows", json!(" ")),
        (
            "inverse_subnormal",
            "/allocations/0/volatility",
            json!(0.02),
        ),
        (
            "inverse_subnormal",
            "/diagnostics/sample/observation_count",
            json!(4),
        ),
        (
            "risk_initial",
            "/source/covariance/column_ids",
            json!(["b", "a"]),
        ),
        ("risk_initial", "/source/covariance/values/1/1", json!(4)),
        ("risk_initial", "/allocations/0/is_active", json!(false)),
        (
            "risk_initial",
            "/allocations/0/target_risk_budget",
            json!("0.5"),
        ),
        (
            "risk_initial",
            "/allocations/0/risk_contribution_residual",
            json!(0.0),
        ),
        (
            "risk_initial",
            "/allocations/0/relative_risk_error",
            json!(0.0),
        ),
        (
            "risk_initial",
            "/diagnostics/risk_budget/max_relative_error",
            json!(0.0),
        ),
        (
            "risk_initial",
            "/source/risk_budget_controls/tolerance",
            json!(1e-30),
        ),
        ("risk_slow", "/diagnostics/risk_budget/sweeps", json!(1)),
        (
            "risk_slow",
            "/diagnostics/risk_budget/portfolio_volatility",
            json!(0.1),
        ),
        (
            "risk_slow",
            "/diagnostics/weights_sum",
            json!(0.9999999999999999),
        ),
        ("risk_slow", "/allocations/0/id", json!("b")),
    ] {
        let result = allocate_json(&cases[case]["request"]).expect("admitted report");
        let mut wire = serde_json::to_value(result).expect("serialize");
        *wire.pointer_mut(path).expect("existing field") = replacement;
        assert!(
            serde_json::from_value::<WeightAllocationResult>(wire).is_err(),
            "{path}"
        );
    }
}

#[test]
fn exact_budget_acceptance_and_exhaustion_use_the_authored_controls() {
    let cases = allocation_cases();
    let mut tight = cases["risk_initial"]["request"].clone();
    tight["risk_budget_controls"]["tolerance"] = json!(1e-30);
    assert!(matches!(
        allocate_json(&tight),
        Err(Error::SolverExhausted { max_sweeps: 10, .. })
    ));
    // The exact miss is just above decimal 2e-28. Its nearest display is
    // 1.999999999999999942...e-28, below the miss, and the next binary64
    // value is 2.000000000000000166...e-28, above it.
    tight["risk_budget_controls"]["tolerance"] = json!(2e-28);
    assert!(matches!(
        allocate_json(&tight),
        Err(Error::SolverExhausted { max_sweeps: 10, .. })
    ));
    tight["risk_budget_controls"]["tolerance"] = json!(2.0000000000000002e-28);
    let accepted = allocate_json(&tight).expect("first binary64 tolerance above the miss");
    let diagnostics = accepted.diagnostics.risk_budget.expect("risk diagnostics");
    assert_eq!(diagnostics.sweeps, 0);
    assert_eq!(diagnostics.max_relative_error, 2e-28);

    // Record 002's full-sweep exhaustion case.
    let mut slow = cases["risk_slow"]["request"].clone();
    slow["covariance"]["values"] = json!([[1.0, -0.9999], [-0.9999, 1.0]]);
    slow["risk_budget_controls"]["max_sweeps"] = json!(10000);
    assert!(matches!(
        allocate_json(&slow),
        Err(Error::SolverExhausted {
            max_sweeps: 10000,
            ..
        })
    ));
}

#[test]
fn capital_signed_ties_and_wide_final_amounts() {
    let cases = allocation_cases();
    let mut one = cases["equal_large"]["request"].clone();
    one["capital_decimal_places"] = json!(2);
    for (requested, expected) in [
        ("1.005", "1"),
        ("-1.005", "-1"),
        ("1.015", "1.02"),
        ("-1.015", "-1.02"),
    ] {
        one["total_capital"] = json!(requested);
        let result = allocate_json(&one).expect("round half to even");
        assert_eq!(result.allocations[0].capital.0.to_string(), expected);
        assert_eq!(
            result.diagnostics.rounded_total_capital.0.to_string(),
            expected
        );
    }
    let mut negative = cases["fixed_sub_ulp"]["request"].clone();
    negative["total_capital"] = json!("-1");
    let negative = allocate_json(&negative).expect("signed remainder");
    assert_eq!(negative.allocations[0].capital.0.to_string(), "0");
    assert_eq!(negative.allocations[1].capital.0.to_string(), "-1");
    let mut huge = cases["equal_large"]["request"].clone();
    huge["strategies"] = json!([{"id": "a"}, {"id": "b"}, {"id": "c"}]);
    assert!(matches!(
        allocate_json(&huge),
        Err(Error::NumericalRange(_))
    ));
}

#[test]
fn allocation_admission_checks_histories_covariance_controls_and_zero_capital() {
    let cases = allocation_cases();
    for (case, path, invalid) in [
        ("inverse_subnormal", "/strategies/1/returns", json!([])),
        ("inverse_subnormal", "/strategies/1/returns", json!([0.1])),
        ("inverse_subnormal", "/strategies/1/id", json!("a")),
        ("inverse_subnormal", "/sample/fees", json!(" ")),
        ("inverse_subnormal", "/sample/sampling", json!("")),
        (
            "risk_initial",
            "/covariance/values",
            json!([[1.0, 0.0], [0.0]]),
        ),
        ("risk_initial", "/covariance/values", json!([[1.0, 0.0]])),
        (
            "risk_initial",
            "/covariance/values",
            json!([[1.0, 1e-310], [0.0, 1.0]]),
        ),
        (
            "risk_initial",
            "/covariance/values",
            json!([[0.0, 1e-310], [1e-310, 1.0]]),
        ),
        ("risk_initial", "/covariance/column_ids", json!(["a"])),
        ("risk_initial", "/covariance/currency", json!(" ")),
        ("risk_initial", "/strategies/1/risk_budget", json!("0.5")),
        ("risk_initial", "/risk_budget_controls/max_sweeps", json!(0)),
        (
            "risk_initial",
            "/risk_budget_controls/max_sweeps",
            json!(10001),
        ),
        (
            "risk_initial",
            "/risk_budget_controls/tolerance",
            json!(1.0),
        ),
        (
            "risk_initial",
            "/risk_budget_controls/tolerance",
            json!(0.0),
        ),
    ] {
        let mut source = cases[case]["request"].clone();
        source["total_capital"] = json!("0");
        *source.pointer_mut(path).expect("existing field") = invalid;
        assert!(
            matches!(allocate_json(&source), Err(Error::InvalidInput(_))),
            "{path}"
        );
    }
}

#[test]
fn covariance_dimension_guard_includes_factorization_and_replay_before_copying() {
    // 1975 dimensions reserve 511,983,200 bytes. The next size needs
    // 512,432,128 bytes and crosses the shared 512,000,000 byte ceiling.
    AllocationCovarianceProvenance::check_shape(1975, 1975).expect("below workspace limit");
    for n in [1976, 65536, usize::MAX] {
        assert!(matches!(
            AllocationCovarianceProvenance::check_shape(n, n),
            Err(Error::ContractLimitExceeded { .. })
        ));
    }
    for (rows, columns) in [(0, 0), (2, 1), (1, usize::MAX)] {
        assert!(matches!(
            AllocationCovarianceProvenance::check_shape(rows, columns),
            Err(Error::InvalidInput(_))
        ));
    }
    let mut input = allocation_cases()["risk_initial"]["request"].clone();
    input["covariance"]["values"] = json!([vec![0.0; 1976]]);
    assert!(serde_json::from_value::<WeightAllocationSpec>(input).is_err());
}

#[test]
fn capital_quotas_use_the_model_scores_before_binary_display_rounding() {
    // Equally spaced triples have sample SD equal to the spacing. Exact
    // spacings 9/16 and 1 yield scores 1 and 9/16, hence shares 16/25 and
    // 9/25. Renormalizing binary displays would shift 13 whole units.
    let inverse = json!({
        "scheme": "inverse_volatility",
        "total_capital": "1000000000000000000",
        "capital_decimal_places": 0,
        "strategies": [
            {"id": "a", "returns": [-0.5625, 0, 0.5625]},
            {"id": "b", "returns": [1, 2, 3]}
        ],
        "sample": sample_meta(4)
    });
    let result = allocate_json(&inverse).expect("dyadic sample scales");
    assert_eq!(result.allocations[0].volatility, Some(0.5625));
    assert_eq!(result.allocations[1].volatility, Some(1.0));
    assert_eq!(result.allocations[0].weight, 0.64);
    assert_eq!(result.allocations[1].weight, 0.36);
    assert_eq!(
        result.allocations[0].capital.0.to_string(),
        "640000000000000000"
    );
    assert_eq!(
        result.allocations[1].capital.0.to_string(),
        "360000000000000000"
    );

    // On this diagonal book the initial exact scores are 3/4, 1, 1/4,
    // 1/4, 1/4. The normalized weights are 3/10, 4/10 and 1/10 each.
    // Their binary displays cannot certify the exact risk targets at 1e-30.
    let risk = json!({
        "scheme": "risk_budget", "total_capital": "1000000000000000000",
        "capital_decimal_places": 0,
        "strategies": [
            {"id": "a", "risk_budget": "0.5625"},
            {"id": "b", "risk_budget": "0.25"},
            {"id": "c", "risk_budget": "0.0625"},
            {"id": "d", "risk_budget": "0.0625"},
            {"id": "e", "risk_budget": "0.0625"}
        ],
        "covariance": {
            "strategy_ids": ["a", "b", "c", "d", "e"],
            "column_ids": ["a", "b", "c", "d", "e"],
            "values": [[1,0,0,0,0], [0,0.25,0,0,0], [0,0,1,0,0], [0,0,0,1,0], [0,0,0,0,1]],
            "currency": "USD", "return_basis": "simple total", "cutoff": "2025-01-05",
            "horizon": "annual", "source": "sample"
        },
        "risk_budget_controls": rb_controls(1e-30, 1)
    });
    let result = allocate_json(&risk).expect("exact initial risk contributions");
    let rb = result.diagnostics.risk_budget.as_ref().expect("risk");
    assert_eq!(rb.sweeps, 0);
    assert_eq!(rb.max_relative_error, 0.0);
    assert_eq!(rb.portfolio_volatility, Some(0.4));
    for (row, expected) in result.allocations.iter().zip([
        "300000000000000000",
        "400000000000000000",
        "100000000000000000",
        "100000000000000000",
        "100000000000000000",
    ]) {
        assert_eq!(row.capital.0.to_string(), expected);
        assert_eq!(row.risk_contribution_residual, Some(0.0));
    }
    result.validate().expect("precise replay");
}

#[test]
fn inverse_volatility_rejects_unrepresentable_positive_weight_or_display_sd() {
    let mut inverse = allocation_cases()["inverse_subnormal"]["request"].clone();
    inverse["strategies"][1]["returns"] = json!([0.0, 1e308]);
    assert!(matches!(
        allocate_json(&inverse),
        Err(Error::NumericalRange(_))
    ));
    // Sample SD u/sqrt(5) for one minimum subnormal among five observations
    // lies strictly below the smallest positive display rounding interval.
    inverse["strategies"] = json!([{"id": "only", "returns": [0, 0, 0, 0, 5e-324]}]);
    inverse["sample"] = sample_meta(6);
    inverse["sample"]["cutoff"] = json!("2025-01-06");
    assert!(matches!(
        allocate_json(&inverse),
        Err(Error::NumericalRange(_))
    ));
}

#[test]
fn risk_budget_unreachable_tolerance_returns_solver_exhausted_not_limit() {
    let spec = json!({
        "scheme": "risk_budget",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [
            {"id": "a", "risk_budget": "0.3333333333"},
            {"id": "b", "risk_budget": "0.3333333333"},
            {"id": "c", "risk_budget": "0.3333333334"}
        ],
        "covariance": {
            "strategy_ids": ["a", "b", "c"],
            "column_ids": ["a", "b", "c"],
            "cutoff": "2025-01-03",
            "currency": "USD",
            "return_basis": "simple_total_return",
            "values": [
                [1.0, 0.2, 0.1],
                [0.2, 2.0, 0.3],
                [0.1, 0.3, 3.0]
            ],
            "horizon": "annual",
            "source": "sample"
        },
        "risk_budget_controls": {"tolerance": 1e-30, "max_sweeps": 10000}
    });
    let err = allocate_json(&spec).expect_err("1e-30 tolerance unreachable in f64");
    assert!(matches!(err, Error::SolverExhausted { .. }), "got {err:?}");
}

#[test]
fn risk_budget_stagnation_reports_actual_completed_sweeps_not_max_sweeps() {
    // Case A1: coordinate stagnation on sweep 1 with max_sweeps = 10.
    // With identity covariance and budgets 0.25 ± 1e-28, b_f64 = 0.25 and sqrt(0.25) = 0.5
    // are exact in binary64, so 0.25 / 0.5 = 0.5 gives max_delta == 0.0 on sweep 1.
    let coord_stagnation_1 = json!({
        "scheme": "risk_budget",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [
            {"id": "a", "risk_budget": "0.2499999999999999999999999999"},
            {"id": "b", "risk_budget": "0.2500000000000000000000000001"},
            {"id": "c", "risk_budget": "0.25"},
            {"id": "d", "risk_budget": "0.25"}
        ],
        "covariance": {
            "strategy_ids": ["a", "b", "c", "d"],
            "column_ids": ["a", "b", "c", "d"],
            "cutoff": "2025-01-03",
            "currency": "USD",
            "return_basis": "simple_total_return",
            "values": [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0]
            ],
            "horizon": "annual",
            "source": "sample"
        },
        "risk_budget_controls": {"tolerance": 1e-30, "max_sweeps": 10}
    });
    let err_a1 = allocate_json(&coord_stagnation_1).expect_err("sweep-1 stagnation must fail");
    assert!(
        matches!(
            err_a1,
            Error::SolverExhausted {
                sweeps: 1,
                max_sweeps: 10,
                ..
            }
        ),
        "expected sweeps == 1, max_sweeps == 10, got {err_a1:?}"
    );

    // Case A2: coordinate stagnation on sweep 2 with max_sweeps = 10.
    // For budgets 0.5 ± 1e-28, sweep 1 moves y from sqrt(0.5) to 0.5 / sqrt(0.5) (1 ULP)
    // and sweep 2 sees max_delta == 0.0 and breaks early.
    let coord_stagnation_2 = json!({
        "scheme": "risk_budget",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [
            {"id": "a", "risk_budget": "0.4999999999999999999999999999"},
            {"id": "b", "risk_budget": "0.5000000000000000000000000001"}
        ],
        "covariance": {
            "strategy_ids": ["a", "b"],
            "column_ids": ["a", "b"],
            "cutoff": "2025-01-03",
            "currency": "USD",
            "return_basis": "simple_total_return",
            "values": [
                [1.0, 0.0],
                [0.0, 1.0]
            ],
            "horizon": "annual",
            "source": "sample"
        },
        "risk_budget_controls": {"tolerance": 1e-30, "max_sweeps": 10}
    });
    let err_a2 = allocate_json(&coord_stagnation_2).expect_err("sweep-2 stagnation must fail");
    assert!(
        matches!(
            err_a2,
            Error::SolverExhausted {
                sweeps: 2,
                max_sweeps: 10,
                ..
            }
        ),
        "expected sweeps == 2, max_sweeps == 10, got {err_a2:?}"
    );

    // Case B: certified-error stagnation before max_sweeps = 10_000 on 3-asset problem
    // with unreachable 1e-30 tolerance.
    let cert_stagnation = json!({
        "scheme": "risk_budget",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [
            {"id": "a", "risk_budget": "0.3333333333"},
            {"id": "b", "risk_budget": "0.3333333333"},
            {"id": "c", "risk_budget": "0.3333333334"}
        ],
        "covariance": {
            "strategy_ids": ["a", "b", "c"],
            "column_ids": ["a", "b", "c"],
            "cutoff": "2025-01-03",
            "currency": "USD",
            "return_basis": "simple_total_return",
            "values": [
                [1.0, 0.2, 0.1],
                [0.2, 2.0, 0.3],
                [0.1, 0.3, 3.0]
            ],
            "horizon": "annual",
            "source": "sample"
        },
        "risk_budget_controls": {"tolerance": 1e-30, "max_sweeps": 10000}
    });
    let err_b = allocate_json(&cert_stagnation).expect_err("certified stagnation must fail");
    match err_b {
        Error::SolverExhausted {
            sweeps,
            max_sweeps: 10_000,
            ..
        } => {
            assert!(
                sweeps > 0 && sweeps < 10_000,
                "expected early stagnation with 0 < sweeps < 10_000, got sweeps={sweeps}"
            );
        }
        other => panic!("expected SolverExhausted with max_sweeps=10_000, got {other:?}"),
    }

    // Case C: true full exhaustion without early stagnation reports sweeps == max_sweeps == 2.
    let full_exhaustion = json!({
        "scheme": "risk_budget",
        "total_capital": "1000",
        "capital_decimal_places": 2,
        "strategies": [
            {"id": "a", "risk_budget": "0.1"},
            {"id": "b", "risk_budget": "0.9"}
        ],
        "covariance": {
            "strategy_ids": ["a", "b"],
            "column_ids": ["a", "b"],
            "cutoff": "2025-01-03",
            "currency": "USD",
            "return_basis": "simple_total_return",
            "values": [
                [1.0, -0.999999],
                [-0.999999, 1.0]
            ],
            "horizon": "annual",
            "source": "sample"
        },
        "risk_budget_controls": {"tolerance": 1e-12, "max_sweeps": 2}
    });
    let err_c = allocate_json(&full_exhaustion).expect_err("2 sweeps insufficient to converge");
    assert!(
        matches!(
            err_c,
            Error::SolverExhausted {
                sweeps: 2,
                max_sweeps: 2,
                ..
            }
        ),
        "expected sweeps == 2, max_sweeps == 2, got {err_c:?}"
    );
}
