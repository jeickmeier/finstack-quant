use finstack_quant_portfolio::grid_attribution::{
    GridAttributionResult, GridCarinoLinkedResult, GridPosition, grid_attribution, grid_carino_link,
};

fn pos(cell: &str, sector: &str, weight: f64, total_return: f64) -> GridPosition {
    GridPosition {
        cell: cell.into(),
        sector: sector.into(),
        weight,
        total_return,
    }
}

fn close(actual: f64, expected: f64, tol: f64, label: &str) {
    assert!(
        (actual - expected).abs() < tol,
        "{label}: got {actual}, expected {expected} (tol {tol})"
    );
}

/// Hand-verified golden fixture (re-derived twice by hand):
///
/// ```text
/// Benchmark: C1 "0.0-3.0": GOVT 0.30@0.010, CORP 0.20@0.020  => x1=0.50, r1=0.014
///            C2 "3.0-6.0": GOVT 0.25@0.030, CORP 0.25@0.040  => x2=0.50, r2=0.035
///            r^B = 0.0245
/// Portfolio: C1: GOVT 0.20@0.012, CORP 0.20@0.025            => x1=0.40
///            C2: GOVT 0.30@0.028, CORP 0.30@0.045            => x2=0.60
///            r^P = 0.0293, active = 0.0048
/// curve:   C1 (0.40-0.50)(0.014-0.0245)=+0.00105 ; C2 (0.60-0.50)(0.035-0.0245)=+0.00105
/// sector:  C1 0.40*[(0.5-0.6)(0.010-0.014)+(0.5-0.4)(0.020-0.014)] = 0.0004 ; C2 = 0
/// select:  0.20(0.002)+0.20(0.005)+0.30(-0.002)+0.30(0.005) = 0.0023
/// totals:  0.0021 + 0.0004 + 0.0023 = 0.0048 (equals active return)
/// ```
#[test]
fn grid_attribution_matches_hand_derived_golden() {
    let p = |cell: &str, sector: &str, w: f64, r: f64| GridPosition {
        cell: cell.into(),
        sector: sector.into(),
        weight: w,
        total_return: r,
    };
    let portfolio = vec![
        p("0.0-3.0", "GOVT", 0.20, 0.012),
        p("0.0-3.0", "CORP", 0.20, 0.025),
        p("3.0-6.0", "GOVT", 0.30, 0.028),
        p("3.0-6.0", "CORP", 0.30, 0.045),
    ];
    let benchmark = vec![
        p("0.0-3.0", "GOVT", 0.30, 0.010),
        p("0.0-3.0", "CORP", 0.20, 0.020),
        p("3.0-6.0", "GOVT", 0.25, 0.030),
        p("3.0-6.0", "CORP", 0.25, 0.040),
    ];
    let r = grid_attribution(&portfolio, &benchmark).expect("valid golden inputs");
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

    // Reconciliation-by-subtraction guard: a `total_*` field back-solved
    // from `active_return` and the *other* totals would still satisfy
    // every assertion above (the identity holds by construction), while
    // silently decoupling from the effects vector it is supposed to
    // summarize. Tie each total directly to an independent sum over its
    // own emitted `Vec`, not to the cross-total identity.
    let sum_curve: f64 = r.curve_effects.iter().map(|e| e.curve_effect).sum();
    let sum_sector: f64 = r.sector_effects.iter().map(|e| e.allocation_effect).sum();
    let sum_selection: f64 = r.sector_effects.iter().map(|e| e.selection_effect).sum();
    assert_eq!(
        r.total_curve, sum_curve,
        "total_curve must equal the sum of curve_effects, not a value back-solved from \
         active_return and the other totals"
    );
    assert_eq!(
        r.total_sector, sum_sector,
        "total_sector must equal the sum of sector_effects"
    );
    assert_eq!(
        r.total_selection, sum_selection,
        "total_selection must equal the sum of sector selection effects"
    );
}

