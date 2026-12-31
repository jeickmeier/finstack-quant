//! Loader for rate index conventions embedded in JSON registries.

use super::json::{LoadedRegistry, RegistrySpec, validate_calendar_id};
use crate::market::conventions::{RateIndexConventions, RateIndexKind};
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::Error;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount};
use finstack_quant_core::types::IndexId;

pub(crate) const SPEC: RegistrySpec = RegistrySpec {
    name: "rate index",
    schema: "finstack_quant.calibration.conventions.registry.v1",
    namespace: "calibration.rate_index",
};

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct RateIndexConventionsRecord {
    currency: Currency,
    kind: RateIndexKind,
    #[serde(default)]
    tenor: Option<String>,
    day_count: DayCount,
    default_payment_frequency: String,
    default_payment_lag_days: i32,
    default_reset_lag_days: i32,
    #[serde(default)]
    ois_compounding: Option<FloatingLegCompounding>,
    #[serde(default)]
    publication_calendar_id: Option<String>,
    #[serde(default)]
    publication_lag_days: u32,
    market_calendar_id: String,
    fixing_calendar_id: String,
    market_settlement_days: i32,
    #[serde(default)]
    index_settlement_days: Option<i32>,
    #[serde(default)]
    index_calendar_id: Option<String>,
    #[serde(default)]
    index_business_eom: bool,
    market_business_day_convention: BusinessDayConvention,
    default_fixed_leg_day_count: DayCount,
    default_fixed_leg_frequency: String,
    swap_end_of_month: bool,
    swap_stub: finstack_quant_core::dates::StubKind,
}

impl RateIndexConventionsRecord {
    fn into_conventions(self) -> Result<RateIndexConventions, Error> {
        let tenor = self
            .tenor
            .as_deref()
            .map(|s| super::json::parse_tenor_field(s, "tenor", SPEC.name))
            .transpose()?;

        let default_payment_frequency = super::json::parse_tenor_field(
            &self.default_payment_frequency,
            "default_payment_frequency",
            SPEC.name,
        )?;

        let default_fixed_leg_frequency = super::json::parse_tenor_field(
            &self.default_fixed_leg_frequency,
            "default_fixed_leg_frequency",
            SPEC.name,
        )?;

        match self.kind {
            RateIndexKind::OvernightRfr => {
                if tenor.is_some() {
                    return Err(Error::Validation(
                        "Overnight RFR index conventions must not specify a tenor".to_string(),
                    ));
                }
                if self.ois_compounding.is_none() {
                    return Err(Error::Validation(
                        "Overnight RFR index conventions must specify `ois_compounding`"
                            .to_string(),
                    ));
                }
            }
            RateIndexKind::Term => {
                if tenor.is_none() {
                    return Err(Error::Validation(
                        "Term index conventions must specify `tenor`".to_string(),
                    ));
                }
                if self.ois_compounding.is_some() {
                    return Err(Error::Validation(
                        "Term index conventions must not specify `ois_compounding`".to_string(),
                    ));
                }
            }
        }

        if self.default_reset_lag_days < 0 {
            return Err(Error::Validation(format!(
                "default_reset_lag_days must be non-negative (got {}); use positive T-minus semantics",
                self.default_reset_lag_days
            )));
        }
        if self.default_payment_lag_days < 0 {
            return Err(Error::Validation(format!(
                "default_payment_lag_days must be non-negative (got {})",
                self.default_payment_lag_days
            )));
        }
        if self.market_settlement_days < 0 {
            return Err(Error::Validation(format!(
                "market_settlement_days must be non-negative (got {})",
                self.market_settlement_days
            )));
        }
        if let Some(lag) = self.index_settlement_days
            && lag < 0
        {
            return Err(Error::Validation(format!(
                "index_settlement_days must be non-negative (got {lag})"
            )));
        }
        if i32::try_from(self.publication_lag_days).is_err() {
            return Err(Error::Validation(format!(
                "publication_lag_days exceeds supported signed day range (got {})",
                self.publication_lag_days
            )));
        }

        validate_calendar_id(&self.market_calendar_id, "market_calendar_id", SPEC.name)?;
        validate_calendar_id(&self.fixing_calendar_id, "fixing_calendar_id", SPEC.name)?;
        if let Some(cal) = &self.publication_calendar_id {
            validate_calendar_id(cal, "publication_calendar_id", SPEC.name)?;
        }
        if let Some(cal) = &self.index_calendar_id {
            validate_calendar_id(cal, "index_calendar_id", SPEC.name)?;
        }

        Ok(RateIndexConventions {
            currency: self.currency,
            kind: self.kind,
            tenor,
            day_count: self.day_count,
            default_payment_frequency,
            default_payment_lag_days: self.default_payment_lag_days,
            default_reset_lag_days: self.default_reset_lag_days,
            ois_compounding: self.ois_compounding,
            publication_calendar_id: self.publication_calendar_id,
            publication_lag_days: self.publication_lag_days,
            market_calendar_id: self.market_calendar_id,
            fixing_calendar_id: self.fixing_calendar_id,
            market_settlement_days: self.market_settlement_days,
            index_settlement_days: self.index_settlement_days,
            index_calendar_id: self.index_calendar_id,
            index_business_eom: self.index_business_eom,
            market_business_day_convention: self.market_business_day_convention,
            default_fixed_leg_day_count: self.default_fixed_leg_day_count,
            default_fixed_leg_frequency,
            swap_end_of_month: self.swap_end_of_month,
            swap_stub: self.swap_stub,
        })
    }
}

