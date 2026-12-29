//! Borrower-level downside decisions, expected loss and recovery reconciliation.

use super::*;
use crate::analysis::{GoalSeekDriver, GoalSeekSearch, GoalSeekSpec, GoalSeekTarget, goal_seek};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, PeriodId};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_statements::builder::ModelBuilder;
use finstack_quant_statements::types::AmountOrScalar;
use time::macros::date;

const FIRST: Date = date!(2026 - 03 - 31);
const SECOND: Date = date!(2026 - 06 - 30);

fn spec() -> CreditDownsideSpec {
    let scenario = |id: &str, earnings, cash, estate| DownsideScenario {
        run_id: id.into(),
        pd: Some(0.02),
        estate,
        periods: vec![DownsidePeriod {
            date: FIRST,
            debt: 400.0,
            ebitda: Some(earnings),
            cash_available: cash,
            cash_due: 10.0,
            principal_due: 30.0,
            refinancing: 5.0,
        }],
    };
    CreditDownsideSpec {
        obligor_id: "Borrower".into(),
        as_of: date!(2025 - 12 - 31),
        currency: Currency::USD,
        leverage_limit: 5.0,
        facilities: vec![DownsideFacility {
            facility_id: "RCF".into(),
            tranche_id: "R1".into(),
            rank: 0,
            drawn: 80.0,
            undrawn: 20.0,
            ccf: 0.5,
            lgd: Some(0.4),
        }],
        base: scenario("base", 100.0, 55.0, Some(180.0)),
        downside: scenario("downside", 80.0, 35.0, Some(60.0)),
        severe: scenario("severe", 79.0, 5.0, Some(0.0)),
    }
}

#[test]
fn inclusive_limit_and_cash_waterfall_do_not_double_count_the_gap() {
    let result = credit_downside(&spec()).unwrap();
    assert_eq!(
        (result.funded, result.committed, result.ead),
        (80.0, 100.0, 90.0)
    );
    assert!((result.base.expected_loss.unwrap() - 0.72).abs() < 1e-14);
    assert_eq!(result.base.periods[0].ebitda_headroom, Some(20.0));
    assert_eq!(result.downside.periods[0].leverage, Some(5.0));
    assert_eq!(result.downside.periods[0].refinancing_need, 5.0);
    assert_eq!(result.downside.first_cash_shortfall, None);
    assert_eq!(result.downside.first_breach, None);
    assert_eq!(result.severe.first_breach, Some(FIRST));
    assert_eq!(result.severe.first_cash_shortfall, Some(FIRST));
    let severe = &result.severe.periods[0];
    assert_eq!(severe.refinancing_need, 30.0);
    assert_eq!(severe.maturity_gap, 25.0);
    assert_eq!(severe.cash_shortfall, 30.0);
    assert_eq!(severe.ebitda_headroom, Some(-1.0));
    assert_eq!(
        result.severe.recovery.unwrap().total_recovered.amount(),
        0.0
    );
    let base = result.base.recovery.unwrap();
    assert_eq!(base.total_recovered.amount(), 90.0);
    assert_eq!(base.outside_equity.amount(), 90.0);
}

#[test]
fn inclusive_boundary_replays_decimal_and_recurring_quotients_without_masking_breaches() {
    // Python math.nextafter placed earnings one binary64 value on either
    // side of the quoted boundary. Headroom uses shortest-decimal amounts.
    // A rounded ratio exactly at the limit must preserve the side of the
    // boundary, so these adjacent-value checks require exact equality.
    for (debt, limit, boundary, high, low) in [
        (
            316.35,
            4.5,
            70.3,
            (70.30000000000001, 1e-14, 4.499999999999999),
            (70.29999999999998, -2e-14, 4.500000000000002),
        ),
        (
            49.0,
            5.5,
            8.909090909090908,
            (8.90909090909091, 2e-15, 5.499999999999999),
            (8.909090909090907, -1e-15, 5.500000000000002),
        ),
    ] {
        let mut input = spec();
        input.leverage_limit = limit;
        for (scenario, earnings) in [
            (&mut input.base, high.0),
            (&mut input.downside, boundary),
            (&mut input.severe, low.0),
        ] {
            scenario.periods[0].debt = debt;
            scenario.periods[0].ebitda = Some(earnings);
        }
        let report = credit_downside(&input).unwrap();
        let above = &report.base.periods[0];
        let at = &report.downside.periods[0];
        let below = &report.severe.periods[0];
        assert_eq!(at.ebitda_boundary, Some(boundary));
        assert_eq!(at.ebitda_headroom, Some(0.0));
        assert_eq!(at.leverage, Some(limit));
        assert_eq!(at.breach, Some(false));
        assert_eq!(report.downside.first_breach, None);
        assert_eq!(above.ebitda_headroom, Some(high.1));
        assert_eq!(above.leverage, Some(high.2));
        assert_eq!(above.breach, Some(false));
        assert_eq!(below.ebitda_headroom, Some(low.1));
        assert_eq!(below.leverage, Some(low.2));
        assert_eq!(below.breach, Some(true));
        assert_eq!(report.severe.first_breach, Some(FIRST));
    }
}

