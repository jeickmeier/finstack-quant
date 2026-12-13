//! Tier 2 boundary, corner-case, error, and proptest invariant tests for Areas 7 & 8:
//! 8. Fixings (`materialize_fixings`, `project_fixings`, `project_fixing_observations`)
//! 7. Debt Sculpting (`sculpt_debt`, `SculptingRequest`, `SculptedDebtResult`)

use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowMeta, CashFlowSchedule, Notional, RateSpec, merge_cashflow_schedules,
};
use finstack_quant_cashflows::fixings::{
    ProjectedFixing, materialize_fixings, project_fixing_observations, project_fixings,
};
use finstack_quant_cashflows::sculpting::{
    CfadsAlignment, SculptingBindingConstraint, SculptingConstraints, SculptingRequest,
    TargetDscrSpec, sculpt_debt,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_core::table::TableColumnData;
use finstack_quant_core::types::CurveId;
use proptest::prelude::*;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use time::Month;

use super::super::support::{
    annual_30360, assert_currency_mismatch, assert_input_not_found,
    assert_sculpt_table_matches_periods, assert_serde_err_contains, assert_validation_err_contains,
    d, money_dec, quarterly_act360, usd,
};

// ---------------------------------------------------------------------------
// Area 8: Fixings Boundaries & Proptest (5 tests)
// ---------------------------------------------------------------------------

#[test]
fn tier2_signed_zero_total_cmp_normalization_and_conflict_semantics() {
    let dt = d(2025, Month::January, 7);
    let mk_sched = |val: Option<f64>| {
        CashFlowSchedule::from_flows(
            vec![],
            Notional::par(1.0, Currency::USD).expect("par"),
            DayCount::Act360,
            CashFlowMeta {
                projected_fixings: vec![ProjectedFixing {
                    series_id: "FIXING:USD-SOFR".into(),
                    date: dt,
                    value: val,
                }],
                ..Default::default()
            },
        )
        .expect("sched")
    };

    // 1. merge_cashflow_schedules exercises normalize_projected_fixings:
    // Some(-0.0) and Some(+0.0) MUST BOTH survive with -0.0 ordered BEFORE +0.0!
    let merged_diff = merge_cashflow_schedules(
        [mk_sched(Some(0.0)), mk_sched(Some(-0.0))],
        Notional::par(1.0, Currency::USD).expect("par"),
        DayCount::Act360,
    )
    .expect("merge -0/+0");
    let fixings = &merged_diff.get_meta().projected_fixings;
    assert_eq!(
        fixings.len(),
        2,
        "-0.0 and +0.0 must stay distinct under total_cmp"
    );
    assert_eq!(
        fixings[0].value.expect("v0").to_bits(),
        (-0.0_f64).to_bits()
    );
    assert_eq!(fixings[1].value.expect("v1").to_bits(), (0.0_f64).to_bits());

    // Merging two identical Some(-0.0) collapses to one Some(-0.0).
    let merged_same = merge_cashflow_schedules(
        [mk_sched(Some(-0.0)), mk_sched(Some(-0.0))],
        Notional::par(1.0, Currency::USD).expect("par"),
        DayCount::Act360,
    )
    .expect("merge -0/-0");
    assert_eq!(merged_same.get_meta().projected_fixings.len(), 1);
    assert_eq!(
        merged_same.get_meta().projected_fixings[0]
            .value
            .expect("v")
            .to_bits(),
        (-0.0_f64).to_bits()
    );

    // 2. materialize_fixings AND project_fixing_observations reject [Some(-0.0), Some(+0.0)]!
    let market = MarketContext::new();
    let old_date = d(2025, Month::January, 6);
    let new_date = d(2025, Month::January, 10);
    assert_validation_err_contains(
        materialize_fixings(&market, [&merged_diff], old_date, new_date),
        "conflicting pre-roll projections",
    );
    assert_validation_err_contains(
        project_fixing_observations(
            &market,
            &merged_diff.get_meta().projected_fixings,
            old_date,
            new_date,
        ),
        "conflicting pre-roll projections",
    );

    // Identical [Some(-0.0), Some(-0.0)] and [None, Some(-0.0)] succeed cleanly!
    let ok_mat = materialize_fixings(&market, [&merged_same], old_date, new_date)
        .expect("identical -0.0 succeeds");
    assert_eq!(
        ok_mat
            .get_series("FIXING:USD-SOFR")
            .expect("series")
            .get_value_exact(dt)
            .expect("val"),
        0.0
    );
    let ok_none_pair = project_fixing_observations(
        &market,
        &[
            ProjectedFixing {
                series_id: "FIXING:USD-SOFR".into(),
                date: dt,
                value: None,
            },
            ProjectedFixing {
                series_id: "FIXING:USD-SOFR".into(),
                date: dt,
                value: Some(-0.0),
            },
        ],
        old_date,
        new_date,
    )
    .expect("[None, Some(-0.0)] succeeds");
    assert!(ok_none_pair.get_series("FIXING:USD-SOFR").is_ok());
}

#[test]
fn tier2_malformed_series_ids_backward_window_and_equal_date_shortcut() {
    let market = MarketContext::new();
    let old_date = d(2025, Month::January, 10);
    let earlier = d(2025, Month::January, 9);
    let new_date = d(2025, Month::January, 15);
    let far_future = d(2026, Month::June, 1);

    let sched_none = CashFlowSchedule::from_flows(
        vec![],
        Notional::par(1.0, Currency::USD).expect("par"),
        DayCount::Act360,
        CashFlowMeta {
            projected_fixings: vec![ProjectedFixing {
                series_id: "FIXING:USD-SOFR".into(),
                date: d(2025, Month::January, 13),
                value: None,
            }],
            ..Default::default()
        },
    )
    .expect("sched");

    // 1. Backward window fails on all 3 entry points.
    assert_validation_err_contains(
        materialize_fixings(&market, [&sched_none], old_date, earlier),
        "forward date window",
    );
    assert_validation_err_contains(
        project_fixings(&market, &sched_none, old_date, earlier),
        "forward date window",
    );
    assert_validation_err_contains(
        project_fixing_observations(
            &market,
            &sched_none.get_meta().projected_fixings,
            old_date,
            earlier,
        ),
        "forward date window",
    );

    // 2. Equal-date shortcut returns cloned MarketContext untouched even with value: None.
    let eq = materialize_fixings(&market, [&sched_none], old_date, old_date).expect("eq date");
    assert_input_not_found(eq.get_series("FIXING:USD-SOFR"), "FIXING:USD-SOFR");

    // 3. Malformed series_id rejected EVEN when date lies completely outside (old_date, new_date]!
    for bad_id in [
        "USD-SOFR",
        "FIXING:",
        "FIXING:   ",
        "FIXING: USD-SOFR",
        "FIXING:USD-SOFR ",
        "FIXING:FIXING:USD-SOFR",
    ] {
        let obs = [ProjectedFixing {
            series_id: bad_id.into(),
            date: far_future,
            value: Some(0.05),
        }];
        assert_validation_err_contains(
            project_fixing_observations(&market, &obs, old_date, new_date),
            "series",
        );
    }
}

#[test]
fn tier2_conflicting_duplicate_and_nonfinite_atomic_market_preservation() {
    let market = MarketContext::new();
    let old_date = d(2025, Month::April, 14);
    let new_date = d(2025, Month::April, 23);
    let valid_a = ProjectedFixing {
        series_id: "FIXING:USD-SOFR".into(),
        date: d(2025, Month::April, 15),
        value: Some(0.043),
    };

    let failing_batches: Vec<(Vec<ProjectedFixing>, &str)> = vec![
        // (a) 1e-13 conflict
        (
            vec![
                valid_a.clone(),
                ProjectedFixing {
                    series_id: "FIXING:EUR-ESTR".into(),
                    date: d(2025, Month::April, 15),
                    value: Some(0.03),
                },
                ProjectedFixing {
                    series_id: "FIXING:EUR-ESTR".into(),
                    date: d(2025, Month::April, 15),
                    value: Some(0.03 + 1e-13),
                },
            ],
            "conflicting",
        ),
        // (b) NaN
        (
            vec![
                valid_a.clone(),
                ProjectedFixing {
                    series_id: "FIXING:EUR-ESTR".into(),
                    date: d(2025, Month::April, 15),
                    value: Some(f64::NAN),
                },
            ],
            "finite",
        ),
        // (c) NEG_INFINITY
        (
            vec![
                valid_a.clone(),
                ProjectedFixing {
                    series_id: "FIXING:EUR-ESTR".into(),
                    date: d(2025, Month::April, 15),
                    value: Some(f64::NEG_INFINITY),
                },
            ],
            "finite",
        ),
        // (d) Missing None
        (
            vec![
                valid_a.clone(),
                ProjectedFixing {
                    series_id: "FIXING:EUR-ESTR".into(),
                    date: d(2025, Month::April, 15),
                    value: None,
                },
            ],
            "missing",
        ),
        // (e) Term non-publication day (Good Friday 2025-04-18 for USD-SOFR-3M)
        (
            vec![
                valid_a,
                ProjectedFixing {
                    series_id: "FIXING:USD-SOFR-3M".into(),
                    date: d(2025, Month::April, 18),
                    value: Some(0.045),
                },
            ],
            "publication",
        ),
    ];

    for (batch, needle) in failing_batches {
        assert_validation_err_contains(
            project_fixing_observations(&market, &batch, old_date, new_date),
            needle,
        );
        // Original market remains completely untouched (series A never leaked).
        assert_input_not_found(market.get_series("FIXING:USD-SOFR"), "FIXING:USD-SOFR");
        assert_input_not_found(market.get_series("FIXING:EUR-ESTR"), "FIXING:EUR-ESTR");
    }
}

#[test]
fn tier2_projected_fixing_serde_rejects_nonfinite_and_unknown_fields() {
    let dt = d(2025, Month::January, 6);
    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
        let pf = ProjectedFixing {
            series_id: "FIXING:USD-SOFR".into(),
            date: dt,
            value: Some(bad),
        };
        assert_serde_err_contains(serde_json::to_string(&pf), "finite");
    }

    for ok_val in [None, Some(0.05)] {
        let pf = ProjectedFixing {
            series_id: "FIXING:USD-SOFR".into(),
            date: dt,
            value: ok_val,
        };
        let wire = serde_json::to_string(&pf).expect("serialize");
        let back: ProjectedFixing = serde_json::from_str(&wire).expect("deserialize");
        assert_eq!(back, pf);
    }

    let unknown = r#"{"series_id":"FIXING:USD-SOFR","date":"2025-01-06","value":0.05,"extra":1}"#;
    assert_serde_err_contains(
        serde_json::from_str::<ProjectedFixing>(unknown),
        "unknown field",
    );
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn tier2_proptest_materialize_partition_and_order_invariance(
        rates_bp in prop::collection::vec(10i32..=900, 6..=12),
        split_count in 1usize..=4,
        rot in 0usize..=20,
    ) {
        let old_date = d(2025, Month::January, 6);
        let new_date = d(2025, Month::January, 24);
        let series_ids = ["FIXING:USD-SOFR", "FIXING:EUR-ESTR", "FIXING:CHF-SARON"];
        let dates = [
            d(2025, Month::January, 7),
            d(2025, Month::January, 8),
            d(2025, Month::January, 9),
            d(2025, Month::January, 10),
        ];

        // Since rates_bp.len() <= 12 == series_ids.len() * dates.len(), every index i maps to a
        // unique (series_id, date) slot, giving every slot its own distinct random rate from `bp`!
        let mut base = Vec::new();
        for (i, &bp) in rates_bp.iter().enumerate() {
            let sid = series_ids[i % series_ids.len()];
            let dt = dates[i / series_ids.len()];
            let canonical_rate = f64::from(bp) * 1e-4;
            base.push(ProjectedFixing {
                series_id: sid.into(),
                date: dt,
                value: Some(canonical_rate),
            });
            // Inject consistent duplicate + None to verify dedup invariance.
            base.push(ProjectedFixing {
                series_id: sid.into(),
                date: dt,
                value: None,
            });
        }

        let mut permuted = base.clone();
        let r = rot % permuted.len();
        permuted.rotate_left(r);
        permuted.reverse();

        let mk_sched = |fixings: Vec<ProjectedFixing>| {
            CashFlowSchedule::from_flows(
                vec![],
                Notional::par(1.0, Currency::USD).expect("par"),
                DayCount::Act360,
                CashFlowMeta {
                    projected_fixings: fixings,
                    ..Default::default()
                },
            )
            .expect("sched")
        };

        let single = mk_sched(base);
        let chunks: Vec<CashFlowSchedule> = (0..split_count)
            .map(|k| {
                let part: Vec<_> = permuted
                    .iter()
                    .enumerate()
                    .filter(|(idx, _)| idx % split_count == k)
                    .map(|(_, v)| v.clone())
                    .collect();
                mk_sched(part)
            })
            .collect();

        let market = MarketContext::new();
        let rolled_single = materialize_fixings(&market, [&single], old_date, new_date).expect("single");
        let rolled_multi = materialize_fixings(&market, chunks.iter(), old_date, new_date).expect("multi");

        for sid in series_ids {
            let o1 = rolled_single.get_series(sid).ok().map(|s| s.observations());
            let o2 = rolled_multi.get_series(sid).ok().map(|s| s.observations());
            prop_assert_eq!(o1, o2, "series {} mismatch across partition/order", sid);
        }
    }
}

