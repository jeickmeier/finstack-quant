//! OTC derivative margin specification.
//!
//! Shared margin specification for CSA-governed OTC derivatives
//! including IRS, CDS, CDS Index, and TRS.

use super::csa::CsaSpec;
use super::enums::{ClearingStatus, ImMethodology};
use super::simm_types::SimmCreditSector;
use crate::registry::embedded_registry;
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;

/// Explicit ISDA SIMM credit risk-class and bucket assignment.
///
/// Corporate, sovereign, and index credit exposures belong to credit
/// qualifying, including high-yield sectors represented by SIMM buckets 7-12.
/// Credit non-qualifying is reserved for securitizations and other exposures
/// governed by the non-qualifying risk class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, schemars::JsonSchema)]
#[serde(tag = "risk_class", rename_all = "snake_case", deny_unknown_fields)]
#[non_exhaustive]
pub enum SimmCreditClassification {
    /// Credit-qualifying exposure assigned to an ISDA SIMM sector bucket.
    Qualifying {
        /// Sector bucket used for credit-qualifying delta aggregation.
        sector: SimmCreditSector,
    },
    /// Credit non-qualifying exposure, typically a securitization.
    NonQualifying,
}

impl SimmCreditClassification {
    /// Create a qualifying credit-risk classification with an explicit sector.
    ///
    /// # Arguments
    /// * `sector` - Industry or issuer-type bucket from the selected SIMM sector definitions.
    #[must_use]
    pub const fn qualifying(sector: SimmCreditSector) -> Self {
        Self::Qualifying { sector }
    }

    /// Create a non-qualifying credit-risk classification for an eligible exposure.
    #[must_use]
    pub const fn non_qualifying() -> Self {
        Self::NonQualifying
    }
}

impl<'de> serde::Deserialize<'de> for SimmCreditClassification {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "snake_case")]
        enum RiskClass {
            Qualifying,
            NonQualifying,
        }

        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            risk_class: RiskClass,
            #[serde(default)]
            sector: Option<SimmCreditSector>,
        }

        let wire = <Wire as serde::Deserialize>::deserialize(deserializer)?;
        match (wire.risk_class, wire.sector) {
            (RiskClass::Qualifying, Some(sector)) => Ok(Self::Qualifying { sector }),
            (RiskClass::Qualifying, None) => Err(serde::de::Error::missing_field("sector")),
            (RiskClass::NonQualifying, None) => Ok(Self::NonQualifying),
            (RiskClass::NonQualifying, Some(_)) => Err(serde::de::Error::custom(
                "non-qualifying SIMM credit classification must not include sector",
            )),
        }
    }
}

/// OTC derivative margin specification (ISDA CSA compliant).
///
/// This is the standard margin specification for bilateral and cleared
/// OTC derivatives. It combines CSA terms with clearing-specific parameters.
///
/// # Usage
///
/// Attach this to any OTC derivative instrument that requires margining:
/// - Interest Rate Swaps (IRS)
/// - Credit Default Swaps (CDS)
/// - CDS Indices
/// - Total Return Swaps (TRS)
///
/// # Example
///
/// ```
/// use finstack_quant_margin::types::{OtcMarginSpec, CsaSpec, SimmCreditClassification, SimmCreditSector};
///
/// # fn main() -> finstack_quant_core::Result<()> {
/// // Bilateral (uncleared) derivative
/// let bilateral_spec = OtcMarginSpec::bilateral_simm(CsaSpec::usd_regulatory("USD-OIS")?);
/// let credit_spec = bilateral_spec.with_simm_credit_classification(
///     SimmCreditClassification::Qualifying {
///         sector: SimmCreditSector::Financial,
///     },
/// );
///
/// // Cleared derivative
/// let cleared_spec = OtcMarginSpec::cleared(
///     "LCH",
///     finstack_quant_core::currency::Currency::USD,
///     "USD-OIS",
/// )?;
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OtcMarginSpec {
    /// Full CSA specification (for bilateral trades)
    ///
    /// For cleared trades, this represents the terms with the CCP.
    pub csa: CsaSpec,

    /// Clearing status: bilateral or cleared through CCP
    pub clearing_status: ClearingStatus,

    /// Explicit counterparty identifier for bilateral netting sets.
    ///
    /// Required by [`finstack_quant_valuations_core::margin::netting_set_id_from_spec`]
    /// for bilateral trades so the agreement `csa.id` is never substituted for
    /// the counterparty legal entity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counterparty_id: Option<String>,

    /// Explicit SIMM credit classification for credit-sensitive instruments.
    ///
    /// Required when a credit product uses `ImMethodology::Simm`; leave `None`
    /// for non-credit instruments and non-SIMM margin methodologies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub simm_credit_classification: Option<SimmCreditClassification>,
}