#[test]
fn statement_goal_seek_finds_the_five_times_boundary() {
    let input = spec();
    let period = PeriodId::quarter(2026, 1).unwrap();
    let statement = |earnings| {
        let mut builder = ModelBuilder::new("reverse");
        builder.source_snapshot("reverse-fixture");
        builder.periods("2026Q1..Q1", None).unwrap();
        builder.value("earnings", &[(period, AmountOrScalar::Scalar(earnings))]);
        builder.compute("ratio", "400 / earnings").unwrap();
        builder.build().unwrap()
    };
    let solve = GoalSeekSpec {
        driver: GoalSeekDriver::Cell {
            node: "earnings".into(),
            period,
        },
        target: GoalSeekTarget::Cell {
            node: "ratio".into(),
            period,
        },
        target_value: AmountOrScalar::Scalar(5.0),
        target_tolerance: AmountOrScalar::Scalar(1e-8),
        driver_tolerance: 1e-10,
        max_iterations: 100,
        search: GoalSeekSearch::Bracket {
            lower: 60.0,
            upper: 120.0,
        },
        as_of: input.as_of,
        observed_through: input.as_of,
        update_model: false,
    };
    let solved = goal_seek(&statement(100.0), &solve, &MarketContext::new()).unwrap();
    // Debt 400 at 5x gives an inclusive 80 EBITDA boundary. Cash due
    // after refinancing is 35. Allow solver precision for the root.
    assert!((solved.solved_value.value() - 80.0).abs() < 1e-8);
    assert!((solved.achieved_value.value() - 5.0).abs() < 1e-8);
}

#[test]
fn independent_cash_replays_confirm_the_boundary() {
    let mut input = spec();
    // 400 debt, 5x inclusive leverage limit and 35 cash due after refinancing.
    for (earnings, cash, leverage, breach, shortfall) in [
        (79.0, 34.0, 5.063291139240507, true, 1.0),
        (80.0, 35.0, 5.0, false, 0.0),
        (81.0, 36.0, 4.938271604938271, false, 0.0),
    ] {
        let row = &mut input.base.periods[0];
        row.ebitda = Some(earnings);
        row.cash_available = cash;
        let report = credit_downside(&input).unwrap();
        let row = &report.base.periods[0];
        assert_eq!(row.ebitda_boundary, Some(80.0));
        assert!((row.leverage.unwrap() - leverage).abs() < 1e-14);
        assert_eq!(row.breach, Some(breach));
        assert_eq!(row.cash_shortfall, shortfall);
    }
}

#[test]
fn two_ranks_share_a_single_default_and_equal_rank_shares_proceeds() {
    let mut input = spec();
    let junior = DownsideFacility {
        facility_id: "Term".into(),
        tranche_id: "Junior".into(),
        rank: 1,
        drawn: 40.0,
        undrawn: 0.0,
        ccf: 0.0,
        lgd: Some(0.5),
    };
    input.facilities.insert(0, junior);
    input.downside.estate = Some(100.0);
    let result = credit_downside(&input).unwrap();
    assert_eq!(result.ead, 130.0);
    assert!((result.downside.expected_loss.unwrap() - 1.12).abs() < 1e-12);
    let distribution = result.downside.recovery.unwrap();
    assert_eq!(distribution.total_recovered.amount(), 100.0);
    assert_eq!(distribution.claims[1].id, "R1");
    assert_eq!(distribution.claims[1].recovered.amount(), 90.0);
    assert_eq!(distribution.claims[0].recovered.amount(), 10.0);
    input.facilities[0].rank = 0;
    input.downside.estate = Some(65.0);
    let equal = credit_downside(&input).unwrap().downside.recovery.unwrap();
    assert_eq!(equal.claims[0].recovered.amount(), 20.0);
    assert_eq!(equal.claims[1].recovered.amount(), 45.0);
}

