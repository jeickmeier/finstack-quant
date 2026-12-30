use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::Date;
use finstack_quant_core::wire::DecimalWire;
use finstack_quant_portfolio::attribution::{AttributionPeriodConfig, ReportingBasis};
use finstack_quant_portfolio::grid_attribution::{
    GridAttributionResult, GridCarinoLinkedResult, GridPosition, grid_attribution, grid_carino_link,
};
use rust_decimal::Decimal;
use time::macros::date;

fn basis() -> ReportingBasis {
    ReportingBasis {
        portfolio_series_id: "PORT".into(),
        benchmark_series_id: "BENCH".into(),
        return_policy: "total_return".into(),
        valuation: "eod".into(),
        fx: "USD".into(),
        fees: "gross".into(),
    }
}

fn cfg(start: Date, end: Date) -> AttributionPeriodConfig {
    AttributionPeriodConfig {
        start,
        end,
        currency: Currency::USD,
        basis: basis(),
    }
}

fn pos(cell: &str, sector: &str, weight: &str, total_return: f64) -> GridPosition {
    GridPosition {
        cell: cell.into(),
        sector: sector.into(),
        weight: DecimalWire(Decimal::from_str_exact(weight).expect("exact decimal")),
        total_return,
    }
}

fn close(actual: f64, expected: f64, tol: f64, label: &str) {
    assert!(
        (actual - expected).abs() < tol,
        "{label}: got {actual}, expected {expected} (tol {tol})"
    );
}

#[test]
fn grid_attribution_matches_hand_derived_values() {
    let portfolio = vec![
        pos("0.0-3.0", "GOVT", "0.20", 0.012),
        pos("0.0-3.0", "CORP", "0.20", 0.025),
        pos("3.0-6.0", "GOVT", "0.30", 0.028),
        pos("3.0-6.0", "CORP", "0.30", 0.045),
    ];
    let benchmark = vec![
        pos("0.0-3.0", "GOVT", "0.30", 0.010),
        pos("0.0-3.0", "CORP", "0.20", 0.020),
        pos("3.0-6.0", "GOVT", "0.25", 0.030),
        pos("3.0-6.0", "CORP", "0.25", 0.040),
    ];
    let r = grid_attribution(
        &portfolio,
        &benchmark,
        &cfg(date!(2025 - 01 - 01), date!(2025 - 04 - 01)),
    )
    .expect("valid hand-derived inputs");
    let c = |a: f64, b: f64| assert!((a - b).abs() < 1e-12, "{a} vs {b}");
    c(r.portfolio_return, 0.0293);
    c(r.benchmark_return, 0.0245);
    c(r.active_return, 0.0048);
    c(r.total_curve, 0.0021);
    c(r.total_sector, 0.0004);
    c(r.total_selection, 0.0023);
    c(r.curve_effects[0].curve_effect, 0.00105);
    c(r.curve_effects[1].curve_effect, 0.00105);
    c(
        r.total_curve + r.total_sector + r.total_selection,
        r.active_return,
    );

    let sum_curve: f64 = r.curve_effects.iter().map(|e| e.curve_effect).sum();
    let sum_sector: f64 = r.sector_effects.iter().map(|e| e.allocation_effect).sum();
    let sum_selection: f64 = r.sector_effects.iter().map(|e| e.selection_effect).sum();
    assert!((r.total_curve - sum_curve).abs() < 1e-15);
    assert!((r.total_sector - sum_sector).abs() < 1e-15);
    assert!((r.total_selection - sum_selection).abs() < 1e-15);
}

