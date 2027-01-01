//! Facility metrics: borrowing base, cushion, advance-rate utilization and
//! the lender / residual IRRs, plus the standard rate and spread
//! sensitivities through the generic calculators.

use std::sync::Arc;

use crate::asset_backed_facility::AssetBackedFacility;
use finstack_quant_core::dates::Date;
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext, MetricRegistry};
use finstack_quant_valuations_core::pricer::InstrumentType;
use finstack_quant_valuations_fixed_income::cs01_z_spread::{
    ZSpreadBucketedCs01, ZSpreadCs01, ZSpreadCs01Inputs, ZSpreadParallelCs01,
};
use finstack_quant_valuations_fixed_income::hazard01::{
    DirectHazardBucketedHazard01, DirectHazardParallelHazard01,
};

impl ZSpreadCs01 for AssetBackedFacility {
    /// The lender's projected receipts (interest, principal, commitment fees)
    /// on or after `as_of`, z-bumped in the facility's quote compounding.
    fn z_spread_cs01_inputs(
        &self,
        curves: &MarketContext,
        as_of: Date,
    ) -> finstack_quant_core::Result<ZSpreadCs01Inputs> {
        let flows = self
            .project(curves, as_of)?
            .lender_cashflows()?
            .into_iter()
            .filter(|(date, _)| *date >= as_of)
            .collect();
        Ok(ZSpreadCs01Inputs {
            settlement: as_of,
            discount_curve_id: self.discount_curve_id.clone(),
            compounding: self.quote_compounding,
            flows,
        })
    }
}

/// Borrowing base on the closing collateral, in currency units.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct AbfBorrowingBaseCalculator;

impl MetricCalculator for AbfBorrowingBaseCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let facility: &AssetBackedFacility = context.instrument_as()?;
        Ok(facility.borrowing_base()?.borrowing_base.amount())
    }
}

/// Borrowing-base cushion: `(borrowing base − drawn) / borrowing base` in
/// percent (negative when the facility is in deficiency).
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct AbfBorrowingBaseCushionCalculator;

impl MetricCalculator for AbfBorrowingBaseCushionCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let facility: &AssetBackedFacility = context.instrument_as()?;
        facility.borrowing_base_cushion()?.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "borrowing-base cushion is unavailable when the borrowing base is zero".to_string(),
            )
        })
    }
}

/// Advance-rate utilization: `drawn / borrowing base` as a decimal (above 1
/// in deficiency).
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct AbfAdvanceRateUtilizationCalculator;

impl MetricCalculator for AbfAdvanceRateUtilizationCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let facility: &AssetBackedFacility = context.instrument_as()?;
        facility.advance_rate_utilization()?.ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "advance-rate utilization is unavailable when the borrowing base is zero"
                    .to_string(),
            )
        })
    }
}

/// Lender IRR as an annual decimal (see `AssetBackedFacility::facility_irr`).
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct AbfFacilityIrrCalculator;

impl MetricCalculator for AbfFacilityIrrCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let facility: &AssetBackedFacility = context.instrument_as()?;
        let market = Arc::clone(&context.curves);
        facility.facility_irr(&market, context.as_of)
    }
}

/// Residual IRR as an annual decimal: the equity XIRR of the synthetic deal
/// at par.
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct AbfResidualIrrCalculator;

impl MetricCalculator for AbfResidualIrrCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let facility: &AssetBackedFacility = context.instrument_as()?;
        let market = Arc::clone(&context.curves);
        let deal = facility.synthesized_deal()?;
        let residual = deal.tranches.require(super::pricing::RESIDUAL_TRANCHE_ID)?;
        if residual.current_balance.amount() <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "residual IRR requires positive retained residual capital".to_string(),
            ));
        }
        deal.equity_metrics(
            super::pricing::RESIDUAL_TRANCHE_ID,
            &market,
            context.as_of,
            100.0,
        )?
        .irr
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(
                "residual IRR does not solve for this projection".to_string(),
            )
        })
    }
}

/// Register the facility metrics.
///
/// # Arguments
///
/// * `registry` - Metric registry receiving the facility calculators.
///
/// # Errors
///
/// Returns the registry's error when a metric id is already registered for
/// the instrument type.
pub(crate) fn register_asset_backed_facility_metrics(
    registry: &mut MetricRegistry,
) -> std::result::Result<(), finstack_quant_valuations_core::metrics::DuplicateMetricRegistration> {
    finstack_quant_valuations_core::register_metrics! {
        registry: registry,
        instrument: InstrumentType::AssetBackedFacility,
        metrics: [
            (Dv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(
                finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::parallel_combined()
            )),
            // Borrower hazard curves govern collateral defaults. The lender's
            // own credit spread sensitivity remains a z-spread on its flows.
            (Cs01, ZSpreadParallelCs01::<AssetBackedFacility>::z_spread_only()),
            (BucketedCs01, ZSpreadBucketedCs01::<AssetBackedFacility>::z_spread_only()),
            (Hazard01, DirectHazardParallelHazard01),
            (BucketedHazard01, DirectHazardBucketedHazard01),
            (BucketedDv01, finstack_quant_valuations_core::metrics::sensitivities::dv01::UnifiedDv01Calculator::new(
                finstack_quant_valuations_core::metrics::sensitivities::dv01::Dv01CalculatorConfig::triangular_key_rate()
            )),
            (AbfBorrowingBase, AbfBorrowingBaseCalculator),
            (AbfBorrowingBaseCushion, AbfBorrowingBaseCushionCalculator),
            (AbfAdvanceRateUtilization, AbfAdvanceRateUtilizationCalculator),
            (AbfFacilityIrr, AbfFacilityIrrCalculator),
            (AbfResidualIrr, AbfResidualIrrCalculator),
        ]
    }

    Ok(())
}
