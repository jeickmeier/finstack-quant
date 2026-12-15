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
        let base = facility.borrowing_base()?.borrowing_base.amount();
        if base <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "borrowing-base cushion needs a positive borrowing base".to_string(),
            ));
        }
        Ok((base - facility.drawn.amount()) / base * 100.0)
    }
}

/// Advance-rate utilization: `drawn / borrowing base` as a decimal (above 1
/// in deficiency).
#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct AbfAdvanceRateUtilizationCalculator;

impl MetricCalculator for AbfAdvanceRateUtilizationCalculator {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let facility: &AssetBackedFacility = context.instrument_as()?;
        let base = facility.borrowing_base()?.borrowing_base.amount();
        if base <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(
                "advance-rate utilization needs a positive borrowing base".to_string(),
            ));
        }
        Ok(facility.drawn.amount() / base)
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
        deal.equity_metrics(&market, context.as_of, None)?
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
