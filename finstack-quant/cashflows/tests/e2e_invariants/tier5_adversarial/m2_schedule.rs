//! Tier 5 adversarial regression tests for M2 Schedule Ordering, Replay, Validation
//! & Merge (`ordering.rs`, `types.rs`, `merge.rs`), closing Challenger 1 `GAP-06`..`GAP-09`.

use std::cmp::Ordering;

use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowMeta, CashFlowSchedule, CouponType, FloatingCouponSpec,
    FloatingLegCompounding, FloatingRateSpec, LevelPaymentResetPolicy, Notional,
    OvernightIndexConstraintApplication, RollRule, ScheduleParams, merge_cashflow_schedules,
};
use finstack_quant_cashflows::fixings::ProjectedFixing;
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowAccrual, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{
    BusinessDayConvention, Date, DayCount, DayCountContextState, StubKind, Tenor, TenorUnit,
};
use finstack_quant_core::table::TableColumnData;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::Month;

use super::super::support::{
    assert_validation_err_contains, cmp_via_public_sort, d, flat_forward_market, flow_repr_key,
    sort_flows_untracked, usd_dec, usd_i,
};

// ---------------------------------------------------------------------------
// GAP-06: sort_flows_canonical >= 16 SortKey + cycle permutation + BCE + L4-L10
// ---------------------------------------------------------------------------

