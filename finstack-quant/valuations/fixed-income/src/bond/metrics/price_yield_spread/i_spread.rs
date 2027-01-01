//! I-spread (yield over a qualified swap benchmark) and shared horizon extraction.

use crate::bond::Bond;
use crate::bond::pricing::quote_conversions::{i_spread_horizon, swap_par_rate};
use crate::bond::pricing::settlement::QuoteDateContext;
use finstack_quant_core::dates::Date;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};

/// Resolve the bond's benchmark yield and horizon (worst exit on a quoted
/// option-bearing bond, or Street YTM to maturity otherwise).
pub(super) fn benchmark_yield_and_horizon(
    context: &mut MetricContext,
) -> finstack_quant_core::Result<(f64, Date, Date)> {
    let workout_result = crate::bond::metrics::context_workout_path(context);
    let bond: &Bond = context.instrument_as()?;
    let ytm = context.computed_metric(&MetricId::Ytm)?;
    let quote_ctx = QuoteDateContext::new(bond, &context.curves, context.as_of)?;
    let workout = match workout_result {
        Ok(path) => path,
        Err(err) => {
            if bond.has_exercise_rights()
                && bond.call_put.as_ref().is_some_and(|cp| {
                    cp.calls
                        .iter()
                        .any(|c| c.start <= quote_ctx.quote_date && c.end >= quote_ctx.quote_date)
                })
            {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "Spread benchmark requires horizon strictly after quote_date ({})",
                    quote_ctx.quote_date
                )));
            }
            return Err(err);
        }
    };
    let (yield_rate, horizon) = match workout {
        Some(path) => (
            path.yield_rate,
            i_spread_horizon(bond, path.flows.last().map(|(date, _)| *date)),
        ),
        None => (ytm, i_spread_horizon(bond, None)),
    };
    Ok((yield_rate, quote_ctx.quote_date, horizon))
}

/// I-Spread: bond yield minus the qualified swap par rate at the same horizon
/// (VALUATIONS-BONDS-12 §5).
///
/// ```text
/// I-Spread = yield − swap_par_rate(quote_date → horizon)
/// ```
///
/// # Dependencies
///
/// Requires `Ytm` metric to be computed first.
#[derive(Debug, Clone, Default)]
pub(crate) struct ISpreadCalculator;

impl MetricCalculator for ISpreadCalculator {
    fn dependencies(&self) -> &[MetricId] {
        &[MetricId::Ytm]
    }

    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let (yield_rate, quote_date, horizon) = benchmark_yield_and_horizon(context)?;
        let bond: &Bond = context.instrument_as()?;
        let disc = context.curves.get_discount(&bond.discount_curve_id)?;
        let par = swap_par_rate(bond, &context.curves, disc.as_ref(), quote_date, horizon)?;
        Ok(yield_rate - par)
    }
}
