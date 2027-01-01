//! How and when a loan ends: called, defaulted or repaid at maturity.

use super::oas::{has_live_call, require_option_volatility};
use super::risk_view::with_term_loan_risk_view;
use crate::term_loan::TermLoan;
use crate::term_loan::pricing::TermLoanTreePricer;
use finstack_quant_core::{Error, Result};
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};

/// One figure of a loan's outcome statistics.
///
/// The five metrics come from one pass over the default model, held at the spread
/// that reproduces the loan's quote. Whichever runs first stores them all, and
/// the registry then skips the rest. They follow the call decisions that price
/// the loan, belong to the pricing measure and are not forecasts.
pub(crate) struct OutcomeCalculator(pub(crate) MetricId);

impl MetricCalculator for OutcomeCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let loan: &TermLoan = context.instrument_as()?;
        super::oas::require_tree_model(loan, context)?;
        require_option_volatility(loan)?;
        let outcomes = |context: &mut MetricContext| {
            TermLoanTreePricer.outcomes(
                context.instrument_as()?,
                context.curves.as_ref(),
                context.as_of,
            )
        };
        // Without a call the price changes nothing here.
        let outcomes = if has_live_call(loan) {
            with_term_loan_risk_view(context, outcomes)?
        } else {
            outcomes(context)?
        };
        let mut requested = None;
        for (id, value) in [
            (MetricId::CallProbability, Some(outcomes.call)),
            (MetricId::DefaultProbability, Some(outcomes.default)),
            (MetricId::MaturityProbability, Some(outcomes.maturity)),
            (MetricId::ExpectedCallTime, outcomes.call_time),
            (MetricId::ExpectedLife, Some(outcomes.life)),
        ] {
            if let Some(value) = value {
                if id == self.0 {
                    requested = Some(value);
                } else {
                    context.insert_computed(id, value)?;
                }
            }
        }
        requested.ok_or_else(|| {
            Error::Validation(format!(
                "{} is unavailable because the borrower never calls the loan",
                self.0
            ))
        })
    }
}