#[test]
fn tier5_gap06_canonical_sort_large_cycle_permutation_bce_and_level4_to_10_ties() {
    let dates = [
        Date::MIN,
        d(-100, Month::March, 15),
        d(-1, Month::December, 31),
        d(0, Month::January, 1),
        d(1, Month::January, 1),
        d(2025, Month::June, 15),
        d(9999, Month::December, 31),
    ];

    let tenors = [
        None,
        Some(Tenor::new(1, TenorUnit::Days).expect("1D")),
        Some(Tenor::new(10, TenorUnit::Days).expect("10D")),
        Some(Tenor::new(u32::MAX, TenorUnit::Days).expect("u32::MAX D")),
        Some(Tenor::new(1, TenorUnit::Weeks).expect("1W")),
        Some(Tenor::new(613_566_756, TenorUnit::Weeks).expect("large W")),
        Some(Tenor::new(1, TenorUnit::Months).expect("1M")),
        Some(Tenor::new(12, TenorUnit::Months).expect("12M")),
        Some(Tenor::new(1, TenorUnit::Years).expect("1Y")),
    ];

    let mut base_flows: Vec<CashFlow> = Vec::new();
    // Add BCE/boundary date rows first to verify XOR sign-bit Julian packing.
    for &dt in &dates {
        base_flows.push(
            CashFlowParams::new(dt, None, usd_i(100), CFKind::Fixed, 0.25, Some(0.05))
                .build()
                .expect("date flow"),
        );
    }

    // Add dense same-(date, kind_rank=0, USD) collisions hitting Levels 4–10 inside SortKey.
    let tie_dt = d(2025, Month::June, 15);
    let amounts = [
        dec!(1.0),
        dec!(1.00),
        dec!(1.000),
        dec!(1.000000000000000001),
    ];
    let kinds = [CFKind::Fixed, CFKind::Floating, CFKind::Stub];
    let factors = [-0.0_f64, 0.0_f64, 0.25];
    let rates = [None, Some(-0.0_f64), Some(0.0_f64), Some(0.05)];

    for (i, &amt) in amounts.iter().enumerate() {
        for (j, &tenor) in tenors.iter().enumerate() {
            let kind = kinds[(i + j) % kinds.len()];
            let factor = factors[(i * 3 + j) % factors.len()];
            let rate = rates[(i + j * 2) % rates.len()];
            let ctx = DayCountContextState::new(
                Some("usny".into()),
                tenor,
                None,
                None,
                Some((i + j).is_multiple_of(2)),
            )
            .expect("ctx");
            let accrual = CashFlowAccrual::new(
                d(2025, Month::March, 15),
                tie_dt,
                DayCount::Act360,
                None,
                ctx,
            )
            .expect("accrual");
            let params = CashFlowParams::new(
                tie_dt,
                j.is_multiple_of(3).then_some(d(2025, Month::March, 13)),
                usd_dec(amt),
                kind,
                factor,
                rate,
            )
            .with_accrual(accrual);
            base_flows.push(params.build().expect("tie flow"));
            // Matching principal_delta tie collisions on CFKind::Notional (Level 9 & Level 10).
            if j % 2 == 1 {
                let p_params =
                    CashFlowParams::new(tie_dt, None, usd_dec(amt), CFKind::Notional, 0.0, None)
                        .with_principal(usd_dec(amounts[j % amounts.len()]), tie_dt);
                base_flows.push(p_params.build().expect("principal tie flow"));
            }
        }
    }
    // Add duplicate representation-identical flows to ensure cycle perm handles duplicates cleanly.
    let dup_a = base_flows[10].clone();
    let dup_b = base_flows[20].clone();
    for _ in 0..12 {
        base_flows.push(dup_a.clone());
        base_flows.push(dup_b.clone());
    }
    assert!(
        base_flows.len() >= 64,
        "must exceed 64 flows to exercise SortKey + cycle perm thoroughly"
    );

    // Exact threshold check at N = 15 (< 16), N = 16 (== 16), N = 17 (> 16), and full N >= 64.
    for n in [15_usize, 16, 17, base_flows.len()] {
        let slice = &base_flows[..n];
        let canonical = sort_flows_untracked(slice.to_vec());
        let canonical_keys: Vec<_> = canonical.iter().map(flow_repr_key).collect();

        // Pairwise non-decreasing order check against opaque-box comparator.
        for pair in canonical.windows(2) {
            assert_ne!(
                cmp_via_public_sort(&pair[0], &pair[1]),
                Ordering::Greater,
                "canonical order violated at N={n}"
            );
        }

        // Reversed input.
        let mut rev = slice.to_vec();
        rev.reverse();
        let rev_sorted = sort_flows_untracked(rev);
        assert_eq!(
            rev_sorted.iter().map(flow_repr_key).collect::<Vec<_>>(),
            canonical_keys,
            "reversed sort diverged at N={n}"
        );

        // Deterministic multi-cycle permutation (2-cycles, 3-cycles, long cycle, fixed points).
        let mut perm = canonical;
        // Fixed point at 0; 2-cycle (1, 2); 3-cycle (3, 4, 5); long rotation on 6..n.
        perm.swap(1, 2);
        perm[3..6].rotate_left(1);
        perm[6..n].rotate_right(5 % (n - 6).max(1));
        let perm_sorted = sort_flows_untracked(perm);
        assert_eq!(
            perm_sorted.iter().map(flow_repr_key).collect::<Vec<_>>(),
            canonical_keys,
            "multi-cycle permutation sort diverged at N={n}"
        );

        // Deterministic stride shuffle (coprime step to mix all cycles).
        let mut stride = Vec::with_capacity(n);
        let mut idx = 3 % n;
        let step = if n.is_multiple_of(5) { 7 } else { 5 };
        // Use a simple bijection via Fisher-Yates with deterministic LCG.
        let mut shuffled = slice.to_vec();
        let mut state: u64 = 0x5EED_CAFE_1234_5678 ^ (n as u64) ^ (step as u64);
        for i in (1..n).rev() {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            let j = (state >> 33) as usize % (i + 1);
            shuffled.swap(i, j);
        }
        let _ = &mut idx;
        stride.extend(shuffled);
        let stride_sorted = sort_flows_untracked(stride);
        assert_eq!(
            stride_sorted.iter().map(flow_repr_key).collect::<Vec<_>>(),
            canonical_keys,
            "LCG-shuffled sort diverged at N={n}"
        );
    }

    // Confirm BCE dates sorted strictly before year 0, year 1, 2025, 9999.
    let full_sorted = sort_flows_untracked(base_flows);
    assert_eq!(full_sorted[0].get_date(), Date::MIN);
    assert_eq!(full_sorted[1].get_date(), d(-100, Month::March, 15));
    assert_eq!(full_sorted[2].get_date(), d(-1, Month::December, 31));
    assert_eq!(full_sorted[3].get_date(), d(0, Month::January, 1));
    assert_eq!(full_sorted[4].get_date(), d(1, Month::January, 1));
    assert_eq!(
        full_sorted.last().expect("last").get_date(),
        d(9999, Month::December, 31)
    );
}

// ---------------------------------------------------------------------------
// GAP-07: Non-monotonic balance_date fallbacks & balances_by_flow backward cursor
// ---------------------------------------------------------------------------

