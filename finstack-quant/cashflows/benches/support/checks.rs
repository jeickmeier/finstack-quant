//! Untimed assertions for the cashflow benchmark fixtures.
#![allow(dead_code)]

use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DateExt, DayCount};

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

pub(super) fn fixed_amounts(schedule: &CashFlowSchedule) {
    for flow in schedule.coupons() {
        assert_eq!(flow.get_kind(), CFKind::Fixed);
        let accrual = flow
            .get_accrual()
            .as_ref()
            .expect("fixed coupon accrual metadata");
        assert_eq!(accrual.get_day_count(), DayCount::Act365F);
        assert!(accrual.get_start() < accrual.get_end());
        let mut principal = schedule.get_notional().initial.amount();
        for movement in schedule.get_flows() {
            if movement.get_kind() == CFKind::Amortization
                && movement
                    .get_balance_date()
                    .expect("principal row balance date")
                    <= accrual.get_start()
            {
                principal -= movement.get_amount().amount();
            }
        }
        let fraction = (accrual.get_end() - accrual.get_start()).whole_days() as f64 / 365.0;
        close(flow.get_accrual_factor(), fraction, 1e-12);
        close(flow.get_rate().expect("fixed coupon rate"), 0.06, 1e-14);
        close(
            flow.get_amount().amount(),
            principal * 0.06 * fraction,
            1e-7,
        );
    }
}

pub(super) fn fixed_bullet(
    schedule: &CashFlowSchedule,
    base: Date,
    years: i32,
    coupons: usize,
    adjust_payments: bool,
) {
    rows(schedule, coupons + 2);
    assert_eq!(schedule.get_meta().issue_date, Some(base));
    let maturity = base.add_months(years * 12).expect("fixture maturity");
    assert_eq!(schedule.get_meta().maturity, Some(maturity));
    assert_eq!(schedule.coupons().count(), coupons);
    assert!(schedule.get_meta().projected_fixings.is_empty());
    let months = years * 12 / coupons as i32;
    for (index, flow) in schedule.coupons().enumerate() {
        let accrual = flow.get_accrual().as_ref().expect("coupon accrual");
        let start = base
            .add_months(index as i32 * months)
            .expect("fixture start");
        let end = base
            .add_months((index as i32 + 1) * months)
            .expect("fixture end");
        assert_eq!((accrual.get_start(), accrual.get_end()), (start, end));
        let mut payment = end;
        if adjust_payments {
            while payment.is_weekend() {
                payment += time::Duration::days(1);
            }
        }
        assert_eq!(flow.get_date(), payment);
    }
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
        schedule.coupons().last().expect("final coupon").get_date()
    );
    fixed_amounts(schedule);
}

