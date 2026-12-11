//! Tier 2 boundary, corner-case, error, and proptest invariant tests for Area 3:
//! Schedule Lifecycle, Ordering (`compare_flows` / `compare_accrual`), Balance Replay,
//! Table Export/Import (`to_table`/`from_rows`), and JSON Bridge.

use std::cmp::Ordering;

use finstack_quant_cashflows::aggregation::{CalendarYearLadderRow, PeriodAggregation};
use finstack_quant_cashflows::builder::{
    CashFlowMeta, CashFlowRow, CashFlowSchedule, CouponType, FixedCouponSpec, FloatingCouponSpec,
    FloatingRateSpec, Notional, PrepaymentApplicationOrder, PrincipalExchange,
    merge_cashflow_schedules,
};
use finstack_quant_cashflows::{
    CashflowScheduleBuildSpec, CouponLegSpec, DatedFlowJson, MarginStepSpec, ScheduleBuildOpts,
    schedule_from_dated_flows,
};
use finstack_quant_core::Error;
use finstack_quant_core::cashflow::{CFKind, CashFlow, CashFlowAccrual, CashFlowParams};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount, DayCountContextState, Tenor, TenorUnit};
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;
use proptest::prelude::*;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::{Duration, Month};

use super::super::support::{
    annual_30360, assert_currency_mismatch, assert_schedule_table_columns_exact,
    assert_serde_err_contains, assert_validation_err_contains, cmp_via_public_sort, d,
    flow_repr_key, money_dec, sort_flows_untracked, usd_dec, usd_i,
};

fn arb_cashflow_strategy() -> impl Strategy<Value = CashFlow> {
    let base = d(2025, Month::January, 1);
    let kind_strat = prop_oneof![
        Just(CFKind::Fixed),
        Just(CFKind::Floating),
        Just(CFKind::Stub),
        Just(CFKind::Fee),
        Just(CFKind::CommitmentFee),
        Just(CFKind::Amortization),
        Just(CFKind::PrePayment),
        Just(CFKind::Pik),
        Just(CFKind::Notional),
        Just(CFKind::RevolvingDraw),
        Just(CFKind::Recovery),
        Just(CFKind::AccruedOnDefault),
    ];
    let ccy_strat = prop_oneof![
        Just(Currency::EUR),
        Just(Currency::GBP),
        Just(Currency::USD)
    ];
    let amt_strat = prop_oneof![
        Just(dec!(1.0)),
        Just(dec!(1.00)),
        Just(dec!(1.000000000000000001)),
        Just(dec!(1.000000000000000002)),
        Just(dec!(10.0)),
        Just(dec!(10.00)),
    ];
    let factor_strat = prop_oneof![Just(-0.0_f64), Just(0.0_f64), Just(0.25_f64)];
    let rate_strat = prop_oneof![
        Just(None),
        Just(Some(-0.0_f64)),
        Just(Some(0.0_f64)),
        Just(Some(0.05_f64)),
    ];
    let proj_rate_strat = prop_oneof![
        Just(None),
        Just(Some(-0.0_f64)),
        Just(Some(0.0_f64)),
        Just(Some(0.04_f64)),
    ];
    let tenor_strat = prop_oneof![
        Just(None),
        Just(Some(Tenor::new(1, TenorUnit::Days).expect("1D"))),
        Just(Some(Tenor::new(10, TenorUnit::Days).expect("10D"))),
        Just(Some(Tenor::new(100, TenorUnit::Days).expect("100D"))),
        Just(Some(Tenor::new(1, TenorUnit::Weeks).expect("1W"))),
        Just(Some(Tenor::new(1, TenorUnit::Months).expect("1M"))),
        Just(Some(Tenor::new(2, TenorUnit::Months).expect("2M"))),
        Just(Some(Tenor::new(10, TenorUnit::Months).expect("10M"))),
        Just(Some(Tenor::new(12, TenorUnit::Months).expect("12M"))),
        Just(Some(Tenor::new(1, TenorUnit::Years).expect("1Y"))),
        Just(Some(Tenor::new(10, TenorUnit::Years).expect("10Y"))),
    ];
    let dc_strat = prop_oneof![
        Just(DayCount::Act360),
        Just(DayCount::Act365F),
        Just(DayCount::Thirty360),
        Just(DayCount::ThirtyE360),
    ];
    let cal_strat = prop_oneof![
        Just(None),
        Just(Some("a".to_string())),
        Just(Some("b".to_string()))
    ];
    let bus_strat = prop_oneof![Just(None), Just(Some(250u16)), Just(Some(252u16))];
    let term_flag_strat = prop_oneof![Just(None), Just(Some(false)), Just(Some(true))];
    let has_accrual = any::<bool>();

    (
        0i64..=2,
        kind_strat,
        ccy_strat,
        amt_strat,
        prop_oneof![Just(None), Just(Some(0i64)), Just(Some(1i64))],
        -1i64..=1,
        factor_strat,
        rate_strat,
        (
            has_accrual,
            tenor_strat,
            dc_strat,
            cal_strat,
            bus_strat,
            term_flag_strat,
            proj_rate_strat,
        ),
        prop_oneof![Just(dec!(10.0)), Just(dec!(10.00)), Just(dec!(-10.0))],
    )
        .prop_map(
            move |(
                day_off,
                kind,
                ccy,
                amt_dec,
                reset_lag,
                bal_off,
                factor,
                rate,
                (use_accrual, tenor, dc, cal, bus_basis, end_is_term, proj_rate),
                delta_dec,
            )| {
                let dt = base + Duration::days(day_off + 10);
                let reset = reset_lag.map(|l| dt - Duration::days(l));
                let amount = if !kind.is_cash_settlement() {
                    Money::zero(ccy)
                } else {
                    money_dec(amt_dec, ccy)
                };
                let mut params = CashFlowParams::new(dt, reset, amount, kind, factor, rate);
                if use_accrual {
                    let ctx = DayCountContextState::new(cal, tenor, bus_basis, None, end_is_term)
                        .expect("valid ctx");
                    let acc = CashFlowAccrual::new(dt - Duration::days(30), dt, dc, proj_rate, ctx)
                        .expect("valid accrual");
                    params = params.with_accrual(acc);
                }
                if kind.is_principal_like() {
                    let bal_date = if kind.is_cash_settlement() {
                        dt + Duration::days(bal_off)
                    } else {
                        dt
                    };
                    params = params
                        .with_principal_delta(money_dec(delta_dec, ccy))
                        .with_principal_date(bal_date);
                }
                params.build().expect("valid generated CashFlow")
            },
        )
}

