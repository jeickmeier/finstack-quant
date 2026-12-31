//! Loader for inflation swap conventions embedded in JSON registries.

use super::json::{LoadedRegistry, RegistrySpec, validate_calendar_id};
use crate::market::conventions::InflationSwapConventions;
use crate::market::conventions::ids::InflationSwapConventionId;
use finstack_quant_core::Error;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount};

pub(crate) const SPEC: RegistrySpec = RegistrySpec {
    name: "Inflation Swap",
    schema: "finstack_quant.instruments.inflation.conventions.registry.v1",
    namespace: "instruments.inflation.market_conventions",
};

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct InflationSwapConventionRecord {
    calendar_id: String,
    settlement_days: i32,
    business_day_convention: BusinessDayConvention,
    day_count: DayCount,
    inflation_lag: String,
    interpolation: finstack_quant_core::market_data::scalars::SeriesInterpolation,
}

impl InflationSwapConventionRecord {
    fn into_conventions(self) -> Result<InflationSwapConventions, Error> {
        validate_calendar_id(&self.calendar_id, "calendar_id", SPEC.name)?;
        if self.settlement_days < 0 {
            return Err(Error::Validation(format!(
                "Inflation Swap conventions settlement_days must be non-negative (got {})",
                self.settlement_days
            )));
        }
        let lag = super::json::parse_tenor_field(&self.inflation_lag, "inflation_lag", SPEC.name)?;
        Ok(InflationSwapConventions {
            calendar_id: self.calendar_id,
            settlement_days: self.settlement_days,
            business_day_convention: self.business_day_convention,
            day_count: self.day_count,
            inflation_lag: lag,
            interpolation: self.interpolation,
        })
    }
}

/// Load inflation swap conventions from JSON text.
pub(crate) fn load_registry_from_str(
    json: &str,
) -> Result<LoadedRegistry<InflationSwapConventionId, InflationSwapConventions>, Error> {
    super::json::parse_and_rekey(
        json,
        SPEC,
        InflationSwapConventionId::new,
        InflationSwapConventionRecord::into_conventions,
    )
}

/// Load the Inflation Swap conventions from the embedded JSON registry.
pub(crate) fn load_registry()
-> Result<LoadedRegistry<InflationSwapConventionId, InflationSwapConventions>, Error> {
    load_registry_from_str(include_str!(
        "../../../../data/conventions/inflation_swap_conventions.json"
    ))
}