/// A cell the portfolio holds but the benchmark entirely lacks falls
/// back to `r_t^B := r_t^P` and, for every sector within it,
/// `z_st^B := z_st^P` / `r_st^B := r_st^P`: every sector's selection *and*
/// allocation effect must be exactly zero and the whole effect must
/// surface as curve, while the identity still closes exactly.
///
/// Cell "B" deliberately holds *two* sectors (IG, HY) with different
/// returns, not one. With a single sector, `z_p = 1` trivially forces
/// `allocation_effect == 0` for *any* value of `z_b` (`0`, `z_p`, or
/// anything else), so a single-sector fixture cannot distinguish the
/// correct `z_st^B := z_st^P` fallback from the wrong `z_st^B := 0`
/// fallback. With two sectors of unequal share, `z_st^B := 0` produces
/// non-zero, sign-opposite per-sector allocations that merely cancel in
/// the cell total — so each sector's allocation must be checked
/// individually, not just the reconciliation identity.
#[test]
fn out_of_benchmark_cell_flows_to_curve_with_zero_selection() {
    let portfolio = vec![
        pos("A", "GOVT", 0.5, 0.02),
        pos("B", "IG", 0.3, 0.01), // benchmark has no "B" cell at all
        pos("B", "HY", 0.2, 0.06),
    ];
    let benchmark = vec![pos("A", "GOVT", 1.0, 0.01)];

    let r = grid_attribution(&portfolio, &benchmark).expect("valid inputs");

    let reconstructed = r.total_curve + r.total_sector + r.total_selection;
    close(reconstructed, r.active_return, 1e-12, "reconciliation");

    let cell_b = r
        .curve_effects
        .iter()
        .find(|e| e.cell == "B")
        .expect("cell B present");
    close(
        cell_b.benchmark_weight,
        0.0,
        1e-15,
        "cell B benchmark weight",
    );
    // r_t^P = (0.3*0.01 + 0.2*0.06) / 0.5 = 0.03.
    close(
        cell_b.benchmark_cell_return,
        0.03,
        1e-12,
        "cell B r_t^B fallback = r_t^P",
    );
    // (0.5 - 0.0) * (0.03 - 0.01) = 0.01, the entire out-of-benchmark
    // effect surfaces as curve.
    close(cell_b.curve_effect, 0.01, 1e-12, "cell B curve effect");

    for sector in ["IG", "HY"] {
        let sel = r
            .sector_effects
            .iter()
            .find(|e| e.cell == "B" && e.sector == sector)
            .unwrap_or_else(|| panic!("selection entry for B/{sector}"));
        close(
            sel.selection_effect,
            0.0,
            1e-15,
            &format!("out-of-benchmark selection is zero for B/{sector}"),
        );

        let alloc = r
            .sector_effects
            .iter()
            .find(|e| e.cell == "B" && e.sector == sector)
            .unwrap_or_else(|| panic!("allocation entry for B/{sector}"));
        // z_st^B := z_st^P for every sector in an out-of-benchmark cell,
        // so (z_p - z_b) == 0 regardless of the sector's own share —
        // this must hold individually for IG (share 0.6) and HY (share
        // 0.4), not just cancel out in the cell total.
        close(
            alloc.allocation_effect,
            0.0,
            1e-15,
            &format!("out-of-benchmark allocation is zero for B/{sector}"),
        );
    }
}

/// A (cell, sector) bucket absent from the benchmark *while the cell
/// itself is present* (`x_t^B != 0`, `y_st^B == 0`) takes the narrower
/// fallback: `z_st^B` is naturally `0` (no fallback needed there), but
/// `r_st^B := r_st^P`.
///
/// This value is structurally invisible to any reconciliation-only
/// check: with `z_st^B = 0`, `r_st^B` enters `selection_effect` with
/// coefficient `-y_st^P` and `allocation_effect` with coefficient
/// `+x_t^P * z_st^P = +y_st^P` — equal and opposite, so it cancels
/// exactly out of every total regardless of what `r_st^B` fallback value
/// is used. Both effects must therefore be pinned individually.
///
/// Fixture and hand-derived values from the review: cell A holds
/// portfolio GOVT 0.6@0.01 and HY 0.4@0.05; benchmark holds only GOVT
/// 1.0@0.012 (so cell A is present on both sides, but HY is
/// benchmark-absent). `r_t^B = 0.012`, `z_p^HY = 0.4`, `z_b^HY = 0`,
/// `r_st^P_HY = 0.05`, fallback `r_st^B_HY := 0.05`:
/// `allocation_effect = 1.0 * 0.4 * (0.05 - 0.012) = 0.0152`,
/// `selection_effect = 0.4 * (0.05 - 0.05) = 0`.
#[test]
fn portfolio_only_sector_in_benchmark_present_cell_pins_allocation_and_selection() {
    let portfolio = vec![pos("A", "GOVT", 0.6, 0.01), pos("A", "HY", 0.4, 0.05)];
    let benchmark = vec![pos("A", "GOVT", 1.0, 0.012)];

    let r = grid_attribution(&portfolio, &benchmark).expect("valid inputs");

    let alloc_hy = r
        .sector_effects
        .iter()
        .find(|e| e.cell == "A" && e.sector == "HY")
        .expect("allocation entry for A/HY");
    let sel_hy = r
        .sector_effects
        .iter()
        .find(|e| e.cell == "A" && e.sector == "HY")
        .expect("selection entry for A/HY");

    close(
        sel_hy.selection_effect,
        0.0,
        1e-15,
        "selection is zero for a benchmark-absent sector (r_st^B fallback = r_st^P)",
    );
    close(
        alloc_hy.allocation_effect,
        0.0152,
        1e-12,
        "hand-derived allocation effect for A/HY",
    );

    let reconstructed = r.total_curve + r.total_sector + r.total_selection;
    close(reconstructed, r.active_return, 1e-12, "reconciliation");
}