// ---------------------------------------------------------------------------
// Area 7: Debt Sculpting Boundaries & Proptest (5 tests)
// ---------------------------------------------------------------------------

fn base_sculpt_req() -> SculptingRequest {
    SculptingRequest {
        issue_date: d(2025, Month::January, 1),
        maturity: d(2029, Month::January, 1),
        currency: Currency::USD,
        cfads: vec![
            (d(2026, Month::January, 1), usd(130.0)),
            (d(2027, Month::January, 1), usd(150.0)),
            (d(2028, Month::January, 1), usd(170.0)),
            (d(2029, Month::January, 1), usd(190.0)),
        ],
        cfads_alignment: CfadsAlignment::Exact,
        target_dscr: TargetDscrSpec::Constant { dscr: 1.30 },
        rate: RateSpec::Fixed { rate: 0.07 },
        schedule: annual_30360(),
        periodic_fee_bp: Decimal::ZERO,
        constraints: SculptingConstraints::default(),
        as_of: None,
    }
}

#[test]
fn tier2_sculpt_request_validation_and_currency_mismatch_matrix() {
    let base = base_sculpt_req();

    // issue >= maturity
    let mut r = base.clone();
    r.issue_date = r.maturity;
    assert_validation_err_contains(sculpt_debt(&r, None), "issue_date");

    // empty cfads
    let mut r = base.clone();
    r.cfads.clear();
    assert_validation_err_contains(sculpt_debt(&r, None), "cfads");

    // cfads currency mismatch
    let mut r = base.clone();
    r.cfads[0].1 = money_dec(dec!(130), Currency::EUR);
    assert_currency_mismatch(sculpt_debt(&r, None), Currency::USD, Currency::EUR);

    // negative cfads
    let mut r = base.clone();
    r.cfads[1].1 = usd(-10.0);
    assert_validation_err_contains(sculpt_debt(&r, None), "cfads");

    // invalid Constant & Stepped TargetDscrSpec
    for (bad_dscr, needle) in [
        (TargetDscrSpec::Constant { dscr: 0.0 }, "dscr"),
        (TargetDscrSpec::Constant { dscr: -1.0 }, "dscr"),
        (TargetDscrSpec::Constant { dscr: f64::NAN }, "dscr"),
        (
            TargetDscrSpec::Constant {
                dscr: f64::INFINITY,
            },
            "dscr",
        ),
        (TargetDscrSpec::Stepped { schedule: vec![] }, "stepped"),
        (
            TargetDscrSpec::Stepped {
                schedule: vec![
                    (d(2025, Month::January, 1), 1.2),
                    (d(2025, Month::January, 1), 1.3),
                ],
            },
            "strictly increasing",
        ),
        (
            TargetDscrSpec::Stepped {
                schedule: vec![
                    (d(2026, Month::January, 1), 1.2),
                    (d(2025, Month::January, 1), 1.3),
                ],
            },
            "strictly increasing",
        ),
        // First step after first accrual_end (2026-01-01)
        (
            TargetDscrSpec::Stepped {
                schedule: vec![(d(2026, Month::June, 1), 1.3)],
            },
            "dscr",
        ),
    ] {
        let mut r = base.clone();
        r.target_dscr = bad_dscr;
        assert_validation_err_contains(sculpt_debt(&r, None), needle);
    }

    // negative periodic_fee_bp
    let mut r = base.clone();
    r.periodic_fee_bp = dec!(-1);
    assert_validation_err_contains(sculpt_debt(&r, None), "periodic_fee_bp");

    // grace_end out of [issue, maturity)
    for bad_grace in [d(2024, Month::December, 31), d(2029, Month::January, 1)] {
        let mut r = base.clone();
        r.constraints.grace_end = Some(bad_grace);
        assert_validation_err_contains(sculpt_debt(&r, None), "grace_end");
    }

    // target_balloon currency mismatch, negative, > unconstrained, > max_debt
    let mut r = base.clone();
    r.constraints.target_balloon = Some(money_dec(dec!(10), Currency::EUR));
    assert_currency_mismatch(sculpt_debt(&r, None), Currency::USD, Currency::EUR);

    let mut r = base.clone();
    r.constraints.target_balloon = Some(usd(-1.0));
    assert_validation_err_contains(sculpt_debt(&r, None), "target_balloon");

    let mut r = base.clone();
    r.constraints.target_balloon = Some(usd(10_000.0));
    assert_validation_err_contains(sculpt_debt(&r, None), "balloon");

    let mut r = base.clone();
    r.constraints.max_debt = Some(usd(100.0));
    r.constraints.target_balloon = Some(usd(150.0));
    assert_validation_err_contains(sculpt_debt(&r, None), "target_balloon");

    // max_debt currency mismatch / <= 0
    let mut r = base.clone();
    r.constraints.max_debt = Some(money_dec(dec!(100), Currency::EUR));
    assert_currency_mismatch(sculpt_debt(&r, None), Currency::USD, Currency::EUR);

    let mut r = base.clone();
    r.constraints.max_debt = Some(usd(0.0));
    assert_validation_err_contains(sculpt_debt(&r, None), "max_debt");

    // min_llcr <= 0 / NaN & llcr_discount_curve_id without MarketContext
    for bad_llcr in [0.0, -1.0, f64::NAN] {
        let mut r = base.clone();
        r.constraints.min_llcr = Some(bad_llcr);
        assert_validation_err_contains(sculpt_debt(&r, None), "min_llcr");
    }
    let mut r = base;
    r.constraints.llcr_discount_curve_id = Some(CurveId::new("USD-OIS"));
    assert_validation_err_contains(sculpt_debt(&r, None), "market");
}

