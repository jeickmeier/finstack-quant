//! Credit Support Annex (CSA) specification.
//!
//! Defines the CSA agreement terms that govern collateral exchange for
//! OTC derivatives under ISDA documentation.

use super::collateral::EligibleCollateralSchedule;
use super::enums::ImMethodology;
use super::thresholds::{ImParameters, VmParameters};
use finstack_quant_core::Result;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::money::Money;
use finstack_quant_core::types::CurveId;

use crate::registry::{embedded_registry, margin_registry_from_config};
use finstack_quant_core::config::FinstackConfig;

/// Credit Support Annex specification (ISDA standard).
///
/// The CSA governs the exchange of collateral between counterparties
/// for OTC derivatives. This specification captures all key commercial
/// terms needed for margin calculation and management.
///
/// # ISDA Documentation
///
/// This type represents terms from:
/// - ISDA 2016 Credit Support Annex for Variation Margin (VM CSA)
/// - ISDA 2018 Credit Support Annex for Initial Margin (IM CSA)
///
/// # References
///
/// - ISDA 2016 VM CSA: `docs/REFERENCES.md#isda-vm-csa-2016`
/// - ISDA 2018 IM CSA: `docs/REFERENCES.md#isda-im-csa-2018`
/// - BCBS-IOSCO uncleared margin framework: `docs/REFERENCES.md#bcbs-iosco-uncleared-margin`
///
/// # Example
///
/// ```
/// use finstack_quant_margin::types::{CsaSpec, VmParameters, ImParameters, EligibleCollateralSchedule, ImMethodology, MarginTenor};
/// use finstack_quant_core::currency::Currency;
/// use finstack_quant_core::money::Money;
///
/// # fn main() -> finstack_quant_core::Result<()> {
/// let csa = CsaSpec {
///     id: "USD-CSA-2024".to_string(),
///     base_currency: Currency::USD,
///     vm_params: VmParameters::regulatory_standard(Currency::USD)?,
///     im_params: Some(ImParameters::for_methodology(finstack_quant_margin::types::ImMethodology::Simm, Currency::USD)?),
///     eligible_collateral: EligibleCollateralSchedule::bcbs_standard()?,
///     collateral_curve_id: "USD-OIS".into(),
///     calendar_id: "usny".into(),
/// };
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CsaSpec {
    /// CSA identifier (e.g., "USD-CSA-STANDARD", "COUNTERPARTY-XYZ-CSA")
    pub id: String,

    /// Base currency for margin calculations.
    ///
    /// All exposures and collateral values are converted to this currency
    /// for netting and comparison with thresholds.
    pub base_currency: Currency,

    /// Contractual business-day calendar for calls and settlements.
    pub calendar_id: String,

    /// Variation margin parameters.
    ///
    /// Governs daily mark-to-market collateral exchange.
    pub vm_params: VmParameters,

    /// Initial margin parameters (optional).
    ///
    /// If None, no IM is exchanged (either not in scope for regulations
    /// or trade is cleared).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub im_params: Option<ImParameters>,

    /// Eligible collateral schedule.
    ///
    /// Defines what collateral types are acceptable and associated haircuts.
    pub eligible_collateral: EligibleCollateralSchedule,

    /// Discount curve ID for collateral valuation.
    ///
    /// Cash collateral is typically discounted at OIS/RFR rates.
    /// This curve should match the CSA's collateral interest rate.
    pub collateral_curve_id: CurveId,
}

impl CsaSpec {
    /// Apply the CSA's allocated IM threshold and MTA to one collateral account.
    ///
    /// # Arguments
    ///
    /// * `gross_initial_margin` - Gross IM summed over this CSA's netting sets,
    ///   in `base_currency` and already calculated for the elected MPOR.
    /// * `current_collateral` - Existing nonnegative one-way IM balance in
    ///   `base_currency`, excluding VM and the opposite party's IM account.
    ///
    /// # Returns
    ///
    /// Target collateral, signed transfer (positive posts), and segregation
    /// requirement, alongside gross IM and the existing collateral balance.
    ///
    /// # Errors
    ///
    /// Rejects a CSA without IM terms, invalid terms, negative/non-finite amounts
    /// or amounts in another currency. No implicit FX conversion is performed.
    pub fn apply_im_terms(
        &self,
        gross_initial_margin: Money,
        current_collateral: Money,
    ) -> Result<super::thresholds::ImCollateralResult> {
        self.validate()?;
        let params = self
            .im_params
            .as_ref()
            .ok_or_else(|| finstack_quant_core::Error::Validation("CSA has no IM terms".into()))?;
        params.apply_collateral_terms(gross_initial_margin, current_collateral)
    }

