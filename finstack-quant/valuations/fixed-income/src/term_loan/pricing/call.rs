//! Shared clean redemption for dated loan call provisions.

use crate::balance_path::principal_due_unpaid;
use crate::bond::pricing::tree::BondValuator;
use crate::earned_interest::EarnedCoupons;
use crate::term_loan::{LoanCall, LoanCallType, TermLoan};
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::Result;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;

/// Exercise-date claims on one loan schedule. The outstanding path and the native
/// coupon observations are built once, so pricing every tree step or candidate
/// exercise date does not rebuild them.
pub(crate) struct ExerciseClaims<'a> {
    schedule: &'a CashFlowSchedule,
    outstanding: Vec<(Date, Money)>,
    earned: EarnedCoupons<'a>,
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
        let principal =
            crate::balance_path::balance_on(&self.outstanding, exercise, self.earned.initial)
                .amount();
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
    use finstack_quant_cashflows::builder::{
        AmortizationSpec, CouponType, FloatingLegCompounding, FloatingRateSpec, RateSpec,
    };
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::{BusinessDayConvention, DayCount, Tenor};
    use finstack_quant_core::money::Money;
    use rust_decimal::Decimal;
    use time::macros::date;

    /// USD 100m on compounded SOFR from Monday 3 March to 31 March 2025.
    fn march_sofr_loan() -> TermLoan {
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
        let spec = FloatingRateSpec {
            index_id: "USD-SOFR".into(),
            forward_curve_id: Some("USD-SOFR".into()),
            spread_bp: 0.into(),
            gearing: Decimal::ONE,
            gearing_includes_spread: true,
            index_floor_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
            index_cap_bp: None,
            overnight_index_constraints: Some(
                finstack_quant_cashflows::builder::OvernightIndexConstraintApplication::Daily,
            ),
            reset_lag_days: 0,
            fixing_calendar_id: Some("sofr".into()),
            compounding: FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 },
            overnight_basis: Some(DayCount::Act360),
            index_day_count: None,
        };

        loan.rate = RateSpec::Floating(spec);
        loan
    }

    /// SOFR published at 2% through Friday 14 March and flat at `future_rate` after.
    fn march_sofr_market(
        cutoff: finstack_quant_core::dates::Date,
        future_rate: f64,
    ) -> MarketContext {
        use finstack_quant_core::market_data::scalars::{
            ScalarTimeSeries, SeriesExtrapolation, SeriesInterpolation,
        };
        use finstack_quant_core::market_data::term_structures::ForwardCurve;
        let history = ScalarTimeSeries::new(
            "FIXING:USD-SOFR",
            (0..14)
                .map(|n| (date!(2025 - 03 - 03) + time::Duration::days(n), 0.02))
                .collect(),
            None,
            SeriesInterpolation::Step,
            SeriesExtrapolation::Error,
        )
        .expect("historical SOFR");
        let forward = ForwardCurve::flat("USD-SOFR", cutoff, future_rate, DayCount::Act360)
            .expect("forward curve");
        MarketContext::new()
            .insert(forward)
            .expect("market")
            .insert_series(history)
            .with_published_fixings(cutoff, vec!["USD-SOFR".into()])
            .expect("March 14 fixing published on March 17")
    }

    #[test]
    fn sofr_exercise_only_earns_observations_through_march_17() {
        let loan = march_sofr_loan();
        let cutoff = date!(2025 - 03 - 17);
        for future_rate in [0.06, 0.14] {
            let market = march_sofr_market(cutoff, future_rate);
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

    /// Ten fixings of 2%, two of them over a weekend, earn
    /// 100m * ((1 + 0.02/360)^8 * (1 + 0.06/360)^2 - 1) = 77,804.02. The unused
    /// commitment pays a fee, which adds nothing to that interest.
    #[test]
    fn delayed_draw_sofr_exercise_counts_each_coupon_once() {
        use crate::loan_terms::DrawEvent;
        use crate::term_loan::{CommitmentFeeBase, DdtlSpec};
        let mut loan = march_sofr_loan();
        let drawn = loan.notional_limit;
        loan.notional_limit = Money::from((150_000_000_i64, Currency::USD));
        loan.ddtl = Some(DdtlSpec {
            commitment: loan.notional_limit,
            availability_start: loan.issue_date,
            availability_end: loan.maturity,
            draws: vec![DrawEvent {
                date: loan.issue_date,
                amount: drawn,
            }],
            commitment_steps: Vec::new(),
            usage_fee_bp: Decimal::ZERO,
            commitment_fee_bp: Decimal::from(50),
            fee_base: CommitmentFeeBase::Undrawn,
            oid_policy: None,
        });
        let cutoff = date!(2025 - 03 - 17);
        let market = march_sofr_market(cutoff, 0.06);
        let schedule = crate::term_loan::cashflows::generate_cashflows(&loan, &market, cutoff)
            .expect("schedule");
        assert!(
            schedule
                .get_flows()
                .iter()
                .any(|flow| flow.get_kind() == finstack_quant_core::cashflow::CFKind::CommitmentFee)
        );
        let (principal, cash) = ExerciseClaims::new(&loan, &schedule)
            .expect("claims")
            .at(cutoff)
            .expect("March 17 exercise");
        assert_eq!(principal, 100_000_000.0);
        assert!((cash - 77_804.02).abs() < 0.005, "earned {cash}");
        assert_eq!(schedule.get_meta().overnight_coupons.len(), 1);
    }

    #[test]
    fn jpy_coupon_is_quoted_in_yen_and_cannot_compound_usd_loan_principal() {
        use finstack_quant_cashflows::accrual::accrued_interest;
        use finstack_quant_cashflows::builder::CashFlowMeta;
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
            Some(finstack_quant_cashflows::builder::Opening {
                opening_date: start,
                balance: finstack_quant_core::money::Money::new(100.0, Currency::USD)
                    .expect("USD principal"),
                through_date: end,
            }),
            CashFlowMeta {
                issue_date: Some(start),
                ..finstack_quant_cashflows::builder::CashFlowMeta::new(
                    finstack_quant_cashflows::builder::CashflowRepresentation::Contractual,
                )
            },
        )
        .expect("schedule");
        let quote = accrued_interest(&schedule, cutoff, Currency::JPY, &[]).expect("quote");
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
    fn call_earns_the_split_coupon_on_each_pre_and_post_sweep_balance() {
        use crate::loan_terms::{LoanScheduleAdjustments, PrincipalPosting};
        let mut loan = TermLoan::example().expect("loan");
        loan.issue_date = date!(2025 - 01 - 01);
        loan.maturity = date!(2026 - 01 - 01);
        loan.notional_limit = Money::from((100_i64, Currency::USD));
        loan.rate = RateSpec::Fixed {
            rate: Decimal::new(12, 2),
        };
        loan.day_count = DayCount::Thirty360;
        loan.coupon_type = CouponType::split(Decimal::new(75, 2)).expect("cash share");
        loan.amortization = AmortizationSpec::None;
        let schedule = loan
            .cashflow_schedule_with_adjustments(
                &MarketContext::new(),
                loan.issue_date,
                &LoanScheduleAdjustments {
                    postings: &[PrincipalPosting {
                        effective_date: date!(2025 - 02 - 01),
                        delta: Money::from((-40_i64, Currency::USD)),
                    }],
                    ..Default::default()
                },
            )
            .expect("schedule after sweep");
        let claims = ExerciseClaims::new(&loan, &schedule).expect("claims");
        // January earns USD 1 on 100 and February earns USD 0.60 on 60.
        // The 75% cash election leaves USD 0.40 in the exercise principal.
        let (principal, cash) = claims.at(date!(2025 - 03 - 01)).expect("mid-coupon call");
        assert!((principal - 60.40).abs() < 1e-10);
        assert!((cash - 1.20).abs() < 1e-10);
        // Another USD 0.60 earned in March. On April 1 only posted PIK remains.
        let (principal, cash) = claims.at(date!(2025 - 04 - 01)).expect("payment date");
        assert!((principal - 60.55).abs() < 1e-10);
        assert_eq!(cash, 0.0);
    }

    #[test]
    fn call_claim_includes_pik_once_after_scheduled_amortization() {
        let mut loan = TermLoan::example().expect("loan");
        loan.issue_date = date!(2025 - 01 - 01);
        loan.maturity = date!(2027 - 01 - 01);
        loan.notional_limit = Money::new(100.0, Currency::USD).expect("principal");
        loan.rate = RateSpec::Fixed {
            rate: rust_decimal::Decimal::new(10, 2),
        };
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
