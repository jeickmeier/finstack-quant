//! Shared clean redemption for dated loan call provisions.

use crate::bond::pricing::tree::BondValuator;
use crate::earned_interest::EarnedCoupons;
use crate::term_loan::{LoanCall, LoanCallType, TermLoan};
use finstack_quant_cashflows::builder::{CashFlowSchedule, outstanding_on};
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;

/// Principal that has left the interest-bearing balance by `date` but is paid
/// later, because its due date is not a business day.
pub(crate) fn principal_due_unpaid(schedule: &CashFlowSchedule, date: Date) -> f64 {
    schedule
        .get_flows()
        .iter()
        .filter(|flow| {
            flow.get_balance_date()
                .is_some_and(|balance| balance <= date)
                && flow.get_date() > date
        })
        // The pending par is the explicit principal decrease.
        .map(|flow| {
            flow.get_principal_delta()
                .map_or(0.0, |delta| (-delta.amount()).max(0.0))
        })
        .sum()
}

/// Exercise-date claims on one loan schedule. The outstanding path and the native
/// coupon observations are built once, so pricing every tree step or candidate
/// exercise date does not rebuild them.
pub(crate) struct ExerciseClaims<'a> {
    schedule: &'a CashFlowSchedule,
    outstanding: Vec<(Date, Money)>,
    earned: EarnedCoupons,
}

impl<'a> ExerciseClaims<'a> {
    pub(crate) fn new(loan: &TermLoan, schedule: &'a CashFlowSchedule) -> Result<Self> {
        Ok(Self {
            schedule,
            outstanding: schedule.outstanding_by_date()?,
            earned: EarnedCoupons::new(schedule, loan.currency)?,
        })
    }

    /// Remaining principal, and the cash already owed, after scheduled
    /// exercise-date events. Earned but not yet capitalized PIK belongs to the
    /// principal. The cash is earned interest plus any instalment due but not yet
    /// paid, which the borrower owes at par whatever the call price.
    pub(crate) fn at(&self, exercise: Date) -> Result<(f64, f64)> {
        let principal = outstanding_on(&self.outstanding, exercise, self.earned.initial.amount());
        let (cash, uncapitalized_pik) = self.earned.at(exercise, &self.outstanding)?;
        Ok((
            principal + uncapitalized_pik,
            cash + principal_due_unpaid(self.schedule, exercise),
        ))
    }
}