#[test]
fn out_of_benchmark_cell_flows_to_curve_with_zero_selection() {
    let portfolio = vec![
        pos("A", "GOVT", "0.5", 0.02),
        pos("B", "IG", "0.3", 0.01),
        pos("B", "HY", "0.2", 0.06),
    ];
    let benchmark = vec![pos("A", "GOVT", "1.0", 0.01)];

    let r = grid_attribution(
        &portfolio,
        &benchmark,
        &cfg(date!(2025 - 01 - 01), date!(2025 - 04 - 01)),
    )
    .expect("valid inputs");
    close(
        r.total_curve + r.total_sector + r.total_selection,
        r.active_return,
        1e-12,
        "reconcile",
    );

    let cell_b = r
        .curve_effects
        .iter()
        .find(|e| e.cell == "B")
        .expect("cell B");
    close(cell_b.benchmark_weight, 0.0, 1e-15, "cell B bw");
    close(cell_b.benchmark_cell_return, 0.03, 1e-12, "cell B r_t^B");
    close(cell_b.curve_effect, 0.01, 1e-12, "cell B curve");

    for sector in ["IG", "HY"] {
        let row = r
            .sector_effects
            .iter()
            .find(|e| e.cell == "B" && e.sector == sector)
            .expect("sector entry");
        close(row.selection_effect, 0.0, 1e-15, "selection");
        close(row.allocation_effect, 0.0, 1e-15, "allocation");
    }
}

#[test]
fn portfolio_only_sector_in_benchmark_present_cell_pins_allocation_and_selection() {
    let portfolio = vec![pos("A", "GOVT", "0.6", 0.01), pos("A", "HY", "0.4", 0.05)];
    let benchmark = vec![pos("A", "GOVT", "1.0", 0.012)];
    let r = grid_attribution(
        &portfolio,
        &benchmark,
        &cfg(date!(2025 - 01 - 01), date!(2025 - 04 - 01)),
    )
    .expect("valid inputs");
    let hy = r
        .sector_effects
        .iter()
        .find(|e| e.cell == "A" && e.sector == "HY")
        .expect("A/HY");
    close(hy.selection_effect, 0.0, 1e-15, "selection");
    close(hy.allocation_effect, 0.0152, 1e-12, "allocation");
    close(
        r.total_curve + r.total_sector + r.total_selection,
        r.active_return,
        1e-12,
        "reconcile",
    );
}

#[test]
fn ordering_is_first_appearance_portfolio_before_benchmark_only() {
    let portfolio = vec![
        pos("X", "S1", "0.3", 0.01),
        pos("X", "S2", "0.2", 0.02),
        pos("Y", "S1", "0.5", 0.03),
    ];
    let benchmark = vec![
        pos("X", "S1", "0.35", 0.015),
        pos("X", "S9", "0.05", 0.025),
        pos("Z", "S3", "0.6", 0.035),
    ];
    let r = grid_attribution(
        &portfolio,
        &benchmark,
        &cfg(date!(2025 - 01 - 01), date!(2025 - 04 - 01)),
    )
    .expect("valid ordering fixture");
    let cell_labels: Vec<&str> = r.curve_effects.iter().map(|e| e.cell.as_str()).collect();
    assert_eq!(cell_labels, vec!["X", "Y", "Z"]);
    let sector_labels: Vec<(&str, &str)> = r
        .sector_effects
        .iter()
        .map(|e| (e.cell.as_str(), e.sector.as_str()))
        .collect();
    assert_eq!(
        sector_labels,
        vec![
            ("X", "S1"),
            ("X", "S2"),
            ("X", "S9"),
            ("Y", "S1"),
            ("Z", "S3")
        ]
    );
}