#[test]
fn tier5_gap07_non_monotonic_balance_date_fallbacks_and_backward_cursor_reset() {
    // 1. Non-monotonic balance_date schedule (`opening = 50`):
    //    - pay Mar 1, bal Jun 1, Notional delta -100 (effective after Feb 1 +200!)
    //    - pay Apr 1, bal Feb 1, Notional delta +200
    //    - pay Apr 20, bal Apr 15, Notional delta -40 (-> 210 on Apr 15, then Jun 1 -> 110)
    //    - pay May 1, Fee 5 (target May 1 -> held 210)
    //    - pay May 5, Fixed 25, accrual [Jan 1, Mar 15) (target Mar 15 < May 1 -> cursor resets back to 250!)
    //    - pay Jul 1, Fee 3 (target Jul 1 -> held 110)
    let feb1 = d(2025, Month::February, 1);
    let mar1 = d(2025, Month::March, 1);
    let mar15 = d(2025, Month::March, 15);
    let apr1 = d(2025, Month::April, 1);
    let apr15 = d(2025, Month::April, 15);
    let apr20 = d(2025, Month::April, 20);
    let may1 = d(2025, Month::May, 1);
    let may5 = d(2025, Month::May, 5);
    let jun1 = d(2025, Month::June, 1);
    let jul1 = d(2025, Month::July, 1);

    let acc_lagged = CashFlowAccrual::new(
        d(2025, Month::January, 1),
        mar15,
        DayCount::Act365F,
        None,
        DayCountContextState::default(),
    )
    .expect("accrual");

    let non_mono = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(mar1, None, usd_i(100), CFKind::Notional, 0.0, None)
                .with_principal(usd_i(-100), jun1)
                .build()
                .expect("f0"),
            CashFlowParams::new(apr1, None, usd_i(-200), CFKind::Notional, 0.0, None)
                .with_principal(usd_i(200), feb1)
                .build()
                .expect("f1"),
            CashFlowParams::new(apr20, None, usd_i(40), CFKind::Notional, 0.0, None)
                .with_principal(usd_i(-40), apr15)
                .build()
                .expect("f2"),
            CashFlowParams::new(may1, None, usd_i(5), CFKind::Fee, 0.0, None)
                .build()
                .expect("f3"),
            CashFlowParams::new(may5, None, usd_i(25), CFKind::Fixed, 0.2, Some(0.05))
                .with_accrual(acc_lagged)
                .build()
                .expect("f4"),
            CashFlowParams::new(jul1, None, usd_i(3), CFKind::Fee, 0.0, None)
                .build()
                .expect("f5"),
        ],
        Notional::par(50.0, Currency::USD).expect("par 50"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("non-monotonic schedule valid");

    assert_eq!(
        non_mono.outstanding_by_date().expect("outstanding_by_date"),
        vec![(feb1, usd_i(250)), (apr15, usd_i(210)), (jun1, usd_i(110))]
    );

    // `outstanding_at_dates` fallback (`types.rs:650-661`).
    let at_dates = non_mono
        .outstanding_at_dates(&[d(2025, Month::January, 1), feb1, mar15, apr15, jun1, jul1])
        .expect("outstanding_at_dates fallback");
    assert_eq!(
        at_dates,
        vec![
            usd_i(50),
            usd_i(250),
            usd_i(250),
            usd_i(210),
            usd_i(110),
            usd_i(110)
        ]
    );

    // `outstanding_f64_at_dates` fallback (`types.rs:704-720`) via `to_table(true)`.
    let tbl = non_mono.to_table(true).expect("to_table(true) fallback");
    let TableColumnData::Float64(ref outstanding_col) =
        tbl.get_columns().last().expect("outstanding col").data
    else {
        panic!("expected Float64 outstanding column");
    };
    // Payment dates in canonical order: Mar 1 (250), Apr 1 (250), Apr 20 (210), May 1 (210), May 5 (210), Jul 1 (110).
    assert_eq!(
        outstanding_col,
        &vec![250.0, 250.0, 210.0, 210.0, 210.0, 110.0]
    );

    // `balances_by_flow` fallback (`types.rs:864-915`) + backward cursor reset (`928-930`):
    // f0 (bal Jun 1, -100): 210 -> 110
    // f1 (bal Feb 1, +200): 50 -> 250
    // f2 (bal Apr 15, -40): 250 -> 210
    // f3 (Fee May 1): held 210 -> 210
    // f4 (Fixed May 5, accrual_end Mar 15 < May 1 -> resets cursor back to Feb 1!): held 250 -> 250!
    // f5 (Fee Jul 1): held 110 -> 110
    let by_flow = non_mono
        .balances_by_flow()
        .expect("balances_by_flow fallback");
    assert_eq!(
        by_flow,
        vec![
            Some((usd_i(210), usd_i(110))),
            Some((usd_i(50), usd_i(250))),
            Some((usd_i(250), usd_i(210))),
            Some((usd_i(210), usd_i(210))),
            Some((usd_i(250), usd_i(250))),
            Some((usd_i(110), usd_i(110))),
        ]
    );

    // 2. Non-monotonic schedule with a multi-row same-bal_date intraday-negative group
    //    hitting `types.rs:888-913` (clearing ONLY that group to `None`).
    //    On bal Apr 15: Amortization (-300, kind_rank=2) runs before Pik (+300, kind_rank=6),
    //    so intraday drops 250 - 300 = -50 < 0 while closing stays 250.
    let non_mono_intraday_neg = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(mar1, None, usd_i(100), CFKind::Notional, 0.0, None)
                .with_principal(usd_i(-100), jun1)
                .build()
                .expect("g0"),
            CashFlowParams::new(apr1, None, usd_i(-200), CFKind::Notional, 0.0, None)
                .with_principal(usd_i(200), feb1)
                .build()
                .expect("g1"),
            CashFlowParams::new(apr15, None, usd_i(300), CFKind::Amortization, 0.0, None)
                .with_principal(usd_i(-300), apr15)
                .build()
                .expect("g2 amort"),
            CashFlowParams::new(apr15, None, usd_i(0), CFKind::Pik, 0.0, None)
                .with_principal(usd_i(300), apr15)
                .build()
                .expect("g3 pik"),
            CashFlowParams::new(jul1, None, usd_i(50), CFKind::Notional, 0.0, None)
                .with_principal(usd_i(-50), jul1)
                .build()
                .expect("g4"),
        ],
        Notional::par(50.0, Currency::USD).expect("par 50"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("non-monotonic intraday-negative group schedule valid");
    let by_flow_neg = non_mono_intraday_neg
        .balances_by_flow()
        .expect("balances_by_flow with intraday-neg group");
    assert_eq!(
        by_flow_neg,
        vec![
            Some((usd_i(250), usd_i(150))), // pay Mar 1, bal Jun 1
            Some((usd_i(50), usd_i(250))),  // pay Apr 1, bal Feb 1
            None,                           // pay Apr 20, bal Apr 15 Amort (cleared)
            None,                           // pay Apr 20, bal Apr 15 Pik (cleared)
            Some((usd_i(150), usd_i(100))), // pay Jul 1, bal Jul 1 (preserved!)
        ]
    );

    // 3. Monotonic schedule backward cursor reset (`types.rs:928-930`):
    //    opening 500, bal Feb 1 (-100 -> 400), bal Apr 1 (-100 -> 300),
    //    pay May 1 Fee (target May 1 -> 300), pay May 5 Fixed accrual_end Mar 1 (target Mar 1 < May 1 -> 400!).
    let acc_mar1 = CashFlowAccrual::new(
        d(2025, Month::January, 1),
        mar1,
        DayCount::Act365F,
        None,
        DayCountContextState::default(),
    )
    .expect("acc mar1");
    let mono = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(feb1, None, usd_i(100), CFKind::Notional, 0.0, None)
                .with_principal(usd_i(-100), feb1)
                .build()
                .expect("m0"),
            CashFlowParams::new(apr1, None, usd_i(100), CFKind::Notional, 0.0, None)
                .with_principal(usd_i(-100), apr1)
                .build()
                .expect("m1"),
            CashFlowParams::new(may1, None, usd_i(5), CFKind::Fee, 0.0, None)
                .build()
                .expect("m2"),
            CashFlowParams::new(may5, None, usd_i(25), CFKind::Fixed, 0.16, Some(0.05))
                .with_accrual(acc_mar1)
                .build()
                .expect("m3"),
        ],
        Notional::par(500.0, Currency::USD).expect("par 500"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("monotonic schedule valid");
    assert_eq!(
        mono.balances_by_flow().expect("mono balances_by_flow"),
        vec![
            Some((usd_i(500), usd_i(400))),
            Some((usd_i(400), usd_i(300))),
            Some((usd_i(300), usd_i(300))),
            Some((usd_i(400), usd_i(400))),
        ]
    );
}