    /// Create a standard regulatory CSA for USD derivatives, id
    /// `"USD-REGULATORY-CSA"`.
    ///
    /// This represents post-2016 regulatory compliant terms with:
    /// - Zero VM threshold
    /// - Daily margin exchange
    /// - SIMM for IM
    /// - Cash and government bonds as eligible collateral
    ///
    /// # Arguments
    ///
    /// * `collateral_curve_id` - Exact identifier of the discount curve used to
    ///   value USD collateral (the CSA's OIS/RFR curve, e.g. `"USD-OIS"`). No
    ///   curve id is inferred from the currency code.
    ///
    /// # Errors
    ///
    /// Returns an error if the embedded margin registry cannot be loaded or
    /// the resulting spec fails [`CsaSpec::validate`] (for example, an empty
    /// `collateral_curve_id`).
    pub fn usd_regulatory(collateral_curve_id: &str) -> Result<Self> {
        Self::regulatory(
            Currency::USD,
            "USD-REGULATORY-CSA",
            collateral_curve_id,
            None,
        )
    }

    /// Create a standard regulatory CSA for EUR derivatives, id
    /// `"EUR-REGULATORY-CSA"`.
    ///
    /// # Arguments
    ///
    /// * `collateral_curve_id` - Exact identifier of the discount curve used to
    ///   value EUR collateral (the CSA's OIS/RFR curve, e.g. `"EUR-ESTR"`). No
    ///   curve id is inferred from the currency code.
    ///
    /// # Errors
    ///
    /// Returns an error if the embedded margin registry cannot be loaded or
    /// the resulting spec fails [`CsaSpec::validate`] (for example, an empty
    /// `collateral_curve_id`).
    pub fn eur_regulatory(collateral_curve_id: &str) -> Result<Self> {
        Self::regulatory(
            Currency::EUR,
            "EUR-REGULATORY-CSA",
            collateral_curve_id,
            None,
        )
    }