#[test]
fn tier2_sculpt_cfads_alignment_exact_and_aggregate_boundaries() {
    let base = base_sculpt_req();

    // Exact: duplicate, missing, extra date all error; reversed valid matches sorted bit-for-bit!
    let mut dup = base.clone();
    dup.cfads[1].0 = dup.cfads[0].0;
    assert_validation_err_contains(sculpt_debt(&dup, None), "duplicate");

    let mut missing = base.clone();
    missing.cfads.pop();
    assert_validation_err_contains(sculpt_debt(&missing, None), "exact cfads alignment expects");

    let mut extra = base.clone();
    extra.cfads.push((d(2025, Month::June, 1), usd(10.0)));
    assert_validation_err_contains(sculpt_debt(&extra, None), "exact cfads alignment expects");

    let mut rev = base.clone();
    rev.cfads.reverse();
    let r_sorted = sculpt_debt(&base, None).expect("sorted exact");
    let r_rev = sculpt_debt(&rev, None).expect("reversed exact");
    assert_eq!(
        r_sorted.sized_principal.amount_decimal(),
        r_rev.sized_principal.amount_decimal()
    );

    // AggregateByPeriod: boundary (accrual_start, accrual_end].
    let mut agg_req = base;
    agg_req.cfads_alignment = CfadsAlignment::AggregateByPeriod;

    // Date on issue_date (== first_start) MUST error!
    let mut on_start = agg_req.clone();
    on_start.cfads.push((d(2025, Month::January, 1), usd(10.0)));
    assert_validation_err_contains(sculpt_debt(&on_start, None), "outside");

    // Date after maturity (> last_end) MUST error!
    let mut past_end = agg_req.clone();
    past_end.cfads.push((d(2029, Month::January, 2), usd(10.0)));
    assert_validation_err_contains(sculpt_debt(&past_end, None), "outside");

    // Date on exact interior accrual_end (2026-01-01) goes into period 0, NOT period 1!
    // Period 1 (2026-01-01..2027-01-01) has NO entries -> gets 0.0!
    let mut boundary = agg_req;
    boundary.cfads = vec![
        (d(2026, Month::January, 1), usd(100.0)),
        (d(2028, Month::January, 1), usd(150.0)),
        (d(2029, Month::January, 1), usd(150.0)),
    ];
    let res_b = sculpt_debt(&boundary, None).expect("boundary aggregate");
    assert!((res_b.periods[0].cfads.amount() - 100.0).abs() < 1e-9);
    assert!((res_b.periods[1].cfads.amount() - 0.0).abs() < 1e-9);
    assert!((res_b.periods[2].cfads.amount() - 150.0).abs() < 1e-9);
}

