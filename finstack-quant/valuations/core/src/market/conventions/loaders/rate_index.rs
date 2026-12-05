//! Loader for rate index conventions embedded in JSON registries.

use crate::market::conventions::{RateIndexConventions, RateIndexKind};
use finstack_quant_cashflows::builder::FloatingLegCompounding;
use finstack_quant_core::Error;
use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount};
use finstack_quant_core::types::IndexId;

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
    #[serde(default, rename = "publication_calendar_id")]
    _publication_calendar_id: Option<String>,
    #[serde(default, rename = "publication_lag_days")]
    _publication_lag_days: u32,
    market_calendar_id: String,
    fixing_calendar_id: String,
    market_settlement_days: i32,
    #[serde(default, rename = "index_settlement_days")]
    _index_settlement_days: Option<i32>,
    #[serde(default, rename = "index_calendar_id")]
    _index_calendar_id: Option<String>,
    #[serde(default, rename = "index_business_eom")]
    _index_business_eom: bool,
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
            .map(|s| super::json::parse_tenor_field(s, "tenor", "rate index"))
            .transpose()?;

        let default_payment_frequency = super::json::parse_tenor_field(
            &self.default_payment_frequency,
            "default_payment_frequency",
            "rate index",
        )?;

        let default_fixed_leg_frequency = super::json::parse_tenor_field(
            &self.default_fixed_leg_frequency,
            "default_fixed_leg_frequency",
            "rate index",
        )?;

        // Basic invariants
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

        // Reset lag validation: must be non-negative (T-minus semantics: positive value means
        // fixing date = accrual_start - reset_lag_days business days).
        if self.default_reset_lag_days < 0 {
            return Err(Error::Validation(format!(
                "default_reset_lag_days must be non-negative (got {}); use positive T-minus semantics",
                self.default_reset_lag_days
            )));
        }
        if self.default_reset_lag_days > 31 {
            return Err(Error::Validation(format!(
                "default_reset_lag_days exceeds reasonable limit of 31 (got {})",
                self.default_reset_lag_days
            )));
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
            market_calendar_id: self.market_calendar_id,
            fixing_calendar_id: self.fixing_calendar_id,
            market_settlement_days: self.market_settlement_days,
            market_business_day_convention: self.market_business_day_convention,
            default_fixed_leg_day_count: self.default_fixed_leg_day_count,
            default_fixed_leg_frequency,
            swap_end_of_month: self.swap_end_of_month,
            swap_stub: self.swap_stub,
        })
    }
}

/// Load the rate index conventions from the embedded JSON registry.
pub(crate) fn load_registry() -> Result<FxHashMap<IndexId, RateIndexConventions>, Error> {
    let json = finstack_quant_cashflows::builder::RATE_INDEX_CONVENTIONS_JSON;
    super::json::parse_and_rekey(
        json,
        "rate index",
        IndexId::new,
        RateIndexConventionsRecord::into_conventions,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::dates::Tenor;

    #[test]
    fn chf_saron_uses_true_observation_shift() {
        let registry = load_registry().expect("rate index registry");
        let chf_saron = registry
            .get(&IndexId::new("CHF-SARON-OIS"))
            .expect("CHF-SARON-OIS conventions");

        assert_eq!(
            chf_saron.ois_compounding,
            Some(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 })
        );
    }

    #[test]
    fn usd_sofr_alias_resolves_to_sofr_conventions() {
        let registry = load_registry().expect("rate index registry");
        let sofr = registry
            .get(&IndexId::new("USD-SOFR"))
            .expect("USD-SOFR conventions");

        assert_eq!(
            sofr.ois_compounding,
            Some(FloatingLegCompounding::CompoundedInArrears { lookback_days: 0 })
        );
    }

    #[test]
    fn eur_euribor_six_month_index_is_available_for_swaption_conventions() {
        let registry = load_registry().expect("rate index registry");
        let euribor = registry
            .get(&IndexId::new("EUR-EURIBOR-6M"))
            .expect("EUR-EURIBOR-6M conventions");

        assert_eq!(euribor.currency, Currency::EUR);
        assert_eq!(euribor.kind, RateIndexKind::Term);
        assert_eq!(
            euribor.tenor,
            Some(Tenor::parse("6M").expect("valid tenor"))
        );
    }
}