impl OtcMarginSpec {
    /// Create a bilateral margin spec using ISDA SIMM.
    ///
    /// This is the standard configuration for large dealer-to-dealer
    /// or dealer-to-client bilateral trades.
    ///
    /// # Arguments
    ///
    /// * `csa` - Agreement terms in their collateral currency. Existing IM terms
    ///   are switched to SIMM; absent IM remains an explicit no-IM election.
    ///   VM frequency and business-day settlement lag are preserved.
    #[must_use]
    pub fn bilateral_simm(mut csa: CsaSpec) -> Self {
        if let Some(im) = &mut csa.im_params {
            im.methodology = ImMethodology::Simm;
        }
        Self {
            csa,
            clearing_status: ClearingStatus::Bilateral,
            counterparty_id: None,
            simm_credit_classification: None,
        }
    }

    /// Create a bilateral margin spec using schedule-based IM.
    ///
    /// Used when SIMM is not implemented or for smaller counterparties.
    ///
    /// # Arguments
    ///
    /// * `csa` - Agreement terms in their collateral currency. Existing IM terms
    ///   are switched to schedule IM; absent IM remains an explicit no-IM
    ///   election. VM frequency and business-day settlement lag are preserved.
    #[must_use]
    pub fn bilateral_schedule(mut csa: CsaSpec) -> Self {
        if let Some(im) = &mut csa.im_params {
            im.methodology = ImMethodology::Schedule;
        }
        Self {
            csa,
            clearing_status: ClearingStatus::Bilateral,
            counterparty_id: None,
            simm_credit_classification: None,
        }
    }

