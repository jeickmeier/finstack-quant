//! Loader for cross-currency swap conventions embedded in JSON registries.

use super::json::{LoadedRegistry, RegistrySpec, require_exact_nonblank, validate_calendar_id};
use crate::market::conventions::XccyConventions;
use crate::market::conventions::ids::XccyConventionId;
use finstack_quant_core::Error;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{BusinessDayConvention, DayCount};
use finstack_quant_core::types::IndexId;

pub(crate) const SPEC: RegistrySpec = RegistrySpec {
    name: "XCCY",
    schema: "finstack_quant.instruments.xccy.conventions.registry.v1",
    namespace: "instruments.xccy.market_conventions",
};

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct XccyConventionRecord {
    base_currency: Currency,
    quote_currency: Currency,
    base_index_id: String,
    quote_index_id: String,
    settlement_days: u32,
    payment_frequency: String,
    payment_lag_days: u32,
    day_count: DayCount,
    business_day_convention: BusinessDayConvention,
    base_calendar_id: String,
    quote_calendar_id: String,
    notional_exchange: crate::instruments::NotionalExchange,
}

impl XccyConventionRecord {
    fn into_conventions(self) -> Result<XccyConventions, Error> {
        if self.base_currency == self.quote_currency {
            return Err(Error::Validation(
                "XCCY conventions must specify different base and quote currencies".to_string(),
            ));
        }
        require_exact_nonblank(&self.base_index_id, "base_index_id", SPEC.name)?;
        require_exact_nonblank(&self.quote_index_id, "quote_index_id", SPEC.name)?;
        validate_calendar_id(&self.base_calendar_id, "base_calendar_id", SPEC.name)?;
        validate_calendar_id(&self.quote_calendar_id, "quote_calendar_id", SPEC.name)?;

        if i32::try_from(self.settlement_days).is_err() {
            return Err(Error::Validation(format!(
                "XCCY settlement_days exceeds supported signed day range: {}",
                self.settlement_days
            )));
        }
        if i32::try_from(self.payment_lag_days).is_err() {
            return Err(Error::Validation(format!(
                "XCCY payment_lag_days exceeds supported signed day range: {}",
                self.payment_lag_days
            )));
        }

        let payment_frequency = super::json::parse_tenor_field(
            &self.payment_frequency,
            "payment_frequency",
            SPEC.name,
        )?;

        Ok(XccyConventions {
            base_currency: self.base_currency,
            quote_currency: self.quote_currency,
            base_index_id: IndexId::new(self.base_index_id),
            quote_index_id: IndexId::new(self.quote_index_id),
            settlement_days: self.settlement_days,
            payment_frequency,
            payment_lag_days: self.payment_lag_days,
            day_count: self.day_count,
            business_day_convention: self.business_day_convention,
            base_calendar_id: self.base_calendar_id,
            quote_calendar_id: self.quote_calendar_id,
            notional_exchange: self.notional_exchange,
        })
    }
}

/// Load XCCY conventions from JSON text.
pub(crate) fn load_registry_from_str(
    json: &str,
) -> Result<LoadedRegistry<XccyConventionId, XccyConventions>, Error> {
    super::json::parse_and_rekey(
        json,
        SPEC,
        XccyConventionId::new,
        XccyConventionRecord::into_conventions,
    )
}

/// Load XCCY conventions from the embedded JSON registry.
pub(crate) fn load_registry() -> Result<LoadedRegistry<XccyConventionId, XccyConventions>, Error> {
    load_registry_from_str(include_str!(
        "../../../../data/conventions/xccy_conventions.json"
    ))
}

#[cfg(test)]
mod mtm_reset_loader_tests {
    use super::*;

    #[test]
    fn xccy_convention_record_requires_explicit_notional_exchange() {
        let json_missing = r#"{
            "base_currency": "EUR",
            "quote_currency": "USD",
            "base_index_id": "EUR-ESTR-OIS",
            "quote_index_id": "USD-SOFR-OIS",
            "settlement_days": 2,
            "payment_frequency": "3M",
            "payment_lag_days": 2,
            "day_count": "act_360",
            "business_day_convention": "modified_following",
            "base_calendar_id": "target2",
            "quote_calendar_id": "usny"
        }"#;
        let err = serde_json::from_str::<XccyConventionRecord>(json_missing)
            .expect_err("notional_exchange must be explicit in registry JSON");
        assert!(err.to_string().contains("notional_exchange"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instruments::{NotionalExchange, ResettingSide};

    #[test]
    fn eurusd_xccy_conventions_are_available() {
        let (_, registry) = load_registry().expect("xccy registry");
        let conv = &registry
            .get(&XccyConventionId::new("EUR/USD-XCCY"))
            .expect("EUR/USD-XCCY conventions")[0]
            .record;

        assert_eq!(conv.base_currency, Currency::EUR);
        assert_eq!(conv.quote_currency, Currency::USD);
        assert_eq!(conv.base_index_id, IndexId::new("EUR-ESTR-OIS"));
        assert_eq!(conv.quote_index_id, IndexId::new("USD-SOFR-OIS"));
        assert_eq!(conv.settlement_days, 2);
        assert_eq!(conv.payment_lag_days, 2);
        assert_eq!(conv.base_calendar_id, "target2");
        assert_eq!(conv.quote_calendar_id, "usny");
        assert_eq!(
            conv.notional_exchange,
            NotionalExchange::MtmResetting {
                resetting_side: ResettingSide::Leg2,
            },
        );
    }
}
