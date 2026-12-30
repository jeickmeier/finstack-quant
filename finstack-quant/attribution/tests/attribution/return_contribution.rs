//! Tests for the surrounding crate component and its documented behavior.
//!
use finstack_quant_attribution::{
    ReturnContributionResult, ReturnContributionSpec, attribute_return_contribution,
};
use finstack_quant_core::table::TableColumnData;
use serde_json::{Value, json};

fn attribute_return_contribution_json(spec_json: &str) -> finstack_quant_core::Result<String> {
    let spec: ReturnContributionSpec = serde_json::from_str(spec_json)
        .map_err(|err| finstack_quant_core::Error::Validation(err.to_string()))?;
    let result = attribute_return_contribution(&spec)?;
    serde_json::to_string(&result)
        .map_err(|err| finstack_quant_core::Error::Internal(err.to_string()))
}

#[test]
fn return_contribution_spec_validate_checks_invariants_without_running_attribution() {
    let valid: ReturnContributionSpec = serde_json::from_value(json!({
        "positions": [{"id": "A", "weight": 1.0, "return": 0.02}],
    }))
    .expect("valid spec shape");
    valid.validate().expect("valid spec passes validation");

    let mixed_benchmark: ReturnContributionSpec = serde_json::from_value(json!({
        "positions": [
            {"id": "A", "weight": 0.5, "return": 0.01, "benchmark_weight": 0.5, "benchmark_return": 0.01},
            {"id": "B", "weight": 0.5, "return": 0.02}
        ]
    }))
    .expect("parses");
    assert!(mixed_benchmark.validate().is_err());
}

#[test]
fn return_contribution_rejects_derived_numeric_overflow() {
    let cases = [
        json!({"positions": [{"id": "A", "weight": 1e308, "return": 2.0}]}),
        json!({"positions": [{"id": "A", "weight": 1.0, "return": 0.02}],
            "factors": [{"factor": "F", "exposure": 1e308, "factor_return": 2.0}]}),
        json!({"positions": [{"id": "A", "market_value": 1e308, "return": 0.02},
            {"id": "B", "market_value": 1e308, "return": 0.02}]}),
        json!({"positions": [{"id": "A", "weight": 1e308, "return": 0.0},
            {"id": "B", "weight": 1e308, "return": 0.0}]}),
        json!({"positions": [{"id": "A", "weight": 1.0, "return": 1e308},
            {"id": "B", "weight": 1.0, "return": 1e308}]}),
        json!({"positions": [{"id": "A", "weight": 1.0, "return": 1e308,
            "benchmark_weight": 1.0, "benchmark_return": -1e308}]}),
        json!({"positions": [{"id": "A", "weight": 1.0, "return": 0.02}],
            "factors": [{"factor": "F", "exposure": 1e308, "factor_return": 1.0},
                {"factor": "G", "exposure": 1e308, "factor_return": 1.0}]}),
        json!({"positions": [
            {"id": "A", "weight": 1.0, "return": 1e308, "groups": {"sector": "positive"}},
            {"id": "B", "weight": 1.0, "return": -1e308, "groups": {"sector": "negative"}},
            {"id": "C", "weight": 1.0, "return": 1e308, "groups": {"sector": "positive"}},
            {"id": "D", "weight": 1.0, "return": -1e308, "groups": {"sector": "negative"}}
        ]}),
    ];
    for spec in cases {
        let spec_json = spec.to_string();
        let error = attribute_return_contribution_json(&spec_json)
            .expect_err("derived non-finite quantities must be rejected");
        assert!(matches!(error, finstack_quant_core::Error::Validation(_)));
        assert!(error.to_string().contains("finite"), "{error}");
    }
}

#[test]
fn return_contribution_large_finite_results_roundtrip() {
    let spec = json!({
        "positions": [{"id": "A", "weight": 1e100, "return": 1e-100}],
        "factors": [{"factor": "F", "exposure": 1e100, "factor_return": 1e-100}],
    });
    let output = attribute_return_contribution_json(&spec.to_string()).expect("finite results");
    let result: ReturnContributionResult = serde_json::from_str(&output).expect("result roundtrip");
    assert!((result.portfolio_return - 1.0).abs() < 1e-12);
    assert!(
        result
            .specific_return
            .is_some_and(|value| value.abs() < 1e-12)
    );
    assert_eq!(result.instrument_contribution[0].weight, 1e100);
}