#[test]
fn tier2_sculpt_brent_uplift_stress_with_balloon_dip_grace_and_tighter_cap() {
    let issue = d(2025, Month::January, 1);
    let mat = d(2029, Month::January, 1);

    // Y1 grace + moderate Y2 dip (90) + positive balloon (100) + BOTH MaxDebt & MinLlcr:
    // because balloon PV does not scale with 1/lambda, closed-form guess fails 1e-9 -> BrentSolver executes!
    let base_req = SculptingRequest {
        issue_date: issue,
        maturity: mat,
        currency: Currency::USD,
        cfads: vec![
            (d(2026, Month::January, 1), usd(140.0)),
            (d(2027, Month::January, 1), usd(90.0)),
            (d(2028, Month::January, 1), usd(200.0)),
            (d(2029, Month::January, 1), usd(220.0)),
        ],
        cfads_alignment: CfadsAlignment::Exact,
        target_dscr: TargetDscrSpec::Constant { dscr: 1.25 },
        rate: RateSpec::Fixed { rate: 0.06 },
        schedule: annual_30360(),
        periodic_fee_bp: dec!(25),
        constraints: SculptingConstraints {
            grace_end: Some(d(2026, Month::January, 1)),
            target_balloon: Some(usd(100.0)),
            max_debt: Some(usd(260.0)),
            min_llcr: Some(1.80),
            llcr_discount_curve_id: None,
            non_negative_principal: true,
        },
        as_of: None,
    };

    let r1 = sculpt_debt(&base_req, None).expect("MaxDebt tighter than MinLlcr");
    assert_eq!(r1.binding_constraint, SculptingBindingConstraint::MaxDebt);
    assert!((r1.sized_principal.amount() - 260.0).abs() < 1e-6);
    assert!(r1.dscr_uplift_factor > 1.0);
    let naive_1 = r1.unconstrained_principal.amount() / r1.sized_principal.amount();
    assert!(
        (r1.dscr_uplift_factor - naive_1).abs() > 1e-3,
        "BrentSolver must produce non-naive uplift with balloon+dip+grace: {} vs {naive_1}",
        r1.dscr_uplift_factor
    );
    for p in &r1.periods {
        assert!(p.scheduled_principal.amount() >= -1e-9);
        assert!(p.actual_dscr.expect("dscr") >= 1.25 - 1e-5);
    }

    // Make MinLlcr strictly tighter than MaxDebt (min_llcr = 2.60 -> cap < 260.0).
    let mut r2_req = base_req;
    r2_req.constraints.min_llcr = Some(2.60);
    let r2 = sculpt_debt(&r2_req, None).expect("MinLlcr tighter than MaxDebt");
    assert_eq!(r2.binding_constraint, SculptingBindingConstraint::MinLlcr);
    assert!(r2.sized_principal.amount() < 260.0);
    assert!((r2.llcr.expect("llcr") - 2.60).abs() < 1e-6);
    assert!(r2.dscr_uplift_factor > r1.dscr_uplift_factor);
    assert!((r2.periods[3].closing_balance.amount() - 100.0).abs() < 1e-6);
}

