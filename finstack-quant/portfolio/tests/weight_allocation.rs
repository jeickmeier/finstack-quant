//! Strategy-level allocation API tests.

use finstack_quant_portfolio::allocation::{WeightAllocationSpec, allocate_weights};
use serde_json::{Value, json};

/// Parse a JSON-literal spec, run the typed allocation, and return the result as JSON.
fn allocate(spec: &Value) -> finstack_quant_portfolio::Result<Value> {
    let spec: WeightAllocationSpec =
        serde_json::from_value(spec.clone()).expect("spec matches WeightAllocationSpec");
    let result = allocate_weights(&spec)?;
    Ok(serde_json::to_value(result).expect("serializable allocation result"))
}

#[test]
fn allocate_weights_supports_equal_fixed_and_inverse_volatility() {
    let equal = json!({
        "scheme": "equal",
        "total_capital": 1000.0,
        "strategies": [{"id": "value:1"}, {"id": "carry:1"}],
        "money_decimal_places": 2
    });
    let result = allocate(&equal).expect("equal allocation");
    assert_eq!(result["scheme"], "equal");
    assert!((result["allocations"][0]["weight"].as_f64().expect("weight") - 0.5).abs() < 1e-12);
    assert_eq!(result["allocations"][0]["capital"], 500.0);

    let fixed = json!({
        "scheme": "fixed",
        "total_capital": 1000.0,
        "strategies": [
            {"id": "value:1", "fixed_weight": 0.25},
            {"id": "carry:1", "fixed_weight": 0.75}
        ],
        "money_decimal_places": 2
    });
    let result = allocate(&fixed).expect("fixed allocation");
    assert!((result["allocations"][1]["weight"].as_f64().expect("weight") - 0.75).abs() < 1e-12);

    let inverse_vol = json!({
        "scheme": "inverse_volatility",
        "total_capital": 1000.0,
        "strategies": [
            {"id": "low_vol", "returns": [0.01, 0.02, 0.01, 0.02]},
            {"id": "high_vol", "returns": [0.05, -0.05, 0.05, -0.05]}
        ],
        "money_decimal_places": 2
    });
    let result = allocate(&inverse_vol).expect("inverse vol allocation");
    let low_weight = result["allocations"][0]["weight"]
        .as_f64()
        .expect("low weight");
    let high_weight = result["allocations"][1]["weight"]
        .as_f64()
        .expect("high weight");
    assert!(low_weight > high_weight);
    assert!((low_weight + high_weight - 1.0).abs() < 1e-12);
}

#[test]
fn allocate_weights_solves_diagonal_risk_budget() {
    let spec = json!({
        "scheme": "risk_budget",
        "total_capital": 1000.0,
        "strategies": [
            {"id": "value:1", "risk_budget": 0.25},
            {"id": "carry:1", "risk_budget": 0.75}
        ],
        "covariance": [[0.04, 0.0], [0.0, 0.01]],
        "money_decimal_places": 2
    });

    let result = allocate(&spec).expect("risk budget allocation");
    assert_eq!(result["scheme"], "risk_budget");
    let first = result["allocations"][0]["weight"]
        .as_f64()
        .expect("first weight");
    let second = result["allocations"][1]["weight"]
        .as_f64()
        .expect("second weight");
    let expected_first = 2.5 / (2.5 + 0.75_f64.sqrt() / 0.1);
    assert!((first - expected_first).abs() < 1e-8);
    assert!((second - (1.0 - expected_first)).abs() < 1e-8);
    assert!((result["diagnostics"]["weights_sum"].as_f64().expect("sum") - 1.0).abs() < 1e-12);
}

#[test]
fn allocate_weights_accepts_singular_psd_covariance() {
    let spec = json!({
        "scheme": "risk_budget",
        "total_capital": 1000.0,
        "strategies": [
            {"id": "higher_vol", "risk_budget": 0.5},
            {"id": "same_vol", "risk_budget": 0.5}
        ],
        "covariance": [[1.0, 1.0], [1.0, 1.0]],
        "money_decimal_places": 2
    });

    let result = allocate(&spec).expect("rank-one PSD covariance should be valid");
    assert!(
        (result["allocations"][0]["weight"]
            .as_f64()
            .expect("first weight")
            - 0.5)
            .abs()
            < 1e-8
    );
    assert!(
        (result["allocations"][1]["weight"]
            .as_f64()
            .expect("second weight")
            - 0.5)
            .abs()
            < 1e-8
    );
}