#[test]
fn return_contribution_groups_factors_and_brinson_reconcile() {
    let spec = json!({
        "weighting": "gross",
        "positions": [
            {
                "id": "AAPL.XNAS",
                "market_value": 9000.0,
                "return": 0.012,
                "groups": {"sector": "tech", "strategy": "value:1"},
                "benchmark_weight": 0.85,
                "benchmark_return": 0.010
            },
            {
                "id": "XOM.XNYS",
                "market_value": 1000.0,
                "return": -0.004,
                "groups": {"sector": "energy"},
                "benchmark_weight": 0.15,
                "benchmark_return": -0.002
            }
        ],
        "factors": [
            {"factor": "value", "exposure": 0.10, "factor_return": 0.02}
        ]
    });

    let out = attribute_return_contribution_json(&spec.to_string()).expect("valid spec");
    let result: Value = serde_json::from_str(&out).expect("json result");

    assert!(
        (result["portfolio_return"]
            .as_f64()
            .expect("portfolio_return")
            - 0.0104)
            .abs()
            < 1e-12
    );
    assert_eq!(result["instrument_contribution"][0]["id"], "AAPL.XNAS");
    assert!(
        (result["instrument_contribution"][0]["weight"]
            .as_f64()
            .expect("weight")
            - 0.9)
            .abs()
            < 1e-12
    );
    let sector_rows = result["group_contribution"]["sector"]
        .as_array()
        .expect("sector rows");
    let tech = sector_rows
        .iter()
        .find(|row| row["key"] == "tech")
        .expect("tech sector");
    assert!((tech["contribution"].as_f64().expect("tech contribution") - 0.0108).abs() < 1e-12);
    let strategy_rows = result["group_contribution"]["strategy"]
        .as_array()
        .expect("strategy rows");
    assert!(strategy_rows.iter().any(|row| row["key"] == "unknown"));
    assert!(
        (result["factor_contribution"][0]["contribution"]
            .as_f64()
            .expect("factor contribution")
            - 0.002)
            .abs()
            < 1e-12
    );

    let relative = &result["benchmark_relative"];
    assert!(!relative.is_null());
    // Audit fix: the Brinson output must record which group dimension the
    // decomposition collapsed to (multi-dimensional inputs pick one).
    assert_eq!(
        relative["group_dimension"], "sector",
        "benchmark_relative must record the Brinson group dimension"
    );
    let active = relative["active_return"].as_f64().expect("active_return");
    // Gross 90/10 book versus 85/15 benchmark. The active 22 bp
    // comprise allocation 6 bp, selection 14 bp and interaction 2 bp.
    assert!((active - 0.0022).abs() < 1e-12);
    for (field, expected) in [
        ("allocation_effect", 0.0006),
        ("selection_effect", 0.0014),
        ("interaction_effect", 0.0002),
    ] {
        assert!(
            (relative[field].as_f64().unwrap() - expected).abs() < 1e-12,
            "{field}"
        );
    }
    assert!(relative["residual"].as_f64().expect("residual").abs() < 1e-12);
}

/// Audit fix (B1): gross weighting is w_i = MV_i / Σ|MV_j| — the numerator
/// keeps its sign; only the denominator is absolute. A short position that
/// gains 5% must contribute negatively. The old code took `.abs()` in the
/// numerator, flipping every short's weight (and contribution) positive.
///
/// `weighting` is omitted so the serde default (`gross`) path is exercised.
#[test]
fn return_contribution_gross_weighting_keeps_short_sign() {
    let spec = json!({
        "positions": [
            {"id": "LONG", "market_value": 100.0, "return": 0.05},
            {"id": "SHORT", "market_value": -100.0, "return": 0.05}
        ]
    });

    let out = attribute_return_contribution_json(&spec.to_string()).expect("valid spec");
    let result: Value = serde_json::from_str(&out).expect("json result");

    // +0.5 * 0.05 + (-0.5) * 0.05 == exactly 0.0.
    assert_eq!(
        result["portfolio_return"]
            .as_f64()
            .expect("portfolio_return"),
        0.0,
        "long +5% and short +5% at equal gross MV must net to exactly zero"
    );
    let short = result["instrument_contribution"]
        .as_array()
        .expect("instrument rows")
        .iter()
        .find(|row| row["id"] == "SHORT")
        .expect("SHORT row");
    assert_eq!(
        short["weight"].as_f64().expect("weight"),
        -0.5,
        "short gross weight must keep the sign of its market value"
    );
    assert_eq!(
        short["contribution"].as_f64().expect("contribution"),
        -0.025,
        "short contribution must be negative when the shorted asset rallies"
    );
}