/// Cell/sector labels must appear in first-appearance order: portfolio
/// positions scanned before benchmark positions, both at the cell level
/// and, within each cell, at the sector level. "X" is present on both
/// sides (portfolio sectors S1, S2 first, then benchmark-only S9
/// appended); "Y" is portfolio-only; "Z" is benchmark-only and must sort
/// last among cells.
#[test]
fn ordering_is_first_appearance_portfolio_before_benchmark_only() {
    let portfolio = vec![
        pos("X", "S1", 0.3, 0.01),
        pos("X", "S2", 0.2, 0.02),
        pos("Y", "S1", 0.5, 0.03),
    ];
    let benchmark = vec![
        pos("X", "S1", 0.35, 0.015),
        pos("X", "S9", 0.05, 0.025),
        pos("Z", "S3", 0.6, 0.035),
    ];

    let r = grid_attribution(&portfolio, &benchmark).expect("valid ordering fixture");

    let cell_labels: Vec<&str> = r.curve_effects.iter().map(|e| e.cell.as_str()).collect();
    assert_eq!(
        cell_labels,
        vec!["X", "Y", "Z"],
        "cells must be first-appearance order, portfolio before benchmark-only"
    );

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
            ("Z", "S3"),
        ],
        "sectors must be first-appearance within each cell, portfolio before benchmark-only"
    );
}

/// A cell can net to exactly zero weight even when *every individual
/// sector within it* nets to a non-zero weight: GOVT +0.5 and CORP -0.5
/// in the same cell each have a well-defined per-sector rate, but the
/// cell-level aggregate is exactly zero with non-zero gross weight. This
/// is a distinct failure mode from the (cell, sector)-level guard (which
/// this fixture does not trip) and requires its own cell-level check.
#[test]
fn cell_level_zero_net_weight_with_nonzero_sector_nets_fails_closed() {
    let portfolio = vec![
        pos("A", "GOVT", 0.5, 0.01),
        pos("A", "CORP", -0.5, 0.02),
        pos("B", "X", 1.0, 0.03),
    ];
    let benchmark = vec![pos("B", "X", 1.0, 0.025)];

    let err = grid_attribution(&portfolio, &benchmark)
        .expect_err("cell netting to zero despite non-zero sector nets must be rejected");
    let message = err.to_string();
    assert!(
        message.contains("bucket 'A'"),
        "error must name the cell: {message}"
    );
    assert!(
        message.contains("Portfolio"),
        "error must name the side: {message}"
    );
}

/// C1 GOVT nets to exactly zero on the portfolio side (a +0.5/-0.5
/// offsetting pair) despite carrying real positions; the per-unit rate
/// is undefined and must be rejected, naming the cell, sector and side.
#[test]
fn zero_net_weight_bucket_with_positions_fails_closed() {
    let portfolio = vec![
        pos("0.0-3.0", "GOVT", 0.5, 0.01),
        pos("0.0-3.0", "GOVT", -0.5, 0.02),
        pos("0.0-3.0", "CORP", 1.0, 0.03),
    ];
    let benchmark = vec![pos("0.0-3.0", "CORP", 1.0, 0.025)];

    let err = grid_attribution(&portfolio, &benchmark)
        .expect_err("zero-net-weight bucket must be rejected");
    let message = err.to_string();
    assert!(
        message.contains("0.0-3.0"),
        "error must name the cell: {message}"
    );
    assert!(
        message.contains("GOVT"),
        "error must name the sector: {message}"
    );
    assert!(
        message.contains("Portfolio"),
        "error must name the side: {message}"
    );
}

