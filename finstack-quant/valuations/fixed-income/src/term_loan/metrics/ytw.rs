//! Yield-to-worst for term loans with callable schedules.
//!
//! Computes the minimum finite pre-rounding yield across all eligible cuts of
//! active standing call windows and final scheduled maturity, preserving all
//! exact co-minimizing workout identities (record VALUATIONS-OTHER-FIXED-INCOME-09 §3).

use crate::term_loan::TermLoan;
use finstack_quant_cashflows::builder::CashFlowSchedule;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

use super::irr_helpers::{
    cached_full_schedule, exercisable_call_candidates, maturity_exercise_date,
    solve_irr_to_exercise, target_price_from_quote_or_model,
};

/// Tie tolerance for identifying co-minimizing pre-rounding workout yields.
const CO_MINIMIZER_TOL: f64 = 1e-12;

/// Classification of a term-loan workout candidate evaluated for YTW/YTC.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum TermLoanWorkoutKind {
    /// Contractual borrower call exercised on `date`.
    Call,
    /// Hold-to-maturity scheduled redemption on `date`.
    Maturity,
}

/// One evaluated term-loan workout candidate with its identity, exercise date,
/// and annual-effective yield on the loan's `yield_basis`.
#[derive(
    Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct TermLoanWorkoutCandidate {
    /// Whether this candidate is a borrower call or scheduled maturity.
    pub kind: TermLoanWorkoutKind,
    /// Exercise or final scheduled payment date.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub date: Date,
    /// Annual-effective decimal yield on the loan's `yield_basis`.
    pub yield_rate: f64,
}

/// Complete yield-to-worst evaluation result reporting the finite pre-rounding
/// minimum yield and all exact co-minimizing workout identities (Rec 09 §3).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TermLoanYtwResult {
    /// Minimum finite pre-rounding yield across all reachable workouts.
    pub yield_to_worst: f64,
    /// All workout candidates achieving `yield_to_worst` (within exact tie
    /// tolerance), ordered chronologically with calls before maturity on equal dates.
    pub co_minimizers: Vec<TermLoanWorkoutCandidate>,
    /// All evaluated reachable workout candidates in chronological order.
    pub candidates: Vec<TermLoanWorkoutCandidate>,
}

/// Evaluate yield-to-worst across all eligible cuts of standing call windows
/// and scheduled maturity, returning the pre-rounding minimum and all exact
/// co-minimizing workout identities (Rec 09 §3).
///
/// Every candidate branch must solve to a finite yield; no failed branch is
/// silently dropped.
///
/// # Arguments
///
/// * `loan` - Term loan whose call schedule and `yield_basis` govern the solve.
/// * `schedule` - Full internal cashflow schedule with historical fixings applied.
/// * `market` - Market context holding reference curves for make-whole calls.
/// * `as_of` - Trade/valuation date used to resolve settlement.
/// * `target_price` - Dirty purchase price at settlement in the loan currency.
///
/// # Errors
///
/// Propagates schedule, redemption, or XIRR errors for any candidate branch,
/// and returns a validation error when no finite workout exists.
pub fn evaluate_ytw(
    loan: &TermLoan,
    schedule: &CashFlowSchedule,
    market: &MarketContext,
    as_of: Date,
    target_price: Money,
) -> finstack_quant_core::Result<TermLoanYtwResult> {
    let candidate_calls = exercisable_call_candidates(loan, schedule, as_of, market)?;
    let maturity = maturity_exercise_date(loan, schedule);

    let mut raw_candidates: Vec<(TermLoanWorkoutKind, Date, Money)> =
        Vec::with_capacity(candidate_calls.len() + 1);
    for (date, redemption) in candidate_calls {
        raw_candidates.push((TermLoanWorkoutKind::Call, date, redemption));
    }
    raw_candidates.push((
        TermLoanWorkoutKind::Maturity,
        maturity,
        Money::from((0_i64, loan.currency)),
    ));

    let mut evaluated = Vec::with_capacity(raw_candidates.len());
    let mut y_worst = f64::INFINITY;
    for (kind, exercise_date, redemption) in raw_candidates {
        let yield_rate = solve_irr_to_exercise(
            loan,
            schedule,
            as_of,
            target_price,
            exercise_date,
            redemption,
        )?;
        if !yield_rate.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "TermLoan '{}' workout candidate ({kind:?} on {exercise_date}) produced non-finite yield {yield_rate}",
                loan.id
            )));
        }
        if yield_rate < y_worst {
            y_worst = yield_rate;
        }
        evaluated.push(TermLoanWorkoutCandidate {
            kind,
            date: exercise_date,
            yield_rate,
        });
    }

    if !y_worst.is_finite() || evaluated.is_empty() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "TermLoan '{}' has no finite workout yield candidate",
            loan.id
        )));
    }

    let mut co_minimizers: Vec<TermLoanWorkoutCandidate> = evaluated
        .iter()
        .copied()
        .filter(|c| (c.yield_rate - y_worst).abs() <= CO_MINIMIZER_TOL)
        .collect();
    co_minimizers.sort_by(|a, b| a.date.cmp(&b.date).then_with(|| a.kind.cmp(&b.kind)));

    Ok(TermLoanYtwResult {
        yield_to_worst: y_worst,
        co_minimizers,
        candidates: evaluated,
    })
}

/// Yield-to-worst calculator for callable term loans.
///
/// Solves for the worst (minimum) yield across all eligible cuts of active
/// standing call windows and final maturity, storing the full
/// [`TermLoanYtwResult`] (including co-minimizing identities) on the metric
/// context.
pub(crate) struct YtwCalculator;

impl MetricCalculator for YtwCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let as_of = context.as_of;
        let schedule = cached_full_schedule(context)?;
        let result = {
            let loan: &TermLoan = context.instrument_as()?;
            let dirty_now = target_price_from_quote_or_model(
                loan,
                &schedule,
                &context.curves,
                as_of,
                context.base_value,
            )?;
            evaluate_ytw(loan, &schedule, &context.curves, as_of, dirty_now)?
        };
        let ytw = result.yield_to_worst;
        context.set_ext(result);
        Ok(ytw)
    }
}
