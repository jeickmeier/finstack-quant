use super::*;
use crate::cmo::types::CmoTranche;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::DateExt;
const PAYMENT: Date = time::macros::date!(2024 - 02 - 25);
fn pac_plan(amount: f64) -> crate::cmo::PacSchedule {
    use crate::cmo::{PacPayment, PacSchedule};
    PacSchedule {
        payments: (0..12)
            .map(|month| PacPayment {
                date: PAYMENT.add_months(month).expect("payment date"),
                principal: amount,
            })
            .collect(),
        collar: super::super::types::PacCollar::standard(),
    }
}

impl CmoWaterfallPeriodResult {
    fn total_principal(&self) -> f64 {
        self.allocations.iter().map(|a| a.principal).sum()
    }

    fn total_scheduled_principal(&self) -> f64 {
        self.allocations.iter().map(|a| a.scheduled_principal).sum()
    }

    fn total_prepayment_principal(&self) -> f64 {
        self.allocations
            .iter()
            .map(|a| a.prepayment_principal)
            .sum()
    }
}

/// An IO strip accrues on its *current* notional and its notional
/// amortizes by the collateral survival ratio, not with (nonexistent)
/// principal payments. The IO here was issued at 100,000 and is now at
/// 70,000 (collateral factor 0.7): interest = 70,000 × 4% / 12 = 233.33.
/// Half the collateral pays down this period, so the IO ends at 35,000.
#[test]
fn io_accrues_on_current_notional_and_amortizes_with_collateral() {
    let mut io = CmoTranche::io_strip("IO", Money::from((100_000_i64, Currency::USD)), 0.04);
    io.current_face = Money::from((70_000_i64, Currency::USD));
    let tranches = vec![
        CmoTranche::sequential("A", Money::from((70_000_i64, Currency::USD)), 0.04, 1),
        io,
    ];
    let mut waterfall = CmoWaterfall::new(tranches);

    let result = execute_waterfall_with_principal_breakdown(
        &mut waterfall,
        1_000.0,
        0.0,
        1_000.0,
        0.5,
        1.0 / 12.0,
        PAYMENT,
    )
    .expect("valid execute_waterfall_with_principal_breakdown fixture");

    let io = result
        .allocations
        .iter()
        .find(|x| x.tranche_id == "IO")
        .expect("IO allocation");
    assert!(
        (io.interest - 70_000.0 * 0.04 / 12.0).abs() < 1e-9,
        "IO interest must accrue on its current notional, got {}",
        io.interest
    );
    assert!(
        (io.ending_balance - 35_000.0).abs() < 1e-9,
        "IO balance must amortize with the collateral, got {}",
        io.ending_balance
    );
    assert!(io.principal.abs() < 1e-12, "IO receives no principal");
}

/// Defect (a): a PO strip is NOT senior to all other classes. It is a
/// principal strip that pays down at its own priority position, not a
/// pre-loop 100% drain of pool principal.
///
/// Structure: sequential A (priority 1), B (priority 2), C (priority 3)
/// plus a PO strip placed at priority 2 (junior to A, pari passu with B).
/// Distributing 10,000 — less than A's 40,000 balance — must pay class A
/// in full and leave the PO with nothing, because the PO is junior to A.
#[test]
fn test_po_strip_does_not_starve_senior_tranche() {
    let tranches = vec![
        CmoTranche::sequential("A", Money::from((40_000_i64, Currency::USD)), 0.04, 1),
        CmoTranche::sequential("B", Money::from((30_000_i64, Currency::USD)), 0.05, 2),
        CmoTranche::sequential("C", Money::from((30_000_i64, Currency::USD)), 0.06, 3),
        // PO strip referencing the junior slice (priority 2, alongside B).
        CmoTranche {
            priority: 2,
            ..CmoTranche::po_strip("PO", Money::from((30_000_i64, Currency::USD)))
        },
    ];
    let mut waterfall = CmoWaterfall::new(tranches);

    let result = execute_waterfall_with_principal_breakdown(
        &mut waterfall,
        10_000.0,
        0.0,
        5_000.0,
        1.0,
        1.0 / 12.0,
        PAYMENT,
    )
    .expect("valid waterfall fixture");

    let a = result
        .allocations
        .iter()
        .find(|x| x.tranche_id == "A")
        .expect("A allocation");
    let po = result
        .allocations
        .iter()
        .find(|x| x.tranche_id == "PO")
        .expect("PO allocation");

    // Class A is senior (priority 1) and must receive the full 10,000.
    assert!(
        (a.principal - 10_000.0).abs() < 1.0,
        "class A should receive all 10,000 of principal, got {}",
        a.principal
    );
    // The PO is junior (priority 2) and must receive nothing this period.
    assert!(
        po.principal < 1.0,
        "PO strip should receive 0 while senior class A is outstanding, got {}",
        po.principal
    );
}

