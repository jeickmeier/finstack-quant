//! Test-only contractual fixtures and independent references shared with Criterion.

#[path = "accrual_reference.rs"]
mod reference;

use finstack_quant_cashflows::accrual::{AccrualIndex, accrued_interest};
use finstack_quant_cashflows::builder::{
    CashFlowSchedule, CouponType, FixedCouponSpec, ScheduleParams,
};
use finstack_quant_core::cashflow::CFKind;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::math::summation::neumaier_sum;
use finstack_quant_core::money::Money;
use rust_decimal_macros::dec;

// Bounds account for binary allocation of each coupon and accumulation
// across up to 480 converted monetary outputs, far below one cent.
pub(super) const SCALAR_BOUND: f64 = 1e-7;
pub(super) const TOTAL_BOUND: f64 = 1e-6;

#[derive(Clone, Copy, Debug)]
pub(super) enum QueryShape {
    Synthetic,
    Early,
    Middle,
    Late,
}

impl QueryShape {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Synthetic => "synthetic",
            Self::Early => "early",
            Self::Middle => "middle",
            Self::Late => "late",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Case {
    pub(super) periods: usize,
    pub(super) shape: QueryShape,
    pub(super) rebuild: bool,
}

pub(super) fn cases() -> Vec<Case> {
    let mut result = Vec::with_capacity(20);
    for periods in [60, 120, 240, 480] {
        for rebuild in [true, false] {
            result.push(Case {
                periods,
                shape: QueryShape::Synthetic,
                rebuild,
            });
        }
        for shape in [QueryShape::Early, QueryShape::Middle, QueryShape::Late] {
            result.push(Case {
                periods,
                shape,
                rebuild: false,
            });
        }
    }
    result
}

pub(super) struct Fixture {
    pub(super) schedule: CashFlowSchedule,
    pub(super) config: [Option<Date>; 0],
    pub(super) dates: Vec<Date>,
    pub(super) expected: reference::CaseData,
}

pub(super) fn fixture(case: Case) -> Fixture {
    assert!([60, 120, 240, 480].contains(&case.periods));
    assert!(!case.rebuild || matches!(case.shape, QueryShape::Synthetic));
    let reference = reference::load(case.periods, case.shape.label());
    let base = reference.coupons.first().expect("monthly issue").0;
    let maturity = reference.coupons.last().expect("monthly maturity").1;
    let schedule = CashFlowSchedule::builder()
        .principal(
            Money::from((1_000_000_i64, Currency::USD)),
            base,
            base,
            maturity,
        )
        .expect("valid principal")
        .principal_exchange(finstack_quant_cashflows::builder::PrincipalExchange::InitialAndFinal)
        .expect("valid principal exchange")
        .amortization(finstack_quant_cashflows::builder::AmortizationSpec::None)
        .expect("valid amortization")
        .fixed_cf(FixedCouponSpec {
            coupon_type: CouponType::Cash,
            rate: dec!(0.06),
            schedule: ScheduleParams::new(finstack_quant_cashflows::builder::ScheduleParamsInput {
                frequency: Tenor::monthly(),
                day_count: DayCount::Act365F,
                business_day_convention: BusinessDayConvention::Unadjusted,
                calendar_id: Some("weekends_only".into()),
                stub: StubKind::None,
                grid: finstack_quant_core::dates::GridMode::Natural,
                payment_lag_days: 0,
                adjust_accrual_dates: false,
            })
            .expect("valid schedule conventions"),
        })
        .expect("valid fixed cf")
        .build(None, None)
        .expect("monthly accrual fixture");
    schedule.validate().expect("valid monthly fixture");
    assert_eq!(schedule.get_flows().len(), case.periods + 2);
    assert_eq!(schedule.coupons().count(), case.periods);
    assert_eq!(schedule.get_meta().issue_date, Some(base));
    assert_eq!(schedule.get_meta().maturity, Some(maturity));
    for flow in schedule.get_flows() {
        assert_eq!(flow.get_amount().currency(), Currency::USD);
        assert!(flow.get_amount().amount().is_finite());
    }
    let principal: Vec<_> = schedule
        .get_flows()
        .iter()
        .filter(|flow| flow.get_kind() == CFKind::Notional)
        .collect();
    assert_eq!(principal.len(), 2);
    assert_eq!(
        (principal[0].get_date(), principal[1].get_date()),
        (base, maturity)
    );
    close(principal[0].get_amount().amount(), -1_000_000.0, 0.0);
    close(principal[1].get_amount().amount(), 1_000_000.0, 0.0);
    for (coupon, &(start, end, factor, amount)) in schedule.coupons().zip(&reference.coupons) {
        let accrual = coupon.get_accrual().as_ref().expect("coupon metadata");
        assert_eq!(coupon.get_kind(), CFKind::Fixed);
        assert_eq!(coupon.get_amount().currency(), Currency::USD);
        assert_eq!(
            (accrual.get_start(), accrual.get_end(), coupon.get_date()),
            (start, end, end)
        );
        assert_eq!(accrual.get_day_count(), DayCount::Act365F);
        close(coupon.get_accrual_factor(), factor, 1e-12);
        close(coupon.get_rate().expect("monthly fixed rate"), 0.06, 1e-14);
        close(coupon.get_amount().amount(), amount, SCALAR_BOUND);
    }
    let expected = reference.results;
    let dates = expected.queries.iter().map(|query| query.0).collect();
    Fixture {
        schedule,
        config: [],
        dates,
        expected,
    }
}

pub(super) fn close(actual: f64, expected: f64, bound: f64) {
    assert!(
        actual.is_finite() && expected.is_finite(),
        "non-finite accrued value"
    );
    assert!(
        (actual - expected).abs() <= bound,
        "actual {actual}, expected {expected}, bound {bound}"
    );
}

pub(super) fn validate(case: Case, fixture: &Fixture) {
    assert_eq!(fixture.dates.len(), case.periods);
    assert_eq!(fixture.expected.queries.len(), case.periods);
    assert!(fixture.dates.windows(2).all(|pair| pair[0] <= pair[1]));
    let index = AccrualIndex::build(
        &fixture.schedule,
        finstack_quant_core::currency::Currency::USD,
        &fixture.config,
    )
    .expect("accrual index");
    let mut amounts = Vec::with_capacity(case.periods);
    for (&date, &(expected_date, first, upper, expected)) in
        fixture.dates.iter().zip(&fixture.expected.queries)
    {
        assert_eq!(date, expected_date);
        assert!(first < upper && upper <= case.periods);
        let direct = accrued_interest(
            &fixture.schedule,
            date,
            finstack_quant_core::currency::Currency::USD,
            &fixture.config,
        )
        .expect("direct query");
        let indexed = index.get_accrued(date).expect("indexed query");
        assert_eq!(direct, indexed);
        close(direct.amount(), expected, SCALAR_BOUND);
        close(indexed.amount(), expected, SCALAR_BOUND);
        amounts.push(indexed.amount());
    }
    close(
        neumaier_sum(amounts).expect("aggregate"),
        fixture.expected.total,
        TOTAL_BOUND,
    );
}