/// Executed regression for the whole-branch review's Important-1
/// finding: the zero-net-weight guard must reject *near* cancellation,
/// not only *exact* cancellation. A single exact-equality test
/// (`agg.weight == 0.0`) lets a benchmark cell net to an arbitrarily
/// small, non-zero weight through unrejected; `BucketAgg::rate` then
/// divides by that near-zero net weight, so the rate — and every effect
/// derived from it — grows without bound as the net weight shrinks,
/// silently breaking the telescoping identity while reporting no error.
///
/// Benchmark cell "X" holds GOVT `+0.5@2%` and CORP `-(0.5 - eps)@1%`
/// (two sectors, so this trips the *cell*-level check specifically, not
/// either sector's own well-defined per-sector rate — mirroring
/// `cell_level_zero_net_weight_with_nonzero_sector_nets_fails_closed`'s
/// fixture shape). Net weight is `eps`, gross weight is `1 - eps`, so the
/// ratio is `eps / (1 - eps) ~= eps`. Cell "Y" carries the rest of the
/// benchmark side so both fixtures still sum to `1.0`.
///
/// Pins the boundary in both directions: `eps = 1e-8` (ratio far below
/// `NET_WEIGHT_RELATIVE_TOLERANCE`, matching the coordinator's own
/// executed evidence of a curve effect on the order of `2.5e5`) must be
/// rejected, naming the cell and side; `eps = 1e-2` (ratio comfortably
/// above the tolerance) must be accepted and produce a bounded, sane
/// curve effect rather than a numerically exploded one.
#[test]
fn near_zero_net_weight_bucket_fails_closed_before_rate_blows_up() {
    let fixture = |eps: f64| {
        let portfolio = vec![pos("X", "GOVT", 0.5, 0.018), pos("Y", "GOVT", 0.5, 0.02)];
        let benchmark = vec![
            pos("X", "GOVT", 0.5, 0.02),
            pos("X", "CORP", -(0.5 - eps), 0.01),
            pos("Y", "GOVT", 1.0 - eps, 0.015),
        ];
        (portfolio, benchmark)
    };

    // eps = 1e-8: net/gross ratio ~1e-8, far below the 1e-6 relative
    // bound. Must be rejected, naming the cell and the side.
    let (portfolio, benchmark) = fixture(1e-8);
    let err = grid_attribution(&portfolio, &benchmark).expect_err(
        "near-zero net weight (ratio ~1e-8) must be rejected, not silently divided through",
    );
    let message = err.to_string();
    assert!(
        message.contains("bucket 'X'"),
        "error must name the cell: {message}"
    );
    assert!(
        message.contains("Benchmark"),
        "error must name the side: {message}"
    );

    // eps = 1e-2: net/gross ratio ~1e-2, comfortably above the bound.
    // Must be accepted, and the resulting curve effect must stay within
    // a sane magnitude — not the ~2.5e5-scale blowup the coordinator
    // measured at eps=1e-8 — confirming the guard's boundary rejects
    // genuine near-cancellation without over-rejecting a legitimate,
    // merely small, net weight.
    let (portfolio, benchmark) = fixture(1e-2);
    let r = grid_attribution(&portfolio, &benchmark)
        .expect("net weight well clear of the relative bound must be accepted");
    let cell_x = r
        .curve_effects
        .iter()
        .find(|e| e.cell == "X")
        .expect("cell X present");
    assert!(
        cell_x.curve_effect.abs() < 10.0,
        "a legitimate small-but-not-near-zero net weight must not produce an exploded \
         curve effect: {}",
        cell_x.curve_effect
    );
}

/// A bucket netting to a non-zero, negative (net-short) weight must be
/// attributed by dividing through the net weight, not zeroed. Pins the
/// non-`.abs()` guard in `BucketAgg::rate` (the Campisi F4 lesson:
/// dropping this silently zeroes every net-short bucket).
#[test]
fn net_short_bucket_is_attributed_not_zeroed() {
    let portfolio = vec![pos("A", "CORE", 1.2, 0.02), pos("A", "SHORT", -0.2, 0.05)];
    let benchmark = vec![pos("A", "CORE", 0.9, 0.015), pos("A", "SHORT", 0.1, 0.04)];

    let r = grid_attribution(&portfolio, &benchmark).expect("net-short is legal");

    let alloc_short = r
        .sector_effects
        .iter()
        .find(|e| e.cell == "A" && e.sector == "SHORT")
        .expect("SHORT allocation entry");
    let sel_short = r
        .sector_effects
        .iter()
        .find(|e| e.cell == "A" && e.sector == "SHORT")
        .expect("SHORT selection entry");

    // Hand-derived: x_p = x_b = 1.0 (single cell), z_p^SHORT = -0.2,
    // z_b^SHORT = 0.1, r_t^B = 0.0175, r_st^B^SHORT = 0.04.
    assert!(
        alloc_short.allocation_effect.abs() > 1e-6,
        "must not be silently zeroed"
    );
    assert!(
        sel_short.selection_effect.abs() > 1e-6,
        "must not be silently zeroed"
    );
    close(
        alloc_short.allocation_effect,
        -0.00675,
        1e-12,
        "SHORT allocation effect",
    );
    close(
        sel_short.selection_effect,
        -0.002,
        1e-12,
        "SHORT selection effect",
    );

    let reconstructed = r.total_curve + r.total_sector + r.total_selection;
    close(reconstructed, r.active_return, 1e-12, "reconciliation");
}