// ---------------------------------------------------------------------------
// GAP-08: validation precedence, funding bounds, true i128 overflow
// ---------------------------------------------------------------------------

#[test]
fn tier5_gap08_validate_parts_precedence_funding_bounds_and_true_i128_overflow_replay() {
    // 1. Level 3 balance error beats Level 4 pre-issue interest-bearing error.
    let err_l3_vs_l4 = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                d(2024, Month::December, 1),
                None,
                usd_i(5),
                CFKind::Fixed,
                0.25,
                Some(0.05),
            )
            .build()
            .expect("pre-issue"),
            CashFlowParams::new(
                d(2025, Month::June, 1),
                None,
                usd_i(500),
                CFKind::Notional,
                0.0,
                None,
            )
            .with_principal(usd_i(-500), d(2025, Month::June, 1))
            .build()
            .expect("over-amort"),
        ],
        Notional::par(100.0, Currency::USD).expect("par 100"),
        DayCount::Act365F,
        CashFlowMeta {
            issue_date: Some(d(2025, Month::January, 1)),
            ..Default::default()
        },
    );
    assert_validation_err_contains(err_l3_vs_l4, "principal repayments exceed outstanding");

    // 2. `issue_date.add_months(1200)` date-range overflow (`types.rs:1479`) beats `first_pre_issue`.
    let err_horizon = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                d(9949, Month::June, 1),
                None,
                usd_i(5),
                CFKind::Fixed,
                0.25,
                Some(0.05),
            )
            .build()
            .expect("pre-issue 9949"),
        ],
        Notional::par(100.0, Currency::USD).expect("par 100"),
        DayCount::Act365F,
        CashFlowMeta {
            issue_date: Some(d(9950, Month::January, 1)),
            ..Default::default()
        },
    );
    assert_validation_err_contains(err_horizon, "month offset exceeds the supported date range");

    // 3. Both balloon rules require funding by their economic end date.
    let lp_notional = Notional {
        initial: usd_i(100),
        amort: AmortizationSpec::LevelPayment {
            start: None,
            end: Some(d(2025, Month::April, 1)),
            final_notional: Some(usd_i(200)),
            amortization_periods: None,
            reset_policy: LevelPaymentResetPolicy::ReamortizeOnReset,
        },
    };
    let ws_notional = Notional {
        initial: usd_i(100),
        amort: AmortizationSpec::WeightedSchedule {
            start: None,
            end: Some(d(2025, Month::April, 1)),
            weights: vec![1.0],
            final_notional: Some(usd_i(200)),
        },
    };
    for (label, notional) in [
        ("LevelPayment", lp_notional),
        ("WeightedSchedule", ws_notional),
    ] {
        // Without positive Notional funding flow -> rejected!
        let err_no_fund = CashFlowSchedule::from_flows(
            vec![],
            notional.clone(),
            DayCount::Act365F,
            CashFlowMeta::default(),
        );
        assert_validation_err_contains(err_no_fund, "final_notional");

        // A draw that settles in March but funds in May comes too late.
        let late = CashFlowParams::new(
            d(2025, Month::March, 1),
            None,
            usd_i(-500),
            CFKind::Notional,
            0.0,
            None,
        )
        .with_principal(usd_i(500), d(2025, Month::May, 1))
        .build()
        .expect("late draw");
        assert_validation_err_contains(
            CashFlowSchedule::from_flows(
                vec![late],
                notional.clone(),
                DayCount::Act365F,
                CashFlowMeta::default(),
            ),
            "final_notional",
        );

        // Funding in March is available even if cash settles in May.
        let draw_flow = CashFlowParams::new(
            d(2025, Month::May, 1),
            None,
            usd_i(-500),
            CFKind::Notional,
            0.0,
            None,
        )
        .with_principal(usd_i(500), d(2025, Month::March, 1))
        .build()
        .expect("draw");
        let ok_sched = CashFlowSchedule::from_flows(
            vec![draw_flow],
            notional,
            DayCount::Act365F,
            CashFlowMeta::default(),
        )
        .unwrap_or_else(|err| panic!("{label} with funding flow should succeed: {err}"));
        ok_sched
            .validate()
            .unwrap_or_else(|err| panic!("{label} validate should succeed: {err}"));
    }

    // 4. True `i128` overflow (`add_scaled_i128 == None`) in balance replay:
    //    opening = 1e28, same-day Pik (+1e-28) and Notional (-1e28).
    let one_e28 = Decimal::from_str_exact("10000000000000000000000000000").expect("1e28");
    let one_e_neg28 = dec!(0.0000000000000000000000000001);
    let dt = d(2025, Month::June, 1);
    let ovf_sched = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(dt, None, usd_i(0), CFKind::Pik, 0.0, None)
                .with_principal(usd_dec(one_e_neg28), dt)
                .build()
                .expect("pik 1e-28"),
            CashFlowParams::new(dt, None, usd_dec(one_e28), CFKind::Notional, 0.0, None)
                .with_principal(usd_dec(-one_e28), dt)
                .build()
                .expect("notional -1e28"),
        ],
        Notional {
            initial: usd_dec(one_e28),
            amort: AmortizationSpec::None,
        },
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("true i128 overflow balance replay succeeds");

    assert_eq!(
        ovf_sched
            .outstanding_by_date()
            .expect("outstanding_by_date"),
        vec![(dt, usd_dec(one_e_neg28))]
    );
    assert_eq!(
        ovf_sched
            .outstanding_at_dates(&[d(2025, Month::May, 1), dt])
            .expect("outstanding_at_dates"),
        vec![usd_dec(one_e28), usd_dec(one_e_neg28)]
    );
    let tbl = ovf_sched.to_table(true).expect("to_table(true) succeeds");
    assert_eq!(tbl.get_row_count(), 2);
    let out_col = tbl
        .get_columns()
        .iter()
        .find(|c| c.name == "outstanding")
        .expect("outstanding column");
    let TableColumnData::Float64(ref out_vals) = out_col.data else {
        panic!("outstanding column must be Float64");
    };
    assert_eq!(
        out_vals.iter().map(|v| v.to_bits()).collect::<Vec<_>>(),
        vec![
            usd_dec(one_e_neg28).amount().to_bits(),
            usd_dec(one_e_neg28).amount().to_bits(),
        ]
    );
    // Intraday `1e28 + 1e-28` cannot be represented as Decimal -> group clears to `[None, None]`.
    assert_eq!(
        ovf_sched.balances_by_flow().expect("balances_by_flow"),
        vec![None, None]
    );
}