/// Focused strategy holding Levels 1–4 identical (same date, same kind_rank=0, same currency,
/// same numeric Decimal value) to guarantee heavy collisions on Levels 5–10!
fn arb_tied_levels_5_to_10_strategy() -> impl Strategy<Value = CashFlow> {
    let dt = d(2025, Month::June, 15);
    let kind_strat = prop_oneof![
        Just(CFKind::Fixed),
        Just(CFKind::Stub),
        Just(CFKind::Floating),
    ];
    let amt_strat = prop_oneof![Just(dec!(1.0)), Just(dec!(1.00))];
    let reset_strat = prop_oneof![
        Just(None),
        Just(Some(d(2025, Month::June, 10))),
        Just(Some(d(2025, Month::June, 12))),
    ];
    let factor_strat = prop_oneof![Just(-0.0_f64), Just(0.0_f64)];
    let rate_strat = prop_oneof![Just(None), Just(Some(-0.0_f64)), Just(Some(0.0_f64))];
    let proj_rate_strat = prop_oneof![Just(None), Just(Some(-0.0_f64)), Just(Some(0.0_f64))];
    let cal_strat = prop_oneof![Just(None), Just(Some("a".to_string()))];
    let tenor_strat = prop_oneof![
        Just(None),
        Just(Some(Tenor::new(10, TenorUnit::Days).expect("10D"))),
        Just(Some(Tenor::new(100, TenorUnit::Days).expect("100D"))),
    ];
    let dc_strat = prop_oneof![
        Just(DayCount::Act360),
        Just(DayCount::Act365F),
        Just(DayCount::Thirty360),
        Just(DayCount::OneOne),
    ];
    let bus_strat = prop_oneof![Just(None), Just(Some(252u16))];
    let term_strat = prop_oneof![Just(None), Just(Some(false)), Just(Some(true))];

    (
        kind_strat,
        amt_strat,
        reset_strat,
        factor_strat,
        rate_strat,
        (
            any::<bool>(),
            cal_strat,
            tenor_strat,
            dc_strat,
            bus_strat,
            term_strat,
            proj_rate_strat,
        ),
    )
        .prop_map(
            move |(
                kind,
                amt_dec,
                reset,
                factor,
                rate,
                (use_accrual, cal, tenor, dc, bus_basis, end_is_term, proj_rate),
            )| {
                let mut params =
                    CashFlowParams::new(dt, reset, usd_dec(amt_dec), kind, factor, rate);
                if use_accrual {
                    let ctx = DayCountContextState::new(cal, tenor, bus_basis, None, end_is_term)
                        .expect("ctx");
                    let acc =
                        CashFlowAccrual::new(d(2025, Month::March, 15), dt, dc, proj_rate, ctx)
                            .expect("acc");
                    params = params.with_accrual(acc);
                }
                params.build().expect("valid tied flow")
            },
        )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn tier2_prop_compare_flows_total_order_axioms_and_tenor_ties(
        a in arb_cashflow_strategy(),
        b in arb_cashflow_strategy(),
        c in arb_cashflow_strategy(),
        vec_flows in prop::collection::vec(arb_cashflow_strategy(), 2..=10),
    ) {
        // 1. Reflexivity.
        prop_assert_eq!(cmp_via_public_sort(&a, &a), Ordering::Equal);

        // 2. Antisymmetry & totality (distinct representation keys cannot tie).
        let ab = cmp_via_public_sort(&a, &b);
        let ba = cmp_via_public_sort(&b, &a);
        prop_assert_eq!(ab, ba.reverse());
        if flow_repr_key(&a) != flow_repr_key(&b) {
            prop_assert_ne!(ab, Ordering::Equal, "total order must distinguish distinct flows");
        }

        // 3. Transitivity on (a, b, c).
        let bc = cmp_via_public_sort(&b, &c);
        let ac = cmp_via_public_sort(&a, &c);
        if ab != Ordering::Greater && bc != Ordering::Greater {
            prop_assert_ne!(ac, Ordering::Greater);
        }
        if ab == Ordering::Less && bc == Ordering::Less {
            prop_assert_eq!(ac, Ordering::Less);
        }

        // 4. Permutation invariance on vectors of flows.
        let s_orig = sort_flows_untracked(vec_flows.clone());
        let mut rev = vec_flows.clone();
        rev.reverse();
        let s_rev = sort_flows_untracked(rev);
        let mut rot = vec_flows;
        rot.rotate_left(1);
        let s_rot = sort_flows_untracked(rot);

        let keys_orig: Vec<_> = s_orig.iter().map(flow_repr_key).collect();
        let keys_rev: Vec<_> = s_rev.iter().map(flow_repr_key).collect();
        let keys_rot: Vec<_> = s_rot.iter().map(flow_repr_key).collect();
        prop_assert_eq!(&keys_orig, &keys_rev);
        prop_assert_eq!(&keys_orig, &keys_rot);
    }

    #[test]
    fn tier2_prop_compare_flows_levels_5_to_10_heavy_ties(
        a in arb_tied_levels_5_to_10_strategy(),
        b in arb_tied_levels_5_to_10_strategy(),
        c in arb_tied_levels_5_to_10_strategy(),
        batch in prop::collection::vec(arb_tied_levels_5_to_10_strategy(), 3..=12),
    ) {
        let ab = cmp_via_public_sort(&a, &b);
        let ba = cmp_via_public_sort(&b, &a);
        prop_assert_eq!(ab, ba.reverse());
        if flow_repr_key(&a) != flow_repr_key(&b) {
            prop_assert_ne!(ab, Ordering::Equal, "Levels 5-10 tie-breakers must form a total order");
        }
        let bc = cmp_via_public_sort(&b, &c);
        let ac = cmp_via_public_sort(&a, &c);
        if ab == Ordering::Less && bc == Ordering::Less {
            prop_assert_eq!(ac, Ordering::Less);
        }
        let mut rev = batch.clone();
        rev.reverse();
        let k1: Vec<_> = sort_flows_untracked(batch).iter().map(flow_repr_key).collect();
        let k2: Vec<_> = sort_flows_untracked(rev).iter().map(flow_repr_key).collect();
        prop_assert_eq!(k1, k2);
    }
}