    /// Create a standard regulatory CSA for any currency: zero VM threshold,
    /// daily exchange, SIMM IM, BCBS-IOSCO eligible collateral, and the
    /// currency's default margin calendar.
    ///
    /// When `config` is `Some`, any `"margin.registry.v1"` extension in `config`
    /// overlays the embedded margin registry; when `None`, the embedded defaults
    /// are used directly.
    ///
    /// # Arguments
    ///
    /// * `currency` - Base currency for thresholds, MTA and collateral values.
    /// * `id` - CSA identifier used in margin lookups; must be non-empty.
    /// * `collateral_curve_id` - Discount curve id for collateral valuation
    ///   (typically the currency's OIS/RFR curve, e.g. `"GBP-SONIA"`).
    /// * `config` - Optional configuration whose `"margin.registry.v1"` extension
    ///   overlays the embedded margin registry.
    ///
    /// # Errors
    ///
    /// Returns an error if the registry or overlay cannot be loaded/validated,
    /// the resolved registry has no regulatory terms for `currency`, or the
    /// resulting spec fails [`CsaSpec::validate`] (for example, an empty `id`).
    pub fn regulatory(
        currency: Currency,
        id: &str,
        collateral_curve_id: &str,
        config: Option<&FinstackConfig>,
    ) -> Result<Self> {
        let configured;
        let registry = match config {
            Some(cfg) => {
                configured = margin_registry_from_config(cfg)?;
                &configured
            }
            None => embedded_registry()?,
        };
        let vm_params = registry.defaults.vm_params(currency)?;
        let im_params =
            ImParameters::from_registry_defaults(ImMethodology::Simm, currency, registry)?;
        let eligible_collateral = registry
            .collateral_schedules
            .get("bcbs_standard")
            .cloned()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(
                    "collateral schedule 'bcbs_standard' not found".into(),
                )
            })?;
        let spec = Self {
            id: id.to_string(),
            base_currency: currency,
            calendar_id: super::default_margin_calendar(currency).to_string(),
            vm_params,
            im_params: Some(im_params),
            eligible_collateral,
            collateral_curve_id: CurveId::new(collateral_curve_id),
        };
        spec.validate()?;
        Ok(spec)
    }

    /// Check if this CSA requires initial margin.
    #[must_use]
    pub fn requires_im(&self) -> bool {
        self.im_params.is_some()
    }

    /// Get the VM threshold amount.
    #[must_use]
    pub fn vm_threshold(&self) -> &finstack_quant_core::money::Money {
        &self.vm_params.threshold
    }

    /// Get the IM threshold amount (if IM is required).
    #[must_use]
    pub fn im_threshold(&self) -> Option<&finstack_quant_core::money::Money> {
        self.im_params.as_ref().map(|p| &p.threshold)
    }

    /// Validate CSA identifiers, monetary elections, eligible collateral, and the contractual holiday calendar.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] if VM or IM terms are
    /// negative, cross-currency, or have zero MPOR, if `eligible_collateral`
    /// fails [`EligibleCollateralSchedule::validate`], if `id` or
    /// `collateral_curve_id` is blank, or if `calendar_id` is unregistered.
    pub fn validate(&self) -> Result<()> {
        self.vm_params.validate(self.base_currency)?;
        if let Some(im) = &self.im_params {
            for (name, amount) in [("threshold", im.threshold), ("MTA", im.mta)] {
                if amount.currency() != self.base_currency
                    || amount.amount_decimal().is_sign_negative()
                {
                    return Err(finstack_quant_core::Error::Validation(format!(
                        "IM {name} must be finite, nonnegative and denominated in {}",
                        self.base_currency
                    )));
                }
            }
            if im.mpor_days == 0 {
                return Err(finstack_quant_core::Error::Validation(
                    "IM MPOR must be positive".into(),
                ));
            }
        }
        self.eligible_collateral.validate()?;
        if self.id.trim().is_empty() {
            return Err(finstack_quant_core::Error::Validation(
                "CSA id must not be empty".into(),
            ));
        }
        if finstack_quant_core::dates::calendar_by_id_strict(&self.calendar_id).is_err() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CSA '{}' calendar '{}' is not registered",
                self.id, self.calendar_id
            )));
        }
        if self.collateral_curve_id.as_str().trim().is_empty() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CSA '{}' collateral curve id must not be empty",
                self.id
            )));
        }
        Ok(())
    }
}

/// Author an agreement from explicit collateral, transfer, and scheduling terms.
#[derive(Debug, Clone)]
pub struct CsaSpecBuilder {
    id: String,
    base_currency: Currency,
    collateral_curve_id: CurveId,
    calendar_id: Option<String>,
    vm_params: Option<VmParameters>,
    vm_rounding: Option<Money>,
    im_params: Option<ImParameters>,
    eligible_collateral: Option<EligibleCollateralSchedule>,
}

impl CsaSpecBuilder {
    /// Select the agreement's registered business-day calendar.
    ///
    /// # Arguments
    /// * `calendar_id` - Calendar used by margin calls and cash settlements.
    pub fn calendar_id(mut self, calendar_id: impl Into<String>) -> Self {
        self.calendar_id = Some(calendar_id.into());
        self
    }

    /// Set the agreement's variation-margin terms.
    ///
    /// # Arguments
    /// * `params` - Threshold, minimum transfer, rounding and settlement terms, in the base currency.
    pub fn vm_params(mut self, params: VmParameters) -> Self {
        self.vm_params = Some(params);
        self
    }

    /// Elect the VM threshold and minimum transfer amount.
    ///
    /// # Arguments
    /// * `threshold` - Uncollateralized allowance in the CSA's base currency.
    /// * `mta` - Minimum transfer amount in the same currency.
    ///
    /// Preserves existing rounding, independent amount and scheduling terms.
    /// With no VM terms selected yet, uses the defaults of `VmParameters::with_threshold`.
    pub fn vm_threshold(mut self, threshold: Money, mta: Money) -> Self {
        match self.vm_params.as_mut() {
            Some(previous) => {
                previous.threshold = threshold;
                previous.mta = mta;
            }
            None => self.vm_params = Some(VmParameters::with_threshold(threshold, mta)),
        }
        self
    }