/// Test 1: Order-permutation guard.
///
/// The bug fixed by commit 8a3b125ef was ORDER-DEPENDENCE: the old code
/// drained a single `remaining_scheduled_principal` counter in
/// `priority_order` iteration, so the tranche visited first consumed as
/// much scheduled principal as possible, leaving none for later tranches.
/// The fix attributes scheduled/prepayment at source (pro-rata, not
/// sequential drain), making the breakdown independent of insertion order.
///
/// This test builds the same PAC + SR structure in both orders and asserts
/// that every tranche's `scheduled_principal` / `prepayment_principal`
/// breakdown is identical regardless of insertion order.
///
/// # Why this would fail on the parent's logic
///
/// In the parent, `priority_order` was built from the tranche `Vec` index,
/// so "SR first" and "PAC first" produced different iteration sequences.
/// Whichever tranche was visited first received `principal.min(remaining)`
/// of scheduled principal.  In the `[SR, PAC]` order SR (which receives
/// 5 000 from the support allocation) drained 5 000 from a pool of
/// 6 000 scheduled, leaving only 1 000 for the PAC — but the PAC
/// genuinely received 4 000 scheduled principal.  In the `[PAC, SR]`
/// order the PAC was first, so it correctly claimed 4 000 scheduled.
/// The two orderings therefore produced different `scheduled_principal`
/// values for both SR and PAC, and this test would have caught that.
#[test]
fn test_order_permutation_scheduled_prepayment_identical() {
    // Waterfall A: [SR, PAC]
    let tranches_a = vec![
        CmoTranche::sequential("SR", Money::from((50_000_i64, Currency::USD)), 0.04, 1),
        CmoTranche::pac(
            "PAC",
            Money::from((50_000_i64, Currency::USD)),
            0.04,
            1,
            pac_plan(4_000.0),
        ),
    ];
    let mut waterfall_a = CmoWaterfall::new(tranches_a);
    let result_a = execute_waterfall_with_principal_breakdown(
        &mut waterfall_a,
        6_000.0,
        3_000.0,
        5_000.0,
        1.0,
        1.0 / 12.0,
        PAYMENT,
    )
    .expect("valid execute_waterfall_with_principal_breakdown fixture");

    // Waterfall B: [PAC, SR]  — reversed insertion order
    let tranches_b = vec![
        CmoTranche::pac(
            "PAC",
            Money::from((50_000_i64, Currency::USD)),
            0.04,
            1,
            pac_plan(4_000.0),
        ),
        CmoTranche::sequential("SR", Money::from((50_000_i64, Currency::USD)), 0.04, 1),
    ];
    let mut waterfall_b = CmoWaterfall::new(tranches_b);
    let result_b = execute_waterfall_with_principal_breakdown(
        &mut waterfall_b,
        6_000.0,
        3_000.0,
        5_000.0,
        1.0,
        1.0 / 12.0,
        PAYMENT,
    )
    .expect("valid execute_waterfall_with_principal_breakdown fixture");

    let find = |res: &CmoWaterfallPeriodResult, id: &str| {
        res.allocations
            .iter()
            .find(|a| a.tranche_id == id)
            .map(|a| (a.scheduled_principal, a.prepayment_principal))
            .expect("tranche not found")
    };

    let (pac_sched_a, pac_prepay_a) = find(&result_a, "PAC");
    let (pac_sched_b, pac_prepay_b) = find(&result_b, "PAC");
    let (sr_sched_a, sr_prepay_a) = find(&result_a, "SR");
    let (sr_sched_b, sr_prepay_b) = find(&result_b, "SR");

    const TOL: f64 = 1e-9;
    assert!(
        (pac_sched_a - pac_sched_b).abs() < TOL,
        "PAC scheduled_principal differs by order: order=[SR,PAC] gave {pac_sched_a}, \
         order=[PAC,SR] gave {pac_sched_b}"
    );
    assert!(
        (pac_prepay_a - pac_prepay_b).abs() < TOL,
        "PAC prepayment_principal differs by order: order=[SR,PAC] gave {pac_prepay_a}, \
         order=[PAC,SR] gave {pac_prepay_b}"
    );
    assert!(
        (sr_sched_a - sr_sched_b).abs() < TOL,
        "SR scheduled_principal differs by order: order=[SR,PAC] gave {sr_sched_a}, \
         order=[PAC,SR] gave {sr_sched_b}"
    );
    assert!(
        (sr_prepay_a - sr_prepay_b).abs() < TOL,
        "SR prepayment_principal differs by order: order=[SR,PAC] gave {sr_prepay_a}, \
         order=[PAC,SR] gave {sr_prepay_b}"
    );

    // The per-tranche totals should also agree with the pool buckets.
    assert!(
        (result_a.total_scheduled_principal() - 6_000.0).abs() < 1e-9,
        "total scheduled should equal pool's 6,000, got {}",
        result_a.total_scheduled_principal()
    );
    assert!(
        (result_a.total_prepayment_principal() - 3_000.0).abs() < 1e-9,
        "total prepayment should equal pool's 3,000, got {}",
        result_a.total_prepayment_principal()
    );
}