    /// Create a margin spec for cleared derivatives.
    ///
    /// # Arguments
    ///
    /// * `ccp` - Clearing house identifier (e.g., "LCH", "CME", "ICE")
    /// * `currency` - Settlement currency
    /// * `collateral_curve_id` - Exact identifier of the discount curve used to
    ///   value collateral in `currency` (the CCP's price-alignment curve, e.g.
    ///   `"USD-OIS"`). No curve id is inferred from the currency code.
    ///
    /// # Errors
    ///
    /// Returns an error if the embedded margin registry cannot be loaded, or if
    /// `ccp` or `collateral_curve_id` is empty or whitespace-only.
    pub fn cleared(
        ccp: impl Into<String>,
        currency: Currency,
        collateral_curve_id: impl Into<finstack_quant_core::types::CurveId>,
    ) -> Result<Self> {
        let registry = embedded_registry()?;
        let eligible_collateral = registry
            .collateral_schedules
            .get("bcbs_standard")
            .cloned()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "collateral schedule 'bcbs_standard' not found in registry".to_string(),
                )
            })?;
        let ccp_name = ccp.into();
        let mut vm_params = registry.defaults.vm.to_vm_params(currency)?;
        vm_params.mta = Money::new(registry.defaults.cleared_settlement.mta, currency)?;
        vm_params.rounding = Money::new(registry.defaults.cleared_settlement.rounding, currency)?;
        vm_params.settlement_lag = registry.defaults.cleared_settlement.settlement_lag;

        let csa = CsaSpec {
            id: format!("{}-CCP-CSA", ccp_name),
            base_currency: currency,
            calendar_id: super::default_margin_calendar(currency).to_string(),
            vm_params,
            im_params: Some(
                registry
                    .defaults
                    .im
                    .cleared
                    .to_im_params(ImMethodology::ClearingHouse, currency)?,
            ),
            eligible_collateral,
            collateral_curve_id: collateral_curve_id.into(),
        };

        let spec = Self {
            csa,
            clearing_status: ClearingStatus::cleared(ccp_name),
            counterparty_id: None,
            simm_credit_classification: None,
        };
        spec.validate()?;
        Ok(spec)
    }

    /// Create a USD bilateral SIMM spec on the standard regulatory CSA
    /// ([`CsaSpec::usd_regulatory`]).
    ///
    /// # Arguments
    ///
    /// * `collateral_curve_id` - Exact identifier of the discount curve used to
    ///   value USD collateral (e.g. `"USD-OIS"`). No curve id is inferred from
    ///   the currency code.
    ///
    /// # Errors
    ///
    /// Returns an error if the embedded margin registry cannot be loaded or
    /// `collateral_curve_id` is empty.
    pub fn usd_bilateral(collateral_curve_id: &str) -> Result<Self> {
        Ok(Self::bilateral_simm(CsaSpec::usd_regulatory(
            collateral_curve_id,
        )?))
    }

    /// Attach an explicit counterparty legal entity identifier for bilateral netting sets.
    ///
    /// # Arguments
    ///
    /// * `counterparty_id` - Non-empty counterparty identifier distinct from the CSA agreement ID.
    #[must_use]
    pub fn with_counterparty_id(mut self, counterparty_id: impl Into<String>) -> Self {
        self.counterparty_id = Some(counterparty_id.into());
        self
    }

    /// Attach an explicit SIMM credit risk-class and sector assignment.
    ///
    /// # Arguments
    ///
    /// * `classification` - Canonical qualifying-sector or non-qualifying
    ///   assignment used when credit delta is generated for the instrument.
    #[must_use]
    pub fn with_simm_credit_classification(
        mut self,
        classification: SimmCreditClassification,
    ) -> Self {
        self.simm_credit_classification = Some(classification);
        self
    }

    /// Validate CSA terms and their compatibility with the clearing status.
    ///
    /// # Errors
    ///
    /// Rejects invalid CSA terms, an empty or whitespace-only CCP identifier on
    /// a cleared spec, or a clearing-house methodology on a bilateral trade (and
    /// vice versa).
    pub fn validate(&self) -> Result<()> {
        self.csa.validate()?;
        if let Some(counterparty_id) = &self.counterparty_id
            && counterparty_id.trim().is_empty()
        {
            return Err(finstack_quant_core::Error::Validation(
                "OTC margin spec counterparty_id must not be blank".into(),
            ));
        }
        if let ClearingStatus::Cleared {
            ccp,
            clearing_member_id,
            account_id,
            service_id,
        } = &self.clearing_status
        {
            if ccp.trim().is_empty() {
                return Err(finstack_quant_core::Error::Validation(
                    "Cleared OTC margin spec requires a non-empty CCP identifier".into(),
                ));
            }
            for (name, value) in [
                ("clearing_member_id", clearing_member_id),
                ("account_id", account_id),
                ("service_id", service_id),
            ] {
                if value.as_deref().is_some_and(|v| v.trim().is_empty()) {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "Cleared OTC margin spec {name} must not be blank"
                    )));
                }
            }
        }
        if let Some(methodology) = self.get_im_methodology()
            && self.is_cleared() != (methodology == ImMethodology::ClearingHouse)
        {
            return Err(finstack_quant_core::Error::Validation(
                "Clearing status conflicts with IM methodology".into(),
            ));
        }
        Ok(())
    }

    /// Validate margin terms required by credit-sensitive instruments.
    ///
    /// # Errors
    ///
    /// Returns a validation error when SIMM is selected without an explicit
    /// credit risk-class and sector classification.
    pub fn validate_for_credit(&self) -> Result<()> {
        self.validate()?;
        if self.get_im_methodology() == Some(ImMethodology::Simm)
            && self.simm_credit_classification.is_none()
        {
            return Err(finstack_quant_core::Error::Validation(
                "SIMM credit products require simm_credit_classification".to_string(),
            ));
        }
        Ok(())
    }

    /// Initial-margin election owned by the CSA, or `None` when no IM is required.
    #[must_use]
    pub fn get_im_methodology(&self) -> Option<ImMethodology> {
        self.csa.im_params.as_ref().map(|im| im.methodology)
    }

    /// Check if this is a cleared trade.
    #[must_use]
    pub fn is_cleared(&self) -> bool {
        matches!(self.clearing_status, ClearingStatus::Cleared { .. })
    }

    /// Check if this is a bilateral trade.
    #[must_use]
    pub fn is_bilateral(&self) -> bool {
        matches!(self.clearing_status, ClearingStatus::Bilateral)
    }

    /// Get the CCP name if cleared.
    #[must_use]
    pub fn ccp(&self) -> Option<&str> {
        match &self.clearing_status {
            ClearingStatus::Cleared { ccp, .. } => Some(ccp.as_str()),
            ClearingStatus::Bilateral => None,
        }
    }

    /// Get the base currency for margin calculations.
    #[must_use]
    pub fn base_currency(&self) -> Currency {
        self.csa.base_currency
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use finstack_quant_core::money::Money;

    #[test]
    fn bilateral_simm_spec() {
        let spec = OtcMarginSpec::usd_bilateral("USD-OIS").expect("registry should load");
        assert!(spec.is_bilateral());
        assert!(!spec.is_cleared());
        assert_eq!(spec.get_im_methodology(), Some(ImMethodology::Simm));
        assert_eq!(
            spec.csa.vm_params.frequency,
            super::super::MarginTenor::Daily
        );
        assert!(spec.simm_credit_classification.is_none());
        assert!(spec.ccp().is_none());
        assert!(spec.validate_for_credit().is_err());
    }

    #[test]
    fn cleared_spec() {
        let spec =
            OtcMarginSpec::cleared("LCH", Currency::USD, "USD-OIS").expect("registry should load");
        assert!(spec.is_cleared());
        assert!(!spec.is_bilateral());
        assert_eq!(
            spec.get_im_methodology(),
            Some(ImMethodology::ClearingHouse)
        );
        assert_eq!(spec.ccp(), Some("LCH"));
        assert_eq!(spec.csa.vm_params.mta, Money::from((0_i64, Currency::USD)));
        assert_eq!(
            spec.csa.vm_params.rounding,
            Money::from((1_i64, Currency::USD))
        );
        assert_eq!(spec.csa.vm_params.settlement_lag, 0);
    }

    #[test]
    fn cleared_spec_rejects_blank_ccp_and_blank_curve_id() {
        assert!(OtcMarginSpec::cleared("", Currency::USD, "USD-OIS").is_err());
        assert!(OtcMarginSpec::cleared("   ", Currency::USD, "USD-OIS").is_err());
        assert!(OtcMarginSpec::cleared("LCH", Currency::USD, "").is_err());
        assert!(OtcMarginSpec::cleared("LCH", Currency::USD, "   ").is_err());

        let mut spec =
            OtcMarginSpec::cleared("LCH", Currency::USD, "USD-OIS").expect("valid cleared spec");
        spec.clearing_status = ClearingStatus::cleared("   ");
        assert!(spec.validate().is_err());
    }

    #[test]
    fn cleared_jpy_spec_uses_zero_vm_mta_and_one_yen_rounding() {
        let spec = OtcMarginSpec::cleared("JSCC", Currency::JPY, "JPY-TONA")
            .expect("valid cleared JPY spec");
        assert_eq!(spec.csa.vm_params.mta, Money::from((0_i64, Currency::JPY)));
        assert_eq!(
            spec.csa.vm_params.rounding,
            Money::from((1_i64, Currency::JPY))
        );
        assert_eq!(
            spec.csa.im_params.as_ref().expect("cleared IM").threshold,
            Money::from((0_i64, Currency::JPY))
        );
    }

    #[test]
    fn ice_clear_credit_spec() {
        let spec =
            OtcMarginSpec::cleared("ICE", Currency::USD, "USD-OIS").expect("registry should load");
        assert!(spec.is_cleared());
        assert_eq!(spec.ccp(), Some("ICE"));
        assert_eq!(spec.base_currency(), Currency::USD);
    }

    #[test]
    fn csa_thresholds() {
        let spec =
            OtcMarginSpec::cleared("CME", Currency::EUR, "EUR-OIS").expect("registry should load");
        assert_eq!(
            spec.csa.vm_params.threshold,
            Money::from((0_i64, Currency::EUR))
        );
    }

    #[test]
    fn simm_credit_classification_has_explicit_tagged_wire_shape() {
        let spec = OtcMarginSpec::usd_bilateral("USD-OIS")
            .expect("registry should load")
            .with_simm_credit_classification(SimmCreditClassification::Qualifying {
                sector: SimmCreditSector::Financial,
            });

        spec.validate_for_credit()
            .expect("qualifying credit product");
        let json = serde_json::to_value(&spec).expect("serialize spec");
        assert_eq!(
            json["simm_credit_classification"],
            serde_json::json!({"risk_class": "qualifying", "sector": "financial"})
        );
        let roundtrip: OtcMarginSpec = serde_json::from_value(json).expect("deserialize spec");
        assert_eq!(roundtrip, spec);
    }

    #[test]
    fn non_qualifying_classification_does_not_accept_a_sector() {
        let payload = serde_json::json!({
            "risk_class": "non_qualifying",
            "sector": "financial"
        });

        assert!(serde_json::from_value::<SimmCreditClassification>(payload).is_err());
    }

    #[test]
    fn qualifying_classification_requires_a_sector() {
        let payload = serde_json::json!({"risk_class": "qualifying"});

        assert!(serde_json::from_value::<SimmCreditClassification>(payload).is_err());
    }
}
