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

/// `jump_to_default`: value on immediate default less matched raw holder PV `H0`,
/// in currency, for the whole loan, from the lender's perspective (Rec 09 §9).
///
/// ```text
/// jump_to_default = R × N_rec + H_surviving − H0
/// ```
///
/// - `N_rec`: funded balance on `as_of` plus principal due but not yet paid.
/// - `H_surviving`: non-principal cash-settlement claims due on `as_of`
///   (`is_cash_settlement() && !is_principal_like()`, excluding non-cash PIK).
/// - `H0`: unrounded raw holder PV on `as_of` evaluated through
///   [`with_term_loan_risk_view`] (never the naked settlement quote mark).
pub(super) struct TermLoanJumpToDefaultCalculator;

impl MetricCalculator for TermLoanJumpToDefaultCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let (hazard_id, includes_today) = {
            let loan: &TermLoan = context.instrument_as()?;
            (
                hazard_curve_id(context, loan, "jump_to_default")?,
                loan.includes_valuation_date_cashflows(),
            )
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
        // Matched-phase surviving same-day non-principal cash-settlement claims
        // (Rec 09 §9): only include `as_of` flows when the valuation phase itself
        // includes `as_of` cashflows in `H0` (preventing a phantom `+same_day_coupon`
        // windfall on ex-same-day-cash holder PVs; non-cash `CFKind::Pik` is always excluded).
        let h_surviving: f64 = if includes_today {
            schedule
                .get_flows()
                .iter()
                .filter(|cf| {
                    cf.get_date() == context.as_of
                        && cf.get_kind().is_cash_settlement()
                        && !cf.get_kind().is_principal_like()
                })
                .map(|cf| cf.get_amount().amount())
                .sum()
        } else {
            0.0
        };
        // Raw unrounded holder PV `H0` from the quote-reproducing risk view,
        // never raw `context.base_value` (which is a settlement quote mark when
        // `quoted_clean_price_pct` is set).
        let h0 = with_term_loan_risk_view(context, |ctx| {
            let loan: &TermLoan = ctx.instrument_as()?;
            loan.value_raw(&ctx.curves, ctx.as_of)
        })?;
        Ok(recovery * recoverable_par + h_surviving - h0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_cashflows::builder::CouponType;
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
    fn term_loan_jtd_includes_same_day_cash_claim_excludes_pik_and_uses_raw_holder_pv() {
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
        let model = &mut loan.instrument_pricing_overrides.model_config;
        model.substeps_per_day = Some(1);
        model.hw1f_sigma = Some(0.0);
        model.hw1f_mean_reversion = Some(0.0);
        model.hazard_sigma = Some(0.0);
        model.hazard_mean_reversion = Some(0.0);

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

        let h0 = loan.value_raw(&market, as_of).expect("raw holder pv");
        // Pass a deliberately distinct dummy base_value to prove JTD uses raw H0,
        // never context.base_value.
        let dummy_base = Money::from((123_456_i64, Currency::USD));
        let mut ctx = MetricContext::new(
            Arc::new(loan.clone()),
            Arc::new(market.clone()),
            as_of,
            dummy_base,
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
            (jtd - (0.40 * 700_000.0 - h0)).abs() < 1e-6,
            "jtd={jtd}, h0={h0}"
        );

        // Under TermLoan's ex-same-day-cash valuation phase (`includes_valuation_date_cashflows == false`),
        // a same-day unadjusted coupon on 2025-03-01 is already excluded from `H0` and must NOT
        // create a phantom `+same_day_coupon` windfall in `h_surviving` (Rec 09 §9 matched-phase rule).
        let mut cash_same_day = loan.clone();
        cash_same_day.business_day_convention =
            finstack_quant_core::dates::BusinessDayConvention::Unadjusted;
        let h0_cash = cash_same_day.value_raw(&market, as_of).expect("h0 cash");
        let cash_sched =
            crate::term_loan::cashflows::generate_cashflows(&cash_same_day, &market, as_of)
                .expect("cash sched");
        let same_day_coupon: f64 = cash_sched
            .get_flows()
            .iter()
            .filter(|cf| cf.get_date() == as_of && cf.get_kind().is_coupon())
            .map(|cf| cf.get_amount().amount())
            .sum();
        assert!(same_day_coupon > 0.0, "same-day coupon must be positive");
        let mut cash_ctx = MetricContext::new(
            Arc::new(cash_same_day.clone()),
            Arc::new(market.clone()),
            as_of,
            dummy_base,
            MetricContext::default_config(),
        );
        let jtd_cash = TermLoanJumpToDefaultCalculator
            .calculate(&mut cash_ctx)
            .expect("jtd cash");
        // Unadjusted 2025-03-01 pays 100k amort on 2025-03-01 (no unpaid_due_par), leaving 600k funded;
        // same-day coupon is excluded from both H0 and h_surviving (zero windfall).
        assert!(
            (jtd_cash - (0.40 * 600_000.0 - h0_cash)).abs() < 1e-6,
            "jtd_cash={jtd_cash}, coupon={same_day_coupon}, h0={h0_cash}"
        );

        let mut pik_same_day = cash_same_day;
        pik_same_day.coupon_type = CouponType::Pik;
        let h0_pik = pik_same_day.value_raw(&market, as_of).expect("h0 pik");
        let pik_sched =
            crate::term_loan::cashflows::generate_cashflows(&pik_same_day, &market, as_of)
                .expect("pik sched");
        let pik_funded = pik_sched.outstanding_at_dates(&[as_of]).expect("out")[0].amount();
        let mut pik_ctx = MetricContext::new(
            Arc::new(pik_same_day),
            Arc::new(market.clone()),
            as_of,
            dummy_base,
            MetricContext::default_config(),
        );
        let jtd_pik = TermLoanJumpToDefaultCalculator
            .calculate(&mut pik_ctx)
            .expect("jtd pik");
        // Non-cash PIK is capitalized into funded balance and excluded from h_surviving.
        assert!(
            (jtd_pik - (0.40 * pik_funded - h0_pik)).abs() < 1e-6,
            "jtd_pik={jtd_pik}, pik_funded={pik_funded}, h0_pik={h0_pik}"
        );

        // Quoted loan: JTD must subtract raw holder PV H0 from risk view, not naked settlement quote.
        let mut quoted = loan;
        quoted.settlement_days = 2;
        quoted
            .instrument_pricing_overrides
            .market_quotes
            .quoted_clean_price_pct = Some(90.0);
        let quote_base = quoted.value(&market, as_of).expect("quoted base");
        let mut quoted_ctx = MetricContext::new(
            Arc::new(quoted),
            Arc::new(market),
            as_of,
            quote_base,
            MetricContext::default_config(),
        );
        let jtd_quoted = TermLoanJumpToDefaultCalculator
            .calculate(&mut quoted_ctx)
            .expect("jtd quoted");
        let expected_h0 = with_term_loan_risk_view(&mut quoted_ctx, |ctx| {
            let l: &TermLoan = ctx.instrument_as()?;
            l.value_raw(&ctx.curves, ctx.as_of)
        })
        .expect("risk view H0");
        assert!(
            (jtd_quoted - (0.40 * 700_000.0 - expected_h0)).abs() < 1e-6,
            "jtd_quoted={jtd_quoted}, expected_h0={expected_h0}, quote_base={quote_base}"
        );
    }
}
