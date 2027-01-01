//! Real estate cap-rate style metrics.

use crate::real_estate::{RealEstateAsset, pricer};
use finstack_quant_core::Error;
use finstack_quant_valuations_core::metrics::{MetricCalculator, MetricContext};

/// Going-in cap rate.
///
/// Uses explicit `stabilized_noi` when provided, otherwise requires a complete
/// annual initial NOI period from `as_of`, divided by `purchase_price`.
#[derive(Debug, Default)]
pub(super) struct GoingInCapRate;

impl MetricCalculator for GoingInCapRate {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let asset: &RealEstateAsset = context.instrument_as()?;

        let noi_1 = if let Some(stabilized) = asset.stabilized_noi {
            if !stabilized.is_finite() {
                return Err(Error::Validation(
                    "GoingInCapRate: stabilized_noi must be finite".into(),
                ));
            }
            stabilized
        } else {
            let flows = pricer::future_noi_flows(asset, context.as_of)?;
            let (first_date, first) = flows
                .first()
                .copied()
                .ok_or_else(|| Error::Validation("NOI schedule is empty".into()))?;
            let elapsed = pricer::year_fraction(asset, context.as_of, first_date)?;
            if first_date <= context.as_of || (elapsed - 1.0).abs() > 1.0 / 180.0 {
                return Err(Error::Validation(format!(
                    "GoingInCapRate requires stabilized_noi or a complete annual initial NOI period (elapsed={elapsed:.6}y)"
                )));
            }
            first
        };

        let denom = pricer::purchase_price(asset)?
            .ok_or_else(|| Error::Validation("GoingInCapRate requires purchase_price".into()))?;

        if denom <= 0.0 {
            return Err(Error::Validation(
                "GoingInCapRate: denominator must be positive".into(),
            ));
        }

        Ok(noi_1 / denom)
    }
}

/// Exit cap rate.
///
/// Returns the configured `terminal_cap_rate` (if present). If the instrument does not have
/// a terminal cap rate configured, this metric errors.
#[derive(Debug, Default)]
pub(super) struct ExitCapRate;

impl MetricCalculator for ExitCapRate {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let asset: &RealEstateAsset = context.instrument_as()?;

        asset
            .terminal_cap_rate
            .ok_or_else(|| Error::Validation("ExitCapRate requires terminal_cap_rate".into()))
    }
}