#[test]
fn tier2_compare_flows_all_ten_tie_break_levels() {
    let dt1 = d(2025, Month::June, 1);
    let dt2 = d(2025, Month::June, 2);

    let assert_strict_chain = |label: &str, expected: &[CashFlow]| {
        for pair in expected.windows(2) {
            assert_eq!(
                cmp_via_public_sort(&pair[0], &pair[1]),
                Ordering::Less,
                "{label}: expected pair[0] < pair[1]"
            );
            assert_eq!(
                cmp_via_public_sort(&pair[1], &pair[0]),
                Ordering::Greater,
                "{label}: expected pair[1] > pair[0]"
            );
        }
        let mut reversed = expected.to_vec();
        reversed.reverse();
        let sorted = sort_flows_untracked(reversed);
        let got_keys: Vec<_> = sorted.iter().map(flow_repr_key).collect();
        let exp_keys: Vec<_> = expected.iter().map(flow_repr_key).collect();
        assert_eq!(
            got_keys, exp_keys,
            "{label}: reverse-sorted output mismatch"
        );
    };

    // Level 1: date
    assert_strict_chain(
        "L1 date",
        &[
            CashFlowParams::new(dt1, None, usd_i(10), CFKind::Fixed, 0.25, None)
                .build()
                .expect("d1"),
            CashFlowParams::new(dt2, None, usd_i(10), CFKind::Fixed, 0.25, None)
                .build()
                .expect("d2"),
        ],
    );

    // Level 2: kind_rank (Fixed 0 < Fee 1 < Amortization 2 < PrePayment 3 < Recovery 5 < Pik 6 < Notional 7)
    assert_strict_chain(
        "L2 kind_rank",
        &[
            CashFlowParams::new(dt1, None, usd_i(0), CFKind::Fixed, 0.0, None)
                .build()
                .expect("k0"),
            CashFlowParams::new(dt1, None, usd_i(0), CFKind::Fee, 0.0, None)
                .build()
                .expect("k1"),
            CashFlowParams::new(dt1, None, usd_i(0), CFKind::Amortization, 0.0, None)
                .with_principal_delta(usd_i(0))
                .with_principal_date(dt1)
                .build()
                .expect("k2"),
            CashFlowParams::new(dt1, None, usd_i(0), CFKind::PrePayment, 0.0, None)
                .with_principal_delta(usd_i(0))
                .with_principal_date(dt1)
                .build()
                .expect("k3"),
            CashFlowParams::new(dt1, None, usd_i(0), CFKind::Recovery, 0.0, None)
                .build()
                .expect("k5"),
            CashFlowParams::new(dt1, None, usd_i(0), CFKind::Pik, 0.0, None)
                .with_principal_delta(usd_i(0))
                .with_principal_date(dt1)
                .build()
                .expect("k6"),
            CashFlowParams::new(dt1, None, usd_i(0), CFKind::Notional, 0.0, None)
                .with_principal_delta(usd_i(0))
                .with_principal_date(dt1)
                .build()
                .expect("k7"),
        ],
    );

    // Level 3: currency (EUR < GBP < USD)
    assert_strict_chain(
        "L3 currency",
        &[
            CashFlowParams::new(
                dt1,
                None,
                money_dec(dec!(10), Currency::EUR),
                CFKind::Fixed,
                0.25,
                None,
            )
            .build()
            .expect("eur"),
            CashFlowParams::new(
                dt1,
                None,
                money_dec(dec!(10), Currency::GBP),
                CFKind::Fixed,
                0.25,
                None,
            )
            .build()
            .expect("gbp"),
            CashFlowParams::new(
                dt1,
                None,
                money_dec(dec!(10), Currency::USD),
                CFKind::Fixed,
                0.25,
                None,
            )
            .build()
            .expect("usd"),
        ],
    );

    // Level 4: sub-f64 Decimal amount (1.000000000000000001 < 1.000000000000000002)
    assert_strict_chain(
        "L4 sub-f64 Decimal",
        &[
            CashFlowParams::new(
                dt1,
                None,
                usd_dec(dec!(1.000000000000000001)),
                CFKind::Fixed,
                0.25,
                None,
            )
            .build()
            .expect("a1"),
            CashFlowParams::new(
                dt1,
                None,
                usd_dec(dec!(1.000000000000000002)),
                CFKind::Fixed,
                0.25,
                None,
            )
            .build()
            .expect("a2"),
        ],
    );

    // Level 5a: reset_date (None < Some(May 30) < Some(May 31))
    assert_strict_chain(
        "L5a reset_date",
        &[
            CashFlowParams::new(dt1, None, usd_i(10), CFKind::Fixed, 0.25, None)
                .build()
                .expect("r_none"),
            CashFlowParams::new(
                dt1,
                Some(d(2025, Month::May, 30)),
                usd_i(10),
                CFKind::Fixed,
                0.25,
                None,
            )
            .build()
            .expect("r_30"),
            CashFlowParams::new(
                dt1,
                Some(d(2025, Month::May, 31)),
                usd_i(10),
                CFKind::Fixed,
                0.25,
                None,
            )
            .build()
            .expect("r_31"),
        ],
    );

    // Level 5b: balance_date (May 30 < May 31 < Jun 1)
    assert_strict_chain(
        "L5b balance_date",
        &[
            CashFlowParams::new(dt1, None, usd_i(10), CFKind::Amortization, 0.0, None)
                .with_principal_delta(usd_i(-10))
                .with_principal_date(d(2025, Month::May, 30))
                .build()
                .expect("b30"),
            CashFlowParams::new(dt1, None, usd_i(10), CFKind::Amortization, 0.0, None)
                .with_principal_delta(usd_i(-10))
                .with_principal_date(d(2025, Month::May, 31))
                .build()
                .expect("b31"),
            CashFlowParams::new(dt1, None, usd_i(10), CFKind::Amortization, 0.0, None)
                .with_principal_delta(usd_i(-10))
                .with_principal_date(dt1)
                .build()
                .expect("b_jun1"),
        ],
    );

    // Level 6: accrual_factor (-0.0 < +0.0 < 0.25)
    assert_strict_chain(
        "L6 accrual_factor",
        &[
            CashFlowParams::new(dt1, None, usd_i(10), CFKind::Fixed, -0.0, None)
                .build()
                .expect("neg0"),
            CashFlowParams::new(dt1, None, usd_i(10), CFKind::Fixed, 0.0, None)
                .build()
                .expect("pos0"),
            CashFlowParams::new(dt1, None, usd_i(10), CFKind::Fixed, 0.25, None)
                .build()
                .expect("quarter"),
        ],
    );

    // Level 7: rate (None < Some(-0.0) < Some(+0.0) < Some(0.05))
    assert_strict_chain(
        "L7 rate",
        &[
            CashFlowParams::new(dt1, None, usd_i(10), CFKind::Fixed, 0.25, None)
                .build()
                .expect("none"),
            CashFlowParams::new(dt1, None, usd_i(10), CFKind::Fixed, 0.25, Some(-0.0))
                .build()
                .expect("neg0"),
            CashFlowParams::new(dt1, None, usd_i(10), CFKind::Fixed, 0.25, Some(0.0))
                .build()
                .expect("pos0"),
            CashFlowParams::new(dt1, None, usd_i(10), CFKind::Fixed, 0.25, Some(0.05))
                .build()
                .expect("0.05"),
        ],
    );

    // Level 8: compare_accrual sub-levels:
    // 8a: None < Some, start, end
    let mk_acc_flow = |acc: Option<CashFlowAccrual>| {
        let mut p = CashFlowParams::new(dt1, None, usd_i(10), CFKind::Fixed, 0.25, Some(0.05));
        if let Some(a) = acc {
            p = p.with_accrual(a);
        }
        p.build().expect("acc flow")
    };
    let s_feb = d(2025, Month::February, 1);
    let s_mar = d(2025, Month::March, 1);
    let e_may = d(2025, Month::May, 15);
    assert_strict_chain(
        "L8a accrual None/start/end",
        &[
            mk_acc_flow(None),
            mk_acc_flow(Some(
                CashFlowAccrual::new(s_feb, e_may, DayCount::Act360, None, Default::default())
                    .expect("feb-may"),
            )),
            mk_acc_flow(Some(
                CashFlowAccrual::new(s_feb, dt1, DayCount::Act360, None, Default::default())
                    .expect("feb-jun"),
            )),
            mk_acc_flow(Some(
                CashFlowAccrual::new(s_mar, dt1, DayCount::Act360, None, Default::default())
                    .expect("mar-jun"),
            )),
        ],
    );

    // 8b: nominal_dates ([] < [Jan 1, Apr 1, Jul 1] < [Feb 1, Apr 1, Jul 1])
    let isma_ctx = DayCountContextState::new(
        None,
        Some(Tenor::quarterly()),
        None,
        Some((d(2025, Month::March, 1), d(2025, Month::June, 1))),
        None,
    )
    .expect("isma ctx");
    let isma_multi_ctx =
        DayCountContextState::new(None, Some(Tenor::quarterly()), None, None, None)
            .expect("isma multi ctx");
    assert_strict_chain(
        "L8b nominal_dates",
        &[
            mk_acc_flow(Some(
                CashFlowAccrual::new(s_mar, dt1, DayCount::ActActIsma, None, isma_ctx)
                    .expect("empty nom"),
            )),
            mk_acc_flow(Some(
                CashFlowAccrual::from_nominal_dates(
                    s_mar,
                    dt1,
                    DayCount::ActActIsma,
                    None,
                    isma_multi_ctx.clone(),
                    vec![
                        d(2025, Month::January, 1),
                        d(2025, Month::April, 1),
                        d(2025, Month::July, 1),
                    ],
                )
                .expect("nom1"),
            )),
            mk_acc_flow(Some(
                CashFlowAccrual::from_nominal_dates(
                    s_mar,
                    dt1,
                    DayCount::ActActIsma,
                    None,
                    isma_multi_ctx,
                    vec![
                        d(2025, Month::February, 1),
                        d(2025, Month::May, 1),
                        d(2025, Month::August, 1),
                    ],
                )
                .expect("nom2"),
            )),
        ],
    );

    // 8c: calendar_id, coupon_period, end_is_termination_date, bus_basis
    let mk_ctx_flow = |ctx: DayCountContextState| {
        mk_acc_flow(Some(
            CashFlowAccrual::new(s_mar, dt1, DayCount::Act360, None, ctx).expect("ctx acc"),
        ))
    };
    assert_strict_chain(
        "L8c calendar_id",
        &[
            mk_ctx_flow(DayCountContextState::new(None, None, None, None, None).expect("c0")),
            mk_ctx_flow(
                DayCountContextState::new(Some("a".into()), None, None, None, None).expect("ca"),
            ),
            mk_ctx_flow(
                DayCountContextState::new(Some("b".into()), None, None, None, None).expect("cb"),
            ),
        ],
    );
    assert_strict_chain(
        "L8d coupon_period",
        &[
            mk_ctx_flow(DayCountContextState::new(None, None, None, None, None).expect("p0")),
            mk_ctx_flow(
                DayCountContextState::new(None, None, None, Some((s_feb, dt1)), None).expect("p1"),
            ),
            mk_ctx_flow(
                DayCountContextState::new(None, None, None, Some((s_mar, dt1)), None).expect("p2"),
            ),
        ],
    );
    assert_strict_chain(
        "L8e end_is_termination_date",
        &[
            mk_ctx_flow(DayCountContextState::new(None, None, None, None, None).expect("t0")),
            mk_ctx_flow(
                DayCountContextState::new(None, None, None, None, Some(false)).expect("tf"),
            ),
            mk_ctx_flow(DayCountContextState::new(None, None, None, None, Some(true)).expect("tt")),
        ],
    );
    assert_strict_chain(
        "L8f bus_basis",
        &[
            mk_ctx_flow(DayCountContextState::new(None, None, None, None, None).expect("b0")),
            mk_ctx_flow(
                DayCountContextState::new(None, None, Some(250), None, None).expect("b250"),
            ),
            mk_ctx_flow(
                DayCountContextState::new(None, None, Some(252), None, None).expect("b252"),
            ),
        ],
    );

    // 8g: day_count_rank across ALL 13 DayCount variants in exact canonical rank order.
    let dc_ctx_isma = DayCountContextState::new(
        Some("weekends_only".into()),
        Some(Tenor::quarterly()),
        None,
        Some((s_mar, dt1)),
        Some(false),
    )
    .expect("dc ctx");
    let all_dcs = [
        DayCount::Act360,
        DayCount::Act365F,
        DayCount::Act365L,
        DayCount::Thirty360,
        DayCount::ThirtyE360,
        DayCount::ThirtyE360Isda,
        DayCount::Nl365,
        DayCount::ActAct,
        DayCount::ActActIsma,
        DayCount::Bus252,
        DayCount::ActActAfb,
        DayCount::Thirty360It,
        DayCount::OneOne,
    ];
    let dc_flows: Vec<CashFlow> = all_dcs
        .iter()
        .map(|&dc| {
            mk_acc_flow(Some(
                CashFlowAccrual::new(s_mar, dt1, dc, None, dc_ctx_isma.clone()).expect("dc acc"),
            ))
        })
        .collect();
    assert_strict_chain("L8g day_count_rank (all 13 variants)", &dc_flows);

    // 8h: projected_index_rate (None < Some(-0.0) < Some(+0.0) < Some(0.05))
    assert_strict_chain(
        "L8h projected_index_rate",
        &[
            mk_acc_flow(Some(
                CashFlowAccrual::new(s_mar, dt1, DayCount::Act360, None, Default::default())
                    .expect("p_none"),
            )),
            mk_acc_flow(Some(
                CashFlowAccrual::new(s_mar, dt1, DayCount::Act360, Some(-0.0), Default::default())
                    .expect("p_neg0"),
            )),
            mk_acc_flow(Some(
                CashFlowAccrual::new(s_mar, dt1, DayCount::Act360, Some(0.0), Default::default())
                    .expect("p_pos0"),
            )),
            mk_acc_flow(Some(
                CashFlowAccrual::new(s_mar, dt1, DayCount::Act360, Some(0.05), Default::default())
                    .expect("p_005"),
            )),
        ],
    );

    // Level 9: principal_delta exact Decimal value (including sub-f64 precision ties!)
    assert_strict_chain(
        "L9 principal_delta",
        &[
            CashFlowParams::new(dt1, None, usd_i(10), CFKind::Amortization, 0.0, None)
                .with_principal_delta(usd_i(-20))
                .with_principal_date(dt1)
                .build()
                .expect("d_usd_m20"),
            CashFlowParams::new(dt1, None, usd_i(10), CFKind::Amortization, 0.0, None)
                .with_principal_delta(usd_dec(dec!(-10.000000000000000002)))
                .with_principal_date(dt1)
                .build()
                .expect("d_usd_sub2"),
            CashFlowParams::new(dt1, None, usd_i(10), CFKind::Amortization, 0.0, None)
                .with_principal_delta(usd_dec(dec!(-10.000000000000000001)))
                .with_principal_date(dt1)
                .build()
                .expect("d_usd_sub1"),
            CashFlowParams::new(dt1, None, usd_i(10), CFKind::Amortization, 0.0, None)
                .with_principal_delta(usd_i(-10))
                .with_principal_date(dt1)
                .build()
                .expect("d_usd_m10"),
        ],
    );

    // Level 10a: same-rank kind as usize (Fixed, Stub, Floating all share kind_rank == 0)
    let mut same_rank_kinds = [CFKind::Fixed, CFKind::Stub, CFKind::Floating];
    same_rank_kinds.sort_by_key(|k| *k as usize);
    let kind_flows: Vec<CashFlow> = same_rank_kinds
        .iter()
        .map(|&k| {
            CashFlowParams::new(dt1, None, usd_i(10), k, 0.25, Some(0.05))
                .build()
                .expect("same rank")
        })
        .collect();
    assert_strict_chain("L10a same-rank kind as usize", &kind_flows);

    // Level 10b: amount.serialize() (dec!(1.0) vs dec!(1.00))
    let mut amt_scales = [dec!(1.0), dec!(1.00)];
    amt_scales.sort_by_key(|v| v.serialize());
    let amt_scale_flows: Vec<CashFlow> = amt_scales
        .iter()
        .map(|&v| {
            CashFlowParams::new(dt1, None, usd_dec(v), CFKind::Fixed, 0.25, Some(0.05))
                .build()
                .expect("amt scale")
        })
        .collect();
    assert_strict_chain("L10b amount.serialize() (1.0 vs 1.00)", &amt_scale_flows);

    // Level 10c: principal_delta.serialize() (dec!(10.0) vs dec!(10.00))
    let mut delta_scales = [dec!(10.0), dec!(10.00)];
    delta_scales.sort_by_key(|v| v.serialize());
    let delta_scale_flows: Vec<CashFlow> = delta_scales
        .iter()
        .map(|&v| {
            CashFlowParams::new(dt1, None, usd_i(-10), CFKind::Notional, 0.0, None)
                .with_principal_delta(usd_dec(v))
                .with_principal_date(dt1)
                .build()
                .expect("delta scale")
        })
        .collect();
    assert_strict_chain(
        "L10c principal_delta.serialize() (10.0 vs 10.00)",
        &delta_scale_flows,
    );
}

