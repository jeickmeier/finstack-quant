//! Metric registration and calculators.

use super::irr_helpers::cached_full_schedule;
use super::irr_helpers::exercisable_call_candidates;
use super::irr_helpers::solve_irr_to_exercise;
use super::irr_helpers::target_price_from_quote_or_model;
use super::{
    AssumedLifeYieldCalculator, DiscountMarginCalculator, OasCalculator, OutcomeCalculator,
    YtmCalculator, YtwCalculator,
};
use crate::term_loan::TermLoan;
use finstack_quant_valuations_core::metrics::MetricCalculator;
use finstack_quant_valuations_core::metrics::MetricContext;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::metrics::MetricRegistry;
use std::borrow::Cow;

/// Register all term loan metrics with the global registry.
///
/// Registers yield, spread, and risk metrics for term loan instruments.
/// Called automatically during registry initialization.
///
/// # Registered Metrics
///
/// YTM, YTW, YTC, YT2Y/3Y/4Y, Discount Margin, DM3Y/4Y, All-In Rate, OID EIR amortization
/// and effective rate, OAS, embedded option value, call, default and
/// maturity probabilities, expected call time and life, DV01, BucketedDV01, CS01,
/// BucketedCS01, Recovery01 and Jump to Default.
///
/// # Examples
///
/// ```text
/// use finstack_quant_valuations_core::metrics::MetricRegistry;
/// use finstack_quant_valuations_fixed_income::term_loan::metrics::register_term_loan_metrics;
///
/// let mut registry = MetricRegistry::new();
/// register_term_loan_metrics(&mut registry);
/// ```
pub(crate) fn register_term_loan_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::TermLoan,
        metrics: [
            (Ytw, YtwCalculator),

            (CarryTotal, super::risk_view::InLoanRiskView(finstack_quant_valuations_core::metrics::sensitivities::carry_decomposition::CarryDecompositionCalculator::default())),
            (Breakeven, super::risk_view::InLoanRiskView(finstack_quant_valuations_core::metrics::sensitivities::breakeven::BreakevenCalculator)),
            (Dv01, super::risk_view::TermLoanParallelDv01Calculator),
            (BucketedDv01, super::risk_view::TermLoanBucketedDv01Calculator),
            (Cs01, super::risk_view::TermLoanCs01Calculator),
            (BucketedCs01, super::risk_view::TermLoanBucketedCs01Calculator),
            (Recovery01, super::default_risk::TermLoanRecovery01Calculator),
            (JumpToDefault, super::default_risk::TermLoanJumpToDefaultCalculator),
            (Ytm, YtmCalculator),
            (DiscountMargin, DiscountMarginCalculator { years: None }),
            (Dm3y, DiscountMarginCalculator { years: Some(3) }),
            (Dm4y, DiscountMarginCalculator { years: Some(4) }),
            // Callable-tree metrics
            (Oas, OasCalculator),
            (EmbeddedOptionValue, EmbeddedOptionValueCalculator),
            (CallProbability, OutcomeCalculator(MetricId::CallProbability)),
            (DefaultProbability, OutcomeCalculator(MetricId::DefaultProbability)),
            (MaturityProbability, OutcomeCalculator(MetricId::MaturityProbability)),
            (ExpectedCallTime, OutcomeCalculator(MetricId::ExpectedCallTime)),
            (ExpectedLife, OutcomeCalculator(MetricId::ExpectedLife)),
            (AllInRate, AllInRateCalculator),
            (EffectiveInterestAdjustment, EffectiveInterestAdjustmentCalculator),
            (OidEirRate, OidEirRateCalculator),
            (Ytc, YtcCalculator),
            (Yt2y, AssumedLifeYieldCalculator { years: 2 }),
            (Yt3y, AssumedLifeYieldCalculator { years: 3 }),
            (Yt4y, AssumedLifeYieldCalculator { years: 4 }),
        ]
    }

    // Loan-specific metrics

    Ok(())
}

/// All-in rate calculator for term loans.
///
/// Returns the cash-cost all-in rate: (cash interest + fees) / time-weighted outstanding.
/// PIK interest is excluded from the numerator (cash cost only) but affects outstanding
/// (through the outstanding path derived from the full schedule).
///
/// Cash flows are read directly from the generated `CashFlowSchedule` to ensure
/// perfect consistency with the cashflow generator. No fee or rate logic is
/// duplicated.
///
/// Computes the effective annualized borrower **cash cost** including cash interest
/// and periodic fees, divided by time-weighted outstanding principal.
///
/// This metric reads cash flows directly from the full cashflow schedule,
/// ensuring perfect consistency with the cashflow generator. PIK interest is
/// excluded from the numerator (cash cost only) but affects outstanding.
///
/// # Scope: running cash cost, not the fee-inclusive effective rate
///
/// Only flows strictly **after** the valuation date enter the numerator (they
/// must align with the post-`as_of` time-weighted outstanding denominator). A
/// one-time origination / upfront fee is dated at the issue date, so for a
/// freshly issued loan (`issue_date == as_of`) it is **excluded** here — this
/// metric reports the ongoing cash running cost, which for a plain bullet loan
/// equals the coupon.
///
/// The fee-inclusive "all-in" borrower cost — the IFRS-9 effective interest
/// rate that amortizes upfront fees and OID over the loan's life — is a
/// separate metric, [`OidEirRateCalculator`]
/// (`"oid_eir_rate"`), which solves an XIRR over the full flow set (including
/// the fee categories authorized in `OidEirSpec::integral_fees`). Use that
/// metric when the borrower's effective rate inclusive of origination economics
/// is required.
pub(crate) struct AllInRateCalculator;

