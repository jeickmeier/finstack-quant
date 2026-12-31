//! Metric registration and calculators.

use super::ApproxWeightedAverageCostCalculator;
use crate::revolving_credit::RevolvingCredit;
use crate::revolving_credit::types::DrawRepaySpec;
use finstack_quant_core::dates::Date;
use finstack_quant_core::money::Money;
use finstack_quant_valuations_core::metrics::MetricCalculator;
use finstack_quant_valuations_core::metrics::MetricContext;
use finstack_quant_valuations_core::metrics::MetricRegistry;

/// Drawn balance on `date`: the deterministic replay of the events after the
/// anchor `as_of` up to `date`, or the anchor balance `drawn` of a stochastic
/// facility. On `date == as_of` no event is replayed (events are future-only).
pub(super) fn drawn_at(
    facility: &RevolvingCredit,
    as_of: Date,
    date: Date,
) -> finstack_quant_core::Result<Money> {
    if facility.is_deterministic() {
        super::super::cashflow_engine::calculate_drawn_balance_at_date(facility, as_of, date)
    } else {
        Ok(facility.drawn)
    }
}

/// Undrawn availability on `as_of` given the `drawn` balance: the commitment
/// in force less drawn and letters of credit outstanding, floored at zero.
pub(super) fn undrawn_at(facility: &RevolvingCredit, as_of: Date, drawn: f64) -> f64 {
    (facility.commitment_at(as_of).amount() - drawn - facility.lc_outstanding_at(as_of).amount())
        .max(0.0)
}

/// Register all revolving credit metrics with the registry.
///
/// Registers both standard metrics (PV, DV01, Theta, BucketedDV01, CS01) and
/// facility-specific metrics (utilization rate, available capacity, weighted average cost).
pub(crate) fn register_revolving_credit_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    use finstack_quant_valuations_core::pricer::InstrumentType;
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::RevolvingCredit,
        metrics: [
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined())),
            // CS01: with a credit curve, requires quote-space replay via its
            // calibration recipe; without one, falls back to z-spread CS01.
            // Hazard01 is a direct intensity bump, a diagnostic for testing.
            (Cs01, crate::cs01_z_spread::ZSpreadParallelCs01::<
                crate::revolving_credit::RevolvingCredit,
            >::hazard_when_credit_curve()),
            (BucketedCs01, crate::cs01_z_spread::ZSpreadBucketedCs01::<
                crate::revolving_credit::RevolvingCredit,
            >::hazard_when_credit_curve()),
            (Hazard01, crate::hazard01::DirectHazardParallelHazard01),
            (BucketedHazard01, crate::hazard01::DirectHazardBucketedHazard01),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate())),
            (Recovery01, super::exposure::Recovery01Calculator),
            (JumpToDefault, super::exposure::JumpToDefaultCalculator),
            // Quote metrics on the settlement schedule (LSTA convention: a
            // quote applies to the drawn balance plus accrued).
            (DiscountMargin, super::quotes::DiscountMarginCalculator),
            (Ytm, super::quotes::YtmCalculator),
            (AllInRate, super::quotes::AllInRateCalculator),
            (EffectiveInterestAdjustment, super::oid_eir::EffectiveInterestAdjustmentCalculator),
            (OidEirRate, super::oid_eir::OidEirRateCalculator),
            (Accrued, super::quotes::AccruedInterestCalculator),
        ],
        custom: [
            ("utilization_rate", UtilizationRateCalculator),
            ("available_capacity", AvailableCapacityCalculator),
            ("weighted_average_cost", ApproxWeightedAverageCostCalculator),
            ("draw_spread_attribution", DrawSpreadAttributionCalculator),
            ("price_from_dm", super::quotes::PriceFromDmCalculator),
            ("exposure_at_default", super::exposure::ExposureAtDefaultCalculator),
            ("expected_loss", super::exposure::ExpectedLossCalculator, PositionOnly),
        ]
    }

    // Register facility-specific metrics with custom IDs

    Ok(())
}

/// Calculator for available facility capacity (`effective_limit - drawn - lc`).
///
/// Respects any active corporate ABL borrowing base (`min(commitment, borrowing_base)`).
/// Returns the amount as a float (in the instrument's currency units).
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct AvailableCapacityCalculator;

impl MetricCalculator for AvailableCapacityCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let facility: &RevolvingCredit = context.instrument_as()?;
        let drawn = drawn_at(facility, context.as_of, context.as_of)?;
        let available = facility
            .effective_limit_at(context.as_of)
            .checked_sub(drawn)?
            .checked_sub(facility.lc_outstanding_at(context.as_of))?;
        Ok(available.amount())
    }
}

/// Calculator for the Monte Carlo mean draw spread attribution: the value to the
/// lender of the facility's simulated draws having been made at the
/// contractual margin instead of each path's fair spread, anchored to the
/// margin at the valuation date so only spread changes count (negative when
/// spreads widen). Deterministic facilities have no simulated draws and
/// report `0.0`.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct DrawSpreadAttributionCalculator;

impl MetricCalculator for DrawSpreadAttributionCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let facility: &RevolvingCredit = context.instrument_as()?;
        match &facility.draw_repay_spec {
            DrawRepaySpec::Deterministic(_) => Ok(0.0),
            DrawRepaySpec::Stochastic(_) => {
                if let Some(cost) =
                    context.ext::<crate::revolving_credit::pricing::unified::DrawCost>()
                {
                    return Ok(cost.0);
                }
                use crate::revolving_credit::RevolvingCreditPricer;
                facility.validate()?;
                RevolvingCreditPricer::require_default_model_for_contingent_exposure(facility)?;
                let result = RevolvingCreditPricer::price_monte_carlo(
                    facility,
                    &context.curves,
                    context.as_of,
                )?;
                Ok(result.draw_spread_attribution.mean.amount())
            }
        }
    }
}

/// Calculator for facility utilization rate (drawn / committed).
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct UtilizationRateCalculator;

impl MetricCalculator for UtilizationRateCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let facility: &RevolvingCredit = context.instrument_as()?;
        let drawn = drawn_at(facility, context.as_of, context.as_of)?.amount();
        let commitment = facility.commitment_at(context.as_of).amount();
        if commitment <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "RevolvingCredit '{}': utilization_rate requires a positive commitment at {as_of}, got {commitment}",
                facility.id,
                as_of = context.as_of
            )));
        }
        Ok(drawn / commitment)
    }
}
