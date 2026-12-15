//! Direct hazard-rate intensity sensitivity (`Hazard01` / `BucketedHazard01`).
//!
//! Shifts canonical hazard intensities `λᵢ` directly in basis points (`1 bp =
//! 1e-4` annual decimal intensity) without `1 / (1 - R)` par-spread conversion,
//! publishing results under `hazard01::<curve>` and
//! `bucketed_hazard01::<curve>`.
//!
//! A calibrated curve is shocked in intensity space without recalibrating its
//! quotes. The scalar sums independently repriced moves for every distinct
//! curve (or curve and knot). Multiple positions referencing the same curve
//! move together. The result is signed PV change per basis point.
//!
//! Uses a central difference when all affected knots satisfy `λ >= bump_bp * 1e-4`
//! and explicitly switches to a forward difference when a downward intensity
//! shock would leave the non-negative domain `λ >= 0`.

use std::sync::Arc;

use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::types::CurveId;
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::sensitivities::cs01::{
    cs01_reval, reprice_with_hazard,
};
use finstack_quant_valuations_core::metrics::{
    MetricCalculator, MetricContext, MetricId, format_key_rate_label, sensitivity_central_diff,
};

/// Parallel direct hazard-rate intensity sensitivity (`hazard01::<curve>`).
#[derive(Default)]
pub struct DirectHazardParallelHazard01;

/// Bucketed direct hazard-rate intensity sensitivity (`bucketed_hazard01::<curve>`):
/// one bucket per exact positive hazard-curve knot.
#[derive(Default)]
pub struct DirectHazardBucketedHazard01;

/// The instrument declares all distinct credit curves it uses in pricing.
fn hazard_curve_ids(
    context: &MetricContext,
    metric: &str,
) -> finstack_quant_core::Result<impl Iterator<Item = CurveId> + use<>> {
    let ids = context
        .instrument
        .market_dependencies()?
        .curves
        .credit_curves;
    if ids.is_empty() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Instrument {} has no credit curve dependencies for {metric} calculation",
            context.instrument.id(),
        )));
    }
    Ok(ids.into_iter())
}

/// Finite-difference sensitivity under direct `bump(±bp)`, selecting forward
/// difference only when the downward bump fails domain validation (`λ < 0` on
/// the live horizon).
fn hazard_bump_sensitivity(
    context: &mut MetricContext,
    hazard: &Arc<HazardCurve>,
    bump_bp: f64,
    bump: impl Fn(&HazardCurve, f64) -> finstack_quant_core::Result<HazardCurve>,
) -> finstack_quant_core::Result<f64> {
    let mut reval = cs01_reval(context);
    context.with_market_scratch(|_, scratch| {
        let up = bump(hazard.as_ref(), bump_bp)?;
        let pv_up = reprice_with_hazard(scratch, up, hazard, &mut reval)?;
        match bump(hazard.as_ref(), -bump_bp) {
            Ok(down) => {
                let pv_down = reprice_with_hazard(scratch, down, hazard, &mut reval)?;
                sensitivity_central_diff(pv_up, pv_down, bump_bp)
            }
            Err(finstack_quant_core::Error::Input(
                finstack_quant_core::InputError::UnsupportedBump { .. },
            )) => {
                let pv_base = reval(scratch)?;
                Ok((pv_up - pv_base) / bump_bp)
            }
            Err(err) => Err(err),
        }
    })
}

impl MetricCalculator for DirectHazardParallelHazard01 {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let bump_bp = bump_config::resolve(context)?.credit_spread_bump_bp;
        let mut total = NeumaierAccumulator::new();
        for hazard_id in hazard_curve_ids(context, "Hazard01")? {
            let hazard = context.curves.get_hazard(hazard_id.as_str())?;
            let hazard01 = hazard_bump_sensitivity(context, &hazard, bump_bp, |curve, bp| {
                curve.with_parallel_hazard_rate_bump_bp(bp)
            })?;
            context.computed.insert(
                MetricId::composite(&MetricId::Hazard01, &[hazard_id.as_str()]),
                hazard01,
            );
            total.add(hazard01)?;
        }
        total.get_total()
    }
}

impl MetricCalculator for DirectHazardBucketedHazard01 {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let bump_bp = bump_config::resolve(context)?.credit_spread_bump_bp;
        let mut total = NeumaierAccumulator::new();
        for hazard_id in hazard_curve_ids(context, "BucketedHazard01")? {
            let hazard = context.curves.get_hazard(hazard_id.as_str())?;
            let mut series = Vec::with_capacity(hazard.knots().len());
            for &tenor in hazard.knots() {
                let hazard01 = hazard_bump_sensitivity(context, &hazard, bump_bp, |curve, bp| {
                    curve.with_tenor_hazard_rate_bumps_bp(&[(tenor, bp)])
                })?;
                series.push((
                    std::borrow::Cow::Owned(format_key_rate_label(tenor)),
                    hazard01,
                ));
                total.add(hazard01)?;
            }
            context.store_bucketed_series(
                MetricId::composite(&MetricId::BucketedHazard01, &[hazard_id.as_str()]),
                series,
            );
        }
        total.get_total()
    }
}