#[test]
fn tier2_sculpt_all_zero_cfads() {
    let mut zero_req = base_sculpt_req();
    for (_, amt) in &mut zero_req.cfads {
        *amt = Money::zero(Currency::USD);
    }
    let z = sculpt_debt(&zero_req, None).expect("all-zero CFADS succeeds");
    assert_eq!(z.sized_principal, Money::zero(Currency::USD));
    assert_eq!(z.binding_constraint, SculptingBindingConstraint::Dscr);
    assert_eq!(z.dscr_uplift_factor, 1.0);
    assert_eq!(z.llcr, None);
    assert_eq!(z.min_dscr, 0.0);
    assert_eq!(z.average_dscr, 0.0);
    assert!(z.periods.iter().all(|p| p.actual_dscr.is_none()));
    let tbl = z.to_table().expect("zero cfads table");
    let TableColumnData::NullableFloat64(ref dscr_col) = tbl.columns[5].data else {
        panic!("actual_dscr column must be NullableFloat64");
    };
    assert!(dscr_col.iter().all(Option::is_none));
}

#[test]
fn tier2_sculpt_capitalizes_only_unpaid_interest_when_opted_in() {
    let mut dip_true = base_sculpt_req();
    dip_true.cfads = vec![
        (d(2026, Month::January, 1), usd(20.0)),
        (d(2027, Month::January, 1), usd(200.0)),
        (d(2028, Month::January, 1), usd(200.0)),
        (d(2029, Month::January, 1), usd(200.0)),
    ];
    let mut dip_false = dip_true.clone();
    dip_false.constraints.non_negative_principal = false;

    let res_true = sculpt_debt(&dip_true, None).expect("non_negative true");
    let res_false = sculpt_debt(&dip_false, None).expect("non_negative false");
    assert!(
        res_false.unconstrained_principal.amount() > res_true.unconstrained_principal.amount(),
        "non_negative_principal=false must yield strictly larger unconstrained capacity"
    );
    assert!(
        res_true
            .periods
            .iter()
            .all(|p| p.capitalized_interest == usd(0.0))
    );
    assert!(matches!(
        res_true.amortization,
        AmortizationSpec::CustomPrincipal { .. }
    ));

    // Annual 30/360: discount cash debt service at 7%, then defer the
    // difference between the first coupon and the first service budget.
    let capacity: f64 = dip_false
        .cfads
        .iter()
        .zip(1..)
        .map(|((_, cash), year)| cash.amount() / 1.30 / 1.07_f64.powi(year))
        .sum();
    assert!((res_false.sized_principal.amount() - capacity).abs() < 1e-10);
    let first = &res_false.periods[0];
    let expected_pik = capacity * 0.07 - 20.0 / 1.30;
    assert!((first.capitalized_interest.amount() - expected_pik).abs() < 1e-10);
    assert_eq!(first.scheduled_principal, usd(0.0));
    let AmortizationSpec::Sculpted { items } = &res_false.amortization else {
        panic!("capitalization must survive a replay of the amortization rule");
    };
    assert_eq!(
        items[0],
        (first.accrual_end, first.capitalized_interest.checked_neg())
    );
    let mut pik_rows = res_false
        .schedule
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Pik);
    let pik = pik_rows.next().expect("one PIK movement");
    assert_eq!(pik.get_amount(), usd(0.0));
    assert_eq!(pik.get_balance_date(), Some(first.accrual_end));
    assert_eq!(pik.get_principal_delta(), Some(first.capitalized_interest));
    assert!(pik_rows.next().is_none());

    let mut balance = res_false.sized_principal;
    for p in &res_false.periods {
        assert_eq!(p.opening_balance, balance);
        let gross = p.interest.amount() + p.capitalized_interest.amount();
        assert!((gross - balance.amount() * 0.07).abs() < 1e-10);
        let cash = p.interest.amount() + p.scheduled_principal.amount();
        assert!((cash - p.cfads.amount() / 1.30).abs() < 1e-10);
        assert!((p.actual_dscr.expect("positive service") - 1.30).abs() < 1e-10);
        balance = balance
            .checked_sum_exact([p.capitalized_interest, p.scheduled_principal.checked_neg()])
            .expect("exact balance");
        assert_eq!(p.closing_balance, balance);
    }
    assert_eq!(balance, usd(0.0));
    assert_sculpt_table_matches_periods(
        &res_false.to_table().expect("PIK table"),
        &res_false.periods,
        "USD",
    );

    let mut fees = dip_false.clone();
    fees.periodic_fee_bp = dec!(1000);
    assert!(sculpt_debt(&fees, None).is_err(), "fees cannot capitalize");
    dip_false.constraints.grace_end = Some(first.accrual_end);
    assert!(
        sculpt_debt(&dip_false, None).is_err(),
        "interest-only grace cannot capitalize"
    );
}