#[test]
fn missing_risk_evidence_is_neither_zero_nor_compliance() {
    let mut input = spec();
    input.base.pd = None;
    input.base.estate = None;
    input.downside.periods[0].ebitda = None;
    input.severe.periods[0].ebitda = Some(-2.0);
    input.severe.periods[0].debt = 0.0;
    let result = credit_downside(&input).unwrap();
    assert_eq!(result.base.expected_loss, None);
    assert!(result.base.recovery.is_none());
    assert_eq!(result.downside.first_unavailable_leverage, Some(FIRST));
    assert_eq!(result.downside.periods[0].breach, None);
    assert_eq!(result.severe.periods[0].leverage, None);
    assert_eq!(result.severe.periods[0].ebitda_boundary, None);
    input.facilities[0].lgd = None;
    let path = credit_downside(&input).unwrap().downside;
    assert_eq!(path.expected_loss, None);
    assert_eq!(path.recovery.unwrap().total_recovered.amount(), 60.0);
    let mut json = serde_json::to_value(input).unwrap();
    json["base"]["periods"][0]["principal_due"] = serde_json::Value::Null;
    assert!(serde_json::from_value::<CreditDownsideSpec>(json).is_err());
}

#[test]
fn first_events_are_independent_and_dates_must_align() {
    let mut input = spec();
    for path in [&mut input.base, &mut input.downside, &mut input.severe] {
        path.periods.push(DownsidePeriod {
            date: SECOND,
            cash_available: 5.0,
            ..path.periods[0].clone()
        });
    }
    input.base.periods[0].principal_due = 0.0;
    input.base.periods[0].refinancing = 0.0;
    input.base.periods[0].cash_available = 8.0;
    input.base.periods[1].ebitda = Some(75.0);
    let path = credit_downside(&input).unwrap().base;
    assert_eq!(path.first_cash_shortfall, Some(FIRST));
    assert_eq!(path.first_maturity_gap, Some(SECOND));
    assert_eq!(path.first_breach, Some(SECOND));
    input.downside.periods.swap(0, 1);
    assert!(credit_downside(&input).is_err());
    input.base.periods.swap(0, 1);
    input.severe.periods.swap(0, 1);
    assert!(credit_downside(&input).is_err());
}

#[test]
fn first_constraint_names_the_earliest_with_ties() {
    use DownsideConstraint::{CashShortfall, CovenantBreach, MaturityGap};
    let mut input = spec();
    for path in [&mut input.base, &mut input.downside, &mut input.severe] {
        path.periods.push(DownsidePeriod {
            date: SECOND,
            ..path.periods[0].clone()
        });
    }
    // Base: senior cash uses go unpaid in March, leverage breaks in June.
    let row = &mut input.base.periods[0];
    (row.cash_available, row.principal_due, row.refinancing) = (8.0, 0.0, 0.0);
    input.base.periods[1].ebitda = Some(75.0);
    // Downside: leverage breaks in March, cash runs out in June.
    input.downside.periods[0].ebitda = Some(75.0);
    input.downside.periods[1].cash_available = 5.0;
    let first = |input: &CreditDownsideSpec| {
        let report = credit_downside(input).unwrap();
        [report.base, report.downside, report.severe].map(|path| path.first_constraint)
    };
    let reached = |date, constraints: &[DownsideConstraint]| FirstConstraint::Reached {
        date,
        constraints: constraints.to_vec(),
    };
    assert_eq!(
        first(&input),
        [
            reached(FIRST, &[CashShortfall]),
            reached(FIRST, &[CovenantBreach]),
            // Severe EBITDA of 79 is 1 below the boundary and 5 of cash
            // leaves principal unpaid on the same date.
            reached(FIRST, &[CovenantBreach, CashShortfall, MaturityGap]),
        ]
    );

    // An untested ratio on or before the first event hides the order. A later
    // one does not.
    input.base.periods[0].ebitda = None;
    input.downside.periods[1].ebitda = None;
    input.severe.periods[0].ebitda = Some(100.0);
    input.severe.periods[0].cash_available = 35.0;
    input.severe.periods[1].ebitda = None;
    let unavailable = |date| FirstConstraint::LeverageUnavailable { date };
    assert_eq!(
        first(&input),
        [
            unavailable(FIRST),
            reached(FIRST, &[CovenantBreach]),
            unavailable(SECOND)
        ]
    );
    assert_eq!(
        credit_downside(&spec()).unwrap().base.first_constraint,
        FirstConstraint::None
    );
}