#[test]
fn tier2_compare_accrual_explicit_tenor_lexicographic_order() {
    let dt = d(2025, Month::June, 1);
    let mk_flow = |freq: Option<Tenor>| {
        let ctx = DayCountContextState::new(None, freq, None, None, None).expect("ctx");
        let acc = CashFlowAccrual::new(d(2025, Month::March, 1), dt, DayCount::Act360, None, ctx)
            .expect("acc");
        CashFlowParams::new(dt, None, usd_i(100), CFKind::Fixed, 0.25, Some(0.05))
            .with_accrual(acc)
            .build()
            .expect("flow")
    };

    // Exact ASCII lexicographic order of Tenor::to_string(), including 10- and 11-byte max u32 tenors
    // guarding zero-alloc stack buffer formatting in M2!
    let f_none = mk_flow(None);
    let f_100m_d = mk_flow(Some(
        Tenor::new(100_000_000, TenorUnit::Days).expect("100000000D"),
    ));
    let f_100d = mk_flow(Some(Tenor::new(100, TenorUnit::Days).expect("100D")));
    let f_10d = mk_flow(Some(Tenor::new(10, TenorUnit::Days).expect("10D")));
    let f_10m = mk_flow(Some(Tenor::new(10, TenorUnit::Months).expect("10M")));
    let f_10y = mk_flow(Some(Tenor::new(10, TenorUnit::Years).expect("10Y")));
    let f_12m = mk_flow(Some(Tenor::new(12, TenorUnit::Months).expect("12M")));
    let f_1d = mk_flow(Some(Tenor::new(1, TenorUnit::Days).expect("1D")));
    let f_1m = mk_flow(Some(Tenor::new(1, TenorUnit::Months).expect("1M")));
    let f_1w = mk_flow(Some(Tenor::new(1, TenorUnit::Weeks).expect("1W")));
    let f_1y = mk_flow(Some(Tenor::new(1, TenorUnit::Years).expect("1Y")));
    let f_2m = mk_flow(Some(Tenor::new(2, TenorUnit::Months).expect("2M")));
    let f_u32_max = mk_flow(Some(
        Tenor::new(u32::MAX, TenorUnit::Days).expect("4294967295D"),
    ));

    assert_eq!(cmp_via_public_sort(&f_none, &f_100m_d), Ordering::Less);
    assert_eq!(cmp_via_public_sort(&f_100m_d, &f_100d), Ordering::Less);
    assert_eq!(cmp_via_public_sort(&f_100d, &f_10d), Ordering::Less);
    assert_eq!(cmp_via_public_sort(&f_10m, &f_2m), Ordering::Less);
    assert_eq!(cmp_via_public_sort(&f_1d, &f_1m), Ordering::Less);
    assert_eq!(cmp_via_public_sort(&f_1m, &f_1w), Ordering::Less);
    assert_eq!(cmp_via_public_sort(&f_1w, &f_1y), Ordering::Less);
    assert_eq!(cmp_via_public_sort(&f_10y, &f_1d), Ordering::Less);
    assert_eq!(cmp_via_public_sort(&f_12m, &f_1y), Ordering::Less);
    assert_eq!(cmp_via_public_sort(&f_2m, &f_u32_max), Ordering::Less);

    // Full reverse-sorted batch through CashFlowSchedule::from_flows.
    let sorted = sort_flows_untracked(vec![
        f_u32_max, f_2m, f_1y, f_1w, f_1m, f_1d, f_12m, f_10y, f_10m, f_10d, f_100d, f_100m_d,
        f_none,
    ]);
    let ordered_freqs: Vec<Option<String>> = sorted
        .iter()
        .map(|f| {
            f.get_accrual()
                .as_ref()
                .and_then(|a| a.get_context().get_frequency())
                .map(|t| t.to_string())
        })
        .collect();
    assert_eq!(
        ordered_freqs,
        vec![
            None,
            Some("100000000D".into()),
            Some("100D".into()),
            Some("10D".into()),
            Some("10M".into()),
            Some("10Y".into()),
            Some("12M".into()),
            Some("1D".into()),
            Some("1M".into()),
            Some("1W".into()),
            Some("1Y".into()),
            Some("2M".into()),
            Some("4294967295D".into()),
        ]
    );
}