#[test]
fn tier2_sculpt_zero_first_cfads_capitalizes_the_full_coupon() {
    let mut req = base_sculpt_req();
    req.cfads[0].1 = usd(0.0);
    req.constraints.non_negative_principal = false;
    let result = sculpt_debt(&req, None).expect("later repayments cover first coupon");
    let first = &result.periods[0];
    assert!(result.sized_principal.amount() > 0.0);
    assert_eq!(first.interest, usd(0.0));
    assert_eq!(first.total_debt_service, usd(0.0));
    assert_eq!(first.actual_dscr, None);
    assert!(
        (first.capitalized_interest.amount() - result.sized_principal.amount() * 0.07).abs()
            < 1e-10
    );
    assert_eq!(first.closing_balance, result.periods[1].opening_balance);
    assert_eq!(
        result.periods.last().expect("maturity").closing_balance,
        usd(0.0)
    );
    assert!((result.min_dscr - 1.30).abs() < 1e-10);
    assert!((result.average_dscr - 1.30).abs() < 1e-10);

    req.constraints.max_debt = Some(usd(100.0));
    let capped = sculpt_debt(&req, None).expect("capped loan defers its full 7% coupon");
    assert_eq!(
        capped.binding_constraint,
        SculptingBindingConstraint::MaxDebt
    );
    let first = &capped.periods[0];
    assert_eq!(first.interest, usd(0.0));
    assert_eq!(first.capitalized_interest, usd(7.0));
    assert_eq!(first.closing_balance, usd(107.0));
}

#[test]
fn tier2_sculpt_final_coupon_can_restore_the_balloon_via_pik() {
    let mut req = base_sculpt_req();
    req.maturity = d(2027, Month::January, 1);
    req.cfads = vec![
        (d(2026, Month::January, 1), usd(120.0)),
        (req.maturity, usd(5.0)),
    ];
    req.rate = RateSpec::Fixed { rate: 0.10 };
    req.target_dscr = TargetDscrSpec::Constant { dscr: 1.0 };
    req.constraints.non_negative_principal = false;
    req.constraints.target_balloon = Some(usd(105.0));

    let result = sculpt_debt(&req, None).expect("the last coupon funds the remaining balloon");
    assert!((result.sized_principal.amount() - 200.0).abs() < 1e-12);
    let [first, last] = result.periods.as_slice() else {
        panic!("expected two annual periods");
    };
    assert!((first.interest.amount() - 20.0).abs() < 1e-12);
    assert!((first.scheduled_principal.amount() - 100.0).abs() < 1e-12);
    assert!((first.closing_balance.amount() - 100.0).abs() < 1e-12);
    assert_eq!(last.opening_balance, first.closing_balance);
    assert!((last.interest.amount() - 5.0).abs() < 1e-12);
    assert!((last.capitalized_interest.amount() - 5.0).abs() < 1e-12);
    assert_eq!(last.scheduled_principal, usd(0.0));
    assert_eq!(last.closing_balance, usd(105.0));
    assert!((last.actual_dscr.expect("last cash coupon") - 1.0).abs() < 1e-12);
    let pik = result
        .schedule
        .get_flows()
        .iter()
        .find(|f| f.get_kind() == CFKind::Pik)
        .expect("PIK at maturity");
    assert_eq!(pik.get_balance_date(), Some(req.maturity));
    assert_eq!(pik.get_amount(), usd(0.0));
    assert_eq!(pik.get_principal_delta(), Some(last.capitalized_interest));
}