    /// Elect the VM rounding increment applied to each delivery and return amount.
    ///
    /// # Arguments
    /// * `rounding` - Nonnegative increment in the CSA's base currency; zero
    ///   transfers exact amounts. It replaces the rounding of whichever VM
    ///   terms are elected, before or after this call, at [`Self::build`].
    ///
    /// Building without VM terms still fails: rounding alone does not elect them.
    pub fn vm_rounding(mut self, rounding: Money) -> Self {
        self.vm_rounding = Some(rounding);
        self
    }

    /// Elect SIMM terms from the registry for the agreement's base currency.
    ///
    /// # Errors
    /// Returns an error if the registry does not contain eligible SIMM terms.
    pub fn im_simm(self) -> Result<Self> {
        let params = ImParameters::for_methodology(ImMethodology::Simm, self.base_currency)?;
        Ok(self.im_params(Some(params)))
    }

    /// Set or clear the agreement's initial-margin terms.
    ///
    /// # Arguments
    /// * `params` - Elected initial-margin method, thresholds and MPOR, or None when IM is out of scope.
    pub fn im_params(mut self, params: Option<ImParameters>) -> Self {
        self.im_params = params;
        self
    }

    /// Establish the assets the CSA may receive and the applicable haircuts.
    ///
    /// # Arguments
    /// * `schedule` - Contractual collateral eligibility and valuation haircuts.
    pub fn eligible_collateral(mut self, schedule: EligibleCollateralSchedule) -> Self {
        self.eligible_collateral = Some(schedule);
        self
    }

    /// Validate and assemble the agreement.
    ///
    /// # Errors
    /// Rejects missing variation-margin, collateral or calendar terms
    /// and invalid agreement identifiers, money currencies or thresholds.
    pub fn build(self) -> Result<CsaSpec> {
        let required = |field| {
            finstack_quant_core::Error::Validation(format!("CSA builder requires explicit {field}"))
        };
        let spec = CsaSpec {
            id: self.id,
            base_currency: self.base_currency,
            collateral_curve_id: self.collateral_curve_id,
            calendar_id: self.calendar_id.ok_or_else(|| required("calendar_id"))?,
            vm_params: self
                .vm_params
                .map(|mut params| {
                    if let Some(rounding) = self.vm_rounding {
                        params.rounding = rounding;
                    }
                    params
                })
                .ok_or_else(|| required("vm_params"))?,
            im_params: self.im_params,
            eligible_collateral: self
                .eligible_collateral
                .ok_or_else(|| required("eligible_collateral"))?,
        };
        spec.validate()?;
        Ok(spec)
    }
}

impl CsaSpec {
    /// Start an agreement with its identifier, margin currency and collateral discounting basis.
    ///
    /// # Arguments
    /// * `id` - Stable identifier used to match the agreement across trades and collateral accounts.
    /// * `base_currency` - Currency of variation-margin and initial-margin thresholds and transfers.
    /// * `collateral_curve_id` - Exact identifier of the discount curve for collateral valuation.
    pub fn builder(
        id: impl Into<String>,
        base_currency: Currency,
        collateral_curve_id: impl Into<CurveId>,
    ) -> CsaSpecBuilder {
        CsaSpecBuilder {
            id: id.into(),
            base_currency,
            collateral_curve_id: collateral_curve_id.into(),
            calendar_id: None,
            vm_params: None,
            vm_rounding: None,
            im_params: None,
            eligible_collateral: None,
        }
    }

