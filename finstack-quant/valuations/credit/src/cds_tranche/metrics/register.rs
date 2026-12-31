//! Metric registration and calculators.

use super::risk::Estimate;
use crate::cds_tranche::{CdsTranche, CdsTranchePricer};
use finstack_quant_core::Result;
use finstack_quant_valuations_core::metrics::MetricCalculator;
use finstack_quant_valuations_core::metrics::MetricContext;
use finstack_quant_valuations_core::metrics::MetricId;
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
            (RiskyPv01, RiskyPv01Calculator, PositionOnly),
            (Correlation01, Correlation01Calculator, PositionOnly),
            (BucketedCorrelation01, BucketedCorrelation01Calculator, PositionOnly),
            (Recovery01, super::recovery01::Recovery01Calculator),
            (Cs01, super::cs01::CdsTrancheCs01Calculator),
            (BucketedCs01, super::cs01::CdsTrancheBucketedCs01Calculator),
            (ParSpread, ParSpreadCalculator),
            (ExpectedLoss, ExpectedLossCalculator, PositionOnly),
            (JumpToDefault, JumpToDefaultCalculator),
            (DefaultPayout, DefaultPayoutCalculator),
            (Dv01, super::dv01::CdsTrancheDv01Calculator(false)),
            (BucketedDv01, super::dv01::CdsTrancheDv01Calculator(true)),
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
        let risk = CdsTranchePricer::for_tranche(tranche, &context.curves)?.correlation_risk(
            tranche,
            &context.curves,
            context.as_of,
        )?;
        Ok(risk.publish(context, &MetricId::Correlation01))
    }
}

/// Sum of independently repriced direct detachment-knot shocks.
struct BucketedCorrelation01Calculator;

impl MetricCalculator for BucketedCorrelation01Calculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let tranche: &CdsTranche = context.instrument_as()?;
        let buckets = CdsTranchePricer::for_tranche(tranche, &context.curves)?
            .correlation_buckets(tranche, &context.curves, context.as_of)?;
        let total = Estimate::sum(buckets.iter().map(|(_, _, v)| *v))?;
        for (curve, strike, risk) in buckets {
            let key = MetricId::composite(&MetricId::BucketedCorrelation01, &[&curve, &strike]);
            let value = risk.publish(context, &key);
            context.computed.insert(key, value);
        }
        Ok(total.publish(context, &MetricId::BucketedCorrelation01))
    }
}

/// Expected Loss calculator for CDS Tranche
///
/// Computes the total expected loss at maturity using the selected dependence model.
pub(crate) struct ExpectedLossCalculator;

impl MetricCalculator for ExpectedLossCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let tranche: &CdsTranche = context.instrument_as()?;
        let notional = tranche.notional.amount();
        let (value, allowance) =
            if let Some(seed) = context.ext::<crate::cds_tranche::pricing::BaseProjection>() {
                (
                    seed.0.closes.last().map_or(0.0, |point| point.loss) * notional,
                    seed.0.work.channel_allowance * notional,
                )
            } else {
                let value = CdsTranchePricer::for_tranche(tranche, &context.curves)?
                    .calculate_expected_loss(tranche, &context.curves, context.as_of)?;
                let bound = if super::residual_ended(tranche, context.as_of)? {
                    0.0
                } else {
                    tranche.settlement.limits.normalized_tolerance * notional
                };
                (value, bound)
            };
        let risk = Estimate::bounded(value, allowance.min(value), allowance)?;
        Ok(risk.publish(context, &MetricId::ExpectedLoss))
    }
}

/// Jump-to-default calculator for CDS Tranche
///
/// The change in tranche value when one name defaults: the average over the
/// surviving names, and `jump_to_default::<issuer>` for each issuer of a pool
/// with issuer curves.
pub(crate) struct JumpToDefaultCalculator;

impl MetricCalculator for JumpToDefaultCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let tranche: &CdsTranche = context.instrument_as()?;
        let jumps = CdsTranchePricer::for_tranche(tranche, &context.curves)?.jumps_to_default(
            tranche,
            &context.curves,
            context.as_of,
            context.ext(),
        )?;
        Ok(jumps.publish(context, &MetricId::JumpToDefault))
    }
}

/// Default payout calculator for CDS Tranche
///
/// The gross protection payment when one name defaults, after subordination,
/// with the same scalar and issuer keys as `jump_to_default`.
pub(crate) struct DefaultPayoutCalculator;

impl MetricCalculator for DefaultPayoutCalculator {
    fn calculate(&self, context: &mut MetricContext) -> Result<f64> {
        let tranche: &CdsTranche = context.instrument_as()?;
        let payouts = CdsTranchePricer::for_tranche(tranche, &context.curves)?.default_payouts(
            tranche,
            &context.curves,
            context.as_of,
        )?;
        Ok(payouts.publish(context, &MetricId::DefaultPayout))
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
        let risk = CdsTranchePricer::for_tranche(tranche, &context.curves)?.par_risk(
            tranche,
            &context.curves,
            context.as_of,
        )?;
        Ok(risk.publish(context, &MetricId::ParSpread))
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
        let risk = CdsTranchePricer::for_tranche(tranche, &context.curves)?.premium_coefficient(
            tranche,
            &context.curves,
            context.as_of,
        )?;
        Ok(risk.publish(context, &MetricId::RiskyPv01))
    }
}
