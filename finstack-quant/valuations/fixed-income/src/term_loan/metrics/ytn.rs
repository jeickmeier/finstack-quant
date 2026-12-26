//! Yield to an assumed par repayment two, three or four years after settlement.

use super::irr_helpers::{
    assumed_exit, cached_full_schedule, solve_irr_to_exercise, target_price_from_quote_or_model,
};
use crate::term_loan::TermLoan;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Yield of buying the loan at settlement and being repaid at par `years` years
/// later. Unavailable when that date is after maturity.
pub(crate) struct AssumedLifeYieldCalculator {
    /// Assumed life in years from settlement.
    pub(crate) years: i32,
}

impl MetricCalculator for AssumedLifeYieldCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let as_of = context.as_of;
        let schedule = cached_full_schedule(context)?;
        let loan: &TermLoan = context.instrument_as()?;
        let (exit, redemption) = assumed_exit(loan, &schedule, as_of, self.years)?;
        // Horizon yields use the same settlement price as YTM, YTC and YTW.
        let price = target_price_from_quote_or_model(
            loan,
            &schedule,
            &context.curves,
            as_of,
            context.base_value,
        )?;
        solve_irr_to_exercise(loan, &schedule, as_of, price, exit, redemption)
    }
}