/// Three cells x three sectors, irregular weights, a negative return,
/// and two one-sided (cell, sector) buckets (one portfolio-only, one
/// benchmark-only) within cells that are otherwise present on both
/// sides. The telescoping identity must still close to float precision.
#[test]
fn adversarial_three_cell_fixture_reconciles_algebraically() {
    let portfolio = vec![
        pos("0-2", "GOVT", 0.15, 0.01),
        pos("0-2", "IG", 0.10, -0.02), // negative return
        pos("2-5", "GOVT", 0.20, 0.015),
        pos("2-5", "HY", 0.05, 0.04),  // portfolio-only bucket in "2-5"
        pos("5-10", "IG", 0.30, 0.03), // portfolio-only bucket in "5-10"
        pos("5-10", "HY", 0.20, 0.06),
    ];
    let benchmark = vec![
        pos("0-2", "GOVT", 0.25, 0.008),
        pos("0-2", "IG", 0.15, -0.01),
        pos("2-5", "GOVT", 0.10, 0.012),
        pos("2-5", "IG", 0.10, 0.02), // benchmark-only bucket in "2-5"
        pos("5-10", "HY", 0.40, 0.05),
    ];

    let r = grid_attribution(&portfolio, &benchmark).expect("valid adversarial inputs");
    let reconstructed = r.total_curve + r.total_sector + r.total_selection;
    assert!(
        (reconstructed - r.active_return).abs() < 1e-15,
        "reconstructed {reconstructed} vs active {}",
        r.active_return
    );
}

/// Pins `WEIGHT_TOLERANCE` itself, in both directions: `1 + 5e-7` must
/// be accepted, `1 + 2e-6` must be rejected.
#[test]
fn weight_tolerance_is_pinned_at_1e_minus_6_both_directions() {
    let base_portfolio = vec![
        pos("0.0-3.0", "GOVT", 0.20, 0.012),
        pos("0.0-3.0", "CORP", 0.20, 0.025),
        pos("3.0-6.0", "GOVT", 0.30, 0.028),
        pos("3.0-6.0", "CORP", 0.30, 0.045),
    ];
    let benchmark = vec![
        pos("0.0-3.0", "GOVT", 0.30, 0.010),
        pos("0.0-3.0", "CORP", 0.20, 0.020),
        pos("3.0-6.0", "GOVT", 0.25, 0.030),
        pos("3.0-6.0", "CORP", 0.25, 0.040),
    ];

    let mut just_over = base_portfolio.clone();
    just_over[0].weight += 2e-6;
    let err = grid_attribution(&just_over, &benchmark)
        .expect_err("1 + 2e-6 must be rejected at a 1e-6 tolerance");
    assert!(err.to_string().contains("Portfolio weights"), "{err}");

    let mut just_under = base_portfolio;
    just_under[0].weight += 5e-7;
    assert!(
        grid_attribution(&just_under, &benchmark).is_ok(),
        "1 + 5e-7 must be accepted at a 1e-6 tolerance"
    );
}

#[test]
fn grid_attribution_result_serde_round_trips() {
    let portfolio = vec![pos("0.0-3.0", "GOVT", 1.0, 0.012)];
    let benchmark = vec![pos("0.0-3.0", "GOVT", 1.0, 0.010)];
    let r = grid_attribution(&portfolio, &benchmark).expect("valid inputs");

    let json = serde_json::to_string(&r).expect("serializes");
    let round_tripped: GridAttributionResult = serde_json::from_str(&json).expect("deserializes");

    close(
        round_tripped.portfolio_return,
        r.portfolio_return,
        1e-15,
        "portfolio_return",
    );
    close(
        round_tripped.benchmark_return,
        r.benchmark_return,
        1e-15,
        "benchmark_return",
    );
    close(
        round_tripped.active_return,
        r.active_return,
        1e-15,
        "active_return",
    );
    close(
        round_tripped.total_curve,
        r.total_curve,
        1e-15,
        "total_curve",
    );
    close(
        round_tripped.total_sector,
        r.total_sector,
        1e-15,
        "total_sector",
    );
    close(
        round_tripped.total_selection,
        r.total_selection,
        1e-15,
        "total_selection",
    );
    assert_eq!(round_tripped.curve_effects.len(), r.curve_effects.len());
    assert_eq!(round_tripped.sector_effects.len(), r.sector_effects.len());
    assert_eq!(round_tripped.curve_effects[0].cell, r.curve_effects[0].cell);
}