#[test]
fn tier2_sculpt_full_deferral_into_a_balloon_preserves_the_coupon_limit() {
    let mut req = base_sculpt_req();
    req.maturity = d(2027, Month::January, 1);
    req.cfads = vec![
        (d(2026, Month::January, 1), usd(20.0)),
        (req.maturity, usd(0.0)),
    ];
    req.target_dscr = TargetDscrSpec::Constant { dscr: 1.0 };
    req.constraints.non_negative_principal = false;
    req.constraints.target_balloon = Some(usd(107.0));
    let result = sculpt_debt(&req, None).expect("repayment followed by full deferral");
    let last = &result.periods[1];
    assert_eq!(last.opening_balance, usd(100.0));
    assert_eq!(last.interest, usd(0.0));
    assert_eq!(last.capitalized_interest, usd(7.0));
    assert_eq!(last.closing_balance, usd(107.0));

    req.constraints.target_balloon = Some(usd(100.0));
    req.cfads[0].1 = usd(0.0);
    for years in [2, 1] {
        req.cfads.truncate(years);
        req.maturity = req.cfads[years - 1].0;
        let result = sculpt_debt(&req, None).expect("fully capitalizing term");
        assert_eq!(result.sized_principal, result.unconstrained_principal);
        assert_eq!(result.periods[years - 1].closing_balance, usd(100.0));
        for p in &result.periods {
            assert_eq!(p.total_debt_service, usd(0.0));
            assert_eq!(
                p.opening_balance
                    .checked_sum_exact([p.capitalized_interest])
                    .unwrap(),
                p.closing_balance
            );
        }
    }
}

#[test]
fn tier2_sculpt_fractional_pik_after_large_repayment_has_no_phantom_cash() {
    let mut req = base_sculpt_req();
    req.issue_date = d(2025, Month::January, 15);
    req.maturity = d(2026, Month::January, 15);
    req.schedule = quarterly_act360();
    req.schedule.payment_lag_days = 2;
    req.constraints.non_negative_principal = false;
    req.cfads = vec![
        (d(2025, Month::April, 15), usd(40_000.0)),
        (d(2025, Month::July, 15), usd(40_000.0)),
        (d(2025, Month::October, 15), usd(40_000.0)),
        (req.maturity, usd(40_000.0)),
    ];
    for start in (0..4).rev() {
        req.cfads[start].1 = usd(0.0);
        for rate in [0.02, 0.06, 0.07, 0.125, 0.203] {
            req.rate = RateSpec::Fixed { rate };
            for target in [0.0, 50.0, 100.0, 107.0] {
                if start == 0 && target == 0.0 {
                    continue;
                }
                req.constraints.target_balloon = Some(usd(target));
                let loan = sculpt_debt(&req, None).expect("fully deferred final coupons");
                for period in &loan.periods[start..] {
                    assert_eq!(period.total_debt_service, usd(0.0));
                    if target == 0.0 {
                        assert_eq!(period.opening_balance, usd(0.0));
                        assert_eq!(period.capitalized_interest, usd(0.0));
                    } else {
                        assert!(period.capitalized_interest.amount() > 0.0);
                    }
                    assert_eq!(
                        period
                            .opening_balance
                            .checked_sum_exact([period.capitalized_interest])
                            .unwrap(),
                        period.closing_balance
                    );
                }
                assert_eq!(
                    loan.periods[3].closing_balance.amount().to_bits(),
                    target.to_bits()
                );
            }
        }
    }
}

#[test]
fn tier2_sculpt_tied_icma_stub_posts_pik_before_the_earlier_repayment_settles() {
    let mut req = base_sculpt_req();
    let friday = d(2025, Month::April, 4);
    req.issue_date = d(2025, Month::January, 4);
    req.maturity = d(2025, Month::April, 5);
    req.schedule = quarterly_act360();
    req.schedule.day_count = DayCount::ActActIsma;
    req.schedule.stub = StubKind::ShortBack;
    req.schedule.business_day_convention = BusinessDayConvention::Preceding;
    req.schedule.payment_lag_days = 2;
    req.cfads = vec![(friday, usd(150.0)), (req.maturity, usd(0.01))];
    req.target_dscr = TargetDscrSpec::Constant { dscr: 1.0 };
    req.rate = RateSpec::Fixed { rate: 0.06 };
    req.periodic_fee_bp = dec!(25);
    req.constraints.non_negative_principal = false;
    req.constraints.target_balloon = Some(usd(100.0));

    let loan = sculpt_debt(&req, None).expect("lagged principal and stub PIK");
    let [regular, stub] = loan.periods.as_slice() else {
        panic!("expected one regular coupon and one stub");
    };
    // The stub earns one day of a 91-day reference quarter from April 4 to July 4.
    let stub_open = (100.0 + 0.01) / (1.0 + 0.0625 / (4.0 * 91.0));
    let initial = (stub_open + 150.0) / (1.0 + 0.0625 / 4.0);
    assert!((loan.sized_principal.amount() - initial).abs() < 1e-10);
    assert!((regular.scheduled_principal.amount() - (initial - stub_open)).abs() < 1e-10);
    assert!((stub.capitalized_interest.amount() - (100.0 - stub_open)).abs() < 1e-10);
    assert_eq!(stub.closing_balance, usd(100.0));
    for (period, exposure) in [(regular, initial / 4.0), (stub, stub_open / (4.0 * 91.0))] {
        let gross = period.interest.amount() + period.capitalized_interest.amount();
        assert!((gross - 0.06 * exposure).abs() < 1e-10);
        assert!((period.fees.amount() - 0.0025 * exposure).abs() < 1e-10);
        assert_eq!(period.payment_date, d(2025, Month::April, 8));
    }
    let flows = loan.schedule.get_flows();
    // Both fees roll to Friday. The smaller stub charge sorts first.
    let fees: Vec<_> = flows
        .iter()
        .filter(|f| f.get_kind() == CFKind::Fee)
        .collect();
    assert_eq!(fees.len(), 2);
    assert!(fees.iter().all(|f| f.get_date() == friday));
    assert_eq!(fees[0].get_amount(), stub.fees);
    assert_eq!(fees[1].get_amount(), regular.fees);
    let pik = flows
        .iter()
        .find(|f| f.get_kind() == CFKind::Pik)
        .expect("PIK");
    let repayment = flows
        .iter()
        .find(|f| f.get_kind() == CFKind::Amortization)
        .expect("repayment");
    assert_eq!(pik.get_balance_date(), Some(req.maturity));
    assert_eq!(repayment.get_balance_date(), Some(friday));
    assert!(pik.get_date() < repayment.get_date());
}

