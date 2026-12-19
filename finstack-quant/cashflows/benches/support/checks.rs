//! Untimed assertions for the cashflow benchmark fixtures.
#![allow(dead_code)]

use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DayCount};

pub(super) fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!(actual.is_finite(), "non-finite benchmark output: {actual}");
    assert!(expected.is_finite());
    assert!(
        (actual - expected).abs() <= tolerance,
        "actual {actual}, expected {expected}, tolerance {tolerance}"
    );
}

pub(super) fn rows(schedule: &CashFlowSchedule, expected_rows: usize) {
    schedule.validate().expect("valid preflight schedule");
    assert_eq!(schedule.get_flows().len(), expected_rows);
    assert!(
        schedule
            .get_flows()
            .windows(2)
            .all(|w| w[0].get_date() <= w[1].get_date())
    );
    for flow in schedule.get_flows() {
        assert_eq!(flow.get_amount().currency(), Currency::USD);
        assert!(flow.get_amount().amount().is_finite());
        assert!(flow.get_accrual_factor().is_finite());
        assert!(flow.get_rate().is_none_or(f64::is_finite));
    }
}

// Dated references use QuantLib Federal Reserve and SOFR calendars and independent
// Decimal coupon schedules. See data/README.md for conventions and error budgets.
use finstack_quant_cashflows::aggregation::CalendarYearLadderRow;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Deserialize)]
pub(super) struct Fixed {
    pub(super) start: Date,
    pub(super) end: Date,
    payment: Date,
    fraction: f64,
    amount: f64,
}

pub(super) fn fixed_rows(case: &str) -> Vec<Fixed> {
    let mut rows: BTreeMap<String, Vec<Fixed>> =
        serde_json::from_str(include_str!("../data/fixed.json")).unwrap();
    rows.remove(case).expect("fixed schedule case")
}

pub(super) fn fixed_amounts(schedule: &CashFlowSchedule, case: &str) {
    let expected = fixed_rows(case);
    let count = schedule.coupons().count();
    assert!(count > 0 && count <= expected.len());
    for (flow, row) in schedule.coupons().zip(&expected) {
        assert_eq!(flow.get_kind(), CFKind::Fixed);
        let accrual = flow
            .get_accrual()
            .as_ref()
            .expect("fixed coupon accrual metadata");
        assert_eq!(accrual.get_day_count(), DayCount::Act365F);
        assert_eq!(
            (accrual.get_start(), accrual.get_end()),
            (row.start, row.end)
        );
        assert_eq!(flow.get_date(), row.payment);
        close(flow.get_accrual_factor(), row.fraction, 1e-12);
        close(flow.get_rate().expect("fixed coupon rate"), 0.06, 1e-14);
        close(flow.get_amount().amount(), row.amount, 1e-7);
    }
    // Contractual maturity remains January 15 when adjusted accrual ends move.
    let maturity = match case {
        "accrual_adjusted" | "accrual_adjusted_lag2" => time::macros::date!(2045 - 01 - 15),
        _ => expected[count - 1].end,
    };
    assert_eq!(schedule.get_meta().maturity, Some(maturity));
}

fn principal(schedule: &CashFlowSchedule, base: Date) {
    let principal: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|f| f.get_kind() == CFKind::Notional)
        .collect();
    assert_eq!(principal.len(), 2);
    assert_eq!(principal[0].get_date(), base);
    close(principal[0].get_amount().amount(), -1_000_000.0, 0.0);
    close(principal[1].get_amount().amount(), 1_000_000.0, 0.0);
    assert_eq!(
        principal[1].get_date(),
        schedule.coupons().last().unwrap().get_date()
    );
}

pub(super) fn fixed_bullet(schedule: &CashFlowSchedule, base: Date, coupons: usize, case: &str) {
    rows(schedule, coupons + 2);
    assert_eq!(schedule.get_meta().issue_date, Some(base));
    assert_eq!(schedule.coupons().count(), coupons);
    assert!(schedule.get_meta().projected_fixings.is_empty());
    fixed_amounts(schedule, case);
    principal(schedule, base);
}