/// Hand-computed accrual (Z) pin: A (current-pay) + Z over two periods.
///
/// Structure: A 100,000 @ 6% (priority 1), Z 60,000 @ 6% accrual
/// (priority 2). Monthly coupon rate = 0.06 / 12 = 0.005.
///
/// Period 1 (scheduled 1,000, prepay 0, interest 900):
///   A cash interest  = 100,000 × 0.005 = 500
///   Z accrual        =  60,000 × 0.005 = 300 (funded: 400 remains ≥ 300)
///   principal pool   = 1,000 + 300 (accretion-directed) = 1,300 → all to A
///   A ending         = 100,000 − 1,300 = 98,700
///   Z ending         =  60,000 + 300   = 60,300 = 60,000 × 1.005
///   residual interest = 900 − 500 − 300 = 100
///
/// Period 2 (same collateral cash):
///   A cash interest  = 98,700 × 0.005 = 493.50
///   Z accrual        = 60,300 × 0.005 = 301.50
///   A principal      = 1,000 + 301.50 = 1,301.50 → A ending 97,398.50
///   Z ending         = 60,300 + 301.50 = 60,601.50 = 60,000 × 1.005²
#[test]
fn accrual_z_pin_hand_computed() {
    let tranches = vec![
        CmoTranche::sequential("A", Money::from((100_000_i64, Currency::USD)), 0.06, 1),
        CmoTranche::accrual("Z", Money::from((60_000_i64, Currency::USD)), 0.06, 2),
    ];
    let mut waterfall = CmoWaterfall::new(tranches);
    let tol = 1e-9;

    // Period 1
    let r1 = execute_waterfall_with_principal_breakdown(
        &mut waterfall,
        1_000.0,
        0.0,
        900.0,
        1.0,
        1.0 / 12.0,
        PAYMENT,
    )
    .expect("valid execute_waterfall_with_principal_breakdown fixture");
    let a1 = r1
        .allocations
        .iter()
        .find(|a| a.tranche_id == "A")
        .expect("A allocation");
    let z1 = r1
        .allocations
        .iter()
        .find(|a| a.tranche_id == "Z")
        .expect("Z allocation");
    assert!(
        (a1.interest - 500.0).abs() < tol,
        "A interest {}",
        a1.interest
    );
    assert!(z1.interest.abs() < tol, "Z receives no cash interest");
    assert!(z1.principal.abs() < tol, "Z receives no principal");
    assert!(
        (z1.accreted_interest - 300.0).abs() < tol,
        "Z accretes 300, got {}",
        z1.accreted_interest
    );
    assert!(
        (a1.principal - 1_300.0).abs() < tol,
        "A principal = 1,000 collateral + 300 accretion-directed, got {}",
        a1.principal
    );
    assert!((a1.ending_balance - 98_700.0).abs() < tol);
    assert!(
        (z1.ending_balance - 60_000.0 * 1.005).abs() < tol,
        "Z balance accretes at (1 + coupon/12), got {}",
        z1.ending_balance
    );
    assert!((r1.residual_interest - 100.0).abs() < tol);

    // Period 2
    let r2 = execute_waterfall_with_principal_breakdown(
        &mut waterfall,
        1_000.0,
        0.0,
        900.0,
        1.0,
        1.0 / 12.0,
        PAYMENT,
    )
    .expect("valid execute_waterfall_with_principal_breakdown fixture");
    let a2 = r2
        .allocations
        .iter()
        .find(|a| a.tranche_id == "A")
        .expect("A allocation");
    let z2 = r2
        .allocations
        .iter()
        .find(|a| a.tranche_id == "Z")
        .expect("Z allocation");
    assert!((a2.interest - 493.50).abs() < tol);
    assert!((z2.accreted_interest - 301.50).abs() < tol);
    assert!((a2.principal - 1_301.50).abs() < tol);
    assert!((a2.ending_balance - 97_398.50).abs() < tol);
    assert!(
        (z2.ending_balance - 60_000.0 * 1.005 * 1.005).abs() < tol,
        "Z balance = 60,000 × 1.005², got {}",
        z2.ending_balance
    );
}