#[test]
fn return_contribution_rejects_mixed_benchmark_fields() {
    let spec = json!({
        "positions": [
            {"id": "A", "weight": 0.5, "return": 0.01, "benchmark_weight": 0.5, "benchmark_return": 0.01},
            {"id": "B", "weight": 0.5, "return": 0.02}
        ]
    });

    let err =
        attribute_return_contribution_json(&spec.to_string()).expect_err("mixed benchmark fields");
    assert!(err.to_string().contains("benchmark"));
}

#[test]
fn return_contribution_rejects_zero_portfolio_weight_for_benchmark_relative() {
    let spec = json!({
        "weighting": "gross",
        "positions": [
            {"id": "A", "market_value": 0.0, "return": 0.01, "benchmark_weight": 1.0, "benchmark_return": 0.01}
        ]
    });

    // An all-zero book has no market-value weights at all, so it is rejected
    // before benchmark-relative weights are considered.
    let err = attribute_return_contribution_json(&spec.to_string())
        .expect_err("benchmark-relative attribution requires normalized portfolio weights");
    assert!(err.to_string().contains("all zero"), "{err}");
}

/// Audit fix: `net_market_value` weighting on a near-flat long/short book
/// produces highly leveraged weights (tiny denominator). The result must
/// carry a warning so the consumer knows the weights are leveraged rather
/// than discovering it from a 2000× contribution row.
#[test]
fn return_contribution_warns_on_near_zero_net_market_value() {
    let spec = json!({
        "weighting": "net_market_value",
        "positions": [
            {"id": "LONG", "market_value": 1000.0, "return": 0.01},
            {"id": "SHORT", "market_value": -999.5, "return": 0.02}
        ]
    });

    let out = attribute_return_contribution_json(&spec.to_string()).expect("valid spec");
    let result: Value = serde_json::from_str(&out).expect("json result");

    let warnings = result["warnings"].as_array().expect("warnings array");
    assert!(
        warnings
            .iter()
            .any(|w| w.as_str().is_some_and(|s| s.contains("net market value"))),
        "near-zero net MV must produce a leveraged-weights warning; got {warnings:?}"
    );
}

/// Audit fix (Mo4): explicit-weight mode without a benchmark never checked
/// Σw. A weight sum away from 1.0 is legitimate (leveraged or partially
/// invested books), so it must warn — not error — so consumers know the
/// contributions are on a non-unit weight basis.
#[test]
fn return_contribution_warns_on_explicit_weights_not_summing_to_one() {
    let spec = json!({
        "positions": [
            {"id": "A", "weight": 0.5, "return": 0.01},
            {"id": "B", "weight": 0.3, "return": 0.02}
        ]
    });

    let out = attribute_return_contribution_json(&spec.to_string()).expect("valid spec");
    let result: Value = serde_json::from_str(&out).expect("json result");

    let warnings = result["warnings"].as_array().expect("warnings array");
    assert!(
        warnings
            .iter()
            .any(|w| w.as_str().is_some_and(|s| s.contains("weights"))),
        "explicit weights summing to 0.8 without a benchmark must warn; got {warnings:?}"
    );
}

/// The Σw warning must NOT fire for a fully-invested explicit-weight book.
#[test]
fn return_contribution_no_warning_for_unit_sum_explicit_weights() {
    let spec = json!({
        "positions": [
            {"id": "A", "weight": 0.5, "return": 0.01},
            {"id": "B", "weight": 0.5, "return": 0.02}
        ]
    });

    let out = attribute_return_contribution_json(&spec.to_string()).expect("valid spec");
    let result: Value = serde_json::from_str(&out).expect("json result");
    assert!(
        result.get("warnings").is_none(),
        "unit-sum explicit weights must not warn; got {:?}",
        result["warnings"]
    );
}