#[test]
fn cash_break_even_shows_whether_cash_or_the_covenant_fails_first() {
    // Cash available is 60% of EBITDA less 25 of reserve needs, against 35 due
    // after refinancing, so cash reaches zero at an EBITDA of 100.
    let period = PeriodId::quarter(2026, 1).unwrap();
    let mut builder = ModelBuilder::new("cash");
    builder.source_snapshot("cash-fixture");
    builder.periods("2026Q1..Q1", None).unwrap();
    builder.value("ebitda", &[(period, AmountOrScalar::Scalar(120.0))]);
    builder
        .compute("cash_available", "0.6 * ebitda - 25")
        .unwrap();
    builder.compute("headroom", "cash_available - 35").unwrap();
    let mut input = spec();
    let solve = GoalSeekSpec {
        driver: GoalSeekDriver::Cell {
            node: "ebitda".into(),
            period,
        },
        target: GoalSeekTarget::Cell {
            node: "headroom".into(),
            period,
        },
        target_value: AmountOrScalar::Scalar(0.0),
        target_tolerance: AmountOrScalar::Scalar(1e-9),
        driver_tolerance: 1e-10,
        max_iterations: 100,
        search: GoalSeekSearch::Bracket {
            lower: 60.0,
            upper: 140.0,
        },
        as_of: input.as_of,
        observed_through: input.as_of,
        update_model: false,
    };
    let model = builder.build().unwrap();
    let solved = goal_seek(&model, &solve, &MarketContext::new()).unwrap();
    assert!((solved.solved_value.value() - 100.0).abs() < 1e-8);

    // Replay the break-even EBITDA and one unit less. At 5x the covenant
    // allows 80, so cash fails first. At 3.9x it needs 102.56, so it is
    // already broken where cash just holds.
    let cases = [(100.0, 35.0), (99.0, 34.4)];
    for (path, (earnings, cash)) in [&mut input.base, &mut input.downside]
        .into_iter()
        .zip(cases)
    {
        path.periods[0].ebitda = Some(earnings);
        path.periods[0].cash_available = cash;
    }
    let reached = |constraints: &[DownsideConstraint]| FirstConstraint::Reached {
        date: FIRST,
        constraints: constraints.to_vec(),
    };
    use DownsideConstraint::{CashShortfall, CovenantBreach, MaturityGap};
    let wide = credit_downside(&input).unwrap();
    assert_eq!(wide.base.periods[0].cash_headroom, 0.0);
    assert_eq!(wide.base.first_constraint, FirstConstraint::None);
    assert!((wide.downside.periods[0].cash_shortfall - 0.6).abs() < 1e-12);
    assert_eq!(
        wide.downside.first_constraint,
        reached(&[CashShortfall, MaturityGap])
    );
    input.leverage_limit = 3.9;
    let tight = credit_downside(&input).unwrap();
    assert_eq!(tight.base.periods[0].cash_headroom, 0.0);
    assert_eq!(tight.base.first_constraint, reached(&[CovenantBreach]));
}

#[test]
fn three_facilities_share_one_estate_by_rank() {
    // Senior loan of 100 drawn and an undrawn revolver of 40 converted at
    // 50% rank together, ahead of a junior loan of 50.
    let mut input = spec();
    let facility = |id: &str, rank, drawn, undrawn, lgd| DownsideFacility {
        facility_id: id.into(),
        tranche_id: id.into(),
        rank,
        drawn,
        undrawn,
        ccf: 0.5,
        lgd: Some(lgd),
    };
    input.facilities = vec![
        facility("senior", 0, 100.0, 0.0, 0.25),
        facility("revolver", 0, 0.0, 40.0, 0.25),
        facility("junior", 1, 50.0, 0.0, 0.8),
    ];
    input.base.estate = Some(150.0);
    input.downside.estate = Some(90.0);
    let result = credit_downside(&input).unwrap();
    assert_eq!(
        (result.funded, result.committed, result.ead),
        (150.0, 190.0, 170.0)
    );
    // Worked by hand. 150 repays 120 of senior claims and 30 of junior. 90
    // covers 75% of the senior claims.
    let paid = |path: &DownsidePath| {
        let recovery = path.recovery.as_ref().unwrap();
        ["senior", "revolver", "junior"].map(|id| {
            let row = recovery.claims.iter().find(|row| row.id == id).unwrap();
            row.recovered.amount()
        })
    };
    assert_eq!(paid(&result.base), [100.0, 20.0, 30.0]);
    assert_eq!(paid(&result.downside), [75.0, 15.0, 0.0]);
    assert_eq!(paid(&result.severe), [0.0, 0.0, 0.0]);
    // 2% of 25 + 5 + 40.
    assert!((result.base.expected_loss.unwrap() - 1.4).abs() < 1e-12);

    input.facilities[2].lgd = None;
    input.base.estate = None;
    let partial = credit_downside(&input).unwrap();
    assert_eq!(partial.facilities[2].loss_at_default, None);
    assert_eq!(partial.base.expected_loss, None);
    assert!(partial.base.recovery.is_none());
    assert_eq!(paid(&partial.downside), [75.0, 15.0, 0.0]);
}