/// Transition period: the last current-pay tranche retires and leftover
/// principal (including accretion-directed cash beyond A's capacity)
/// flows to the Z via the sweep; the following period the Z is
/// current-pay and receives cash interest on its accreted balance.
///
/// Period 1: A 1,000 @ 6%, Z 60,000 @ 6%; scheduled 800, interest 400.
///   A interest = 1,000 × 0.005 = 5
///   Z accrual  = 60,000 × 0.005 = 300 (funded)
///   pool       = 800 + 300 = 1,100; A absorbs 1,000; sweep → Z gets 100
///   Z ending   = 60,000 + 300 − 100 = 60,200
///
/// Period 2 (A retired → accretion phase over): scheduled 500, interest 310.
///   Z cash interest = 60,200 × 0.005 = 301; Z principal = 500
#[test]
fn accrual_transition_to_current_pay() {
    let tranches = vec![
        CmoTranche::sequential("A", Money::from((1_000_i64, Currency::USD)), 0.06, 1),
        CmoTranche::accrual("Z", Money::from((60_000_i64, Currency::USD)), 0.06, 2),
    ];
    let mut waterfall = CmoWaterfall::new(tranches);
    let tol = 1e-9;

    let r1 = execute_waterfall_with_principal_breakdown(
        &mut waterfall,
        800.0,
        0.0,
        400.0,
        1.0,
        1.0 / 12.0,
        PAYMENT,
    )
    .expect("valid execute_waterfall_with_principal_breakdown fixture");
    let a1 = r1
        .allocations
        .iter()
        .find(|a| a.tranche_id == "A")
        .expect("A allocation");
    let z1 = r1
        .allocations
        .iter()
        .find(|a| a.tranche_id == "Z")
        .expect("Z allocation");
    assert!((a1.principal - 1_000.0).abs() < tol, "A retires fully");
    assert!(a1.ending_balance.abs() < tol);
    assert!((z1.accreted_interest - 300.0).abs() < tol);
    assert!(
        (z1.principal - 100.0).abs() < tol,
        "leftover principal sweeps to the Z, got {}",
        z1.principal
    );
    assert!((z1.ending_balance - 60_200.0).abs() < tol);
    assert!(
        r1.residual_principal.abs() < tol,
        "no principal stranded, got {}",
        r1.residual_principal
    );

    // Period 2: Z is now current-pay.
    let r2 = execute_waterfall_with_principal_breakdown(
        &mut waterfall,
        500.0,
        0.0,
        310.0,
        1.0,
        1.0 / 12.0,
        PAYMENT,
    )
    .expect("valid execute_waterfall_with_principal_breakdown fixture");
    let z2 = r2
        .allocations
        .iter()
        .find(|a| a.tranche_id == "Z")
        .expect("Z allocation");
    assert!(
        (z2.interest - 301.0).abs() < tol,
        "Z pays cash interest on its accreted balance, got {}",
        z2.interest
    );
    assert!(z2.accreted_interest.abs() < tol, "no further accretion");
    assert!((z2.principal - 500.0).abs() < tol);
    assert!((z2.ending_balance - 59_700.0).abs() < tol);
}

/// Interest-short accretion: when remaining interest cannot fully fund
/// the Z accrual, only the funded portion is capitalized and the
/// unfunded remainder is reported as `interest_shortfall`.
///
/// A 100,000 @ 6%, Z 60,000 @ 6%; interest 600 only.
///   A interest = 500; remaining 100 < Z accrual 300
///   Z accretes 100 (funded), shortfall 200; Z ending 60,100
///   A receives the 100 as accretion-directed principal.
#[test]
fn accrual_shortfall_accretes_only_funded_amount() {
    let tranches = vec![
        CmoTranche::sequential("A", Money::from((100_000_i64, Currency::USD)), 0.06, 1),
        CmoTranche::accrual("Z", Money::from((60_000_i64, Currency::USD)), 0.06, 2),
    ];
    let mut waterfall = CmoWaterfall::new(tranches);
    let tol = 1e-9;

    let r = execute_waterfall_with_principal_breakdown(
        &mut waterfall,
        0.0,
        0.0,
        600.0,
        1.0,
        1.0 / 12.0,
        PAYMENT,
    )
    .expect("valid execute_waterfall_with_principal_breakdown fixture");
    let a = r
        .allocations
        .iter()
        .find(|x| x.tranche_id == "A")
        .expect("A allocation");
    let z = r
        .allocations
        .iter()
        .find(|x| x.tranche_id == "Z")
        .expect("Z allocation");
    assert!((a.interest - 500.0).abs() < tol);
    assert!((z.accreted_interest - 100.0).abs() < tol);
    assert!(
        (z.interest_shortfall - 200.0).abs() < tol,
        "unfunded accrual reported as shortfall, got {}",
        z.interest_shortfall
    );
    assert!(
        (z.ending_balance - 60_100.0).abs() < tol,
        "only funded accrual capitalized"
    );
    assert!(
        (a.principal - 100.0).abs() < tol,
        "funded accretion redirected to A"
    );
    assert!(r.residual_interest.abs() < tol);
}