#[test]
fn grid_position_serde_denies_unknown_fields() {
    let json = r#"{
        "cell": "0.0-3.0", "sector": "GOVT", "weight": 0.5, "total_return": 0.01
    }"#;
    let parsed: GridPosition = serde_json::from_str(json).expect("stable names parse");
    assert_eq!(parsed.cell, "0.0-3.0");

    let bad = r#"{
        "cell": "0.0-3.0", "sector": "GOVT", "weight": 0.5, "total_return": 0.01,
        "surprise": 1.0
    }"#;
    assert!(
        serde_json::from_str::<GridPosition>(bad).is_err(),
        "unknown field must be rejected"
    );
}

#[test]
fn grid_attribution_rejects_non_finite_inputs() {
    let mut portfolio = vec![pos("0.0-3.0", "GOVT", 1.0, 0.01)];
    portfolio[0].total_return = f64::NAN;
    let benchmark = vec![pos("0.0-3.0", "GOVT", 1.0, 0.008)];
    let err = grid_attribution(&portfolio, &benchmark).expect_err("NaN must be rejected");
    assert!(err.to_string().contains("finite"), "{err}");
}

/// The Task-4 golden fixture, built through the public [`grid_attribution`]
/// entry point (not hand-assembled) so the per-period effect vectors are
/// guaranteed internally consistent: `r^P = 0.0293`, `r^B = 0.0245`,
/// `total_curve = 0.0021`, `total_sector = 0.0004`,
/// `total_selection = 0.0023`.
fn golden_period() -> GridAttributionResult {
    let portfolio = vec![
        pos("0.0-3.0", "GOVT", 0.20, 0.012),
        pos("0.0-3.0", "CORP", 0.20, 0.025),
        pos("3.0-6.0", "GOVT", 0.30, 0.028),
        pos("3.0-6.0", "CORP", 0.30, 0.045),
    ];
    let benchmark = vec![
        pos("0.0-3.0", "GOVT", 0.30, 0.010),
        pos("0.0-3.0", "CORP", 0.20, 0.020),
        pos("3.0-6.0", "GOVT", 0.25, 0.030),
        pos("3.0-6.0", "CORP", 0.25, 0.040),
    ];
    grid_attribution(&portfolio, &benchmark).expect("golden fixture is valid")
}

#[test]
fn linked_effects_reconstruct_compounded_active_return() {
    // Two copies of the Task-4 golden period.
    // R_p = 1.0293² − 1 = 0.05945849 ; R_b = 1.0245² − 1 = 0.04960025.
    let period = golden_period();
    let linked = grid_carino_link(&[period.clone(), period]).expect("two valid periods");
    let close = |a: f64, b: f64, tol: f64| assert!((a - b).abs() < tol, "{a} vs {b}");
    close(linked.portfolio_return_compounded, 0.05945849, 1e-8);
    close(linked.benchmark_return_compounded, 0.04960025, 1e-8);
    // The defining property: linked effects sum to geometric active exactly.
    let sum = linked.linked_curve + linked.linked_sector + linked.linked_selection;
    close(
        sum,
        linked.portfolio_return_compounded - linked.benchmark_return_compounded,
        1e-12,
    );
    // Each effect equals 2 · scale · per-period effect; assert per-effect values via the
    // scale recomputed in-test from the Carino formula (identity-based, no fragile hand
    // logs). This also pins the effect->accumulator mapping: swapping linked_sector and
    // linked_selection would fail these assertions since 0.0004 != 0.0023.
    let k = ((1.0293f64).ln() - (1.0245f64).ln()) / 0.0048;
    let kk = ((1.05945849f64).ln() - (1.04960025f64).ln()) / (0.05945849 - 0.04960025);
    let scale = k / kk;
    close(linked.linked_curve, 2.0 * scale * 0.0021, 1e-10);
    close(linked.linked_sector, 2.0 * scale * 0.0004, 1e-10);
    close(linked.linked_selection, 2.0 * scale * 0.0023, 1e-10);
    assert_eq!(
        linked.periods.len(),
        2,
        "periods passthrough must preserve every input period"
    );
}

#[test]
fn grid_link_rejects_materially_tampered_effect_totals() {
    let period = GridAttributionResult {
        portfolio_return: 0.05,
        benchmark_return: 0.02,
        active_return: 0.03,
        curve_effects: Vec::new(),
        sector_effects: Vec::new(),

        total_curve: 0.01,
        total_sector: 0.01,
        total_selection: 0.005,
    };

    let err = grid_carino_link(&[period])
        .expect_err("linking must reject inconsistent totals rather than repair them");
    assert!(
        err.to_string().contains("effect totals"),
        "error must name the violated reconciliation: {err}"
    );
}