/// Audit fix (Mo2): when factor rows are supplied, the result must carry the
/// idiosyncratic residual `specific_return = portfolio_return − Σ factor
/// contributions`, so factor attributions reconcile to the total.
#[test]
fn return_contribution_reports_specific_return_with_factors() {
    let spec = json!({
        "positions": [
            {"id": "A", "weight": 1.0, "return": 0.015}
        ],
        "factors": [
            {"factor": "value", "exposure": 0.5, "factor_return": 0.02}
        ]
    });

    let out = attribute_return_contribution_json(&spec.to_string()).expect("valid spec");
    let result: Value = serde_json::from_str(&out).expect("json result");

    let specific = result["specific_return"]
        .as_f64()
        .expect("specific_return must be present when factors are supplied");
    // 0.015 - 0.5 * 0.02 = 0.005
    assert!((specific - 0.005).abs() < 1e-12, "specific: {specific}");
}

/// `specific_return` is meaningless without factor rows: the field must be
/// omitted from the JSON entirely (additive schema).
#[test]
fn return_contribution_omits_specific_return_without_factors() {
    let spec = json!({
        "positions": [
            {"id": "A", "weight": 1.0, "return": 0.015}
        ]
    });

    let out = attribute_return_contribution_json(&spec.to_string()).expect("valid spec");
    let result: Value = serde_json::from_str(&out).expect("json result");
    assert!(
        result.get("specific_return").is_none(),
        "specific_return must be omitted when no factors are supplied; got {:?}",
        result["specific_return"]
    );
}

/// Audit fix (M3): Brinson-Fachler groups absent from one side must use the
/// standard degenerate-group conventions (Bacon, *Practical Portfolio
/// Performance Measurement and Attribution*, 2e, Ch. 5): when `w_b = 0` the
/// benchmark group return defaults to the total benchmark return; when
/// `w_p = 0` the portfolio group return defaults to the benchmark group
/// return. The old code forced both to 0.0, which preserved the active total
/// but mislabelled allocation vs selection vs interaction.
///
/// Portfolio: tech 60% @ +10%, cashlike 40% @ 0%.
/// Benchmark: tech 80% @ +10%, energy 20% @ +10% (R_b = +10%).
/// Under the conventions every group's benchmark-relative return spread and
/// allocation spread is zero except cashlike's, so the whole −4% active
/// return is pure interaction (underweighting nothing, holding cash the
/// benchmark does not).
#[test]
fn return_contribution_brinson_degenerate_groups_use_standard_conventions() {
    let spec = json!({
        "positions": [
            {
                "id": "TECH",
                "weight": 0.6,
                "return": 0.10,
                "groups": {"sector": "tech"},
                "benchmark_weight": 0.8,
                "benchmark_return": 0.10
            },
            {
                "id": "CASH",
                "weight": 0.4,
                "return": 0.0,
                "groups": {"sector": "cashlike"},
                "benchmark_weight": 0.0,
                "benchmark_return": 0.0
            },
            {
                "id": "ENERGY",
                "weight": 0.0,
                "return": 0.0,
                "groups": {"sector": "energy"},
                "benchmark_weight": 0.2,
                "benchmark_return": 0.10
            }
        ]
    });

    let out = attribute_return_contribution_json(&spec.to_string()).expect("valid spec");
    let result: Value = serde_json::from_str(&out).expect("json result");

    let relative = &result["benchmark_relative"];
    let active = relative["active_return"].as_f64().expect("active_return");
    let allocation = relative["allocation_effect"].as_f64().expect("allocation");
    let selection = relative["selection_effect"].as_f64().expect("selection");
    let interaction = relative["interaction_effect"]
        .as_f64()
        .expect("interaction");
    let residual = relative["residual"].as_f64().expect("residual");

    assert!((active - (-0.04)).abs() < 1e-12, "active: {active}");
    assert!(allocation.abs() < 1e-12, "allocation: {allocation}");
    assert!(selection.abs() < 1e-12, "selection: {selection}");
    assert!(
        (interaction - (-0.04)).abs() < 1e-12,
        "interaction: {interaction}"
    );
    assert!(residual.abs() < 1e-12);

    let warnings = result["warnings"].as_array().expect("warnings array");
    assert!(
        warnings.iter().any(|w| w
            .as_str()
            .is_some_and(|s| s.contains("benchmark group return"))),
        "degenerate-group substitution must be surfaced as a warning; got {warnings:?}"
    );
}