/// Per-period cash conservation with a Z tranche: total cash distributed
/// to tranches plus residuals equals total collateral cash received. The
/// accretion-directed principal is not new money — it is interest
/// collections redirected — so
/// `Σ tranche interest + Σ tranche principal + residual_interest +
///  residual_principal == collateral principal + collateral interest`.
#[test]
fn accrual_cash_conservation_per_period() {
    let tranches = vec![
        CmoTranche::sequential("A", Money::from((50_000_i64, Currency::USD)), 0.05, 1),
        CmoTranche::sequential("B", Money::from((30_000_i64, Currency::USD)), 0.055, 2),
        CmoTranche::accrual("Z", Money::from((20_000_i64, Currency::USD)), 0.06, 3),
    ];
    let mut waterfall = CmoWaterfall::new(tranches);

    // Run enough periods to cross the A and B retirements.
    for period in 0..120 {
        let scheduled = 1_500.0;
        let prepay = 500.0;
        let interest = 450.0;
        let r = execute_waterfall_with_principal_breakdown(
            &mut waterfall,
            scheduled,
            prepay,
            interest,
            1.0,
            1.0 / 12.0,
            PAYMENT,
        )
        .expect("valid execute_waterfall_with_principal_breakdown fixture");
        let cash_out: f64 = r.allocations.iter().map(|a| a.interest + a.principal).sum();
        let cash_in = scheduled + prepay + interest;
        assert!(
            (cash_out + r.residual_interest + r.residual_principal - cash_in).abs() < 1e-6,
            "period {period}: cash out {cash_out} + residuals ({}, {}) != cash in {cash_in}",
            r.residual_interest,
            r.residual_principal
        );
        // Scheduled/prepay breakdown stays consistent with the total.
        let breakdown: f64 = r
            .allocations
            .iter()
            .map(|a| a.scheduled_principal + a.prepayment_principal)
            .sum();
        assert!(
            (breakdown - r.total_principal()).abs() < 1e-6,
            "period {period}: scheduled+prepay {breakdown} != principal {}",
            r.total_principal()
        );
    }
}

/// Test 2: Residual-conservation assertion.
///
/// When tranches are balance-capped so that some principal goes
/// undistributed (residual > 0), the per-tranche breakdown must still
/// conserve the distributed amounts: `total_scheduled_principal +
/// total_prepayment_principal == total_principal_actually_distributed`.
/// Additionally each total must be ≤ the corresponding pool bucket
/// (scheduled and prepayment shrink pro-rata on a residual).
#[test]
fn test_residual_conservation_scheduled_prepayment() {
    // Two sequential tranches with small balances so most principal is
    // left as residual.
    let tranches = vec![
        CmoTranche::sequential("A", Money::from((1_000_i64, Currency::USD)), 0.04, 1),
        CmoTranche::sequential("B", Money::from((500_i64, Currency::USD)), 0.04, 2),
    ];
    let mut waterfall = CmoWaterfall::new(tranches);

    // Pool delivers 6,000 scheduled + 4,000 prepayment = 10,000 total,
    // but the tranches can only absorb 1,500 (A's 1,000 + B's 500).
    let scheduled_pool = 6_000.0_f64;
    let prepayment_pool = 4_000.0_f64;
    let result = execute_waterfall_with_principal_breakdown(
        &mut waterfall,
        scheduled_pool,
        prepayment_pool,
        0.0, // interest irrelevant here
        1.0,
        1.0 / 12.0,
        PAYMENT,
    )
    .expect("valid execute_waterfall_with_principal_breakdown fixture");

    // Residual must be positive (most principal undistributed).
    assert!(
        result.residual_principal > 0.0,
        "expected residual principal > 0, got {}",
        result.residual_principal
    );

    let total_distributed = result.total_principal();
    let tol = 1e-9;

    // Conservation: scheduled + prepayment == total distributed.
    assert!(
        (result.total_scheduled_principal() + result.total_prepayment_principal()
            - total_distributed)
            .abs()
            < tol,
        "scheduled {} + prepayment {} != distributed {total_distributed}",
        result.total_scheduled_principal(),
        result.total_prepayment_principal()
    );

    // Each bucket must not exceed the pool amount.
    assert!(
        result.total_scheduled_principal() <= scheduled_pool + tol,
        "distributed scheduled {} exceeds pool scheduled {scheduled_pool}",
        result.total_scheduled_principal()
    );
    assert!(
        result.total_prepayment_principal() <= prepayment_pool + tol,
        "distributed prepayment {} exceeds pool prepayment {prepayment_pool}",
        result.total_prepayment_principal()
    );

    // Both buckets are strictly positive (since 1,500 < 10,000 total the
    // distribution is non-trivial in both dimensions).
    assert!(
        result.total_scheduled_principal() > 0.0,
        "expected some scheduled principal distributed"
    );
    assert!(
        result.total_prepayment_principal() > 0.0,
        "expected some prepayment principal distributed"
    );
}