pub(super) fn floating_bullet(
    schedule: &CashFlowSchedule,
    base: Date,
    years: i32,
    coupons: usize,
    overnight: bool,
) {
    use finstack_quant_core::dates::{BusinessDayConvention, Tenor, adjust, calendar_by_id_strict};

    rows(schedule, coupons + 2);
    assert_eq!(schedule.get_meta().issue_date, Some(base));
    let maturity = base.add_months(years * 12).expect("fixture maturity");
    assert_eq!(schedule.get_meta().maturity, Some(maturity));
    assert_eq!(schedule.coupons().count(), coupons);
    let sofr = calendar_by_id_strict("sofr").expect("sofr calendar");
    let mut business_days = 0;
    let mut date = base;
    while date < maturity {
        business_days += usize::from(!date.is_weekend());
        date += time::Duration::days(1);
    }
    assert_eq!(
        schedule.get_meta().projected_fixings.len(),
        if overnight { business_days } else { coupons }
    );
    if overnight {
        for fixing in &schedule.get_meta().projected_fixings {
            assert_eq!(fixing.series_id, "FIXING:USD-SOFR-3M");
            let mut obs_end = fixing.date + time::Duration::days(1);
            while obs_end.is_weekend() {
                obs_end += time::Duration::days(1);
            }
            let delta = (obs_end - fixing.date).whole_days() as f64 / 360.0;
            let expected_raw = (0.045 * delta).exp_m1() / delta;
            close(
                fixing.value.expect("projected raw fixing"),
                expected_raw,
                1e-11,
            );
        }
    }
    for (index, flow) in schedule.coupons().enumerate() {
        assert_eq!(flow.get_kind(), CFKind::Floating);
        let accrual = flow.get_accrual().as_ref().expect("floating accrual");
        assert_eq!(accrual.get_day_count(), DayCount::Act360);
        assert_eq!(
            accrual.get_start(),
            base.add_months(index as i32 * 3).expect("quarter start")
        );
        assert_eq!(
            accrual.get_end(),
            base.add_months((index as i32 + 1) * 3)
                .expect("quarter end")
        );
        let days = (accrual.get_end() - accrual.get_start()).whole_days() as f64;
        close(flow.get_accrual_factor(), days / 360.0, 1e-12);
        let reset = if overnight {
            accrual.get_start()
        } else {
            adjust(
                accrual
                    .get_start()
                    .add_business_days(-2, sofr)
                    .expect("term reset lag"),
                BusinessDayConvention::ModifiedFollowing,
                sofr,
            )
            .expect("term reset date")
        };
        assert_eq!(flow.get_reset_date(), Some(reset));
        let mut payment = accrual.get_end();
        while payment.is_weekend() {
            payment += time::Duration::days(1);
        }
        assert_eq!(flow.get_date(), payment);
        let index_growth = if overnight {
            let mut growth = 1.0;
            let mut cursor = accrual.get_start();
            while cursor < accrual.get_end() {
                let mut obs_start = cursor;
                while obs_start.is_weekend() {
                    obs_start -= time::Duration::days(1);
                }
                let mut obs_end = obs_start + time::Duration::days(1);
                while obs_end.is_weekend() {
                    obs_end += time::Duration::days(1);
                }
                let obs_delta = (obs_end - obs_start).whole_days() as f64 / 360.0;
                let raw_on = (0.045 * obs_delta).exp_m1() / obs_delta;
                let weight_end = obs_end.min(accrual.get_end());
                growth *= 1.0 + raw_on * (weight_end - cursor).whole_days() as f64 / 360.0;
                cursor = weight_end;
            }
            growth - 1.0
        } else {
            let deposit_start = reset.add_business_days(2, sofr).expect("term spot start");
            let deposit_end = Tenor::quarterly()
                .add_to_date(
                    deposit_start,
                    Some(sofr),
                    BusinessDayConvention::ModifiedFollowing,
                )
                .expect("term deposit end");
            let index_alpha = (deposit_end - deposit_start).whole_days() as f64 / 360.0;
            let expected_raw = (0.045 * index_alpha).exp_m1() / index_alpha;
            let fixing = &schedule.get_meta().projected_fixings[index];
            assert_eq!(fixing.series_id, "FIXING:USD-SOFR-3M");
            assert_eq!(fixing.date, reset);
            close(
                fixing.value.expect("projected term raw fixing"),
                expected_raw,
                1e-11,
            );
            expected_raw * days / 360.0
        };
        close(
            flow.get_amount().amount(),
            1_000_000.0 * (index_growth + 0.02 * days / 360.0),
            1e-5,
        );
        close(
            flow.get_rate().expect("floating rate"),
            index_growth / (days / 360.0) + 0.02,
            1e-10,
        );
    }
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
        schedule.coupons().last().expect("final coupon").get_date()
    );
}

pub(super) fn linear_accrued(schedule: &CashFlowSchedule, date: Date) -> f64 {
    schedule
        .coupons()
        .map(|flow| {
            let accrual = flow.get_accrual().as_ref().expect("fixture accrual");
            assert_eq!(accrual.get_day_count(), DayCount::Act365F);
            if accrual.get_start() <= date && date < flow.get_date() {
                let elapsed =
                    (date.min(accrual.get_end()) - accrual.get_start()).whole_days() as f64;
                flow.get_amount().amount() * elapsed
                    / (accrual.get_end() - accrual.get_start()).whole_days() as f64
            } else {
                0.0
            }
        })
        .sum()
}

pub(super) fn amortization_path(schedule: &CashFlowSchedule, n: usize, base: Date) {
    rows(schedule, n);
    let path = schedule
        .outstanding_by_date()
        .expect("amortization balances");
    assert_eq!(path.len(), n);
    for (index, ((date, balance), flow)) in path.iter().zip(schedule.get_flows()).enumerate() {
        assert_eq!(*date, base + time::Duration::days((index as i64 + 1) * 90));
        assert_eq!(flow.get_kind(), CFKind::Amortization);
        assert_eq!(balance.currency(), Currency::USD);
        close(flow.get_amount().amount(), 1_000_000.0 / n as f64, 1e-8);
        close(
            balance.amount(),
            1_000_000.0 * (1.0 - (index + 1) as f64 / n as f64),
            1e-6,
        );
    }
}