/// Audit fix (M6): an exactly-flat net-MV book has no defined net weights.
/// The old code silently returned all-zero weights, making a real long/short
/// P&L day indistinguishable from a flat book. It must fail loud instead.
#[test]
fn return_contribution_rejects_exactly_flat_net_market_value_book() {
    let spec = json!({
        "weighting": "net_market_value",
        "positions": [
            {"id": "LONG", "market_value": 100.0, "return": 0.05},
            {"id": "SHORT", "market_value": -100.0, "return": -0.03}
        ]
    });

    let err = attribute_return_contribution_json(&spec.to_string())
        .expect_err("exactly-flat net-MV book must be rejected, not zeroed");
    let message = err.to_string();
    assert!(
        message.contains("net market value"),
        "error must name the flat net-market-value condition; got: {message}"
    );
    assert!(
        message.contains("gross"),
        "error must suggest gross weighting; got: {message}"
    );
}

/// The warning must NOT fire for an ordinary net book — the field is then
/// omitted from the JSON entirely (additive schema).
#[test]
fn return_contribution_no_warning_for_ordinary_net_book() {
    let spec = json!({
        "weighting": "net_market_value",
        "positions": [
            {"id": "A", "market_value": 6000.0, "return": 0.01},
            {"id": "B", "market_value": 4000.0, "return": 0.02}
        ]
    });

    let out = attribute_return_contribution_json(&spec.to_string()).expect("valid spec");
    let result: Value = serde_json::from_str(&out).expect("json result");
    assert!(
        result.get("warnings").is_none(),
        "ordinary net book must not carry warnings; got {:?}",
        result["warnings"]
    );
}

#[test]
fn brinson_rejects_offsetting_group_with_nonzero_contribution() {
    for side in ["portfolio", "benchmark"] {
        let mut positions = json!([
            {"id": "LONG", "weight": 0.5, "return": 0.1, "groups": {"sector": "tech"}, "benchmark_weight": 0.5, "benchmark_return": 0.0},
            {"id": "SHORT", "weight": -0.5, "return": 0.0, "groups": {"sector": "tech"}, "benchmark_weight": 0.5, "benchmark_return": 0.0}
        ]);
        if side == "benchmark" {
            positions[1]["weight"] = json!(0.5);
            positions[1]["benchmark_weight"] = json!(-0.5);
            positions[0]["benchmark_return"] = json!(0.1);
        }
        positions.as_array_mut().unwrap().push(json!({"id": "ANCHOR", "weight": if side == "portfolio" { 1.0 } else { 0.0 }, "return": 0.0, "groups": {"sector": "cash"}, "benchmark_weight": if side == "benchmark" { 1.0 } else { 0.0 }, "benchmark_return": 0.0}));
        let spec = json!({"positions": positions});
        let error = attribute_return_contribution_json(&spec.to_string()).unwrap_err();
        assert!(
            error
                .to_string()
                .contains(&format!("zero net {side} weight")),
            "{error}"
        );
    }
}

#[test]
fn return_contribution_group_table_preserves_order_and_nulls() {
    let mut result: ReturnContributionResult = serde_json::from_value(json!({
        "portfolio_return": 0.30,
        "instrument_contribution": [],
        "group_contribution": {
            "zeta": [
                {"key": "later", "contribution": 0.2},
                {"key": "earlier", "contribution": 0.3}
            ],
            "alpha": [{"key": "first", "contribution": 0.1}]
        },
        "factor_contribution": [],
        "benchmark_relative": null
    }))
    .expect("valid return contribution result");
    result
        .group_contribution
        .get_mut("zeta")
        .expect("zeta buckets")[0]
        .contribution = f64::NAN;

    let table = result.to_group_table().expect("valid group table");
    assert_eq!(table.get_row_count(), 3);
    assert_eq!(
        table
            .get_columns()
            .iter()
            .map(|column| column.name.as_str())
            .collect::<Vec<_>>(),
        ["dimension", "key", "contribution"]
    );
    assert_eq!(
        table.get_columns()[0].data,
        TableColumnData::NullableString(vec![
            Some("alpha".into()),
            Some("zeta".into()),
            Some("zeta".into())
        ])
    );
    assert_eq!(
        table.get_columns()[1].data,
        TableColumnData::NullableString(vec![
            Some("first".into()),
            Some("later".into()),
            Some("earlier".into())
        ])
    );
    assert_eq!(
        table.get_columns()[2].data,
        TableColumnData::NullableFloat64(vec![Some(0.1), None, Some(0.3)])
    );

    result.group_contribution.clear();
    let empty = result.to_group_table().expect("valid empty group table");
    assert_eq!(empty.get_row_count(), 0);
    assert_eq!(
        empty.get_columns()[0].data,
        TableColumnData::NullableString(vec![])
    );
    assert_eq!(
        empty.get_columns()[1].data,
        TableColumnData::NullableString(vec![])
    );
    assert_eq!(
        empty.get_columns()[2].data,
        TableColumnData::NullableFloat64(vec![])
    );
}