/// Test 3: PAC excess branch — allocation above PAC schedule is prepayment.
///
/// `attribute_scheduled_principal` contains an explicit excess branch:
/// when a PAC tranche's total principal allocation exceeds the PAC
/// schedule amount (`total_pac_alloc > pac_scheduled`), the excess is
/// prepayment-eligible rather than scheduled.  This branch is exercised
/// when an explicit zero contractual target receives excess principal
/// after all support balances have retired. Source attribution still
/// conserves scheduled and prepaid collateral buckets.
#[test]
fn test_pac_excess_over_schedule_labeled_prepayment() {
    // An explicit zero target makes the broken-PAC sweep's allocation
    // excess, funded pro rata from scheduled and prepaid collections.

    let tranches = vec![CmoTranche::pac(
        "PAC",
        Money::from((50_000_i64, Currency::USD)),
        0.04,
        1,
        pac_plan(0.0),
    )];
    let mut waterfall = CmoWaterfall::new(tranches);

    // Pool: 4,000 scheduled + 8,000 prepayment = 12,000 total.
    // Broken-PAC sweep: PAC receives 12,000 (balance >> available).
    // Attribution: pac_scheduled = 0 → PAC excess = 12,000 → entire
    // 12,000 splits pro-rata from (4,000 scheduled + 8,000 prepay).
    // Since the PAC is the only eligible tranche (fraction = 1.0):
    //   PAC.scheduled_principal = 4,000
    //   PAC.prepayment_principal = 8,000
    let scheduled_pool = 4_000.0_f64;
    let prepayment_pool = 8_000.0_f64;
    let result = execute_waterfall_with_principal_breakdown(
        &mut waterfall,
        scheduled_pool,
        prepayment_pool,
        0.0,
        1.0,
        1.0 / 12.0,
        PAYMENT,
    )
    .expect("valid execute_waterfall_with_principal_breakdown fixture");

    let pac = result
        .allocations
        .iter()
        .find(|a| a.tranche_id == "PAC")
        .expect("PAC allocation");

    // Fallback path: PAC receives the full 12,000.
    assert!(
        (pac.principal - 12_000.0).abs() < 1.0,
        "PAC should receive all 12,000 via fallback, got {}",
        pac.principal
    );

    // With pac_scheduled = 0, entire allocation is excess → the split
    // takes from both pool buckets pro-rata.  The PAC is the sole eligible
    // tranche so it absorbs the full scheduled pool (4,000).
    assert!(
        (pac.scheduled_principal - 4_000.0).abs() < 1.0,
        "PAC.scheduled_principal should equal pool scheduled 4,000 (excess path, \
         single eligible tranche), got {}",
        pac.scheduled_principal
    );

    // And the full prepayment pool (8,000) goes to the PAC as well.
    assert!(
        (pac.prepayment_principal - 8_000.0).abs() < 1.0,
        "PAC.prepayment_principal should equal pool prepayment 8,000 (excess path, \
         single eligible tranche), got {}",
        pac.prepayment_principal
    );

    // Both pool buckets conserved.
    let tol = 1e-9;
    assert!(
        (result.total_scheduled_principal() + result.total_prepayment_principal() - 12_000.0).abs()
            < tol,
        "scheduled {} + prepayment {} should equal 12,000",
        result.total_scheduled_principal(),
        result.total_prepayment_principal()
    );
}