#[test]
fn tier2_schedule_atomic_failure_mutators_and_same_day_cancel_balances() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2026, Month::January, 1);
    let mut b = CashFlowSchedule::builder();
    let _ = b
        .principal(usd_i(1000), issue, mat)
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.05),
            schedule: annual_30360(),
        });
    let mut sched = b.build(None).expect("base schedule");
    let orig_flows = sched.get_flows().to_vec();
    let orig_notional = sched.get_notional().clone();

    // (a) update_flows failing on negative accrual_factor leaves schedule untouched.
    assert_validation_err_contains(
        sched.update_flows(|p| {
            p.accrual_factor = -0.5;
            Ok(())
        }),
        "accrual",
    );
    assert_eq!(sched.get_flows(), orig_flows.as_slice());

    // (b) update_flows failing mid-stream via closure error leaves schedule untouched.
    let mut seen = 0usize;
    assert_validation_err_contains(
        sched.update_flows(|p| {
            seen += 1;
            if seen == 1 {
                p.amount = usd_i(999_999);
                Ok(())
            } else {
                Err(Error::Validation("abort mid-stream".into()))
            }
        }),
        "abort mid-stream",
    );
    assert_eq!(sched.get_flows(), orig_flows.as_slice());

    // (c) push_flow over-amortizing (negative closing balance) leaves schedule untouched.
    let over_amort = CashFlowParams::new(
        d(2025, Month::June, 1),
        None,
        usd_i(5000),
        CFKind::Amortization,
        0.0,
        None,
    )
    .with_principal_delta(usd_i(-5000))
    .with_principal_date(d(2025, Month::June, 1))
    .build()
    .expect("over amort row");
    assert_validation_err_contains(
        sched.push_flow(over_amort),
        "principal repayments exceed outstanding",
    );
    assert_eq!(sched.get_flows(), orig_flows.as_slice());

    // (d) push_flow pre-issue interest flow fails and leaves schedule untouched,
    //     while a pre-issue CFKind::Fee is allowed!
    let pre_issue_coupon = CashFlowParams::new(
        d(2024, Month::December, 1),
        None,
        usd_i(10),
        CFKind::Fixed,
        0.25,
        Some(0.05),
    )
    .build()
    .expect("pre-issue coupon");
    assert_validation_err_contains(sched.push_flow(pre_issue_coupon), "before issue date");
    assert_eq!(sched.get_flows(), orig_flows.as_slice());

    let mut fee_sched = sched.clone();
    let pre_issue_fee = CashFlowParams::new(
        d(2024, Month::December, 15),
        None,
        usd_i(25),
        CFKind::Fee,
        0.0,
        None,
    )
    .build()
    .expect("pre-issue fee");
    fee_sched
        .push_flow(pre_issue_fee)
        .expect("pre-issue Fee must be allowed");
    fee_sched.validate().expect("pre-issue fee schedule valid");

    // (e) retain_flows removing an explicit funding draw (causing negative balance at redemption) fails atomically.
    let mut funded_sched = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(issue, None, usd_i(-1000), CFKind::Notional, 0.0, None)
                .with_principal_delta(usd_i(1000))
                .with_principal_date(issue)
                .build()
                .expect("draw"),
            CashFlowParams::new(mat, None, usd_i(1000), CFKind::Notional, 0.0, None)
                .with_principal_delta(usd_i(-1000))
                .with_principal_date(mat)
                .build()
                .expect("repay"),
        ],
        Notional::par(0.0, Currency::USD).expect("zero opening"),
        DayCount::Thirty360,
        CashFlowMeta {
            issue_date: Some(issue),
            maturity: Some(mat),
            ..Default::default()
        },
    )
    .expect("funded sched");
    let funded_orig = funded_sched.get_flows().to_vec();
    assert_validation_err_contains(
        funded_sched.retain_flows(|f| f.get_date() > issue),
        "principal repayments exceed outstanding",
    );
    assert_eq!(funded_sched.get_flows(), funded_orig.as_slice());
    assert_eq!(sched.get_flows(), orig_flows.as_slice());
    assert_eq!(sched.get_notional(), &orig_notional);

    // Same-day exact cancellation with TRUE intermediate Decimal::MAX + Decimal::MAX overflow:
    // CFKind::Pik (+MAX, rank 6) sorts BEFORE CFKind::Notional (-MAX, rank 7), so sequential
    // opening(MAX) + MAX overflows Decimal::checked_add, forcing exact fallback!
    let day1 = d(2025, Month::March, 1);
    let day2 = d(2025, Month::March, 2);
    let max_sched = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(day1, None, usd_i(0), CFKind::Pik, 0.0, None)
                .with_principal_delta(usd_dec(Decimal::MAX))
                .with_principal_date(day1)
                .build()
                .expect("Pik +MAX (rank 6)"),
            CashFlowParams::new(
                day1,
                None,
                usd_dec(Decimal::MAX),
                CFKind::Notional,
                0.0,
                None,
            )
            .with_principal_delta(usd_dec(Decimal::MIN))
            .with_principal_date(day1)
            .build()
            .expect("Notional -MAX (rank 7)"),
            CashFlowParams::new(day2, None, usd_i(1), CFKind::Fee, 0.0, None)
                .build()
                .expect("day2 fee"),
        ],
        Notional {
            initial: usd_dec(Decimal::MAX),
            amort: Default::default(),
        },
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("same-day MAX+MAX-MAX cancellation valid");
    assert_eq!(
        max_sched.outstanding_by_date().expect("path"),
        vec![(day1, usd_dec(Decimal::MAX))]
    );
    let max_bbf = max_sched.balances_by_flow().expect("max balances_by_flow");
    assert_eq!(max_bbf[0], None, "overflowing intraday group reports None");
    assert_eq!(max_bbf[1], None, "overflowing intraday group reports None");
    assert_eq!(
        max_bbf[2],
        Some((usd_dec(Decimal::MAX), usd_dec(Decimal::MAX)))
    );

    // Wide scale-loss balance cancellation: opening = 1e20, Amortization -1e-10 (rank 2)
    // followed by Notional -(1e20 - 1) (rank 7) -> exact closing 0.9999999999!
    let e20 = Money::from_decimal_str("100000000000000000000", Currency::USD).expect("1e20");
    let e20_minus_1 =
        Money::from_decimal_str("99999999999999999999", Currency::USD).expect("1e20 - 1");
    let neg_e20_minus_1 =
        Money::from_decimal_str("-99999999999999999999", Currency::USD).expect("-(1e20 - 1)");
    let scale_sched = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                day1,
                None,
                usd_dec(dec!(0.0000000001)),
                CFKind::Amortization,
                0.0,
                None,
            )
            .with_principal_delta(usd_dec(dec!(-0.0000000001)))
            .with_principal_date(day1)
            .build()
            .expect("-1e-10"),
            CashFlowParams::new(day1, None, e20_minus_1, CFKind::Notional, 0.0, None)
                .with_principal_delta(neg_e20_minus_1)
                .with_principal_date(day1)
                .build()
                .expect("-(1e20-1)"),
        ],
        Notional {
            initial: e20,
            amort: Default::default(),
        },
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("wide scale-loss balance cancellation valid");
    assert_eq!(
        scale_sched.outstanding_by_date().expect("scale path")[0]
            .1
            .amount_decimal(),
        dec!(0.9999999999)
    );
    assert_eq!(
        scale_sched
            .balances_by_flow()
            .expect("scale_sched balances_by_flow"),
        vec![None, None],
        "intraday 1e20 - 1e-10 is unrepresentable in Decimal and must report [None, None]"
    );

    // Scale-loss negative closing balance rejection: opening = 1e20, Amortization -1e-10 (rank 2),
    // Notional -1e20 (rank 7) -> exact closing is -0.0000000001 < 0!
    // Raw `Decimal::checked_add` silently rounds 1e20 - 1e-10 -> 1e20, then 1e20 - 1e20 = 0 >= 0;
    // exact balance validation MUST reject it!
    let neg_e20 = Money::from_decimal_str("-100000000000000000000", Currency::USD).expect("-1e20");
    let scale_loss_neg = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                day1,
                None,
                usd_dec(dec!(0.0000000001)),
                CFKind::Amortization,
                0.0,
                None,
            )
            .with_principal_delta(usd_dec(dec!(-0.0000000001)))
            .with_principal_date(day1)
            .build()
            .expect("-1e-10"),
            CashFlowParams::new(day1, None, e20, CFKind::Notional, 0.0, None)
                .with_principal_delta(neg_e20)
                .with_principal_date(day1)
                .build()
                .expect("-1e20"),
        ],
        Notional {
            initial: e20,
            amort: Default::default(),
        },
        DayCount::Act365F,
        CashFlowMeta::default(),
    );
    assert_validation_err_contains(scale_loss_neg, "principal repayments exceed outstanding");

    // Same-day net-zero with negative intermediate: opening 100, same-day [-150, +50] -> closing 0.
    let neg_inter = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(day1, None, usd_i(150), CFKind::Amortization, 0.0, None)
                .with_principal_delta(usd_i(-150))
                .with_principal_date(day1)
                .build()
                .expect("-150"),
            CashFlowParams::new(day1, None, usd_i(-50), CFKind::Notional, 0.0, None)
                .with_principal_delta(usd_i(50))
                .with_principal_date(day1)
                .build()
                .expect("+50"),
            CashFlowParams::new(day2, None, usd_i(1), CFKind::Fee, 0.0, None)
                .build()
                .expect("day2 fee"),
        ],
        Notional::par(100.0, Currency::USD).expect("100"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("same-day negative intermediate net 0 valid");
    assert_eq!(
        neg_inter.outstanding_by_date().expect("path"),
        vec![(day1, usd_i(0))]
    );
    let bbf = neg_inter.balances_by_flow().expect("balances_by_flow");
    assert_eq!(bbf[0], None, "intraday negative group must report None");
    assert_eq!(bbf[1], None, "intraday negative group must report None");
    assert_eq!(bbf[2], Some((usd_i(0), usd_i(0))));

    // Payment-date order goes negative (Apr 1: -150), while economic balance_date order stays
    // non-negative (Mar 1: 100 -> 200; Jun 1: 200 -> 50) -> MUST succeed!
    let econ_vs_pay = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                d(2025, Month::April, 1),
                None,
                usd_i(150),
                CFKind::Amortization,
                0.0,
                None,
            )
            .with_principal_delta(usd_i(-150))
            .with_principal_date(d(2025, Month::June, 1))
            .build()
            .expect("pay apr 1, bal jun 1"),
            CashFlowParams::new(
                d(2025, Month::May, 1),
                None,
                usd_i(-100),
                CFKind::Notional,
                0.0,
                None,
            )
            .with_principal_delta(usd_i(100))
            .with_principal_date(d(2025, Month::March, 1))
            .build()
            .expect("pay may 1, bal mar 1"),
        ],
        Notional::par(100.0, Currency::USD).expect("100"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("economic balance_date order valid even when payment-date order dips negative");
    assert_eq!(
        econ_vs_pay.outstanding_by_date().expect("econ path"),
        vec![
            (d(2025, Month::March, 1), usd_i(200)),
            (d(2025, Month::June, 1), usd_i(50)),
        ]
    );

    // balances_by_flow: Fee on a principal-change date returns None, while an accrual-bearing
    // coupon ending on that date returns Some((before, before))!
    let same_day_fee_vs_coupon = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(day1, None, usd_i(25), CFKind::Fixed, 0.25, Some(0.05))
                .with_accrual(
                    CashFlowAccrual::new(issue, day1, DayCount::Act365F, None, Default::default())
                        .expect("acc"),
                )
                .build()
                .expect("coupon on principal date"),
            CashFlowParams::new(day1, None, usd_i(5), CFKind::Fee, 0.0, None)
                .build()
                .expect("fee on principal date"),
            CashFlowParams::new(day1, None, usd_i(200), CFKind::Amortization, 0.0, None)
                .with_principal_delta(usd_i(-200))
                .with_principal_date(day1)
                .build()
                .expect("amort on day1"),
        ],
        Notional::par(1000.0, Currency::USD).expect("1000"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("same-day fee + coupon + amort");
    let bbf_mixed = same_day_fee_vs_coupon
        .balances_by_flow()
        .expect("balances_by_flow");
    assert_eq!(
        bbf_mixed[0],
        Some((usd_i(1000), usd_i(1000))),
        "accrual-bearing coupon reports pre-move stock"
    );
    assert_eq!(
        bbf_mixed[1], None,
        "non-accrual Fee on a principal-change date must report None"
    );
    assert_eq!(bbf_mixed[2], Some((usd_i(1000), usd_i(800))));

    // Tracked schedule rejects nonzero wrong-currency principal_delta with CurrencyMismatch.
    let bad_delta_ccy = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                day1,
                None,
                money_dec(dec!(100), Currency::EUR),
                CFKind::Amortization,
                0.0,
                None,
            )
            .with_principal_delta(money_dec(dec!(-100), Currency::EUR))
            .with_principal_date(day1)
            .build()
            .expect("eur delta"),
        ],
        Notional::par(1000.0, Currency::USD).expect("usd notional"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    );
    assert_currency_mismatch(bad_delta_ccy, Currency::USD, Currency::EUR);

    // merge_cashflow_schedules invalid tracked merges:
    // (a) Two individually valid tracked schedules (Amort -600 each against 1000 notional)
    //     over-amortize when merged into 1000 notional -> Validation("principal repayments exceed outstanding").
    let s_amort_1 = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(day1, None, usd_i(600), CFKind::Amortization, 0.0, None)
                .with_principal_delta(usd_i(-600))
                .with_principal_date(day1)
                .build()
                .expect("s1 amort -600"),
        ],
        Notional::par(1000.0, Currency::USD).expect("1000"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("s1 valid");
    let s_amort_2 = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(day2, None, usd_i(600), CFKind::Amortization, 0.0, None)
                .with_principal_delta(usd_i(-600))
                .with_principal_date(day2)
                .build()
                .expect("s2 amort -600"),
        ],
        Notional::par(1000.0, Currency::USD).expect("1000"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("s2 valid");
    assert_validation_err_contains(
        merge_cashflow_schedules(
            [s_amort_1.clone(), s_amort_2],
            Notional::par(1000.0, Currency::USD).expect("merged 1000"),
            DayCount::Act365F,
        ),
        "principal repayments exceed outstanding",
    );

    // (b) Tracked currency mismatch merge: USD + EUR individually valid tracked schedules
    //     merged against 1000 USD notional -> CurrencyMismatch { expected: USD, actual: EUR }.
    let s_eur = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(
                day2,
                None,
                money_dec(dec!(200), Currency::EUR),
                CFKind::Amortization,
                0.0,
                None,
            )
            .with_principal_delta(money_dec(dec!(-200), Currency::EUR))
            .with_principal_date(day2)
            .build()
            .expect("eur amort -200"),
        ],
        Notional::par(1000.0, Currency::EUR).expect("1000 eur"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("s_eur valid");
    assert_currency_mismatch(
        merge_cashflow_schedules(
            [s_amort_1, s_eur],
            Notional::par(1000.0, Currency::USD).expect("merged 1000 usd"),
            DayCount::Act365F,
        ),
        Currency::USD,
        Currency::EUR,
    );
}