#[test]
fn grid_link_rejects_active_return_mismatch() {
    let mut period = golden_period();
    period.active_return += 0.001;

    let err = grid_carino_link(&[period])
        .expect_err("declared active return must match portfolio minus benchmark");
    assert!(
        err.to_string().contains("active_return"),
        "error must name the mismatched field: {err}"
    );
}

#[test]
fn grid_link_rejects_non_finite_effects() {
    let mut period = golden_period();
    period.total_sector = f64::NAN;

    let err = grid_carino_link(&[period]).expect_err("NaN top-level effects must be rejected");
    assert!(
        err.to_string().contains("total_sector"),
        "error must name the non-finite field: {err}"
    );
}

fn synthetic_grid_period(
    portfolio_return: f64,
    benchmark_return: f64,
    active_return: f64,
    effects: [f64; 3],
) -> GridAttributionResult {
    GridAttributionResult {
        portfolio_return,
        benchmark_return,
        active_return,
        curve_effects: Vec::new(),
        sector_effects: Vec::new(),

        total_curve: effects[0],
        total_sector: effects[1],
        total_selection: effects[2],
    }
}

#[test]
fn grid_link_rejects_active_mismatch_when_additive_return_scale_overflows() {
    let period = synthetic_grid_period(1e308, 9e307, 0.0, [0.0; 3]);
    let err = grid_carino_link(&[period])
        .expect_err("finite return magnitudes must not overflow the validation scale");
    assert!(err.to_string().contains("active_return"), "{err}");
}

#[test]
fn grid_link_rejects_non_finite_expected_active_explicitly() {
    let period = synthetic_grid_period(f64::MAX, -f64::MAX, 0.0, [0.0; 3]);
    let err = grid_carino_link(&[period])
        .expect_err("overflowed portfolio-minus-benchmark return must be rejected");
    assert!(
        err.to_string()
            .contains("portfolio_return - benchmark_return must be finite"),
        "{err}"
    );
}

#[test]
fn grid_link_accepts_huge_finite_cancelling_effects() {
    let period = synthetic_grid_period(0.01, 0.01, 0.0, [f64::MAX, -f64::MAX, 0.0]);
    let linked = grid_carino_link(&[period])
        .expect("scaled L1 tolerance must not overflow on finite cancelling effects");
    assert_eq!(linked.linked_curve, f64::MAX);
    assert_eq!(linked.linked_sector, -f64::MAX);
}

#[test]
fn grid_link_rejects_non_finite_reconciliation_residual_explicitly() {
    let period = synthetic_grid_period(0.01, 0.01, 0.0, [f64::MAX, f64::MAX, -f64::MAX]);
    let err =
        grid_carino_link(&[period]).expect_err("overflowed effect reconciliation must be rejected");
    assert!(
        err.to_string()
            .contains("reconciliation residual must be finite"),
        "{err}"
    );
}

#[test]
fn grid_link_accepts_generated_near_cancelling_output() {
    let eps = 1.1e-6;
    let portfolio = vec![pos("X", "GOVT", 0.5, 0.8), pos("Y", "GOVT", 0.5, -0.2)];
    let benchmark = vec![
        pos("X", "GOVT", 0.5, 1.0),
        pos("X", "CORP", -(0.5 - eps), -0.2),
        pos("Y", "GOVT", 1.0 - eps, 0.1),
    ];
    let period = grid_attribution(&portfolio, &benchmark)
        .expect("the bucket remains just outside the near-zero rejection boundary");
    let gross = period.total_curve.abs() + period.total_sector.abs() + period.total_selection.abs();
    assert!(
        gross > 1_000.0,
        "fixture must exercise cancellation between large effects (gross {gross})"
    );

    grid_carino_link(&[period])
        .expect("scale-aware validation must accept generated near-cancelling output");
}

/// S18 (F5-9). An inbound period whose per-cell or per-sector rows do
/// not sum to its declared totals is rejected, as Brinson links are; the
/// totals alone still reconcile, so only a row check catches it.
#[test]
fn link_rejects_rows_that_do_not_sum_to_the_totals() {
    let mut curve_drift = golden_period();
    curve_drift.curve_effects[0].curve_effect += 0.01;
    let mut sector_drift = golden_period();
    sector_drift.sector_effects[0].selection_effect += 0.01;
    for bad in [curve_drift, sector_drift] {
        let err = grid_carino_link(&[bad]).expect_err("rows disagree with totals");
        assert!(err.to_string().contains("does not reconcile"), "{err}");
    }
}