/// Clean call redemption; the caller adds accrued cash interest once.
///
/// # Arguments
///
/// * `call` - Effective call provision, including its clean percentage-of-par floor.
/// * `schedule` - Canonical loan schedule; PIK capitalization is not cash consideration.
/// * `market` - Reference discount curve for a make-whole provision.
/// * `exercise` - Exercise date, which excludes already-due flows from the reference PV.
/// * `outstanding` - Remaining principal after scheduled events plus earned PIK,
///   in loan currency. Scheduled cash principal is paid separately.
/// * `accrued` - Cash already owed at exercise from [`ExerciseClaims::at`], subtracted
///   from the reference PV before applying the clean floor.
pub(crate) fn clean_call_price(
    call: &LoanCall,
    schedule: &CashFlowSchedule,
    market: &MarketContext,
    exercise: Date,
    outstanding: f64,
    accrued: f64,
) -> Result<f64> {
    let floor = outstanding * call.price_pct_of_par / 100.0;
    match &call.call_type {
        LoanCallType::MakeWhole(spec) => {
            let reference = market.get_discount(&spec.reference_curve_id)?;
            let flows = schedule
                .get_flows()
                .iter()
                .filter(|flow| flow.get_kind().is_cash_settlement())
                .map(|flow| (flow.get_date(), flow.get_amount()))
                .collect::<Vec<_>>();
            BondValuator::make_whole_call_price(
                spec,
                reference.as_ref(),
                exercise,
                &flows,
                floor,
                accrued,
            )
        }
        _ => Ok(floor),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_cashflows::builder::CouponType;
    use finstack_quant_cashflows::builder::{AmortizationSpec, RateSpec};
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, Tenor};
    use finstack_quant_core::money::Money;
    use time::macros::date;

    #[test]
    fn sofr_exercise_only_earns_observations_through_march_17() {
        use finstack_quant_core::market_data::scalars::{
            ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
        };
        use finstack_quant_core::market_data::term_structures::ForwardCurve;
        let mut loan = TermLoan::example().expect("loan");
        loan.issue_date = date!(2025 - 03 - 03);
        loan.maturity = date!(2025 - 03 - 31);
        loan.notional_limit = Money::from((100_000_000_i64, Currency::USD));
        loan.frequency = Tenor::monthly();
        loan.stub = finstack_quant_core::dates::StubKind::ShortBack;
        loan.day_count = DayCount::Act360;
        loan.business_day_convention = BusinessDayConvention::Unadjusted;
        loan.amortization = AmortizationSpec::None;
        loan.calendar_id = Some("weekends_only".into());
        let mut spec = finstack_quant_cashflows::builder::FloatingRateSpec::sofr(0.into());
        spec.reset_frequency = Tenor::monthly();
        loan.rate = RateSpec::Floating(spec);
        let cutoff = date!(2025 - 03 - 17);
        let history = ScalarTimeSeries::new(
            "FIXING:USD-SOFR",
            (0..14)
                .map(|n| (loan.issue_date + time::Duration::days(n), 0.02))
                .collect(),
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("historical SOFR");
        for future_rate in [0.06, 0.14] {
            let forward = ForwardCurve::flat("USD-SOFR", cutoff, future_rate, DayCount::Act360)
                .expect("forward curve");
            let market = MarketContext::new()
                .insert(forward)
                .expect("market")
                .insert_series(history.clone())
                .with_published_fixings(cutoff, vec!["USD-SOFR".into()])
                .expect("March 14 fixing published on March 17");
            let schedule = crate::term_loan::cashflows::generate_cashflows(&loan, &market, cutoff)
                .expect("schedule");
            let claims = ExerciseClaims::new(&loan, &schedule).expect("claims");
            let (principal, cash) = claims.at(cutoff).expect("March 17 exercise");
            assert_eq!(principal, 100_000_000.0);
            let reporting =
                finstack_quant_valuations_core::instruments::Instrument::earned_cash_interest(
                    &loan, &schedule, cutoff,
                )
                .expect("earned reporting cash");
            assert!((reporting.amount() - 77_804.02).abs() < 0.005);
            assert!(
                (cash - 77_804.02).abs() < 0.005,
                "earned {cash} at {future_rate}"
            );
        }
    }

    #[test]
    fn jpy_coupon_is_quoted_in_yen_and_cannot_compound_usd_loan_principal() {
        use finstack_quant_cashflows::accrual::{AccrualConfig, accrued_interest_amount};
        use finstack_quant_cashflows::builder::{CashFlowMeta, Notional};
        use finstack_quant_core::cashflow::{CFKind, CashFlowAccrual, CashFlowParams};
        let start = date!(2025 - 03 - 03);
        let end = date!(2025 - 03 - 31);
        let cutoff = date!(2025 - 03 - 17);
        let coupon = CashFlowParams::new(
            end,
            None,
            Money::from((1_000_000_i64, Currency::JPY)),
            CFKind::Floating,
            28.0 / 360.0,
            None,
        )
        .with_accrual(
            CashFlowAccrual::new(start, end, DayCount::Act360, None, Default::default())
                .expect("accrual"),
        )
        .build()
        .expect("JPY coupon");
        let schedule = CashFlowSchedule::from_flows(
            vec![coupon],
            Notional::par(100.0, Currency::USD).expect("USD principal"),
            DayCount::Act360,
            CashFlowMeta {
                issue_date: Some(start),
                ..Default::default()
            },
        )
        .expect("schedule");
        let quote =
            accrued_interest_amount(&schedule, cutoff, &AccrualConfig::default()).expect("quote");
        assert_eq!(quote, Money::from((500_000_i64, Currency::JPY)));
        let loan = TermLoan::example().expect("USD loan");
        assert!(matches!(
            ExerciseClaims::new(&loan, &schedule),
            Err(finstack_quant_core::Error::CurrencyMismatch {
                expected: Currency::USD,
                actual: Currency::JPY
            })
        ));
    }

    #[test]
    fn call_claim_includes_pik_once_after_scheduled_amortization() {
        let mut loan = TermLoan::example().expect("loan");
        loan.issue_date = date!(2025 - 01 - 01);
        loan.maturity = date!(2027 - 01 - 01);
        loan.notional_limit = Money::new(100.0, Currency::USD).expect("principal");
        loan.rate = RateSpec::Fixed { rate: 0.10 };
        loan.frequency = Tenor::annual();
        loan.day_count = DayCount::Thirty360;
        loan.business_day_convention = BusinessDayConvention::Unadjusted;
        loan.coupon_type = CouponType::Pik;
        loan.amortization = AmortizationSpec::None;
        let market = MarketContext::new();
        let schedule =
            crate::term_loan::cashflows::generate_cashflows(&loan, &market, loan.issue_date)
                .expect("schedule");
        assert_eq!(
            ExerciseClaims::new(&loan, &schedule)
                .expect("claims")
                .at(date!(2026 - 01 - 01))
                .expect("anniversary"),
            (110.0, 0.0)
        );
        let (principal, cash) = ExerciseClaims::new(&loan, &schedule)
            .expect("claims")
            .at(date!(2025 - 07 - 01))
            .expect("off-cycle");
        assert!((principal - 105.0).abs() < 1e-10);
        assert_eq!(cash, 0.0);
        loan.amortization = AmortizationSpec::PercentOfRemainingPerPeriod {
            fraction: rust_decimal::Decimal::new(5, 1),
        };
        let schedule =
            crate::term_loan::cashflows::generate_cashflows(&loan, &market, loan.issue_date)
                .expect("schedule");
        assert_eq!(
            ExerciseClaims::new(&loan, &schedule)
                .expect("claims")
                .at(date!(2026 - 01 - 01))
                .expect("after amort"),
            (55.0, 0.0)
        );
    }
}