#[test]
fn tier2_sculpt_pik_pays_fees_in_cash_and_preserves_the_balloon() {
    let mut req = base_sculpt_req();
    req.cfads[0].1 = usd(20.0);
    req.periodic_fee_bp = dec!(35);
    req.constraints.non_negative_principal = false;
    req.constraints.target_balloon = Some(usd(50.0));
    let result = sculpt_debt(&req, None).expect("partial interest deferral");
    let first = &result.periods[0];
    let fee = result.sized_principal.amount() * 0.0035;
    assert!((first.fees.amount() - fee).abs() < 1e-10);
    assert!((first.interest.amount() - (20.0 / 1.30 - fee)).abs() < 1e-10);
    assert!(first.capitalized_interest.amount() > 0.0);
    let last = result.periods.last().expect("maturity");
    assert_eq!(last.closing_balance, usd(50.0));
    assert!((last.actual_dscr.expect("scheduled service") - 1.30).abs() < 1e-10);
    let redemption = result
        .schedule
        .get_flows()
        .iter()
        .find(|f| f.get_kind() == CFKind::Notional && f.get_date() == req.maturity)
        .expect("separate redemption");
    assert_eq!(redemption.get_amount(), last.closing_balance);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn tier2_proptest_sculpt_determinism_permutation_and_dscr_floor(
        cfads_vals in prop::collection::vec(10u32..=500, 4..=8),
        dscr_x100 in 110u32..=200,
        rate_bp in 100u32..=1000,
        fee_bp in 0u32..=80,
        quarterly in any::<bool>(),
        rot in 0usize..=16,
    ) {
        let n = cfads_vals.len();
        let issue = d(2025, Month::January, 1);
        let (schedule, maturity, dates): (_, Date, Vec<Date>) = if quarterly {
            let mut ds = Vec::with_capacity(n);
            for i in 1..=n {
                let y = 2025 + ((i * 3) / 12) as i32;
                let m = Month::try_from(((i * 3) % 12) as u8 + 1).expect("month");
                ds.push(d(y, m, 1));
            }
            let mat = *ds.last().expect("mat");
            (quarterly_act360(), mat, ds)
        } else {
            let ds: Vec<Date> = (1..=n).map(|i| d(2025 + i as i32, Month::January, 1)).collect();
            let mat = *ds.last().expect("mat");
            (annual_30360(), mat, ds)
        };

        let target_dscr = f64::from(dscr_x100) / 100.0;
        let cfads: Vec<(Date, Money)> = dates
            .into_iter()
            .zip(cfads_vals)
            .map(|(dt, amt)| (dt, usd(f64::from(amt))))
            .collect();
        let mut perm = cfads.clone();
        let r = rot % perm.len();
        perm.rotate_left(r);
        perm.reverse();

        let mk = |c| SculptingRequest {
            issue_date: issue,
            maturity,
            currency: Currency::USD,
            cfads: c,
            cfads_alignment: CfadsAlignment::Exact,
            target_dscr: TargetDscrSpec::Constant { dscr: target_dscr },
            rate: RateSpec::Fixed { rate: f64::from(rate_bp) * 1e-4 },
            schedule: schedule.clone(),
            periodic_fee_bp: Decimal::from(fee_bp),
            constraints: SculptingConstraints::default(),
            as_of: None,
        };

        let r1 = sculpt_debt(&mk(cfads), None).expect("r1");
        let r2 = sculpt_debt(&mk(perm), None).expect("r2");

        prop_assert_eq!(r1.sized_principal.amount_decimal(), r2.sized_principal.amount_decimal());
        prop_assert_eq!(r1.dscr_uplift_factor.to_bits(), r2.dscr_uplift_factor.to_bits());
        prop_assert_eq!(r1.periods.len(), r2.periods.len());
        prop_assert!(r1.min_dscr >= target_dscr - 1e-5);
        prop_assert_eq!(r1.periods[0].opening_balance, r1.sized_principal);
        prop_assert!(r1.periods.last().expect("last").closing_balance.amount().abs() < 1e-5);
        for p in &r1.periods {
            prop_assert!(p.scheduled_principal.amount() >= -1e-9);
        }
    }
}