#[test]
fn link_rejects_non_finite_period_returns() {
    let mut bad = golden_period();
    bad.portfolio_return = f64::NAN;
    let err = grid_carino_link(&[bad]).expect_err("NaN portfolio_return must be rejected");
    let message = err.to_string();
    assert!(
        message.contains("finite period returns"),
        "error must name the finiteness requirement (this pins the dedicated per-period \
         finiteness guard, distinct from carino_coefficient's own finiteness check on the \
         compounded/per-period Carino coefficients): {message}"
    );
}

#[test]
fn grid_carino_linked_result_serde_round_trips() {
    let period = golden_period();
    let linked = grid_carino_link(&[period.clone(), period]).expect("two valid periods");

    let json = serde_json::to_string(&linked).expect("serializes");
    let round_tripped: GridCarinoLinkedResult = serde_json::from_str(&json).expect("deserializes");

    assert_eq!(
        round_tripped.periods.len(),
        linked.periods.len(),
        "periods passthrough must survive a serde round trip"
    );
    close(
        round_tripped.portfolio_return_compounded,
        linked.portfolio_return_compounded,
        1e-15,
        "portfolio_return_compounded",
    );
    close(
        round_tripped.benchmark_return_compounded,
        linked.benchmark_return_compounded,
        1e-15,
        "benchmark_return_compounded",
    );
    close(
        round_tripped.linked_curve,
        linked.linked_curve,
        1e-15,
        "linked_curve",
    );
    close(
        round_tripped.linked_sector,
        linked.linked_sector,
        1e-15,
        "linked_sector",
    );
    close(
        round_tripped.linked_selection,
        linked.linked_selection,
        1e-15,
        "linked_selection",
    );
}

/// Both rejection paths, with message assertions (not merely "is an
/// error"): empty input, and a period return at/below −100 %, which is
/// outside the Carino formula's `ln(1 + r)` domain.
#[test]
fn link_rejects_empty_and_sub_minus_100_percent_returns() {
    let empty: Vec<GridAttributionResult> = Vec::new();
    let err = grid_carino_link(&empty).expect_err("empty periods must be rejected");
    assert!(
        err.to_string().contains("at least one period"),
        "empty-input error must explain the requirement: {err}"
    );

    let mut sub_100 = golden_period();
    sub_100.portfolio_return = -1.5; // 1 + r = -0.5 <= 0, outside ln(1+r)'s domain.
    sub_100.active_return = sub_100.portfolio_return - sub_100.benchmark_return;
    sub_100.total_curve = sub_100.active_return;
    sub_100.total_sector = 0.0;
    sub_100.total_selection = 0.0;
    // Rows consistent with those totals, so only the return domain fails.
    sub_100.curve_effects.truncate(1);
    sub_100.curve_effects[0].curve_effect = sub_100.active_return;
    sub_100.sector_effects.clear();
    let err = grid_carino_link(&[sub_100]).expect_err("return <= -100% must be rejected");
    let message = err.to_string();
    assert!(
        message.contains("-100%") || message.contains("100 %"),
        "sub-minus-100%-return error must name the domain violation: {message}"
    );
}

/// Two periods with genuinely different effect vectors and returns (not
/// two copies of the golden, which is already covered by the
/// reconstruction test above): the golden two-cell period, and a single
/// (cell, sector) period whose entire active return surfaces as
/// selection (`total_curve = total_sector = 0`). Mixed period lengths
/// (position counts) are inherent — there is no `period_years` input.
#[test]
fn mixed_length_periods_link_and_reconcile() {
    let golden = golden_period();

    let small_portfolio = vec![pos("A", "X", 1.0, 0.03)];
    let small_benchmark = vec![pos("A", "X", 1.0, 0.02)];
    let small =
        grid_attribution(&small_portfolio, &small_benchmark).expect("single-cell period is valid");
    // Sanity: this period's effect vector genuinely differs from the
    // golden's (0.0021, 0.0004, 0.0023) — it is a pure-selection period.
    assert_eq!(small.total_curve, 0.0);
    assert_eq!(small.total_sector, 0.0);
    let close = |a: f64, b: f64, tol: f64| assert!((a - b).abs() < tol, "{a} vs {b}");
    close(small.total_selection, 0.01, 1e-12);

    let linked = grid_carino_link(&[golden, small]).expect("mixed-length periods link");
    let sum = linked.linked_curve + linked.linked_sector + linked.linked_selection;
    let active = linked.portfolio_return_compounded - linked.benchmark_return_compounded;
    close(sum, active, 1e-12);
}