/// Audit 2026-12-06 Q8 (decision D6) and return-contribution validation gaps.
#[test]
fn return_contribution_rejects_ill_defined_books() {
    let run = |spec: Value| {
        let spec: ReturnContributionSpec = serde_json::from_value(spec).expect("spec shape");
        attribute_return_contribution(&spec)
    };
    // Long 40 at +10% and short −100 at −5% earn +9, but the net market value
    // is −60: net-MV weights would report −15%.
    let net_short = run(json!({
        "weighting": "net_market_value",
        "positions": [
            {"id": "LONG", "market_value": 40.0, "return": 0.10},
            {"id": "SHORT", "market_value": -100.0, "return": -0.05}
        ]
    }));
    let error = net_short.expect_err("a net-short book has no net-MV weights");
    assert!(error.to_string().contains("negative"), "{error}");

    // The same book under gross weighting is fine: 40·0.10/140 + (−100)(−0.05)/140.
    let gross = run(json!({
        "positions": [
            {"id": "LONG", "market_value": 40.0, "return": 0.10},
            {"id": "SHORT", "market_value": -100.0, "return": -0.05}
        ]
    }))
    .expect("gross weighting");
    assert!((gross.portfolio_return - 0.06428571428571428).abs() < 1e-12);

    let duplicate = run(json!({
        "positions": [
            {"id": "A", "weight": 0.5, "return": 0.01},
            {"id": "A", "weight": 0.5, "return": 0.02}
        ]
    }));
    assert!(
        duplicate
            .expect_err("duplicate ids")
            .to_string()
            .contains("more than once")
    );

    let all_zero = run(json!({
        "positions": [
            {"id": "A", "market_value": 0.0, "return": 0.01},
            {"id": "B", "market_value": 0.0, "return": 0.02}
        ]
    }));
    assert!(
        all_zero
            .expect_err("all-zero book")
            .to_string()
            .contains("all zero")
    );
}

/// A weighting mode normalizes market values. With explicit weights it would
/// have no effect, so naming one is an error rather than silently ignored;
/// omitting it is accepted.
#[test]
fn return_contribution_rejects_a_weighting_mode_with_explicit_weights() {
    let weighted = |weighting: Option<&str>| {
        let mut spec = json!({
            "positions": [
                {"id": "A", "weight": 0.6, "return": 0.01},
                {"id": "B", "weight": 0.4, "return": 0.02}
            ]
        });
        if let Some(weighting) = weighting {
            spec["weighting"] = json!(weighting);
        }
        attribute_return_contribution_json(&spec.to_string())
    };
    weighted(None).expect("explicit weights take no weighting mode");
    for mode in ["gross", "net_market_value"] {
        let error = weighted(Some(mode)).expect_err("a weighting mode with explicit weights");
        assert!(error.to_string().contains("explicit weights"), "{error}");
    }
}

/// `"unknown"` names the bucket of positions missing a group dimension. A
/// supplied key of that name would silently merge with it, so it is rejected.
#[test]
fn return_contribution_reserves_the_unknown_group_key() {
    let spec = json!({
        "positions": [
            {"id": "A", "weight": 0.5, "return": 0.01, "groups": {"sector": "unknown"}},
            {"id": "B", "weight": 0.5, "return": 0.02}
        ]
    });
    let error =
        attribute_return_contribution_json(&spec.to_string()).expect_err("the reserved group key");
    assert!(error.to_string().contains("reserved"), "{error}");
}