/// Finding 16 (broken PAC): once the support tranche is exhausted, excess
/// principal must accelerate the PAC beyond its schedule (balance-capped)
/// instead of being stranded as `residual_principal` while tranches are
/// still outstanding — principal must be conserved.
#[test]
fn broken_pac_excess_principal_accelerates_pac() {
    // PAC 50,000 + a nearly-depleted support of 2,000 at the same priority.
    let tranches = vec![
        CmoTranche::pac(
            "PAC",
            Money::from((50_000_i64, Currency::USD)),
            0.04,
            1,
            pac_plan(4_000.0),
        ),
        CmoTranche::sequential("SUP", Money::from((2_000_i64, Currency::USD)), 0.05, 1),
    ];
    let mut waterfall = CmoWaterfall::new(tranches);

    // Fast-prepay pool: 4,000 scheduled + 6,000 prepayment = 10,000 total.
    // PAC schedule claims 4,000; support absorbs its full 2,000 balance
    // and is exhausted; the remaining 4,000 must go to the PAC.
    let result = execute_waterfall_with_principal_breakdown(
        &mut waterfall,
        4_000.0,
        6_000.0,
        1_000.0,
        1.0,
        1.0 / 12.0,
        PAYMENT,
    )
    .expect("valid execute_waterfall_with_principal_breakdown fixture");

    let pac = result
        .allocations
        .iter()
        .find(|a| a.tranche_id == "PAC")
        .expect("PAC allocation");
    let sup = result
        .allocations
        .iter()
        .find(|a| a.tranche_id == "SUP")
        .expect("SUP allocation");

    assert!(
        (sup.principal - 2_000.0).abs() < 1e-9,
        "support must be fully depleted, got {}",
        sup.principal
    );
    assert!(
        (pac.principal - 8_000.0).abs() < 1e-9,
        "broken PAC must absorb the excess beyond schedule (4,000 + 4,000), got {}",
        pac.principal
    );
    // Conservation: every dollar of pool principal reaches a tranche.
    assert!(
        (result.total_principal() - 10_000.0).abs() < 1e-9,
        "tranche principal must equal collateral principal, got {}",
        result.total_principal()
    );
    assert!(
        result.residual_principal.abs() < 1e-9,
        "no residual principal while tranches are outstanding, got {}",
        result.residual_principal
    );
}

/// Defect (b): scheduled-vs-prepayment principal must be attributed per
/// tranche at source, not by draining one shared counter in priority
/// order. A PAC tranche that genuinely receives PAC-scheduled principal
/// must see it labeled `scheduled`, even when another tranche is
/// iterated first.
///
/// Structure: a senior sequential SR and a PAC sharing priority 1, with
/// a PAC schedule so the PAC receives its scheduled amount via
/// `allocate_principal_to_group`. The PAC's collar allocation is, by
/// construction, scheduled principal (capped by `pac_scheduled`). Under
/// the buggy shared counter SR is iterated first and consumes
/// `remaining_scheduled_principal`, mislabeling the PAC's genuine
/// scheduled principal as prepayment.
#[test]
fn test_pac_scheduled_principal_labeled_scheduled_regardless_of_order() {
    // SR and PAC share priority 1 so the PAC/Support split applies.
    let tranches = vec![
        CmoTranche::sequential("SR", Money::from((50_000_i64, Currency::USD)), 0.04, 1),
        CmoTranche::pac(
            "PAC",
            Money::from((50_000_i64, Currency::USD)),
            0.04,
            1,
            pac_plan(4_000.0),
        ),
    ];
    let mut waterfall = CmoWaterfall::new(tranches);

    // PAC schedule with a known scheduled amount for period 0.

    // Period principal: 6,000 scheduled + 3,000 prepayment = 9,000 total.
    // Within the collar, `allocate_principal_to_group` gives the PAC its
    // scheduled amount (4,000) and the support SR the remaining 5,000.
    // The PAC's 4,000 is, by construction, scheduled principal.
    let result = execute_waterfall_with_principal_breakdown(
        &mut waterfall,
        6_000.0, // scheduled
        3_000.0, // prepayment
        5_000.0, // interest
        1.0,
        1.0 / 12.0,
        PAYMENT,
    )
    .expect("valid execute_waterfall_with_principal_breakdown fixture");

    let pac = result
        .allocations
        .iter()
        .find(|x| x.tranche_id == "PAC")
        .expect("PAC allocation");

    // PAC receives its scheduled collar allocation of 4,000.
    assert!(
        (pac.principal - 4_000.0).abs() < 1.0,
        "PAC should receive 4,000 of scheduled collar principal, got {}",
        pac.principal
    );
    // The PAC's principal is scheduled principal (its PAC schedule
    // covers it), NOT prepayment. The buggy shared counter labels most
    // of it prepayment because SR consumed `remaining_scheduled_principal`.
    assert!(
        (pac.scheduled_principal - pac.principal).abs() < 1.0,
        "PAC principal {} should be labeled scheduled, but scheduled_principal={} \
         prepayment_principal={}",
        pac.principal,
        pac.scheduled_principal,
        pac.prepayment_principal
    );
    assert!(
        pac.prepayment_principal < 1.0,
        "PAC should have zero prepayment principal, got {}",
        pac.prepayment_principal
    );

    // The split is conserved: scheduled + prepayment across all tranches
    // equals the pool's 6,000 scheduled + 3,000 prepayment. The PAC's
    // 4,000 scheduled leaves 2,000 of pool-scheduled principal for the
    // support SR, whose remaining 3,000 is prepayment.
    let sr = result
        .allocations
        .iter()
        .find(|x| x.tranche_id == "SR")
        .expect("SR allocation");
    assert!(
        (sr.scheduled_principal - 2_000.0).abs() < 1.0,
        "support SR should be labeled 2,000 scheduled, got {}",
        sr.scheduled_principal
    );
    assert!(
        (result.total_scheduled_principal() - 6_000.0).abs() < 1.0,
        "total scheduled principal should equal the pool's 6,000, got {}",
        result.total_scheduled_principal()
    );
    assert!(
        (result.total_prepayment_principal() - 3_000.0).abs() < 1.0,
        "total prepayment principal should equal the pool's 3,000, got {}",
        result.total_prepayment_principal()
    );
}