#[test]
fn tier2_schedule_untracked_vs_tracked_and_unsorted_query_errors() {
    let dt = d(2025, Month::May, 1);
    let untracked = CashFlowSchedule::from_flows(
        vec![
            CashFlowParams::new(dt, None, usd_i(100), CFKind::Amortization, 0.0, None)
                .with_principal_delta(usd_i(-100))
                .with_principal_date(dt)
                .build()
                .expect("usd amort"),
            CashFlowParams::new(
                dt,
                None,
                money_dec(dec!(200), Currency::EUR),
                CFKind::Amortization,
                0.0,
                None,
            )
            .with_principal_delta(money_dec(dec!(-200), Currency::EUR))
            .with_principal_date(dt)
            .build()
            .expect("eur amort"),
        ],
        Notional::par(0.0, Currency::USD).expect("zero"),
        DayCount::Act365F,
        CashFlowMeta {
            untracked_principal: true,
            ..Default::default()
        },
    )
    .expect("untracked multi-ccy valid");
    untracked.validate().expect("untracked validate");
    assert_eq!(untracked.dated_flows().expect("dated").len(), 2);
    assert_validation_err_contains(untracked.outstanding_by_date(), "no tracked principal");
    assert_validation_err_contains(
        untracked.outstanding_at_dates(&[dt]),
        "no tracked principal",
    );
    assert_validation_err_contains(untracked.balances_by_flow(), "no tracked principal");
    assert_validation_err_contains(untracked.to_table(true), "no tracked principal");
    let tbl_untracked = untracked.to_table(false).expect("table false");
    assert_schedule_table_columns_exact(&tbl_untracked, false);

    // Empty tracked schedule: to_table(false) and to_table(true) preserve exact column schemas & 0 rows.
    let tracked = CashFlowSchedule::from_flows(
        vec![],
        Notional::par(100.0, Currency::USD).expect("100"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("tracked");
    let empty_tbl_no = tracked.to_table(false).expect("empty table false");
    assert_eq!(empty_tbl_no.row_count, 0);
    assert_schedule_table_columns_exact(&empty_tbl_no, false);
    let empty_tbl_yes = tracked.to_table(true).expect("empty table true");
    assert_eq!(empty_tbl_yes.row_count, 0);
    assert_schedule_table_columns_exact(&empty_tbl_yes, true);

    // Tracked schedule outstanding_at_dates: empty -> Ok([]), duplicates -> Ok, unsorted -> Err.
    assert!(tracked.outstanding_at_dates(&[]).expect("empty").is_empty());
    let d1 = d(2025, Month::January, 1);
    let d2 = d(2025, Month::June, 1);
    assert_eq!(
        tracked
            .outstanding_at_dates(&[d1, d1, d2])
            .expect("dups")
            .len(),
        3
    );
    assert_validation_err_contains(tracked.outstanding_at_dates(&[d2, d1]), "sorted");

    // from_rows boundaries: unsorted rows sort canonically, exact sub-f64 Decimal preserved,
    // and invalid rows (negative accrual_factor, reset_date > date, bad principal_delta currency,
    // over-amortization) are cleanly rejected!
    let base_row = |date: Date, amt: Decimal| CashFlowRow {
        date,
        reset_date: None,
        amount: amt,
        currency: Currency::USD,
        kind: CFKind::Fixed,
        accrual_factor: 0.25,
        rate: Some(0.05),
        accrual: None,
        principal_delta: None,
        principal_date: None,
    };
    let sub_f64 = dec!(1.000000000000000001);
    let rebuilt_unsorted = CashFlowSchedule::from_rows(
        &[base_row(d2, dec!(20)), base_row(d1, sub_f64)],
        Notional::par(100.0, Currency::USD).expect("100"),
        DayCount::Act365F,
        CashFlowMeta::default(),
    )
    .expect("unsorted from_rows succeeds");
    assert_eq!(rebuilt_unsorted.get_flows()[0].get_date(), d1);
    assert_eq!(
        rebuilt_unsorted.get_flows()[0]
            .get_amount()
            .amount_decimal(),
        sub_f64
    );
    assert_eq!(rebuilt_unsorted.get_flows()[1].get_date(), d2);

    let mut bad_af = base_row(d1, dec!(10));
    bad_af.accrual_factor = -0.1;
    assert_validation_err_contains(
        CashFlowSchedule::from_rows(
            &[bad_af],
            Notional::par(100.0, Currency::USD).expect("100"),
            DayCount::Act365F,
            CashFlowMeta::default(),
        ),
        "accrual",
    );

    let mut bad_reset = base_row(d1, dec!(10));
    bad_reset.reset_date = Some(d2);
    assert_validation_err_contains(
        CashFlowSchedule::from_rows(
            &[bad_reset],
            Notional::par(100.0, Currency::USD).expect("100"),
            DayCount::Act365F,
            CashFlowMeta::default(),
        ),
        "reset",
    );

    let bad_delta_row = CashFlowRow {
        date: d1,
        reset_date: None,
        amount: dec!(50),
        currency: Currency::USD,
        kind: CFKind::Amortization,
        accrual_factor: 0.0,
        rate: None,
        accrual: None,
        principal_delta: Some(money_dec(dec!(-50), Currency::EUR)),
        principal_date: Some(d1),
    };
    assert_currency_mismatch(
        CashFlowSchedule::from_rows(
            &[bad_delta_row],
            Notional::par(100.0, Currency::USD).expect("100"),
            DayCount::Act365F,
            CashFlowMeta::default(),
        ),
        Currency::USD,
        Currency::EUR,
    );

    let over_amort_row = CashFlowRow {
        date: d1,
        reset_date: None,
        amount: dec!(500),
        currency: Currency::USD,
        kind: CFKind::Amortization,
        accrual_factor: 0.0,
        rate: None,
        accrual: None,
        principal_delta: Some(usd_i(-500)),
        principal_date: Some(d1),
    };
    assert_validation_err_contains(
        CashFlowSchedule::from_rows(
            &[over_amort_row],
            Notional::par(100.0, Currency::USD).expect("100"),
            DayCount::Act365F,
            CashFlowMeta::default(),
        ),
        "principal repayments exceed outstanding",
    );

    // schedule_from_dated_flows rejects ALL 7 principal-like CFKinds.
    for principal_kind in [
        CFKind::Notional,
        CFKind::Pik,
        CFKind::Amortization,
        CFKind::PrePayment,
        CFKind::RevolvingDraw,
        CFKind::RevolvingRepayment,
        CFKind::DefaultedNotional,
    ] {
        assert_validation_err_contains(
            schedule_from_dated_flows(
                vec![(dt, usd_i(100))],
                principal_kind,
                DayCount::Act365F,
                ScheduleBuildOpts::default(),
            ),
            "principal",
        );
    }
}

#[test]
fn tier2_json_bridge_error_paths_and_strict_serde() {
    let issue = d(2025, Month::January, 1);
    let mid = d(2026, Month::January, 1);
    let mat = d(2027, Month::January, 1);
    let fixed_spec = FixedCouponSpec {
        coupon_type: CouponType::Cash,
        rate: dec!(0.05),
        schedule: annual_30360(),
    };
    let float_spec = FloatingCouponSpec {
        coupon_type: CouponType::Cash,
        rate_spec: FloatingRateSpec {
            index_id: "USD-FLOAT".into(),
            forward_curve_id: CurveId::new("USD-FLOAT"),
            spread_bp: dec!(100),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: Default::default(),
            reset_frequency: Tenor::annual(),
            index_tenor: None,
            reset_lag_days: 0,
            fixing_calendar_id: None,
            compounding: None,
            overnight_basis: None,
            index_day_count: None,
        },
        schedule: annual_30360(),
    };

    // Every floating CouponLegSpec variant with `as_of: Some(...)` and `market: None` MUST fail.
    let floating_programs = [
        vec![CouponLegSpec::Floating {
            spec: float_spec.clone(),
        }],
        vec![
            CouponLegSpec::FixedWindow {
                start: issue,
                end: mid,
                spec: fixed_spec.clone(),
            },
            CouponLegSpec::FloatingWindow {
                start: mid,
                end: mat,
                spec: float_spec.clone(),
            },
        ],
        vec![CouponLegSpec::FixedToFloat {
            switch: mid,
            fixed: fixed_spec,
            floating: float_spec.clone(),
        }],
        vec![CouponLegSpec::FloatingMarginProgram {
            steps: vec![MarginStepSpec {
                date: mid,
                spread_bp: dec!(150),
            }],
            base: float_spec,
        }],
    ];
    for program in floating_programs {
        let spec = CashflowScheduleBuildSpec {
            notional: Notional::par(1000.0, Currency::USD).expect("par"),
            issue_date: issue,
            maturity: mat,
            coupon_program: program,
            payment_program: vec![],
            fees: vec![],
            principal_events: vec![],
            principal_exchange: PrincipalExchange::InitialAndFinal,
            prepayment_application_order: PrepaymentApplicationOrder::InverseOrder,
            as_of: Some(issue),
        };
        assert_validation_err_contains(spec.build(None, None), "market");
    }

    // Strict deny_unknown_fields on JSON DTOs — explicitly assert `"unknown field"`!
    let bad_dated = r#"{"date":"2025-01-01","amount":{"amount":"10","currency":"USD"},"extra":1}"#;
    assert_serde_err_contains(
        serde_json::from_str::<DatedFlowJson>(bad_dated),
        "unknown field",
    );

    let bad_ladder = r#"{"year":2025,"non_principal":1.0,"principal":0.0,"pv":1.0,"extra":true}"#;
    assert_serde_err_contains(
        serde_json::from_str::<CalendarYearLadderRow>(bad_ladder),
        "unknown field",
    );

    let bad_agg = r#"{"2025Q1":{"USD":{"amount":"10","currency":"EUR"}}}"#;
    assert_serde_err_contains(
        serde_json::from_str::<PeriodAggregation>(bad_agg),
        "currency",
    );

    // CashFlowSchedule JSON deserialization rejects unknown fields AND over-amortized payloads.
    let valid_sched = CashFlowSchedule::from_flows(
        vec![],
        Notional::par(100.0, Currency::USD).expect("100"),
        DayCount::Act360,
        CashFlowMeta {
            issue_date: Some(issue),
            ..Default::default()
        },
    )
    .expect("valid");
    let mut val = serde_json::to_value(&valid_sched).expect("to_value");
    val["unknown_extra_key"] = serde_json::json!(123);
    assert_serde_err_contains(
        serde_json::from_value::<CashFlowSchedule>(val),
        "unknown field",
    );

    // Valid wire schema control payload (amortize 50 of 100) MUST deserialize Ok!
    let mk_wire_amort_json = |amt: &str, neg_amt: &str| {
        serde_json::json!({
            "flows": [{
                "date": "2025-06-01",
                "amount": { "amount": amt, "currency": "USD" },
                "kind": "amortization",
                "accrual_factor": 0.0,
                "principal_delta": { "amount": neg_amt, "currency": "USD" },
                "principal_date": "2025-06-01"
            }],
            "notional": { "initial": { "amount": "100", "currency": "USD" }, "amort": "none" },
            "day_count": "act_360",
            "meta": { "calendar_ids": [], "commitment": null }
        })
    };
    let control_ok = serde_json::from_value::<CashFlowSchedule>(mk_wire_amort_json("50", "-50"))
        .expect("valid non-over-amortized control wire payload MUST deserialize Ok");
    assert_eq!(
        control_ok.outstanding_by_date().expect("path")[0]
            .1
            .amount_decimal(),
        dec!(50)
    );

    // Mutating the exact same valid wire schema to over-amortize 500 of 100 MUST reach
    // CashFlowSchedule::from_flows and fail specifically on negative principal balance!
    assert_serde_err_contains(
        serde_json::from_value::<CashFlowSchedule>(mk_wire_amort_json("500", "-500")),
        "principal repayments exceed outstanding",
    );
}