#[test]
fn brinson_fachler_exact_matches_reference_example_and_validation_rules() {
    use finstack_quant_attribution::{BrinsonGroupInput, brinson_fachler_exact, project_rational};
    use rust_decimal::Decimal;

    // Exact Brinson-Fachler -110 bp reference: -10 bp allocation, -160 bp selection, +60 bp interaction.
    let reference = brinson_fachler_exact(&[
        BrinsonGroupInput {
            label: "Equities".into(),
            portfolio_weight: Decimal::new(7, 1),
            benchmark_weight: Decimal::new(5, 1),
            portfolio_return: Some(0.044),
            benchmark_return: Some(0.045),
        },
        BrinsonGroupInput {
            label: "Bonds".into(),
            portfolio_weight: Decimal::new(3, 1),
            benchmark_weight: Decimal::new(5, 1),
            portfolio_return: Some(0.019),
            benchmark_return: Some(0.050),
        },
    ])
    .expect("reference inputs");
    let alloc = project_rational(&reference.total_allocation, "alloc").unwrap();
    let sel = project_rational(&reference.total_selection, "sel").unwrap();
    let inter = project_rational(&reference.total_interaction, "inter").unwrap();
    let active = project_rational(&reference.active_return, "active").unwrap();
    assert!((alloc - (-0.0010)).abs() < 1e-15, "alloc={alloc}");
    assert!((sel - (-0.0160)).abs() < 1e-15, "sel={sel}");
    assert!((inter - 0.0060).abs() < 1e-15, "inter={inter}");
    assert!((active - (-0.0110)).abs() < 1e-15, "active={active}");

    // Reject approximate weights such as 1.0000005.
    let approx = brinson_fachler_exact(&[BrinsonGroupInput {
        label: "A".into(),
        portfolio_weight: Decimal::new(10_000_005, 7),
        benchmark_weight: Decimal::ONE,
        portfolio_return: Some(0.20),
        benchmark_return: Some(0.20),
    }]);
    assert!(approx.is_err());

    // Single-period arithmetic admits returns <= -1.0, absent sides, both-absent, and signed weights.
    let edge = brinson_fachler_exact(&[
        BrinsonGroupInput {
            label: "PortOnly".into(),
            portfolio_weight: Decimal::new(12, 1),
            benchmark_weight: Decimal::ZERO,
            portfolio_return: Some(-1.2),
            benchmark_return: None,
        },
        BrinsonGroupInput {
            label: "BenchOnly".into(),
            portfolio_weight: Decimal::ZERO,
            benchmark_weight: Decimal::new(10, 1),
            portfolio_return: None,
            benchmark_return: Some(0.05),
        },
        BrinsonGroupInput {
            label: "Short".into(),
            portfolio_weight: Decimal::new(-2, 1),
            benchmark_weight: Decimal::ZERO,
            portfolio_return: Some(0.10),
            benchmark_return: None,
        },
        BrinsonGroupInput {
            label: "Empty".into(),
            portfolio_weight: Decimal::ZERO,
            benchmark_weight: Decimal::ZERO,
            portfolio_return: None,
            benchmark_return: None,
        },
    ])
    .expect("single-period <= -1, absent, and signed weights allowed");
    assert_eq!(
        project_rational(&edge.groups[3].total, "empty").unwrap(),
        0.0
    );
    assert_eq!(
        project_rational(&edge.groups[0].allocation, "port_only_alloc").unwrap(),
        0.0
    );
    assert_eq!(
        project_rational(&edge.groups[1].selection, "bench_only_sel").unwrap(),
        0.0
    );

    // Zero-weight side supplying a return is rejected.
    let bad_zero = brinson_fachler_exact(&[BrinsonGroupInput {
        label: "A".into(),
        portfolio_weight: Decimal::ONE,
        benchmark_weight: Decimal::ONE,
        portfolio_return: Some(0.01),
        benchmark_return: Some(0.01),
    }]);
    assert!(bad_zero.is_ok());
    let reject_ret = brinson_fachler_exact(&[
        BrinsonGroupInput {
            label: "A".into(),
            portfolio_weight: Decimal::ZERO,
            benchmark_weight: Decimal::ONE,
            portfolio_return: Some(0.01),
            benchmark_return: Some(0.01),
        },
        BrinsonGroupInput {
            label: "B".into(),
            portfolio_weight: Decimal::ONE,
            benchmark_weight: Decimal::ZERO,
            portfolio_return: Some(0.02),
            benchmark_return: None,
        },
    ]);
    assert!(reject_ret.is_err());
}
