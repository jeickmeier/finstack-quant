//! Metric registration and calculators.

use super::ParSpreadCalculator;
use crate::fi_trs::FiIndexTotalReturnSwap;
use finstack_quant_core::Result;
use finstack_quant_core::math::units::ONE_BASIS_POINT;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::instruments::pricing::market_inputs::get_unitless_scalar_strict;
use finstack_quant_valuations_core::metrics::MetricCalculator;
use finstack_quant_valuations_core::metrics::MetricContext;
use finstack_quant_valuations_core::metrics::MetricId;
use finstack_quant_valuations_core::metrics::MetricRegistry;
use finstack_quant_valuations_core::pricer::InstrumentType;

/// Registers all fixed income TRS metrics with the metric registry.
///
/// # Arguments
/// * `registry` — Metric registry to add FI TRS metrics to
pub(crate) fn register_fi_trs_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::FiIndexTotalReturnSwap,
        metrics: [
            // FI TRS specific metrics
            //
            // Duration-based yield sensitivity. Registered under DurationDv01 (not Delta)
            // because this measures yield sensitivity (N × D × 1bp), which is conceptually
            // distinct from equity TRS Delta (dV/dS per unit of index level change).
            (DurationDv01, DurationDv01Calculator),
            (Cs01, IndexCs01Calculator),
            (ParSpread, ParSpreadCalculator),
            (FinancingAnnuity, FinancingAnnuityCalculator),
            // DV01 for financing leg sensitivity
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined())),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate())),
        ]
    }

    Ok(())
}

/// Calculates the financing annuity for a fixed income index TRS.
///
/// The annuity is the discounted notional-weighted accrual sum used by the
/// par-spread solve. Multiplying it by `0.0001` gives the PV of one basis point
/// of financing spread.
pub(crate) struct FinancingAnnuityCalculator;

impl MetricCalculator for FinancingAnnuityCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let trs: &FiIndexTotalReturnSwap = context.instrument_as()?;
        trs.financing_annuity(context.curves.as_ref(), context.as_of)
    }
}

/// First-order change in reference-index value for a one basis point
/// increase in the yield or credit spread associated with this duration.
fn signed_duration_risk(trs: &FiIndexTotalReturnSwap, duration: f64) -> Result<f64> {
    if !duration.is_finite() || duration < 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "FI TRS '{}' index duration must be finite and non-negative, got {duration}",
            trs.id
        )));
    }
    let risk = trs.notional.amount() * duration * ONE_BASIS_POINT;
    if !risk.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "FI TRS '{}' index duration sensitivity must be finite",
            trs.id
        )));
    }
    Ok(match trs.side {
        PayReceive::Receive => -risk,
        PayReceive::Pay => risk,
    })
}

/// Signed index exposure to a parallel one basis point credit spread widening.
///
/// The credit index's spread duration measures price risk at fixed rates
/// and carry. The resulting exposure is keyed by the reference index,
/// independently of the funding spread and the index's rate duration.
struct IndexCs01Calculator;

impl MetricCalculator for IndexCs01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let trs: &FiIndexTotalReturnSwap = context.instrument_as()?;
        let id = trs.underlying.spread_duration_id.as_ref().ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "FI TRS CS01 requires a credit index with spread_duration_id".into(),
            )
        })?;
        let cs01 = if context.as_of >= trs.schedule.reset_date_for(trs.schedule.end)? {
            0.0
        } else {
            let duration = get_unitless_scalar_strict(
                &context.curves,
                id.as_str(),
                "FI TRS index spread duration",
            )?;
            signed_duration_risk(trs, duration)?
        };
        let key = MetricId::composite(&MetricId::Cs01, &[trs.underlying.index_id.as_str()]);
        context.insert_computed(key, cs01)?;
        Ok(cs01)
    }
}

/// Calculates duration-based DV01 for fixed income index TRS.
///
/// Measures the dollar value change for a 1 basis point yield shift:
///
/// ```text
/// DurationDv01 = Notional × Duration × 0.0001
/// ```
///
/// This is a yield sensitivity metric (not an index-level delta). For equity TRS,
/// use `Delta` which measures `dV/dS` per unit of index level change.
///
/// # Sign Convention
///
/// Returns **negative** for `ReceiveTotalReturn` and **positive** for
/// `PayTotalReturn`. A total-return receiver is economically long the reference
/// bond index, so its signed rate sensitivity is negative: the position loses
/// value when yields rise. This matches the ISDA SIMM IR-delta convention (see
/// the `Marginable::simm_sensitivities` implementation for this instrument) and
/// the workspace CS01 convention (long credit → negative to spread widening).
///
/// Note: the underlying FI-TRS pricer is carry/income-only — it has no price
/// mark-to-market term, so `dV/dy` of the carry model itself would not produce
/// this sign. The convention here is chosen for economic consistency with the
/// rest of the workspace, not derived from the carry model.
///
/// # Errors
///
/// Requires `duration_id` and its finite unitless market scalar
/// in years. Missing inputs or a monetary scalar return an error.
pub(crate) struct DurationDv01Calculator;

impl MetricCalculator for DurationDv01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let trs: &FiIndexTotalReturnSwap = context.instrument_as()?;
        if context.as_of >= trs.schedule.reset_date_for(trs.schedule.end)? {
            return Ok(0.0);
        }

        signed_duration_risk(trs, trs.index_duration(&context.curves)?)
    }
}