#[derive(Deserialize)]
struct Floating {
    start: Date,
    end: Date,
    payment: Date,
    reset: Date,
    fraction: f64,
    rate: f64,
    amount: f64,
}
#[derive(Deserialize)]
struct Bullet {
    coupons: Vec<Floating>,
    fixings: Vec<(Date, f64)>,
    counts: BTreeMap<usize, usize>,
}
pub(super) fn floating_bullet(
    schedule: &CashFlowSchedule,
    base: Date,
    coupons: usize,
    lookback: Option<u32>,
) {
    let data = match lookback {
        None => include_str!("../data/bullet_term.json"),
        Some(0) => include_str!("../data/bullet_overnight.json"),
        Some(5) => include_str!("../data/bullet_lookback.json"),
        _ => panic!("unregistered overnight case"),
    };
    let expected: Bullet = serde_json::from_str(data).unwrap();
    rows(schedule, coupons + 2);
    assert_eq!(schedule.get_meta().issue_date, Some(base));
    assert_eq!(
        schedule.get_meta().maturity,
        Some(expected.coupons[coupons - 1].end)
    );
    assert_eq!(schedule.coupons().count(), coupons);
    let fixings = &schedule.get_meta().projected_fixings;
    assert_eq!(fixings.len(), expected.counts[&coupons]);
    for (fixing, (date, rate)) in fixings.iter().zip(&expected.fixings) {
        assert_eq!(fixing.series_id, "FIXING:USD-SOFR-3M");
        assert_eq!(fixing.date, *date);
        close(fixing.value.expect("raw fixing"), *rate, 1e-11);
    }
    for (flow, row) in schedule.coupons().zip(&expected.coupons) {
        assert_eq!(flow.get_kind(), CFKind::Floating);
        let accrual = flow.get_accrual().as_ref().expect("floating accrual");
        assert_eq!(accrual.get_day_count(), DayCount::Act360);
        assert_eq!(
            (accrual.get_start(), accrual.get_end()),
            (row.start, row.end)
        );
        assert_eq!(flow.get_date(), row.payment);
        assert_eq!(flow.get_reset_date(), Some(row.reset));
        close(flow.get_accrual_factor(), row.fraction, 1e-12);
        close(flow.get_amount().amount(), row.amount, 1e-5);
        close(flow.get_rate().expect("floating rate"), row.rate, 1e-10);
    }
    principal(schedule, base);
}

pub(super) fn amortization_path(schedule: &CashFlowSchedule, n: usize) {
    let tables: BTreeMap<usize, Vec<(Date, f64, f64)>> =
        serde_json::from_str(include_str!("../data/balances.json")).unwrap();
    let reference = &tables[&n];
    rows(schedule, n);
    let path = schedule
        .outstanding_by_date()
        .expect("amortization balances");
    assert_eq!(path.len(), n);
    assert_eq!(reference.len(), n);
    for (((date, balance), flow), &(expected, amount, outstanding)) in
        path.iter().zip(schedule.get_flows()).zip(reference)
    {
        assert_eq!(*date, expected);
        assert_eq!(flow.get_kind(), CFKind::Amortization);
        assert_eq!(balance.currency(), Currency::USD);
        close(flow.get_amount().amount(), amount, 1e-8);
        close(balance.amount(), outstanding, 1e-6);
    }
}

#[derive(Deserialize)]
pub(super) struct Ladder {
    pub(super) pvs: Vec<f64>,
    rows: Vec<(i32, f64, f64, f64)>,
}
impl Ladder {
    pub(super) fn load(n: usize) -> Self {
        let mut data: BTreeMap<usize, Self> =
            serde_json::from_str(include_str!("../data/ladders.json")).unwrap();
        let ladder = data.remove(&n).expect("ladder case");
        assert_eq!(ladder.pvs.len(), n);
        ladder
    }
    pub(super) fn check(&self, actual: &[CalendarYearLadderRow]) {
        assert_eq!(actual.len(), self.rows.len());
        for (row, &(year, principal, coupon, pv)) in actual.iter().zip(&self.rows) {
            assert_eq!(row.year, year);
            close(row.principal, principal, 1e-7);
            close(row.non_principal, coupon, 1e-7);
            close(row.pv, pv, 1e-7);
        }
    }
}