mod dated_pac_regressions {
    use super::*;
    use crate::cmo::PacCollar;
    use crate::cmo::{PacPayment, PacSchedule};
    use finstack_quant_core::currency::Currency;
    use time::macros::date;

    fn pac(id: &str, principal: f64, priority: u32) -> CmoTranche {
        CmoTranche::pac(
            id,
            Money::from((100_i64, Currency::USD)),
            0.0,
            priority,
            PacSchedule {
                payments: vec![PacPayment {
                    date: date!(2025 - 02 - 25),
                    principal,
                }],
                collar: PacCollar::standard(),
            },
        )
    }

    #[test]
    fn junior_pac_does_not_change_senior_pro_rata() {
        let mut waterfall = CmoWaterfall::new(vec![
            CmoTranche::sequential("A", Money::from((50_i64, Currency::USD)), 0.0, 1),
            CmoTranche::sequential("B", Money::from((50_i64, Currency::USD)), 0.0, 1),
            pac("PAC", 20.0, 2),
        ]);
        waterfall.pro_rata_same_priority = true;
        let result = execute_waterfall_with_principal_breakdown(
            &mut waterfall,
            10.0,
            0.0,
            0.0,
            1.0,
            1.0 / 12.0,
            date!(2025 - 02 - 25),
        )
        .expect("waterfall");
        assert_eq!(result.allocations[0].principal, 5.0);
        assert_eq!(result.allocations[1].principal, 5.0);
        assert_eq!(result.allocations[2].principal, 0.0);
    }

    #[test]
    fn pacs_with_distinct_targets_get_their_own_contractual_principal() {
        let mut waterfall = CmoWaterfall::new(vec![
            pac("P1", 10.0, 1),
            pac("P2", 30.0, 1),
            CmoTranche::support("SUP", Money::from((100_i64, Currency::USD)), 0.0, 2),
        ]);
        let result = execute_waterfall_with_principal_breakdown(
            &mut waterfall,
            20.0,
            30.0,
            0.0,
            1.0,
            1.0 / 12.0,
            date!(2025 - 02 - 25),
        )
        .expect("waterfall");
        assert_eq!(result.allocations[0].principal, 10.0);
        assert_eq!(result.allocations[1].principal, 30.0);
        assert_eq!(result.allocations[2].principal, 10.0);
        assert!((result.total_scheduled_principal() - 40.0).abs() < 1e-12);
        assert!((result.total_prepayment_principal() - 10.0).abs() < 1e-12);
        for allocation in &result.allocations {
            assert!(
                (allocation.scheduled_principal + allocation.prepayment_principal
                    - allocation.principal)
                    .abs()
                    < 1e-12
            );
        }
    }
}
