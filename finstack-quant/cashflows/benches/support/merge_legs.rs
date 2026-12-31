//! Schedules in four currencies and calendars, as input of a merge.

use super::common::{maturity_of, schedule_params_with};
use super::schedules::loan;
use finstack_quant_cashflows::builder::{
    AmortizationSpec, CashFlowMeta, CashFlowSchedule, CashflowRepresentation, CouponType,
    FeeAccrualBasis, FeeBase, FeeSpec, FixedCouponSpec,
};
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, Date, DayCount, StubKind, Tenor};
use finstack_quant_core::money::Money;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

/// Legs that vary in currency, calendar, issue, tenor, frequency, rate and
/// size; a third amortize and a third pay a fee.
pub(crate) fn heterogeneous_multicurrency_schedules(
    base: Date,
    count: usize,
) -> Vec<CashFlowSchedule> {
    const CURRENCIES: [Currency; 4] = [Currency::USD, Currency::EUR, Currency::GBP, Currency::JPY];
    const CALENDARS: [&str; 4] = ["usny", "target2", "gblo", "jpto"];

    (0..count)
        .map(|i| {
            let ccy = CURRENCIES[i % 4];
            let cal = CALENDARS[i % 4];
            let issue = base + time::Duration::days((i % 7) as i64 * 15);
            let maturity = maturity_of(issue, 3 + (i % 5) as i32);
            let (frequency, day_count) = if i % 2 == 0 {
                (Tenor::quarterly(), DayCount::Act360)
            } else {
                (Tenor::semi_annual(), DayCount::Act365F)
            };
            let principal = Money::new(500_000.0 + (i % 5) as f64 * 250_000.0, ccy)
                .expect("valid leg principal");
            let amortization = if i % 3 == 1 {
                AmortizationSpec::LinearTo {
                    final_notional: Money::zero(ccy),
                }
            } else {
                AmortizationSpec::None
            };
            let mut builder = loan(principal, issue, maturity, amortization);
            let _ = builder
                .fixed_cf(FixedCouponSpec {
                    coupon_type: CouponType::Cash,
                    rate: dec!(0.03) + Decimal::new((i % 9) as i64 * 25, 4),
                    schedule: schedule_params_with(frequency, day_count, |input| {
                        input.calendar_id = Some(cal.into());
                    }),
                })
                .expect("valid coupon");
            if i % 3 == 2 {
                let _ = builder
                    .fee(FeeSpec::PeriodicBp {
                        base: FeeBase::Drawn,
                        bp: dec!(25),
                        frequency,
                        day_count: DayCount::Act360,
                        business_day_convention: BusinessDayConvention::ModifiedFollowing,
                        calendar_id: cal.to_string(),
                        stub: StubKind::None,
                        accrual_basis: FeeAccrualBasis::Opening,
                    })
                    .expect("valid fee");
            }
            let built = builder.build(None, None).expect("valid heterogeneous leg");
            CashFlowSchedule::from_flows(
                built.into_flows(),
                None,
                CashFlowMeta::new(CashflowRepresentation::Contractual),
            )
            .expect("valid untracked multi-currency leg")
        })
        .collect()
}