#[test]
fn risk_budget_accepts_rank_two_negative_equicorrelation() {
    let spec = json!({
        "scheme": "risk_budget",
        "total_capital": 1000.0,
        "strategies": [
            {"id": "a", "risk_budget": 0.5},
            {"id": "b", "risk_budget": 0.5},
            {"id": "c", "risk_budget": 0.0}
        ],
        "covariance": [[1.0, -0.5, -0.5], [-0.5, 1.0, -0.5], [-0.5, -0.5, 1.0]]
    });
    let result = allocate(&spec).expect("rank-two covariance with a full-rank active block");
    for (i, expected) in [500.0, 500.0, 0.0].into_iter().enumerate() {
        assert_eq!(result["allocations"][i]["capital"], expected);
    }
}

#[test]
fn risk_budget_rejects_indefinite_mixed_unit_covariance() {
    let spec = json!({
        "scheme": "risk_budget",
        "total_capital": 1_000.0,
        "strategies": [{"id": "index", "risk_budget": 0.5}, {"id": "rate", "risk_budget": 0.5}],
        "covariance": [[10_000.0, 0.02], [0.02, 1e-8]]
    });
    let error = allocate(&spec).expect_err("the implied correlation is two");
    assert!(error.to_string().contains("positive semi-definite"));
}

#[test]
fn allocate_weights_rejects_invalid_fixed_weights() {
    let spec = json!({
        "scheme": "fixed",
        "total_capital": 1000.0,
        "strategies": [
            {"id": "value:1", "fixed_weight": 0.25},
            {"id": "carry:1", "fixed_weight": 0.50}
        ]
    });

    let err = allocate(&spec).expect_err("fixed weights must sum to one");
    assert!(err.to_string().contains("sum"));
}

#[test]
fn single_strategy_inverse_volatility_does_not_require_returns() {
    let spec = json!({
        "scheme": "inverse_volatility",
        "total_capital": 1000.0,
        "strategies": [{"id": "only"}],
        "money_decimal_places": 2
    });

    let result = allocate(&spec).expect("single strategy inverse-vol");
    assert_eq!(result["allocations"][0]["weight"], 1.0);
    assert!(result["allocations"][0].get("volatility").is_none());
}

#[test]
fn single_strategy_risk_budget_still_validates_budget() {
    let missing = json!({
        "scheme": "risk_budget",
        "total_capital": 1000.0,
        "strategies": [{"id": "only"}],
        "covariance": [[0.04]]
    });
    let err = allocate(&missing).expect_err("missing risk budget");
    assert!(err.to_string().contains("risk_budget"));

    let wrong_sum = json!({
        "scheme": "risk_budget",
        "total_capital": 1000.0,
        "strategies": [{"id": "only", "risk_budget": 0.5}],
        "covariance": [[0.04]]
    });
    let err = allocate(&wrong_sum).expect_err("risk budget must sum to one");
    assert!(err.to_string().contains("sum"));
}

#[test]
fn capital_rounding_preserves_sign_and_budget_with_deterministic_ties() {
    for total_capital in [0.02_f64, -0.02, 0.0] {
        let spec = json!({
            "scheme": "equal",
            "total_capital": total_capital,
            "strategies": [{"id": "a"}, {"id": "b"}, {"id": "c"}, {"id": "d"}],
            "money_decimal_places": 2
        });
        let result: Value = allocate(&spec).expect("signed minor-unit allocation");
        let capitals: Vec<f64> = result["allocations"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["capital"].as_f64().unwrap())
            .collect();
        assert!(capitals.iter().all(|capital| capital.is_finite()));
        assert!(
            capitals
                .iter()
                .all(|capital| capital * total_capital >= 0.0)
        );
        assert!((capitals.iter().sum::<f64>() - total_capital).abs() < 1e-12);
        assert_eq!(
            capitals,
            vec![total_capital / 2.0, total_capital / 2.0, 0.0, 0.0]
        );
    }
}

#[test]
fn capital_rounding_assigns_largest_remainders_and_keeps_zero_weights_zero() {
    let spec = json!({
        "scheme": "fixed",
        "total_capital": 0.03,
        "strategies": [
            {"id": "a", "fixed_weight": 0.6},
            {"id": "b", "fixed_weight": 0.3},
            {"id": "c", "fixed_weight": 0.1},
            {"id": "zero", "fixed_weight": 0.0}
        ],
        "money_decimal_places": 2
    });
    let result: Value = allocate(&spec).expect("largest remainder allocation");
    let capitals: Vec<f64> = result["allocations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row["capital"].as_f64().unwrap())
        .collect();
    assert_eq!(capitals, vec![0.02, 0.01, 0.0, 0.0]);
}

#[test]
fn allocation_rejects_minor_unit_overflow_instead_of_serializing_null_capital() {
    let spec = json!({
        "scheme": "equal", "total_capital": 1e308,
        "strategies": [{"id": "only"}], "money_decimal_places": 2
    });
    let error =
        allocate(&spec).expect_err("finite capital with overflowing rounded minor units must fail");
    assert!(error.to_string().contains("finite minor units"));
}
