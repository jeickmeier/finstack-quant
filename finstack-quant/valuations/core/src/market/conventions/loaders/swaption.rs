//! Loader for swaption conventions embedded in JSON registries.

use super::json::{LoadedRegistry, RegistrySpec, require_exact_nonblank, validate_calendar_id};
use crate::market::conventions::SwaptionConventions;
use crate::market::conventions::ids::SwaptionConventionId;
use finstack_quant_core::Error;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount};

pub(crate) const SPEC: RegistrySpec = RegistrySpec {
    name: "Swaption",
    schema: "finstack_quant.instruments.swaption.conventions.registry.v1",
    namespace: "instruments.swaption.market_conventions",
};

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct SwaptionConventionRecord {
    calendar_id: String,
    settlement_days: i32,
    business_day_convention: BusinessDayConvention,
    fixed_leg_frequency: String,
    fixed_leg_day_count: DayCount,
    float_leg_index: String,
}

impl SwaptionConventionRecord {
    fn into_conventions(self) -> Result<SwaptionConventions, Error> {
        validate_calendar_id(&self.calendar_id, "calendar_id", SPEC.name)?;
        require_exact_nonblank(&self.float_leg_index, "float_leg_index", SPEC.name)?;
        if self.settlement_days < 0 {
            return Err(Error::Validation(format!(
                "Swaption conventions settlement_days must be non-negative (got {})",
                self.settlement_days
            )));
        }
        let fixed_leg_frequency = super::json::parse_tenor_field(
            &self.fixed_leg_frequency,
            "fixed_leg_frequency",
            SPEC.name,
        )?;
        Ok(SwaptionConventions {
            calendar_id: self.calendar_id,
            settlement_days: self.settlement_days,
            business_day_convention: self.business_day_convention,
            fixed_leg_frequency,
            fixed_leg_day_count: self.fixed_leg_day_count,
            float_leg_index: self.float_leg_index,
        })
    }
}

/// Load swaption conventions from JSON text.
pub(crate) fn load_registry_from_str(
    json: &str,
) -> Result<LoadedRegistry<SwaptionConventionId, SwaptionConventions>, Error> {
    super::json::parse_and_rekey(
        json,
        SPEC,
        SwaptionConventionId::new,
        SwaptionConventionRecord::into_conventions,
    )
}

/// Load the Swaption conventions from the embedded JSON registry.
pub(crate) fn load_registry()
-> Result<LoadedRegistry<SwaptionConventionId, SwaptionConventions>, Error> {
    load_registry_from_str(include_str!(
        "../../../../data/conventions/swaption_conventions.json"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::{DayCount, Tenor};

    #[test]
    fn usd_swaption_convention_uses_sofr_ois_and_usny_calendar() {
        let (_, registry) = load_registry().expect("swaption registry");
        let usd = &registry
            .get(&SwaptionConventionId::new("USD"))
            .expect("USD swaption conventions")[0]
            .record;

        assert_eq!(usd.calendar_id, "usny");
        assert_eq!(
            usd.fixed_leg_frequency,
            Tenor::parse("1Y").expect("valid tenor")
        );
        assert_eq!(usd.fixed_leg_day_count, DayCount::Act360);
        assert_eq!(usd.float_leg_index, "USD-SOFR-OIS");
    }
}