/// Load rate index conventions from JSON text.
pub(crate) fn load_registry_from_str(
    json: &str,
) -> Result<LoadedRegistry<IndexId, RateIndexConventions>, Error> {
    super::json::parse_and_rekey(
        json,
        SPEC,
        IndexId::new,
        RateIndexConventionsRecord::into_conventions,
    )
}

/// Load the rate index conventions from the embedded JSON registry.
pub(crate) fn load_registry() -> Result<LoadedRegistry<IndexId, RateIndexConventions>, Error> {
    load_registry_from_str(finstack_quant_cashflows::builder::RATE_INDEX_CONVENTIONS_JSON)
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::Tenor;

    #[test]
    fn chf_saron_uses_true_observation_shift() {
        let (_, registry) = load_registry().expect("rate index registry");
        let chf_saron = &registry
            .get(&IndexId::new("CHF-SARON-OIS"))
            .expect("CHF-SARON-OIS conventions")[0]
            .record;

        assert_eq!(
            chf_saron.ois_compounding,
            Some(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 })
        );
    }

    #[test]
    fn usd_sofr_alias_resolves_to_sofr_conventions() {
        let (_, registry) = load_registry().expect("rate index registry");
        let sofr = &registry
            .get(&IndexId::new("USD-SOFR"))
            .expect("USD-SOFR conventions")[0]
            .record;

        assert_eq!(
            sofr.ois_compounding,
            Some(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 })
        );
        assert_eq!(sofr.publication_calendar_id.as_deref(), Some("sofr"));
        assert_eq!(sofr.publication_lag_days, 1);
    }

    #[test]
    fn eur_euribor_six_month_index_is_available_for_swaption_conventions() {
        let (_, registry) = load_registry().expect("rate index registry");
        let euribor = &registry
            .get(&IndexId::new("EUR-EURIBOR-6M"))
            .expect("EUR-EURIBOR-6M conventions")[0]
            .record;

        assert_eq!(euribor.currency, Currency::EUR);
        assert_eq!(euribor.kind, RateIndexKind::Term);
        assert_eq!(
            euribor.tenor,
            Some(Tenor::parse("6M").expect("valid tenor"))
        );
        assert_eq!(euribor.index_settlement_days, Some(2));
        assert!(euribor.index_business_eom);
    }
}