#[test]
fn exactly_covered_payments_leave_positive_zero_headroom() {
    // Downside path: cash 35 plus refinancing 5 meets 10 due and 30 principal.
    let result = credit_downside(&spec()).unwrap();
    let period = &result.downside.periods[0];
    assert_eq!(period.cash_shortfall, 0.0);
    assert_eq!(period.cash_headroom, 0.0);
    assert!(period.cash_headroom.is_sign_positive());
    assert!(period.cash_shortfall.is_sign_positive());
}

#[test]
fn exact_decimal_funding_and_material_deficits_survive_subtraction() {
    let mut input = spec();
    let row = &mut input.base.periods[0];
    row.cash_available = 0.30;
    row.cash_due = 0.10;
    row.principal_due = 0.20;
    row.refinancing = 0.0;
    let row = &mut input.downside.periods[0];
    row.cash_available = 1e16;
    row.cash_due = 1.0;
    row.principal_due = 1e16;
    row.refinancing = 0.0;
    let result = credit_downside(&input).unwrap();
    assert_eq!(result.base.first_cash_shortfall, None);
    assert_eq!(result.downside.periods[0].maturity_gap, 1.0);
    assert_eq!(result.downside.periods[0].cash_shortfall, 1.0);
}

#[test]
fn reject_duplicates_nonfinite_bounds_and_overflows() {
    let mut input = spec();
    input.facilities.push(input.facilities[0].clone());
    assert!(credit_downside(&input).is_err());
    input = spec();
    input.severe.run_id.clone_from(&input.base.run_id);
    assert!(credit_downside(&input).is_err());
    input = spec();
    input.as_of = FIRST;
    assert!(credit_downside(&input).is_err());
    for invalid in [f64::NAN, f64::INFINITY, -0.01, 1.01] {
        input = spec();
        input.facilities[0].ccf = invalid;
        assert!(credit_downside(&input).is_err());
        input = spec();
        input.base.pd = Some(invalid);
        assert!(credit_downside(&input).is_err());
        input = spec();
        input.facilities[0].lgd = Some(invalid);
        assert!(credit_downside(&input).is_err());
    }
    input = spec();
    input.downside.periods[0].refinancing = 31.0;
    assert!(credit_downside(&input).is_err());
    input = spec();
    input.downside.periods[0].cash_available = -f64::MAX;
    input.downside.periods[0].cash_due = f64::MAX;
    assert!(credit_downside(&input).is_err());
    input = spec();
    input.base.pd = Some(f64::from_bits(1));
    input.facilities[0].lgd = Some(0.001);
    assert!(credit_downside(&input).is_err());
}

#[test]
fn downside_table_lists_paths_and_tests_in_order() {
    use finstack_quant_core::table::TableColumnData;
    let result = credit_downside(&spec()).unwrap();
    let table = result.to_table().unwrap();
    let column = |name: &str| table.column(name).unwrap().data.clone();
    assert_eq!(
        column("path"),
        TableColumnData::String(vec!["base".into(), "downside".into(), "severe".into()])
    );
    // Values pinned in `inclusive_limit_and_cash_waterfall_do_not_double_count_the_gap`.
    assert_eq!(
        column("leverage"),
        TableColumnData::NullableFloat64(vec![
            result.base.periods[0].leverage,
            Some(5.0),
            result.severe.periods[0].leverage,
        ])
    );
    assert_eq!(
        column("breach"),
        TableColumnData::NullableBoolean(vec![Some(false), Some(false), Some(true)])
    );
    assert_eq!(
        column("cash_shortfall"),
        TableColumnData::NullableFloat64(vec![
            Some(result.base.periods[0].cash_shortfall),
            Some(result.downside.periods[0].cash_shortfall),
            Some(30.0),
        ])
    );
    assert_eq!(
        column("recovery"),
        TableColumnData::NullableFloat64(vec![
            Some(90.0),
            result.downside.recovery.map(|r| r.total_recovered.amount()),
            Some(0.0)
        ])
    );
    let TableColumnData::NullableFloat64(losses) = column("expected_loss") else {
        panic!("expected_loss is a float column");
    };
    assert!((losses[0].unwrap() - 0.72).abs() < 1e-14);
}
