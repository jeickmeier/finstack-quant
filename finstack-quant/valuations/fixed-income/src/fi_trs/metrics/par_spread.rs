//! Par spread calculator for fixed income index TRS.

use crate::fi_trs::FiIndexTotalReturnSwap;
use finstack_quant_core::Result;
use finstack_quant_valuations_core::instruments::TrsEngine;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};

/// Calculates the par spread for a fixed income index TRS under the carry-only return model.
///
/// The par spread solves `NPV_receiver = 0`:
///
/// ```text
/// NPV = PV(total_return) - PV(financing_float) - s * Annuity = 0
/// s_par = (PV(total_return) - PV(financing_float)) / Annuity
/// ```
///
/// where `PV(financing_float)` is the financing leg PV excluding the spread
/// component. This is a market-level quote (analogous to a swap rate) computed
/// from the total-return-receiver's perspective regardless of trade side.
pub(crate) struct ParSpreadCalculator;

impl MetricCalculator for ParSpreadCalculator {
    fn dependencies(&self) -> &[MetricId] {
        &[MetricId::FinancingAnnuity]
    }

    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        // Warn once per process, not on every metric call (matches the pricer).
        static CARRY_MODEL_WARNING: std::sync::Once = std::sync::Once::new();
        CARRY_MODEL_WARNING.call_once(|| {
            tracing::warn!(
                "FiIndexTotalReturnSwap par spread is computed from a carry-only analytic \
                 model, not a full fixed-income index mark-to-market model"
            );
        });
        let annuity = context.computed_metric(&MetricId::FinancingAnnuity)?;
        if !annuity.is_finite() || annuity <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FiIndexTotalReturnSwap par spread is unavailable when financing annuity is non-positive or non-finite ({annuity})"
            )));
        }
        let trs: &FiIndexTotalReturnSwap = context.instrument_as()?;
        let curves = context.curves.as_ref();
        let tr_pv = trs.pv_total_return_leg(curves, context.as_of)?;
        let spread_bp = TrsEngine::par_spread_bp(
            finstack_quant_valuations_core::instruments::ParSpreadParams {
                total_return_pv: tr_pv,
                financing: &trs.financing_leg,
                schedule: &trs.schedule,
                notional: trs.notional,
                market: curves,
                as_of: context.as_of,
                annuity,
                include_today: finstack_quant_valuations_core::instruments::Instrument::includes_valuation_date_cashflows(trs),
            },
        )?;
        // Verify the solved par spread reprices the swap to zero within a tight
        // native-currency residual tolerance (Rec 16 §4).
        let mut par_trs = trs.clone();
        par_trs.financing_leg.spread_bp = finstack_quant_core::decimal::f64_to_decimal(spread_bp)?;
        let residual = finstack_quant_valuations_core::instruments::Instrument::value(
            &par_trs,
            curves,
            context.as_of,
        )?
        .amount()
        .abs();
        let tol = 1e-6 * trs.notional.amount().max(1.0);
        if !residual.is_finite() || residual > tol {
            return Err(finstack_quant_core::Error::Validation(format!(
                "FiIndexTotalReturnSwap '{}' par spread {spread_bp} bp failed repricing residual check: |PV| = {residual} > {tol}",
                trs.id
            )));
        }
        Ok(spread_bp)
    }
}