#[test]
fn zero_and_near_zero_net_weight_buckets_fail_closed() {
    let c = cfg(date!(2025 - 01 - 01), date!(2025 - 04 - 01));
    let portfolio_zero_cell = vec![
        pos("A", "GOVT", "0.5", 0.01),
        pos("A", "CORP", "-0.5", 0.02),
        pos("B", "X", "1.0", 0.03),
    ];
    let benchmark_b = vec![pos("B", "X", "1.0", 0.025)];
    let err = grid_attribution(&portfolio_zero_cell, &benchmark_b, &c).expect_err("cell nets to 0");
    assert!(err.to_string().contains("bucket 'A'"));

    let portfolio_zero_bucket = vec![
        pos("0.0-3.0", "GOVT", "0.5", 0.01),
        pos("0.0-3.0", "GOVT", "-0.5", 0.02),
        pos("0.0-3.0", "CORP", "1.0", 0.03),
    ];
    let benchmark_c = vec![pos("0.0-3.0", "CORP", "1.0", 0.025)];
    let err =
        grid_attribution(&portfolio_zero_bucket, &benchmark_c, &c).expect_err("bucket nets to 0");
    assert!(err.to_string().contains("0.0-3.0") && err.to_string().contains("GOVT"));

    let near_port = vec![
        pos("X", "GOVT", "0.5", 0.018),
        pos("Y", "GOVT", "0.5", 0.02),
    ];
    let near_bench = vec![
        pos("X", "GOVT", "0.5", 0.02),
        pos("X", "CORP", "-0.49999999", 0.01),
        pos("Y", "GOVT", "0.99999999", 0.015),
    ];
    let err = grid_attribution(&near_port, &near_bench, &c).expect_err("ratio ~1e-8 fails closed");
    assert!(err.to_string().contains("bucket 'X'"));
}

#[test]
fn net_short_bucket_is_attributed_not_zeroed() {
    let portfolio = vec![
        pos("A", "CORE", "1.2", 0.02),
        pos("A", "SHORT", "-0.2", 0.05),
    ];
    let benchmark = vec![
        pos("A", "CORE", "0.9", 0.015),
        pos("A", "SHORT", "0.1", 0.04),
    ];
    let r = grid_attribution(
        &portfolio,
        &benchmark,
        &cfg(date!(2025 - 01 - 01), date!(2025 - 04 - 01)),
    )
    .expect("net-short is legal");
    let short_row = r
        .sector_effects
        .iter()
        .find(|e| e.cell == "A" && e.sector == "SHORT")
        .expect("SHORT entry");
    close(short_row.allocation_effect, -0.00675, 1e-12, "SHORT alloc");
    close(short_row.selection_effect, -0.002, 1e-12, "SHORT sel");
    close(
        r.total_curve + r.total_sector + r.total_selection,
        r.active_return,
        1e-12,
        "reconcile",
    );
}

#[test]
fn exact_weights_reject_1_0000005_and_preserve_adversarial_reconciliation() {
    let c = cfg(date!(2025 - 01 - 01), date!(2025 - 04 - 01));
    let portfolio_bad = vec![
        pos("0.0-3.0", "GOVT", "0.2000005", 0.012),
        pos("0.0-3.0", "CORP", "0.20", 0.025),
        pos("3.0-6.0", "GOVT", "0.30", 0.028),
        pos("3.0-6.0", "CORP", "0.30", 0.045),
    ];
    let benchmark = vec![
        pos("0.0-3.0", "GOVT", "0.30", 0.010),
        pos("0.0-3.0", "CORP", "0.20", 0.020),
        pos("3.0-6.0", "GOVT", "0.25", 0.030),
        pos("3.0-6.0", "CORP", "0.25", 0.040),
    ];
    let err = grid_attribution(&portfolio_bad, &benchmark, &c).expect_err("1.0000005 must fail");
    assert!(err.to_string().contains("Portfolio weights"));

    let adv_p = vec![
        pos("0-2", "GOVT", "0.15", 0.01),
        pos("0-2", "IG", "0.10", -0.02),
        pos("2-5", "GOVT", "0.20", 0.015),
        pos("2-5", "HY", "0.05", 0.04),
        pos("5-10", "IG", "0.30", 0.03),
        pos("5-10", "HY", "0.20", 0.06),
    ];
    let adv_b = vec![
        pos("0-2", "GOVT", "0.25", 0.008),
        pos("0-2", "IG", "0.15", -0.01),
        pos("2-5", "GOVT", "0.10", 0.012),
        pos("2-5", "IG", "0.10", 0.02),
        pos("5-10", "HY", "0.40", 0.05),
    ];
    let r = grid_attribution(&adv_p, &adv_b, &c).expect("adversarial valid");
    close(
        r.total_curve + r.total_sector + r.total_selection,
        r.active_return,
        1e-15,
        "reconcile",
    );
}

