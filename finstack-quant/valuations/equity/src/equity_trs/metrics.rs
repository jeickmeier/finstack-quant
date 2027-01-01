//! Risk metrics for Equity Total Return Swaps.
//!
//! This module provides equity TRS-specific risk metrics:
//! - **Delta**: Lifecycle-aware spot sensitivity with reset fixings held constant
//! - **Dividend01**: Sensitivity to dividend yield changes
//! - **ParSpread**: Spread that makes NPV = 0
//! - **FinancingAnnuity**: Discounted notional-weighted financing accrual sum

use crate::dividend01::dividend01_central_diff;
use crate::equity_trs::EquityTotalReturnSwap;
use finstack_quant_core::Error;
use finstack_quant_core::Result;
use finstack_quant_valuations_core::instruments::Instrument;
use finstack_quant_valuations_core::instruments::TrsEngine;
use finstack_quant_valuations_core::metrics::MetricRegistry;
use finstack_quant_valuations_core::metrics::bump_scalar_price;
use finstack_quant_valuations_core::metrics::sensitivities::bump_config;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricId};
use finstack_quant_valuations_core::pricer::InstrumentType;

/// Registers all equity TRS metrics with the metric registry.
///
/// # Arguments
/// * `registry` — Metric registry to add equity TRS metrics to
pub(crate) fn register_equity_trs_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::EquityTotalReturnSwap,
        metrics: [
            // Equity TRS specific metrics
            (Dividend01, Dividend01Calculator),
            // PV per index point has no shared unit without the index coordinate.
            (Delta, EquityDeltaCalculator),
            (ParSpread, ParSpreadCalculator),
            (FinancingAnnuity, FinancingAnnuityCalculator),
            // DV01 for financing leg sensitivity
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined())),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate())),
        ]
    }

    Ok(())
}

/// Calculates the financing annuity for an equity TRS.
///
/// The annuity is the discounted notional-weighted accrual sum used by the
/// par-spread solve. Multiplying it by `0.0001` gives the PV of one basis point
/// of financing spread.
pub(crate) struct FinancingAnnuityCalculator;

impl MetricCalculator for FinancingAnnuityCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let trs: &EquityTotalReturnSwap = context.instrument_as()?;
        trs.financing_annuity(context.curves.as_ref(), context.as_of)
    }
}

/// Calculates delta to the underlying equity index level.
///
/// Delta is the central difference of the same lifecycle-aware TRS PV the
/// pricer reports, with the live spot bumped and contractual reset fixings
/// and any authored `initial_level` held constant. An authored
/// `initial_level` strikes the first period, so a forward-starting trade
/// reports the struck position's delta before its start. An omitted
/// `initial_level` is not invented from spot: until the first period's start
/// level is recorded the period prices as fully future, the spot cancels
/// from its return and delta is zero, matching a PV that does not move with
/// spot.
pub(crate) struct EquityDeltaCalculator;

impl MetricCalculator for EquityDeltaCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let spot_bump = bump_config::resolve(context)?.spot_bump_decimal;
        let trs: &EquityTotalReturnSwap = context.instrument_as()?;

        let scalar = context.curves.get_price(&trs.underlying.spot_id)?;
        let spot = finstack_quant_valuations_core::metrics::scalar_numeric_value(scalar);
        if !spot.is_finite() || spot <= 0.0 {
            return Err(Error::Validation(
                "Spot price must be finite and positive for delta calculation".into(),
            ));
        }

        let up = bump_scalar_price(context.curves.as_ref(), &trs.underlying.spot_id, spot_bump)?;
        let down = bump_scalar_price(context.curves.as_ref(), &trs.underlying.spot_id, -spot_bump)?;
        let s_up = finstack_quant_valuations_core::metrics::scalar_numeric_value(
            up.get_price(&trs.underlying.spot_id)?,
        );
        let s_down = finstack_quant_valuations_core::metrics::scalar_numeric_value(
            down.get_price(&trs.underlying.spot_id)?,
        );
        if !(s_up.is_finite() && s_down.is_finite() && s_up > spot && spot > s_down && s_down > 0.0)
        {
            return Err(Error::Validation(format!(
                "Equity TRS delta spot stencil must be positive and strictly ordered (got [{s_down}, {spot}, {s_up}])"
            )));
        }
        let pv_up = trs.value_raw(&up, context.as_of)?;
        let pv_down = trs.value_raw(&down, context.as_of)?;
        Ok((pv_up - pv_down) / (s_up - s_down))
    }
}

/// Dividend risk (Dividend01) calculator for equity TRS.
///
/// Dividend01 is the change in PV for a 1bp (0.0001) move in dividend yield;
/// see [`crate::dividend01`] for the finite-difference
/// contract. For equity TRS, dividend yield affects the forward price of the
/// underlying equity, which impacts the total return leg value.
///
/// The dividend-yield scalar is accepted as either `Unitless` or `Price`
/// (matching the equity-option calculator); earlier revisions rejected a
/// `Price`-typed scalar here.
pub(crate) struct Dividend01Calculator;

impl MetricCalculator for Dividend01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let trs: &EquityTotalReturnSwap = context.instrument_as()?;
        dividend01_central_diff(trs, trs.underlying.div_yield_id.as_ref(), context)
    }
}

// Par spread calculator for equity TRS.

/// Calculates the par spread for an equity TRS (spread that makes NPV = 0).
///
/// The par spread solves `NPV_receiver = 0`:
///
/// ```text
/// NPV = PV(total_return) - PV(financing_float) - s * Annuity = 0
/// s_par = (PV(total_return) - PV(financing_float)) / Annuity
/// ```
///
/// where `PV(financing_float)` is the financing leg PV excluding the spread
/// component.
pub(crate) struct ParSpreadCalculator;

impl MetricCalculator for ParSpreadCalculator {
    fn dependencies(&self) -> &[MetricId] {
        &[MetricId::FinancingAnnuity]
    }

    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let annuity = context.computed_metric(&MetricId::FinancingAnnuity)?;
        let trs: &EquityTotalReturnSwap = context.instrument_as()?;
        let curves = context.curves.as_ref();
        let tr_pv = trs.pv_total_return_leg(curves, context.as_of)?;
        TrsEngine::par_spread_bp(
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
        )
    }
}
