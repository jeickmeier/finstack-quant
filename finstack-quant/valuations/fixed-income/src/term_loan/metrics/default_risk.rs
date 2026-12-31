//! Recovery01 and jump-to-default on a term loan priced on a hazard curve.
//!
//! A loan with a `credit_curve_id` prices on the rates-credit tree, which takes
//! recovery from that hazard curve and applies it as fractional recovery of par:
//! a default pays `R` times the funded balance, with no accrued interest. Both
//! metrics use that source and that claim, and the bump convention is the shared
//! one ([`finstack_quant_valuations_core::metrics::sensitivities::recovery01`]).
//! A loan priced any other way has no default in its price, and asking for one
//! is an error rather than a zero. A loan's notional must be positive, so a short
//! is a position with negative quantity, which flips both signs.

use super::irr_helpers::cached_full_schedule;
use super::risk_view::{uses_credit_tree, with_term_loan_risk_view};
use crate::term_loan::TermLoan;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::metrics::sensitivities::recovery01::hazard_recovery01;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// The hazard curve of a loan on the credit tree, or the error saying it is not.
fn hazard_curve_id(
    context: &MetricContext,
    loan: &TermLoan,
    metric: &str,
) -> finstack_quant_core::Result<CurveId> {
    match &loan.credit_curve_id {
        Some(id) if uses_credit_tree(context, loan) => Ok(id.clone()),
        _ => Err(finstack_quant_core::Error::Validation(format!(
            "{metric} for term loan '{}' requires hazard pricing: a credit_curve_id and the \
             'tree' model",
            loan.id
        ))),
    }
}

/// `recovery01`: PV change in currency per +1% (0.01 absolute) move in the hazard
/// curve's recovery rate.
///
/// A central finite difference of the full tree PV at `R ± 0.01`, one-sided at a
/// bound. The curve is re-bootstrapped to the same par spreads at the bumped
/// recovery; a hand-built curve has no quotes to hold and is an error. A
/// quoted loan is held at its calibrated spread, as CS01 is.
pub(super) struct TermLoanRecovery01Calculator;

impl MetricCalculator for TermLoanRecovery01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let hazard_id = {
            let loan: &TermLoan = context.instrument_as()?;
            hazard_curve_id(context, loan, "recovery01")?
        };
        with_term_loan_risk_view(context, |context| {
            let loan: &TermLoan = context.instrument_as()?;
            let as_of = context.as_of;
            hazard_recovery01(
                context,
                hazard_id.as_str(),
                loan.discount_curve_id.clone(),
                None,
                "Term loan Recovery01",
                |market, _| loan.value_raw(market, as_of),
            )
        })
    }
}

/// `jump_to_default`: value on immediate default less current value, in currency,
/// for the whole loan, from the lender's perspective.
///
/// ```text
/// jump_to_default = R × funded balance(as_of) − PV(as_of)
/// ```
///
/// The value on default is what the tree pays: `R` of the curve times the funded
/// balance after events on `as_of`, without accrued interest. An undrawn delayed
/// draw is not part of the claim.
pub(super) struct TermLoanJumpToDefaultCalculator;

impl MetricCalculator for TermLoanJumpToDefaultCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let hazard_id = {
            let loan: &TermLoan = context.instrument_as()?;
            hazard_curve_id(context, loan, "jump_to_default")?
        };
        let recovery = context.curves.get_hazard(&hazard_id)?.recovery_rate();
        if !recovery.is_finite() || !(0.0..=1.0).contains(&recovery) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Term loan '{}' jump_to_default requires recovery_rate in [0, 1], got {recovery}",
                hazard_id
            )));
        }
        let schedule = cached_full_schedule(context)?;
        let funded_balance = schedule.outstanding_at_dates(&[context.as_of])?[0].amount();
        let unpaid_due_par = crate::balance_path::principal_due_unpaid(&schedule, context.as_of);
        let recoverable_par = funded_balance + unpaid_due_par;
        // Surviving same-day non-principal cash claims (e.g. coupons/fees due on
        // as_of) survive immediate default when the loan includes valuation-date
        // cashflows (Rec 09 §9: R * N_rec + H_surviving - H0).
        let h_surviving = {
            let loan: &TermLoan = context.instrument_as()?;
            if loan.includes_valuation_date_cashflows() {
                schedule
                    .get_flows()
                    .iter()
                    .filter(|cf| {
                        cf.get_date() == context.as_of && !cf.get_kind().is_principal_like()
                    })
                    .map(|cf| cf.get_amount().amount())
                    .sum::<f64>()
            } else {
                0.0
            }
        };
        Ok(recovery * recoverable_par + h_surviving - context.base_value.amount())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::currency::Currency;
    use finstack_quant_core::dates::DayCount;
    use finstack_quant_core::market_data::context::MarketContext;
    use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
    use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
    use finstack_quant_core::money::Money;
    use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};
    use std::sync::Arc;
    use time::macros::date;

    #[test]
    fn term_loan_jtd_includes_same_day_coupon_and_due_par() {
        let mut loan = TermLoan::example().expect("example");
        loan.credit_curve_id = Some("HAZ".into());
        loan.issue_date = date!(2024 - 03 - 01);
        loan.maturity = date!(2026 - 03 - 01);
        loan.frequency = finstack_quant_core::dates::Tenor::quarterly();
        loan.notional_limit = Money::from((1_000_000_i64, Currency::USD));
        // 10% of original principal on quarterly dates: after 3 prior quarters
        // (700k left), Saturday 2025-03-01 drops 100k from interest-bearing balance
        // (600k funded) and pays Monday 2025-03-03 (100k unpaid_due_par).
        loan.amortization =
            finstack_quant_cashflows::builder::AmortizationSpec::PercentOfOriginalPerPeriod {
                fraction: rust_decimal::Decimal::new(10, 2),
            };
        loan.business_day_convention = finstack_quant_core::dates::BusinessDayConvention::Following;
        loan.calendar_id = Some("weekends_only".into());
        let as_of = date!(2025 - 03 - 01);
        let disc = DiscountCurve::builder(loan.discount_curve_id.clone())
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .knots([(0.0, 1.0), (5.0, 0.80)])
            .interp(InterpStyle::LogLinear)
            .extrapolation(ExtrapolationPolicy::Extend)
            .build()
            .expect("disc");
        let haz = HazardCurve::builder("HAZ")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .recovery_rate(0.40)
            .knots([(0.01, 0.02), (5.0, 0.02)])
            .build()
            .expect("haz");
        let market = MarketContext::new()
            .insert(disc)
            .expect("disc")
            .insert(haz)
            .expect("haz");
        let base = Money::from((950_000_i64, Currency::USD));
        let mut ctx = MetricContext::new(
            Arc::new(loan.clone()),
            Arc::new(market),
            as_of,
            base,
            MetricContext::default_config(),
        );
        let jtd = TermLoanJumpToDefaultCalculator
            .calculate(&mut ctx)
            .expect("jtd");
        let sched = crate::term_loan::cashflows::generate_cashflows(&loan, &ctx.curves, as_of)
            .expect("sched");
        let unpaid_par = crate::balance_path::principal_due_unpaid(&sched, as_of);
        assert!(
            (unpaid_par - 100_000.0).abs() < 1e-6,
            "expected 100k unpaid due par on 2025-03-01, got {unpaid_par}"
        );
        // Recovery covers 600k funded + 100k unpaid_due_par = 700k -> 0.40 * 700k = 280k.
        assert!(
            (jtd - (0.40 * 700_000.0 - 950_000.0)).abs() < 1e-6,
            "jtd={jtd}"
        );
    }
}