fn sample_period(start: Date, end: Date) -> GridAttributionResult {
    let portfolio = vec![
        pos("0.0-3.0", "GOVT", "0.20", 0.012),
        pos("0.0-3.0", "CORP", "0.20", 0.025),
        pos("3.0-6.0", "GOVT", "0.30", 0.028),
        pos("3.0-6.0", "CORP", "0.30", 0.045),
    ];
    let benchmark = vec![
        pos("0.0-3.0", "GOVT", "0.30", 0.010),
        pos("0.0-3.0", "CORP", "0.20", 0.020),
        pos("3.0-6.0", "GOVT", "0.25", 0.030),
        pos("3.0-6.0", "CORP", "0.25", 0.040),
    ];
    grid_attribution(&portfolio, &benchmark, &cfg(start, end)).expect("valid sample period")
}

#[test]
fn grid_attribution_serde_round_trips_and_rejects_tampering() {
    let r = sample_period(date!(2025 - 01 - 01), date!(2025 - 04 - 01));
    let json = serde_json::to_string(&r).expect("serializes");
    let round_tripped: GridAttributionResult = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(round_tripped, r);

    let tampered = json.replace(&format!("{}", r.total_curve), "99.0");
    assert!(serde_json::from_str::<GridAttributionResult>(&tampered).is_err());
}

#[test]
fn linked_effects_reconstruct_compounded_active_return_and_reject_tampering_or_gaps() {
    let p1 = sample_period(date!(2025 - 01 - 01), date!(2025 - 04 - 01));
    let p2 = sample_period(date!(2025 - 04 - 01), date!(2025 - 07 - 01));
    let linked = grid_carino_link(&[p1.clone(), p2]).expect("two contiguous periods");
    close(linked.portfolio_return_compounded, 0.05945849, 1e-12, "R_p");
    close(linked.benchmark_return_compounded, 0.04960025, 1e-12, "R_b");
    close(
        linked.active_return_compounded,
        linked.portfolio_return_compounded - linked.benchmark_return_compounded,
        1e-12,
        "active",
    );
    let sum = linked.linked_curve + linked.linked_sector + linked.linked_selection;
    close(sum, linked.active_return_compounded, 1e-12, "sum == active");

    let json = serde_json::to_string(&linked).expect("serializes");
    let round: GridCarinoLinkedResult = serde_json::from_str(&json).expect("deserializes");
    assert_eq!(round, linked);

    // Reject tampered totals/active/rows or non-contiguous dates.
    let mut bad_total = p1.clone();
    bad_total.total_selection += 0.01;
    assert!(grid_carino_link(&[bad_total]).is_err());

    let mut bad_active = p1.clone();
    bad_active.active_return += 0.001;
    assert!(grid_carino_link(&[bad_active]).is_err());

    let p_gap = sample_period(date!(2025 - 04 - 02), date!(2025 - 07 - 01));
    assert!(grid_carino_link(&[p1, p_gap]).is_err());

    // Reject empty and nonpositive growth.
    assert!(grid_carino_link(&[]).is_err());
    let sub_100 = grid_attribution(
        &[pos("A", "X", "1.0", -1.5)],
        &[pos("A", "X", "1.0", 0.01)],
        &cfg(date!(2025 - 01 - 01), date!(2025 - 02 - 01)),
    )
    .expect("single-period <= -100% is valid");
    assert!(grid_carino_link(&[sub_100]).is_err());

    // Different cell/sector grids across contiguous periods remain linkable.
    let small = grid_attribution(
        &[pos("A", "X", "1.0", 0.03)],
        &[pos("A", "X", "1.0", 0.02)],
        &cfg(date!(2025 - 04 - 01), date!(2025 - 07 - 01)),
    )
    .expect("single-cell");
    let mixed = grid_carino_link(&[
        sample_period(date!(2025 - 01 - 01), date!(2025 - 04 - 01)),
        small,
    ])
    .expect("mixed grids link cleanly");
    close(
        mixed.linked_curve + mixed.linked_sector + mixed.linked_selection,
        mixed.active_return_compounded,
        1e-12,
        "mixed grid sum",
    );
}