    /// Seed an independent builder from this agreement's complete terms.
    pub fn to_builder(&self) -> CsaSpecBuilder {
        Self::builder(
            self.id.clone(),
            self.base_currency,
            self.collateral_curve_id.clone(),
        )
        .calendar_id(self.calendar_id.clone())
        .vm_params(self.vm_params.clone())
        .im_params(self.im_params.clone())
        .eligible_collateral(self.eligible_collateral.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usd_regulatory_csa() {
        let csa = CsaSpec::usd_regulatory("USD-SOFR-OIS").expect("registry should load");
        assert_eq!(csa.base_currency, Currency::USD);
        assert_eq!(csa.collateral_curve_id.as_str(), "USD-SOFR-OIS");
        assert_eq!(csa.vm_params.threshold, Money::from((0_i64, Currency::USD)));
        assert!(csa.requires_im());
    }

    #[test]
    fn regulatory_presets_reject_an_empty_collateral_curve() {
        for result in [CsaSpec::usd_regulatory(""), CsaSpec::eur_regulatory("  ")] {
            let error = result.expect_err("a preset without a collateral curve must fail");
            assert!(
                matches!(error, finstack_quant_core::Error::Validation(_)),
                "{error}"
            );
        }
    }

    #[test]
    fn regulatory_constructors_return_validated_specs() {
        for id in ["", "   "] {
            let error = CsaSpec::regulatory(Currency::USD, id, "USD-OIS", None)
                .expect_err("an empty or blank CSA id must fail at construction");
            assert!(
                matches!(error, finstack_quant_core::Error::Validation(_))
                    && error.to_string().contains("CSA id must not be empty"),
                "{error}"
            );
        }
    }

    #[test]
    fn eur_regulatory_csa() {
        let csa = CsaSpec::eur_regulatory("EUR-ESTR").expect("registry should load");
        assert_eq!(csa.base_currency, Currency::EUR);
        assert_eq!(csa.collateral_curve_id.as_str(), "EUR-ESTR");
    }

    #[test]
    fn builder_overrides_vm_and_im_terms_in_base_currency() {
        let original = CsaSpec::usd_regulatory("USD-OIS").expect("registry should load");
        let vm = VmParameters {
            threshold: Money::from((300_000_i64, Currency::USD)),
            mta: Money::from((50_000_i64, Currency::USD)),
            independent_amount: Money::from((100_000_i64, Currency::USD)),
            ..original.vm_params
        };
        let im = ImParameters {
            mpor_days: 5,
            threshold: Money::from((1_000_000_i64, Currency::USD)),
            mta: Money::from((0_i64, Currency::USD)),
            ..ImParameters::for_methodology(ImMethodology::Schedule, Currency::USD)
                .expect("registry")
        };
        let csa = original
            .to_builder()
            .vm_params(vm)
            .im_params(Some(im))
            .build()
            .expect("same-currency terms");

        assert_eq!(csa.vm_threshold().amount(), 300_000.0);
        assert_eq!(csa.vm_params.independent_amount.amount(), 100_000.0);
        assert_eq!(csa.vm_params.rounding.amount(), 10_000.0);
        let im = csa.im_params.as_ref().expect("im");
        assert_eq!(im.methodology, ImMethodology::Schedule);
        assert_eq!(im.mpor_days, 5);
        assert!(im.segregated);

        let mismatch = original
            .to_builder()
            .vm_threshold(
                Money::from((1_i64, Currency::EUR)),
                Money::from((0_i64, Currency::USD)),
            )
            .build();
        assert!(mismatch.is_err());
    }

    #[test]
    fn vm_rounding_replaces_the_elected_vm_rounding_in_either_order() {
        let original = CsaSpec::usd_regulatory("USD-OIS").expect("registry should load");
        let zero = Money::from((0_i64, Currency::USD));
        let rounding = Money::from((500_i64, Currency::USD));
        let before = original
            .to_builder()
            .vm_rounding(rounding)
            .vm_threshold(zero, zero)
            .build()
            .expect("rounding then threshold");
        let after = original
            .to_builder()
            .vm_params(VmParameters::with_threshold(zero, zero))
            .vm_rounding(rounding)
            .build()
            .expect("VM terms then rounding");
        let then_full_terms = original
            .to_builder()
            .vm_rounding(rounding)
            .vm_params(VmParameters::with_threshold(zero, zero))
            .build()
            .expect("rounding then full VM terms");
        for csa in [&before, &after, &then_full_terms] {
            assert_eq!(csa.vm_params.rounding, rounding);
            assert_eq!(csa.vm_params.threshold, zero);
            assert_eq!(csa.vm_params.mta, zero);
        }
        assert_eq!(
            before.vm_params.settlement_lag,
            original.vm_params.settlement_lag
        );

        let without_vm = CsaSpec::builder("CSA", Currency::USD, "USD-OIS")
            .calendar_id("weekends_only")
            .eligible_collateral(original.eligible_collateral.clone())
            .vm_rounding(rounding)
            .build()
            .expect_err("rounding alone does not elect VM terms");
        assert!(without_vm.to_string().contains("vm_params"));
        let negative = original
            .to_builder()
            .vm_rounding(Money::from((-1_i64, Currency::USD)))
            .build();
        assert!(negative.is_err());
    }

    #[test]
    fn unmapped_currency_uses_registered_weekends_calendar() {
        let csa = CsaSpec::regulatory(Currency::NZD, "NZD-CSA", "NZD-OIS", None)
            .expect("registry should load");
        assert_eq!(csa.calendar_id, "weekends_only");
        csa.validate().expect("fallback calendar should resolve");
    }

    #[test]
    fn im_builder_preserves_selected_segregation_terms() {
        let original = CsaSpec::usd_regulatory("USD-OIS").expect("registry should load");
        for (methodology, expected) in [
            (ImMethodology::Simm, true),
            (ImMethodology::Schedule, true),
            (ImMethodology::ClearingHouse, false),
            (ImMethodology::Haircut, false),
        ] {
            let registry =
                ImParameters::for_methodology(methodology, Currency::USD).expect("registry");
            assert_eq!(
                registry.segregated, expected,
                "{methodology:?} registry default"
            );
            let elected = original
                .to_builder()
                .im_params(Some(registry.clone()))
                .build()
                .expect("IM terms");
            assert_eq!(
                elected.im_params.expect("im").segregated,
                expected,
                "{methodology:?}"
            );
            let amended = original
                .to_builder()
                .im_params(Some(ImParameters {
                    segregated: !expected,
                    ..registry
                }))
                .build()
                .expect("IM terms");
            assert_eq!(
                amended.im_params.expect("im").segregated,
                !expected,
                "{methodology:?}"
            );
        }
    }

    #[test]
    fn regulatory_jpy_csa_uses_jfsa_umr_scale() {
        let jpy = CsaSpec::regulatory(Currency::JPY, "JPY-CSA", "JPY-TONA", None)
            .expect("JPY regulatory CSA");
        assert_eq!(jpy.calendar_id, "jpto");
        assert_eq!(jpy.vm_params.threshold, Money::from((0_i64, Currency::JPY)));
        assert_eq!(
            jpy.vm_params.mta,
            Money::from((70_000_000_i64, Currency::JPY))
        );
        assert_eq!(
            jpy.vm_params.rounding,
            Money::from((1_000_000_i64, Currency::JPY))
        );
        let im = jpy.im_params.as_ref().expect("SIMM IM");
        assert_eq!(
            im.threshold,
            Money::from((7_000_000_000_i64, Currency::JPY))
        );
        assert_eq!(im.mta, Money::from((0_i64, Currency::JPY)));

        // Non-bilateral IM methodologies keep zero threshold in JPY.
        let cleared_im = ImParameters::for_methodology(ImMethodology::ClearingHouse, Currency::JPY)
            .expect("cleared JPY IM");
        assert_eq!(cleared_im.threshold, Money::from((0_i64, Currency::JPY)));
        let haircut_im = ImParameters::for_methodology(ImMethodology::Haircut, Currency::JPY)
            .expect("haircut JPY IM");
        assert_eq!(haircut_im.threshold, Money::from((0_i64, Currency::JPY)));
    }

    #[test]
    fn csa_validate_enforces_eligible_collateral_bounds() {
        let mut csa = CsaSpec::usd_regulatory("USD-OIS").expect("USD CSA");
        csa.eligible_collateral.eligible[0].haircut = 0.92;
        csa.eligible_collateral.eligible[0].fx_haircut_addon = 0.08;
        csa.validate()
            .expect("boundary combined haircut 0.92 + 0.08 must pass");

        csa.eligible_collateral.eligible[0].haircut = 0.95;
        let err = csa
            .validate()
            .expect_err("combined haircut 0.95 + 0.08 must fail CsaSpec::validate");
        assert!(
            err.to_string().contains("haircut") && err.to_string().contains("fx_haircut_addon")
        );

        csa.eligible_collateral.eligible[0].haircut = 0.0;
        csa.eligible_collateral.eligible[0].concentration_limit = Some(1.05);
        assert!(csa.validate().is_err());

        csa.eligible_collateral.eligible[0].concentration_limit = None;
        csa.eligible_collateral.default_haircut = Some(-0.01);
        assert!(csa.validate().is_err());
    }
}