impl MetricCalculator for AllInRateCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        // Snapshot scalar fields off the loan before borrowing the cached schedule.
        let (day_count, maturity) = {
            let loan: &TermLoan = context.instrument_as()?;
            (loan.day_count, loan.maturity)
        };
        let as_of = context.as_of;

        // Use the cached full cashflow schedule — the single source of truth for
        // all flows. Cached across other yield/spread calculators on the same
        // loan to avoid repeated rebuilds in multi-metric requests.
        let schedule = cached_full_schedule(context)?;

        crate::loan_quotes::all_in_rate_from_schedule(&schedule, as_of, day_count, maturity)
    }
}

/// Embedded option value calculator for term loans (callability only).
///
/// Prices the callable and straight loans on the same tree at one spread:
/// 1) With call schedule -> P_callable
/// 2) Without call schedule -> P_straight
///
/// The spread is the loan's OAS when it has a quote, so `P_callable` is the
/// quote and `P_straight` the price of the same loan without the call at that
/// OAS. An unquoted loan is priced on its curves both times.
///
/// The metric is the holder/lender value:
/// V_embedded = P_callable - P_straight
///
/// This is negative when callability reduces lender value (borrower owns the call),
/// matching the bond `EmbeddedOptionValue` convention.
pub(crate) struct EmbeddedOptionValueCalculator;

impl MetricCalculator for EmbeddedOptionValueCalculator {
    fn dynamic_dependencies<'a>(&'a self, context: &MetricContext) -> Cow<'a, [MetricId]> {
        super::oas::quoted_oas_dependency(context)
    }

    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let loan: &TermLoan = context.instrument_as()?;

        let has_calls = loan
            .call_schedule
            .as_ref()
            .is_some_and(|cs| !cs.calls.is_empty());
        if !has_calls {
            return Ok(0.0);
        }
        super::oas::require_tree_model(loan, context)?;

        super::risk_view::with_loan_at_oas(context, |ctx| {
            let priced: TermLoan = ctx.instrument_as::<TermLoan>()?.clone();
            let price_callable =
                ctx.reprice_instrument_raw(&priced, ctx.curves.as_ref(), ctx.as_of)?;
            let mut straight = priced;
            straight.call_schedule = None;
            let price_straight =
                ctx.reprice_instrument_raw(&straight, ctx.curves.as_ref(), ctx.as_of)?;
            Ok(price_callable - price_straight)
        })
    }
}

/// Computes EIR amortization series and returns total effective interest adjustment.
pub(crate) struct EffectiveInterestAdjustmentCalculator;

impl MetricCalculator for EffectiveInterestAdjustmentCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let loan: &TermLoan = context.instrument_as()?;
        let market = &context.curves;

        let schedule =
            crate::term_loan::cashflows::build_oid_eir_schedule(loan, market, context.as_of)?;
        schedule.record(context, MetricId::EffectiveInterestAdjustment)?;
        Ok(schedule.total_amortization())
    }
}

/// Computes the effective interest rate (decimal XIRR of the full flow set).
///
/// Shares one solve with [`EffectiveInterestAdjustmentCalculator`]: whichever of the two
/// runs first stores both results, and the registry then skips the other.
pub(crate) struct OidEirRateCalculator;

impl MetricCalculator for OidEirRateCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let loan: &TermLoan = context.instrument_as()?;
        let market = &context.curves;

        let schedule =
            crate::term_loan::cashflows::build_oid_eir_schedule(loan, market, context.as_of)?;
        schedule.record(context, MetricId::OidEirRate)?;
        Ok(schedule.effective_rate)
    }
}

/// Yield-to-call calculator for callable term loans.
///
/// Solves for IRR to the earliest exercisable call candidate — the first
/// coupon date after settlement when a standing provision is already
/// effective, or the first future-dated provision otherwise. Redemption
/// uses the contractual clean call price or make-whole value plus accrued cash.
///
/// Computes the IRR to the earliest valid call date, using the full cashflow
/// schedule with kind-aware filtering plus the call redemption based on
/// pre-exercise outstanding principal.
pub(crate) struct YtcCalculator;

impl MetricCalculator for YtcCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let as_of = context.as_of;

        // Use the cached internal schedule (rebuilt only if absent).
        let schedule = cached_full_schedule(context)?;

        let loan: &TermLoan = context.instrument_as()?;

        // Earliest exercisable cut (all candidates sharing the earliest reachable date).
        let candidates = exercisable_call_candidates(loan, &schedule, as_of, &context.curves)?;
        let Some(earliest_date) = candidates.first().map(|(d, _)| *d) else {
            return Err(finstack_quant_core::Error::Validation(format!(
                "TermLoan '{}': yield-to-call requires at least one exercisable call candidate after settlement",
                loan.id
            )));
        };
        let earliest_candidates: Vec<_> = candidates
            .into_iter()
            .take_while(|(d, _)| *d == earliest_date)
            .collect();

        let target_price = {
            let loan: &TermLoan = context.instrument_as()?;
            target_price_from_quote_or_model(
                loan,
                &schedule,
                &context.curves,
                as_of,
                context.base_value,
            )?
        };

        // Re-fetch the loan reference (cache write path released the borrow).
        let loan: &TermLoan = context.instrument_as()?;
        let mut best = f64::INFINITY;
        for (call_date, redemption) in earliest_candidates {
            let y =
                solve_irr_to_exercise(loan, &schedule, as_of, target_price, call_date, redemption)?;
            if !y.is_finite() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "TermLoan '{}': yield-to-call on {call_date} produced non-finite yield {y}",
                    loan.id
                )));
            }
            if y < best {
                best = y;
            }
        }
        Ok(best)
    }
}
