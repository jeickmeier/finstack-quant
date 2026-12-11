//! Metric registration and calculators.

use crate::cds_tranche::{CdsTranche, CdsTranchePricer};
use finstack_quant_core::Result;
use finstack_quant_valuations_core::instruments::PayReceive;
use finstack_quant_valuations_core::metrics::MetricCalculator;
use finstack_quant_valuations_core::metrics::MetricContext;
use finstack_quant_valuations_core::metrics::MetricRegistry;

/// Register all CDS Tranche metrics with the registry
pub(crate) fn register_cds_tranche_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;

    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::CdsTranche,
        metrics: [
            (RiskyPv01, RiskyPv01Calculator, NativeMoney),
            (Correlation01, Correlation01Calculator),
            (Recovery01, super::recovery01::Recovery01Calculator),
            (Cs01, super::cs01::CdsTrancheCs01Calculator, NativeMoney),
            (BucketedCs01, super::cs01::CdsTrancheBucketedCs01Calculator, NativeMoney),
            (ParSpread, ParSpreadCalculator),
            (ExpectedLoss, ExpectedLossCalculator),
            (JumpToDefault, JumpToDefaultCalculator),
            (Dv01, super::dv01::CdsTrancheDv01Calculator(false), NativeMoney),
            (BucketedDv01, super::dv01::CdsTrancheDv01Calculator(true), NativeMoney),
        ]
    }
    Ok(())
}

/// Correlation01 calculator for CDS Tranche
///
/// Measures PV sensitivity to a shift in the base correlation curve, reported
/// **per 1% (0.01 absolute) correlation change** — the same per-1% unit as
/// `Recovery01`.
pub(crate) struct Correlation01Calculator;

impl MetricCalculator for Correlation01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let tranche: &CdsTranche = context.instrument_as()?;
        CdsTranchePricer::for_tranche(tranche, &context.curves)?.calculate_correlation_delta(
            tranche,
            &context.curves,
            context.as_of,
        )
    }
}

/// Expected Loss calculator for CDS Tranche
///
/// Computes the total expected loss at maturity using the selected dependence model.
pub(crate) struct ExpectedLossCalculator;

impl MetricCalculator for ExpectedLossCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let tranche: &CdsTranche = context.instrument_as()?;
        // Propagate error when credit index data is missing rather than silently
        // returning zero, which would mask missing market data in risk reports.
        CdsTranchePricer::for_tranche(tranche, &context.curves)?
            .calculate_expected_loss(tranche, &context.curves)
    }
}

/// Jump-to-default calculator for CDS Tranche
///
/// Computes the instantaneous tranche loss if an average constituent defaults.
pub(crate) struct JumpToDefaultCalculator;

impl MetricCalculator for JumpToDefaultCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let tranche: &CdsTranche = context.instrument_as()?;
        // Propagate error when credit index data is missing rather than silently
        // returning zero, which would mask missing market data in risk reports.
        CdsTranchePricer::for_tranche(tranche, &context.curves)?.calculate_jump_to_default(
            tranche,
            &context.curves,
            context.as_of,
        )
    }
}

/// Par spread calculator for CDS tranches.
///
/// Computes the running coupon in basis points that sets the tranche NPV to zero
/// using the selected tranche model.
pub(crate) struct ParSpreadCalculator;

impl MetricCalculator for ParSpreadCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let tranche: &CdsTranche = context.instrument_as()?;
        CdsTranchePricer::for_tranche(tranche, &context.curves)?.calculate_par_spread(
            tranche,
            &context.curves,
            context.as_of,
        )
    }
}

/// Risky PV01 calculator for CDS Tranche
///
/// The premium-leg PV of one basis point of running coupon on the outstanding
/// tranche, reported as the annuity coefficient of the premium receiver, so
/// the protection side does not change its sign.
pub(crate) struct RiskyPv01Calculator;

impl MetricCalculator for RiskyPv01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let tranche: &CdsTranche = context.instrument_as()?;
        // Propagate error when credit index data is missing rather than silently
        // returning zero, which would mask missing market data in risk reports.
        let signed = CdsTranchePricer::for_tranche(tranche, &context.curves)?
            .calculate_premium_pv01(tranche, &context.curves, context.as_of)?;
        Ok(match tranche.side {
            PayReceive::Receive => signed,
            PayReceive::Pay => -signed,
        })
    }
}