// ---------------------------------------------------------------------------
// GAP-09: merge_cashflow_schedules non-pow2 Loser Tree, L5-10 ties, overnight flatten
// ---------------------------------------------------------------------------

#[test]
fn tier5_gap09_merge_k_way_loser_tree_non_pow2_collisions_and_overnight_flatten() {
    let tie_dt = d(2025, Month::June, 15);
    let issue = d(2025, Month::January, 15);
    let mat = d(2025, Month::July, 15);

    // Helper to build a real overnight SOFR schedule carrying `overnight_coupons`.
    let market = flat_forward_market("USD-SOFR", issue, 0.045, DayCount::Act360);
    let mk_overnight = |spread: Decimal| {
        let mut b = CashFlowSchedule::builder();
        let _ = b
            .principal(usd_i(100_000), issue, mat)
            .floating_cf(FloatingCouponSpec {
                rate_spec: FloatingRateSpec {
                    index_id: "USD-SOFR".into(),
                    forward_curve_id: "USD-SOFR".into(),
                    spread_bp: spread,
                    gearing: Decimal::ONE,
                    gearing_includes_spread: true,
                    index_floor_bp: None,
                    all_in_floor_bp: None,
                    all_in_cap_bp: None,
                    index_cap_bp: None,
                    overnight_index_constraints: OvernightIndexConstraintApplication::default(),
                    reset_frequency: Tenor::quarterly(),
                    index_tenor: None,
                    reset_lag_days: 0,
                    fixing_calendar_id: Some("sofr".into()),
                    compounding: Some(FloatingLegCompounding::CompoundedInArrears {
                        lookback_days: 0,
                    }),
                    overnight_basis: Some(DayCount::Act360),
                    index_day_count: None,
                },
                coupon_type: CouponType::Cash,
                schedule: ScheduleParams {
                    frequency: Tenor::quarterly(),
                    day_count: DayCount::Act360,
                    business_day_convention: BusinessDayConvention::ModifiedFollowing,
                    calendar_id: "usny".into(),
                    stub: StubKind::None,
                    end_of_month: false,
                    payment_lag_days: 0,
                    adjust_accrual_dates: false,
                    roll_rule: RollRule::None,
                },
            });
        b.build(Some(&market), Some(issue))
            .expect("overnight sched")
    };

    // 1. Merge 3 real overnight schedules + 1 empty schedule to verify `flatten_runs`
    //    with >= 2 non-empty `overnight_coupons` runs and `calendar_ids` dedup.
    let on1 = mk_overnight(dec!(50));
    let on2 = mk_overnight(dec!(100));
    let on3 = mk_overnight(dec!(150));
    assert!(!on1.get_meta().overnight_coupons.is_empty());
    let expected_on_count = on1.get_meta().overnight_coupons.len()
        + on2.get_meta().overnight_coupons.len()
        + on3.get_meta().overnight_coupons.len();
    let empty_sched = CashFlowSchedule::from_flows(
        vec![],
        Notional::par(0.0, Currency::USD).expect("zero"),
        DayCount::Act360,
        CashFlowMeta {
            calendar_ids: vec!["target2".into(), "usny".into()],
            ..Default::default()
        },
    )
    .expect("empty");

    let merged_on = merge_cashflow_schedules(
        [on1, empty_sched, on2, on3],
        Notional::par(300_000.0, Currency::USD).expect("300k"),
        DayCount::Act360,
    )
    .expect("merge 3 overnight schedules");
    assert_eq!(
        merged_on.get_meta().overnight_coupons.len(),
        expected_on_count
    );
    assert_eq!(merged_on.get_meta().calendar_ids, vec!["target2", "usny"]);

    // 2. Non-power-of-two K in `[3, 5, 7, 9, 17]` with interleaved empty runs,
    //    identical `(date, kind_rank, currency, amount)` collisions across Levels 5–10,
    //    and completely identical flows across runs (testing `entry_lt` + `a.run_idx < b.run_idx`).
    let mk_colliding_flow = |run_idx: usize, variant: usize| -> CashFlow {
        let kind = match variant % 3 {
            0 => CFKind::Fixed,
            1 => CFKind::Floating,
            _ => CFKind::Stub,
        };
        let reset = variant
            .is_multiple_of(2)
            .then_some(d(2025, Month::March, 13));
        let factor = if run_idx.is_multiple_of(4) {
            -0.0
        } else {
            0.25
        };
        let rate = match variant % 4 {
            0 => None,
            1 => Some(-0.0),
            2 => Some(0.0),
            _ => Some(0.05 + (run_idx as f64) * 1e-4),
        };
        CashFlowParams::new(tie_dt, reset, usd_dec(dec!(100.00)), kind, factor, rate)
            .build()
            .expect("colliding flow")
    };

    for k in [3_usize, 5, 7, 9, 17] {
        let mut schedules = Vec::with_capacity(k + 2);
        let mut all_flows = Vec::new();
        let identical_flow = CashFlowParams::new(
            tie_dt,
            None,
            usd_dec(dec!(100.00)),
            CFKind::Fixed,
            0.25,
            Some(0.05),
        )
        .build()
        .expect("identical");

        for run_idx in 0..k {
            if run_idx == 1 || run_idx == k / 2 {
                schedules.push(
                    CashFlowSchedule::from_flows(
                        vec![],
                        Notional::par(0.0, Currency::USD).expect("0"),
                        DayCount::Act365F,
                        CashFlowMeta {
                            untracked_principal: true,
                            calendar_ids: vec!["gblo".into(), "usny".into()],
                            ..Default::default()
                        },
                    )
                    .expect("interleaved empty"),
                );
            }
            let run_flows = vec![
                mk_colliding_flow(run_idx, run_idx),
                mk_colliding_flow(run_idx, run_idx + 1),
                identical_flow.clone(),
                CashFlowParams::new(
                    d(2025, Month::January, 1 + (run_idx as u8 % 25)),
                    None,
                    usd_i(10 + run_idx as i64),
                    CFKind::Fee,
                    0.0,
                    None,
                )
                .build()
                .expect("fee"),
            ];
            all_flows.extend(run_flows.iter().cloned());
            schedules.push(
                CashFlowSchedule::from_flows(
                    run_flows,
                    Notional::par(0.0, Currency::USD).expect("0"),
                    DayCount::Act365F,
                    CashFlowMeta {
                        untracked_principal: true,
                        calendar_ids: vec!["usny".into(), "target2".into(), "usny".into()],
                        projected_fixings: vec![
                            ProjectedFixing {
                                series_id: "FIXING:USD-SOFR".into(),
                                date: d(2025, Month::March, 10),
                                value: Some(0.04),
                            },
                            ProjectedFixing {
                                series_id: "FIXING:EUR-ESTR".into(),
                                date: d(2025, Month::February, 10),
                                value: Some(0.03),
                            },
                        ],
                        ..Default::default()
                    },
                )
                .expect("run sched"),
            );
        }

        let merged = merge_cashflow_schedules(
            schedules,
            Notional::par(0.0, Currency::USD).expect("0"),
            DayCount::Act365F,
        )
        .unwrap_or_else(|err| panic!("K={k} merge failed: {err}"));
        let oracle = CashFlowSchedule::from_flows(
            all_flows,
            Notional::par(0.0, Currency::USD).expect("0"),
            DayCount::Act365F,
            CashFlowMeta {
                untracked_principal: true,
                ..Default::default()
            },
        )
        .expect("oracle schedule");

        assert_eq!(
            serde_json::to_string(merged.get_flows()).expect("merged json"),
            serde_json::to_string(oracle.get_flows()).expect("oracle json"),
            "K={k} loser-tree merge flows must match canonical from_flows byte-for-byte"
        );
        assert_eq!(
            merged.get_meta().calendar_ids,
            vec!["gblo", "target2", "usny"]
        );
        // Normalized deduplicated projected fixings: exactly 2 entries sorted by (series_id, date).
        assert_eq!(merged.get_meta().projected_fixings.len(), 2);
        assert_eq!(
            merged.get_meta().projected_fixings[0].series_id,
            "FIXING:EUR-ESTR"
        );
        assert_eq!(
            merged.get_meta().projected_fixings[1].series_id,
            "FIXING:USD-SOFR"
        );
    }

    // 3. `K = 2` (`merge_two_runs`, `merge.rs:217-221`) with colliding `primary_flow_key`
    //    across Levels 4–10.
    let run_a_flows = vec![
        CashFlowParams::new(tie_dt, None, usd_dec(dec!(50.0)), CFKind::Fixed, 0.25, None)
            .build()
            .expect("a0"),
        CashFlowParams::new(
            tie_dt,
            Some(d(2025, Month::March, 13)),
            usd_dec(dec!(50.00)),
            CFKind::Floating,
            0.25,
            Some(0.06),
        )
        .build()
        .expect("a1"),
    ];
    let run_b_flows = vec![
        CashFlowParams::new(
            tie_dt,
            None,
            usd_dec(dec!(50.00)),
            CFKind::Fixed,
            0.25,
            Some(0.04),
        )
        .build()
        .expect("b0"),
        CashFlowParams::new(
            tie_dt,
            Some(d(2025, Month::March, 13)),
            usd_dec(dec!(50.0)),
            CFKind::Stub,
            0.25,
            Some(0.05),
        )
        .build()
        .expect("b1"),
    ];
    let mut concat_2 = run_a_flows.clone();
    concat_2.extend(run_b_flows.iter().cloned());
    let s_a = CashFlowSchedule::from_flows(
        run_a_flows,
        Notional::par(0.0, Currency::USD).expect("0"),
        DayCount::Act365F,
        CashFlowMeta {
            untracked_principal: true,
            ..Default::default()
        },
    )
    .expect("s_a");
    let s_b = CashFlowSchedule::from_flows(
        run_b_flows,
        Notional::par(0.0, Currency::USD).expect("0"),
        DayCount::Act365F,
        CashFlowMeta {
            untracked_principal: true,
            ..Default::default()
        },
    )
    .expect("s_b");
    let merged_2 = merge_cashflow_schedules(
        [s_a, s_b],
        Notional::par(0.0, Currency::USD).expect("0"),
        DayCount::Act365F,
    )
    .expect("K=2 merge");
    let oracle_2 = CashFlowSchedule::from_flows(
        concat_2,
        Notional::par(0.0, Currency::USD).expect("0"),
        DayCount::Act365F,
        CashFlowMeta {
            untracked_principal: true,
            ..Default::default()
        },
    )
    .expect("oracle_2");
    assert_eq!(
        serde_json::to_string(merged_2.get_flows()).expect("merged_2 json"),
        serde_json::to_string(oracle_2.get_flows()).expect("oracle_2 json")
    );
}
