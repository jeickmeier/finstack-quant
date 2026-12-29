//! Eligible collateral specifications and haircuts.
//!
//! Defines collateral eligibility criteria and haircut schedules following
//! BCBS-IOSCO standards for non-centrally cleared derivatives and GMRA
//! conventions for repos.

use std::fmt;

use crate::registry::margin_registry_from_config;
use crate::registry::{AssetClassDefault, default_collateral_asset_class, embedded_registry};
use crate::types::serde_validation;
use finstack_quant_core::config::FinstackConfig;
use serde::{Deserialize, Serialize};

/// Collateral asset classes per BCBS-IOSCO standards.
///
/// Asset classes determine baseline haircuts and eligibility criteria.
/// The BCBS-IOSCO framework specifies minimum haircuts by asset class.
///
/// # Reference
///
/// BCBS-IOSCO "Margin requirements for non-centrally cleared derivatives" (2020)
/// Annex A: Standardized haircut schedule `docs/REFERENCES.md#bcbs-iosco-uncleared-margin`
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Default,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum CollateralAssetClass {
    /// Cash in eligible currency
    #[default]
    Cash,
    /// Sovereign government bonds accepted as collateral.
    GovernmentBonds,
    /// Debt issued or guaranteed by eligible agencies.
    AgencyBonds,
    /// Covered bonds meeting the applicable eligibility criteria.
    CoveredBonds,
    /// Investment-grade corporate bonds accepted under the CSA.
    CorporateBonds,
    /// Eligible listed equity collateral.
    Equity,
    /// Eligible gold collateral.
    Gold,
    /// Eligible mutual funds or exchange-traded funds.
    MutualFunds,
}

impl CollateralAssetClass {
    const fn defaults(self) -> AssetClassDefault {
        default_collateral_asset_class(self)
    }

    /// Normalized string identifier for this asset class.
    pub fn as_str(&self) -> &str {
        match self {
            CollateralAssetClass::Cash => "cash",
            CollateralAssetClass::GovernmentBonds => "government_bonds",
            CollateralAssetClass::AgencyBonds => "agency_bonds",
            CollateralAssetClass::CoveredBonds => "covered_bonds",
            CollateralAssetClass::CorporateBonds => "corporate_bonds",
            CollateralAssetClass::Equity => "equity",
            CollateralAssetClass::Gold => "gold",
            CollateralAssetClass::MutualFunds => "mutual_funds",
        }
    }

    /// Get the BCBS-IOSCO standard haircut for this asset class.
    ///
    /// These are baseline haircuts; actual haircuts may vary based on
    /// rating, maturity, and bilateral agreement.
    ///
    /// # Returns
    ///
    /// Haircut as a decimal (e.g., 0.02 = 2%)
    ///
    /// The returned value is the embedded baseline for the asset class, before
    /// maturity, rating, concentration, wrong-way-risk, or bilateral CSA
    /// adjustments.
    ///
    /// # Errors
    ///
    /// Currently infallible; baseline defaults are compiled in from
    /// `collateral_schedules.v1.json`.
    pub fn standard_haircut(&self) -> finstack_quant_core::Result<f64> {
        Ok(self.defaults().standard_haircut)
    }

    /// Get the FX haircut add-on for currency mismatch.
    ///
    /// Per BCBS-IOSCO, an 8% add-on applies when collateral currency
    /// differs from the settlement currency of the derivative.
    ///
    /// The result is a decimal multiplier applied only after the caller has
    /// determined that the currencies differ; this method does not compare
    /// currencies itself.
    ///
    /// # Errors
    ///
    /// Currently infallible; baseline defaults are compiled in from
    /// `collateral_schedules.v1.json`.
    pub fn fx_addon(&self) -> finstack_quant_core::Result<f64> {
        Ok(self.defaults().fx_addon)
    }
}

impl fmt::Display for CollateralAssetClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.as_str())
    }
}

impl std::str::FromStr for CollateralAssetClass {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "cash" => Ok(CollateralAssetClass::Cash),
            "government_bonds" => Ok(CollateralAssetClass::GovernmentBonds),
            "agency_bonds" => Ok(CollateralAssetClass::AgencyBonds),
            "covered_bonds" => Ok(CollateralAssetClass::CoveredBonds),
            "corporate_bonds" => Ok(CollateralAssetClass::CorporateBonds),
            "equity" => Ok(CollateralAssetClass::Equity),
            "gold" => Ok(CollateralAssetClass::Gold),
            "mutual_funds" => Ok(CollateralAssetClass::MutualFunds),
            other => Err(format!("Unknown collateral asset class: {other}")),
        }
    }
}

/// Maturity constraints for eligible collateral.
///
/// Some CSAs restrict collateral based on remaining maturity to limit
/// duration risk in the collateral portfolio.
#[derive(Debug, Clone, PartialEq, Default, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct MaturityConstraints {
    /// Minimum remaining years to maturity (if any)
    #[schemars(default, range(min = 0.0))]
    pub min_remaining_years: Option<f64>,
    /// Maximum remaining years to maturity (if any)
    #[schemars(default, range(min = 0.0))]
    pub max_remaining_years: Option<f64>,
}

impl Serialize for MaturityConstraints {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        #[derive(Serialize)]
        struct Wire {
            min_remaining_years: Option<f64>,
            max_remaining_years: Option<f64>,
        }

        self.validate().map_err(serde::ser::Error::custom)?;
        Wire {
            min_remaining_years: self.min_remaining_years,
            max_remaining_years: self.max_remaining_years,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for MaturityConstraints {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Wire {
            #[serde(default)]
            min_remaining_years: Option<f64>,
            #[serde(default)]
            max_remaining_years: Option<f64>,
        }

        let wire = Wire::deserialize(deserializer)?;
        let constraints = Self {
            min_remaining_years: wire.min_remaining_years,
            max_remaining_years: wire.max_remaining_years,
        };
        constraints.validate().map_err(serde::de::Error::custom)?;
        Ok(constraints)
    }
}

impl MaturityConstraints {
    /// Create validated maturity bounds from optional minimum and maximum remaining years.
    ///
    /// # Arguments
    ///
    /// * `min_remaining_years` - Optional inclusive lower bound on remaining maturity in years (finite and non-negative).
    /// * `max_remaining_years` - Optional inclusive upper bound on remaining maturity in years (finite and non-negative).
    ///
    /// # Errors
    ///
    /// Returns a validation error if either bound is non-finite or negative, or
    /// if `min_remaining_years > max_remaining_years`.
    pub fn new(
        min_remaining_years: Option<f64>,
        max_remaining_years: Option<f64>,
    ) -> finstack_quant_core::Result<Self> {
        let constraints = Self {
            min_remaining_years,
            max_remaining_years,
        };
        constraints.validate()?;
        Ok(constraints)
    }

    /// Create constraints with maximum maturity only.
    ///
    /// # Arguments
    ///
    /// * `years` - Maximum permitted remaining maturity in years (finite and non-negative).
    ///
    /// # Errors
    ///
    /// Returns a validation error if `years` is negative or non-finite.
    pub fn max_maturity(years: f64) -> finstack_quant_core::Result<Self> {
        Self::new(None, Some(years))
    }

    /// Validate that bounds are finite, non-negative, and ordered (`min <= max`).
    ///
    /// # Errors
    ///
    /// Returns a validation error naming `min_remaining_years` or
    /// `max_remaining_years` when a bound is negative, non-finite, or inverted.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        if let Some(min) = self.min_remaining_years
            && (!min.is_finite() || min < 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(
                "min_remaining_years must be finite and at least 0".into(),
            ));
        }
        if let Some(max) = self.max_remaining_years
            && (!max.is_finite() || max < 0.0)
        {
            return Err(finstack_quant_core::Error::Validation(
                "max_remaining_years must be finite and at least 0".into(),
            ));
        }
        if let (Some(min), Some(max)) = (self.min_remaining_years, self.max_remaining_years)
            && min > max
        {
            return Err(finstack_quant_core::Error::Validation(format!(
                "min_remaining_years ({min}) must not exceed max_remaining_years ({max})"
            )));
        }
        Ok(())
    }

    /// Check if a given remaining maturity satisfies the constraints.
    ///
    /// Returns `false` if `remaining_years` is negative or non-finite, or if the
    /// stored constraints themselves fail [`Self::validate`].
    ///
    /// Boundary comparisons use a small tolerance (~1.4 minutes of a
    /// year) to avoid IEEE 754 rounding error rejecting an instrument
    /// that exactly matches the registry boundary. The tolerance is
    /// tight enough that daily-bucketed schedules (the typical case)
    /// never see boundary leak: 2.7e-6 years × 365 days/year ≈ 0.001
    /// days = ~1.4 minutes.
    ///
    /// # Arguments
    ///
    /// * `remaining_years` - Collateral asset's remaining time to maturity in years.
    #[must_use]
    pub fn is_satisfied(&self, remaining_years: f64) -> bool {
        // 2.7e-6 years ≈ 1.4 minutes — well below any operational
        // boundary used in eligibility schedules, comfortably above
        // f64 round-trip error from `time::Duration` ↔ year fractions.
        const TOLERANCE_YEARS: f64 = 2.7e-6;
        if !remaining_years.is_finite() || remaining_years < 0.0 || self.validate().is_err() {
            return false;
        }
        if let Some(min) = self.min_remaining_years
            && remaining_years < min - TOLERANCE_YEARS
        {
            return false;
        }
        if let Some(max) = self.max_remaining_years
            && remaining_years > max + TOLERANCE_YEARS
        {
            return false;
        }
        true
    }
}

fn combined_haircut_exceeds_one(haircut: f64, fx_haircut_addon: f64) -> bool {
    if (haircut >= 1.0 && fx_haircut_addon > 0.0) || (fx_haircut_addon >= 1.0 && haircut > 0.0) {
        return true;
    }
    let one = finstack_quant_core::money::Money::from((
        1_i64,
        finstack_quant_core::currency::Currency::USD,
    ))
    .amount_decimal();
    match (
        finstack_quant_core::decimal::f64_to_decimal(haircut),
        finstack_quant_core::decimal::f64_to_decimal(fx_haircut_addon),
    ) {
        (Ok(base), Ok(addon)) => base + addon > one,
        (Ok(base), Err(_)) => {
            fx_haircut_addon > finstack_quant_core::decimal::decimal_to_f64_nearest(one - base)
        }
        (Err(_), Ok(addon)) => {
            haircut > finstack_quant_core::decimal::decimal_to_f64_nearest(one - addon)
        }
        (Err(_), Err(_)) => false,
    }
}

/// Single collateral eligibility entry.
///
/// Defines eligibility criteria and haircut for a specific type of collateral.
#[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
#[schemars(with = "CollateralEligibilityWire")]
pub struct CollateralEligibility {
    /// Asset class
    pub asset_class: CollateralAssetClass,

    /// Minimum credit rating requirement (e.g., "A-", "BBB")
    ///
    /// If None, no rating constraint applies.
    pub min_rating: Option<String>,

    /// Remaining maturity constraints
    pub maturity_constraints: Option<MaturityConstraints>,

    /// Haircut as decimal (e.g., 0.02 = 2%)
    pub haircut: f64,

    /// Additional FX haircut for currency mismatch (decimal)
    ///
    /// Applied when collateral currency differs from settlement currency.
    pub fx_haircut_addon: f64,

    /// Concentration limit as fraction of total collateral (optional)
    ///
    /// E.g., 0.30 means max 30% of collateral can be this type.
    pub concentration_limit: Option<f64>,
}

/// Single collateral eligibility entry.
///
/// Defines eligibility criteria and haircut for a specific type of collateral.
#[derive(Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "CollateralEligibility")]
struct CollateralEligibilityWire {
    /// Asset class
    asset_class: CollateralAssetClass,

    /// Minimum credit rating requirement (e.g., "A-", "BBB")
    ///
    /// If None, no rating constraint applies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    min_rating: Option<String>,

    /// Remaining maturity constraints
    #[serde(default, skip_serializing_if = "Option::is_none")]
    maturity_constraints: Option<MaturityConstraints>,

    /// Haircut as decimal (e.g., 0.02 = 2%)
    #[schemars(range(min = 0.0, max = 1.0))]
    haircut: f64,

    /// Additional FX haircut for currency mismatch (decimal)
    ///
    /// Applied when collateral currency differs from settlement currency.
    #[serde(default)]
    #[schemars(range(min = 0.0, max = 1.0))]
    fx_haircut_addon: f64,

    /// Concentration limit as fraction of total collateral (optional)
    ///
    /// E.g., 0.30 means max 30% of collateral can be this type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(range(min = 0.0, max = 1.0))]
    concentration_limit: Option<f64>,
}

impl Serialize for CollateralEligibility {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        self.validate().map_err(serde::ser::Error::custom)?;
        CollateralEligibilityWire {
            asset_class: self.asset_class,
            min_rating: self.min_rating.clone(),
            maturity_constraints: self.maturity_constraints.clone(),
            haircut: self.haircut,
            fx_haircut_addon: self.fx_haircut_addon,
            concentration_limit: self.concentration_limit,
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for CollateralEligibility {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let wire = CollateralEligibilityWire::deserialize(deserializer)?;
        let eligibility = Self {
            asset_class: wire.asset_class,
            min_rating: wire.min_rating,
            maturity_constraints: wire.maturity_constraints,
            haircut: wire.haircut,
            fx_haircut_addon: wire.fx_haircut_addon,
            concentration_limit: wire.concentration_limit,
        };
        eligibility.validate().map_err(serde::de::Error::custom)?;
        Ok(eligibility)
    }
}

impl CollateralEligibility {
    /// Validate haircuts, combined FX add-on bound, concentration limit, and maturity bounds.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] if `haircut` or
    /// `fx_haircut_addon` is non-finite or outside `[0.0, 1.0]`, if
    /// `haircut + fx_haircut_addon > 1.0`, if `concentration_limit` is
    /// non-finite or outside `[0.0, 1.0]`, or if `maturity_constraints` fails
    /// [`MaturityConstraints::validate`].
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        use finstack_quant_core::validation::validate_f64_unit_interval;

        validate_f64_unit_interval(self.haircut, "haircut")?;
        validate_f64_unit_interval(self.fx_haircut_addon, "fx_haircut_addon")?;
        if combined_haircut_exceeds_one(self.haircut, self.fx_haircut_addon) {
            return Err(finstack_quant_core::Error::Validation(format!(
                "combined haircut (haircut {} + fx_haircut_addon {}) must not exceed 1.0",
                self.haircut, self.fx_haircut_addon
            )));
        }
        if let Some(limit) = self.concentration_limit {
            validate_f64_unit_interval(limit, "concentration_limit")?;
        }
        if let Some(constraints) = &self.maturity_constraints {
            constraints.validate()?;
        }
        Ok(())
    }

    /// Create a cash eligibility entry.
    #[must_use]
    pub fn cash() -> Self {
        let defaults = CollateralAssetClass::Cash.defaults();
        Self {
            asset_class: CollateralAssetClass::Cash,
            min_rating: None,
            maturity_constraints: None,
            haircut: defaults.standard_haircut,
            fx_haircut_addon: defaults.fx_addon,
            concentration_limit: None,
        }
    }

    /// Create a government bonds eligibility entry with standard BCBS FX add-on.
    ///
    /// # Arguments
    ///
    /// * `haircut` - Base valuation haircut as a decimal fraction in `[0.0, 1.0]` such that `haircut + fx_haircut_addon <= 1.0`.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] if `haircut` is
    /// non-finite, outside `[0.0, 1.0]`, or exceeds `1.0` when combined with
    /// the standard FX haircut add-on.
    pub fn government_bonds(haircut: f64) -> finstack_quant_core::Result<Self> {
        let defaults = CollateralAssetClass::GovernmentBonds.defaults();
        let entry = Self {
            asset_class: CollateralAssetClass::GovernmentBonds,
            min_rating: Some("A-".to_string()),
            maturity_constraints: None,
            haircut,
            fx_haircut_addon: defaults.fx_addon,
            concentration_limit: None,
        };
        entry.validate()?;
        Ok(entry)
    }

    /// Create a corporate bonds eligibility entry.
    ///
    /// # Arguments
    ///
    /// * `haircut` - Base valuation haircut as a decimal fraction in `[0.0, 1.0]` such that `haircut + fx_haircut_addon <= 1.0`.
    /// * `min_rating` - Minimum accepted credit rating string (for example, `"BBB"` or `"A-"`).
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] if `haircut` is
    /// non-finite, outside `[0.0, 1.0]`, or exceeds `1.0` when combined with
    /// the standard FX haircut add-on.
    pub fn corporate_bonds(haircut: f64, min_rating: &str) -> finstack_quant_core::Result<Self> {
        let defaults = CollateralAssetClass::CorporateBonds.defaults();
        let entry = Self {
            asset_class: CollateralAssetClass::CorporateBonds,
            min_rating: Some(min_rating.to_string()),
            maturity_constraints: None,
            haircut,
            fx_haircut_addon: defaults.fx_addon,
            concentration_limit: defaults.concentration_limit,
        };
        entry.validate()?;
        Ok(entry)
    }

    /// Calculate total haircut including FX add-on if applicable.
    ///
    /// # Arguments
    ///
    /// * `currency_mismatch` - Whether posted collateral currency differs from exposure currency; adds `fx_haircut_addon` when `true`.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] if this entry fails
    /// [`Self::validate`] (for example, `haircut + fx_haircut_addon > 1.0`).
    pub fn total_haircut(&self, currency_mismatch: bool) -> finstack_quant_core::Result<f64> {
        self.validate()?;
        Ok(if currency_mismatch {
            (self.haircut + self.fx_haircut_addon).min(1.0)
        } else {
            self.haircut
        })
    }
}

#[cfg(test)]
mod collateral_maturity_tests {
    use super::*;

    #[test]
    fn treasury_haircut_uses_remaining_maturity_bucket() {
        let schedule =
            EligibleCollateralSchedule::bcbs_standard().expect("registry schedule should load");

        assert_eq!(
            schedule.haircut_for_maturity(&CollateralAssetClass::GovernmentBonds, 0.5),
            Some(0.005)
        );
        assert_eq!(
            schedule.haircut_for_maturity(&CollateralAssetClass::GovernmentBonds, 3.0),
            Some(0.02)
        );
        assert_eq!(
            schedule.haircut_for_maturity(&CollateralAssetClass::GovernmentBonds, 30.0),
            Some(0.04)
        );
    }
}

/// Eligible collateral schedule with haircuts.
///
/// Defines the complete set of collateral types accepted under a CSA
/// or margin agreement, along with associated haircuts and constraints.
///
/// # Example
///
/// ```
/// use finstack_quant_margin::types::{CollateralEligibility, EligibleCollateralSchedule};
///
/// // Start from a standard schedule (BCBS-IOSCO compliant)
/// let schedule = EligibleCollateralSchedule::bcbs_standard()?;
/// # let _ = schedule;
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EligibleCollateralSchedule {
    /// List of eligible collateral types with haircuts
    pub eligible: Vec<CollateralEligibility>,

    /// Default haircut for unlisted collateral (if accepted)
    ///
    /// If None, only explicitly listed collateral types are accepted.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "serde_validation::default_haircut::deserialize",
        serialize_with = "serde_validation::default_haircut::serialize"
    )]
    #[schemars(range(min = 0.0, max = 1.0))]
    pub default_haircut: Option<f64>,
}

impl Default for EligibleCollateralSchedule {
    fn default() -> Self {
        Self {
            eligible: vec![CollateralEligibility::cash()],
            default_haircut: None,
        }
    }
}

impl EligibleCollateralSchedule {
    /// Validate the optional default haircut and every eligibility entry in this schedule.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] if `default_haircut`
    /// is non-finite or outside `[0.0, 1.0]`, or if any entry in `eligible`
    /// fails [`CollateralEligibility::validate`].
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        if let Some(default_haircut) = self.default_haircut {
            finstack_quant_core::validation::validate_f64_unit_interval(
                default_haircut,
                "default_haircut",
            )?;
        }
        for entry in &self.eligible {
            entry.validate()?;
        }
        Ok(())
    }

    fn from_embedded_registry(schedule_id: &str) -> finstack_quant_core::Result<Self> {
        let registry = embedded_registry()?;
        registry
            .collateral_schedules
            .get(schedule_id)
            .cloned()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "collateral schedule '{schedule_id}' not found in registry"
                ))
            })
    }

    /// Create a schedule accepting only cash.
    ///
    /// # Errors
    ///
    /// Returns an error if the embedded margin registry cannot be loaded.
    pub fn cash_only() -> finstack_quant_core::Result<Self> {
        Self::from_embedded_registry("cash_only")
    }

    /// Create a standard BCBS-IOSCO compliant schedule.
    ///
    /// Includes cash and government bonds with standard haircuts.
    ///
    /// # Errors
    ///
    /// Returns an error if the embedded margin registry cannot be loaded.
    pub fn bcbs_standard() -> finstack_quant_core::Result<Self> {
        Self::from_embedded_registry("bcbs_standard")
    }

    /// Create a standard repo collateral schedule (US Treasuries).
    ///
    /// # Errors
    ///
    /// Returns an error if the embedded margin registry cannot be loaded.
    pub fn us_treasuries() -> finstack_quant_core::Result<Self> {
        Self::from_embedded_registry("us_treasuries")
    }

    /// Load a named schedule from a provided config (with overrides).
    ///
    /// Configured registry overrides take precedence over the embedded margin
    /// registry. The returned schedule is cloned from the registry, so later
    /// changes to `cfg` do not mutate it.
    ///
    /// # Arguments
    ///
    /// * `cfg` - Config whose `margin.registry.v1` extension (if any) overlays
    ///   the embedded margin registry.
    /// * `schedule_id` - Registry id of the collateral schedule, for example
    ///   `"bcbs_standard"`, `"cash_only"` or `"us_treasuries"`.
    ///
    /// # Errors
    ///
    /// Returns an error if registry configuration cannot be parsed or validated,
    /// or `schedule_id` does not name a configured or embedded schedule.
    pub fn from_finstack_config(
        cfg: &FinstackConfig,
        schedule_id: &str,
    ) -> finstack_quant_core::Result<Self> {
        let registry = margin_registry_from_config(cfg)?;
        registry
            .collateral_schedules
            .get(schedule_id)
            .cloned()
            .ok_or_else(|| {
                finstack_quant_core::Error::Validation(format!(
                    "collateral schedule '{schedule_id}' not found"
                ))
            })
    }

    /// Find the applicable haircut for a given asset class.
    ///
    /// Returns the first matching eligibility entry's haircut, or the default
    /// haircut if no specific match is found.
    ///
    /// # Arguments
    ///
    /// * `asset_class` - Collateral asset class matched against `self.eligible`
    ///   in agreement order, falling back to `self.default_haircut` if no entry
    ///   matches.
    #[must_use]
    pub fn haircut_for(&self, asset_class: &CollateralAssetClass) -> Option<f64> {
        self.eligible
            .iter()
            .find(|e| &e.asset_class == asset_class)
            .map(|e| e.haircut)
            .or(self.default_haircut)
    }

    /// Find the applicable haircut for a given asset class and remaining maturity.
    ///
    /// Entries with maturity constraints are matched against `remaining_years`;
    /// unconstrained entries for the asset class remain eligible. Returns the
    /// schedule default only when no explicit entry for the asset class matches.
    /// Returns `None` if `remaining_years` is negative or non-finite.
    ///
    /// # Arguments
    ///
    /// * `asset_class` - Collateral asset class to look up in the schedule.
    /// * `remaining_years` - Collateral asset's remaining maturity in years (must be finite and non-negative).
    #[must_use]
    pub fn haircut_for_maturity(
        &self,
        asset_class: &CollateralAssetClass,
        remaining_years: f64,
    ) -> Option<f64> {
        if !remaining_years.is_finite() || remaining_years < 0.0 {
            return None;
        }
        self.eligible
            .iter()
            .find(|e| {
                &e.asset_class == asset_class
                    && e.maturity_constraints
                        .as_ref()
                        .is_none_or(|c| c.is_satisfied(remaining_years))
            })
            .map(|e| e.haircut)
            .or(self.default_haircut)
    }

    /// Check if an asset class is eligible.
    ///
    /// # Arguments
    ///
    /// * `asset_class` - Collateral asset class checked against `self.eligible`
    ///   or the presence of `self.default_haircut`.
    #[must_use]
    pub fn is_eligible(&self, asset_class: &CollateralAssetClass) -> bool {
        self.eligible.iter().any(|e| &e.asset_class == asset_class)
            || self.default_haircut.is_some()
    }

    /// Validate a proposed collateral portfolio against concentration limits.
    ///
    /// Allocations for the same asset class are aggregated in canonical order
    /// before computing portfolio fractions, and every matching entry in
    /// `self.eligible` that carries a `concentration_limit` is checked in
    /// agreement order. Exact equality (`fraction == limit`) passes.
    ///
    /// # Arguments
    ///
    /// * `allocations` - Pairs of `(asset_class, amount)` in one common currency;
    ///   every amount must be finite and non-negative.
    ///
    /// # Errors
    ///
    /// Returns a validation error if any allocation amount is negative or
    /// non-finite, if any schedule entry has a `concentration_limit` outside
    /// `[0, 1]`, or if summation overflows.
    pub fn check_concentration_limits(
        &self,
        allocations: &[(CollateralAssetClass, f64)],
    ) -> finstack_quant_core::Result<Vec<ConcentrationBreach>> {
        use crate::aggregation::canonical_scaled_sum;
        use finstack_quant_core::math::summation::scaled_sum;
        use finstack_quant_core::validation::validate_f64_unit_interval;
        use std::collections::BTreeMap;

        for entry in &self.eligible {
            if let Some(limit) = entry.concentration_limit {
                validate_f64_unit_interval(limit, "concentration_limit")?;
            }
        }

        let mut by_class: BTreeMap<CollateralAssetClass, Vec<f64>> = BTreeMap::new();
        for &(asset_class, amount) in allocations {
            if !amount.is_finite() || amount < 0.0 {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "collateral allocation for {asset_class} must be finite and non-negative, got {amount}"
                )));
            }
            by_class.entry(asset_class).or_default().push(amount);
        }

        let mut class_totals = BTreeMap::new();
        let mut class_total_values = Vec::with_capacity(by_class.len());
        for (asset_class, mut amounts) in by_class {
            let sum = canonical_scaled_sum(&mut amounts).map_err(|_| {
                finstack_quant_core::Error::Validation(format!(
                    "collateral allocation sum for {asset_class} overflows finite range"
                ))
            })?;
            if !sum.is_finite() {
                return Err(finstack_quant_core::Error::Validation(format!(
                    "collateral allocation sum for {asset_class} overflows finite range"
                )));
            }
            class_total_values.push(sum);
            class_totals.insert(asset_class, sum);
        }

        let total = scaled_sum(&class_total_values).map_err(|_| {
            finstack_quant_core::Error::Validation(
                "total collateral allocation sum overflows finite range".to_string(),
            )
        })?;
        if !total.is_finite() {
            return Err(finstack_quant_core::Error::Validation(
                "total collateral allocation sum overflows finite range".to_string(),
            ));
        }
        if total == 0.0 {
            return Ok(Vec::new());
        }

        let mut breaches = Vec::new();
        for entry in &self.eligible {
            if let Some(limit) = entry.concentration_limit
                && let Some(&class_amount) = class_totals.get(&entry.asset_class)
            {
                let fraction = class_amount / total;
                if fraction > limit {
                    breaches.push(ConcentrationBreach {
                        asset_class: entry.asset_class,
                        fraction,
                        limit,
                        excess: fraction - limit,
                    });
                }
            }
        }
        Ok(breaches)
    }
}

/// A breach of a collateral concentration limit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ConcentrationBreach {
    /// Asset class that breached
    pub asset_class: CollateralAssetClass,
    /// Actual fraction of total collateral
    pub fraction: f64,
    /// Allowed concentration limit
    pub limit: f64,
    /// Excess fraction above limit
    pub excess: f64,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collateral_asset_class_haircuts() {
        assert_eq!(
            CollateralAssetClass::Cash
                .standard_haircut()
                .expect("standard class should have haircut"),
            0.0
        );
        assert_eq!(
            CollateralAssetClass::Equity
                .standard_haircut()
                .expect("standard class should have haircut"),
            0.15
        );
        assert_eq!(
            CollateralAssetClass::Gold
                .standard_haircut()
                .expect("standard class should have haircut"),
            0.15
        );
    }

    #[test]
    fn maturity_constraints_work() {
        let constraints = MaturityConstraints {
            min_remaining_years: Some(1.0),
            max_remaining_years: Some(5.0),
        };
        assert!(!constraints.is_satisfied(0.5)); // Too short
        assert!(constraints.is_satisfied(2.0)); // Within range
        assert!(!constraints.is_satisfied(6.0)); // Too long
    }

    #[test]
    fn total_haircut_includes_fx_addon() {
        let eligibility = CollateralEligibility::government_bonds(0.02).expect("valid haircut");
        assert_eq!(eligibility.total_haircut(false).expect("valid base"), 0.02);
        assert_eq!(
            eligibility.total_haircut(true).expect("valid combined"),
            0.10
        ); // 0.02 + 0.08
    }

    #[test]
    fn combined_haircut_bounds_enforced_across_constructors_serde_and_schedule_validate() {
        // Exact boundary 0.92 + 0.08 = 1.00 is accepted.
        let boundary = CollateralEligibility::government_bonds(0.92).expect("0.92 + 0.08 ok");
        assert_eq!(boundary.total_haircut(true).expect("boundary"), 1.0);
        let wire = serde_json::to_value(&boundary).expect("serialize boundary");
        let back: CollateralEligibility =
            serde_json::from_value(wire).expect("deserialize boundary");
        assert_eq!(back, boundary);

        // 0.95 + 0.08 = 1.03 > 1.0 rejected by constructors, validate, total_haircut, and serde.
        let err =
            CollateralEligibility::government_bonds(0.95).expect_err("0.95 + 0.08 > 1.0 must fail");
        assert!(
            err.to_string().contains("haircut") && err.to_string().contains("fx_haircut_addon")
        );
        assert!(CollateralEligibility::corporate_bonds(0.95, "BBB").is_err());

        let invalid = CollateralEligibility {
            asset_class: CollateralAssetClass::GovernmentBonds,
            min_rating: None,
            maturity_constraints: None,
            haircut: 0.95,
            fx_haircut_addon: 0.08,
            concentration_limit: None,
        };
        assert!(invalid.validate().is_err());
        assert!(invalid.total_haircut(false).is_err());
        assert!(invalid.total_haircut(true).is_err());
        assert!(serde_json::to_value(&invalid).is_err());
        let invalid_json = serde_json::json!({
            "asset_class": "government_bonds",
            "haircut": 0.95,
            "fx_haircut_addon": 0.08
        });
        assert!(serde_json::from_value::<CollateralEligibility>(invalid_json).is_err());

        // Sub-ULP overshoot 1.0 + 1e-17 > 1.0 must also be rejected.
        let tiny_overshoot = CollateralEligibility {
            asset_class: CollateralAssetClass::Cash,
            min_rating: None,
            maturity_constraints: None,
            haircut: 1.0,
            fx_haircut_addon: 1e-17,
            concentration_limit: None,
        };
        assert!(tiny_overshoot.validate().is_err());
        assert!(serde_json::to_value(&tiny_overshoot).is_err());

        let schedule = EligibleCollateralSchedule {
            eligible: vec![invalid],
            default_haircut: None,
        };
        assert!(schedule.validate().is_err());

        let bad_default = EligibleCollateralSchedule {
            eligible: vec![CollateralEligibility::cash()],
            default_haircut: Some(1.01),
        };
        assert!(bad_default.validate().is_err());
    }

    #[test]
    fn combined_haircut_validation_is_monotonic_for_scale_over_28_operands() {
        let base_csa = crate::types::CsaSpec::usd_regulatory("USD-OIS")
            .expect("USD regulatory CSA should load");

        let rejected_pairs: [(&str, f64, f64); 6] = [
            ("1-2^-53 + f64::EPSILON", 0.9999999999999999, f64::EPSILON),
            (
                "f64::EPSILON + 1-2^-53 (swapped)",
                f64::EPSILON,
                0.9999999999999999,
            ),
            (
                "1-2^-53 + 1.5000000000000002e-16",
                0.9999999999999999,
                1.5000000000000002e-16,
            ),
            (
                "1-2^-52 + 3*2^-53",
                1.0 - 2.0_f64.powi(-52),
                3.0 * 2.0_f64.powi(-53),
            ),
            (
                "1-2^-44 + (2^-44 + 2^-53)",
                1.0 - 2.0_f64.powi(-44),
                2.0_f64.powi(-44) + 2.0_f64.powi(-53),
            ),
            (
                "1-2^-53 + nextafter(2^-53, +inf)",
                0.9999999999999999,
                1.1102230246251568e-16,
            ),
        ];

        for (label, haircut, fx_haircut_addon) in rejected_pairs {
            let entry = CollateralEligibility {
                asset_class: CollateralAssetClass::GovernmentBonds,
                min_rating: None,
                maturity_constraints: None,
                haircut,
                fx_haircut_addon,
                concentration_limit: None,
            };
            assert!(entry.validate().is_err(), "{label}: validate must reject");
            assert!(
                entry.total_haircut(true).is_err(),
                "{label}: total_haircut(true) must reject"
            );
            assert!(
                serde_json::to_value(&entry).is_err(),
                "{label}: serde serialize must reject"
            );
            let wire_json = serde_json::json!({
                "asset_class": "government_bonds",
                "haircut": haircut,
                "fx_haircut_addon": fx_haircut_addon,
            });
            assert!(
                serde_json::from_value::<CollateralEligibility>(wire_json).is_err(),
                "{label}: serde deserialize must reject"
            );

            let schedule = EligibleCollateralSchedule {
                eligible: vec![entry],
                default_haircut: None,
            };
            assert!(
                schedule.validate().is_err(),
                "{label}: EligibleCollateralSchedule::validate must reject"
            );

            let mut csa = base_csa.clone();
            csa.eligible_collateral = schedule;
            assert!(
                csa.validate().is_err(),
                "{label}: CsaSpec::validate must reject"
            );
        }

        let accepted_pairs: [(&str, f64, f64); 4] = [
            ("1-2^-53 + 1e-16", 0.9999999999999999, 1e-16),
            (
                "1-2^-53 + 9.999999999999999e-17",
                0.9999999999999999,
                9.999999999999999e-17,
            ),
            ("0.5 + 1e-30", 0.5, 1e-30),
            ("1e-30 + 1e-30", 1e-30, 1e-30),
        ];

        for (label, haircut, fx_haircut_addon) in accepted_pairs {
            let entry = CollateralEligibility {
                asset_class: CollateralAssetClass::GovernmentBonds,
                min_rating: None,
                maturity_constraints: None,
                haircut,
                fx_haircut_addon,
                concentration_limit: None,
            };
            assert!(entry.validate().is_ok(), "{label}: validate must accept");
            let total = entry
                .total_haircut(true)
                .expect("accepted pair must compute total_haircut");
            assert!(total <= 1.0, "{label}: total_haircut must not exceed 1.0");
            let wire = serde_json::to_value(&entry).expect("accepted pair must serialize");
            let back: CollateralEligibility =
                serde_json::from_value(wire).expect("accepted pair must deserialize");
            assert_eq!(back, entry, "{label}: serde roundtrip");

            let schedule = EligibleCollateralSchedule {
                eligible: vec![entry],
                default_haircut: None,
            };
            assert!(
                schedule.validate().is_ok(),
                "{label}: EligibleCollateralSchedule::validate must accept"
            );

            let mut csa = base_csa.clone();
            csa.eligible_collateral = schedule;
            assert!(
                csa.validate().is_ok(),
                "{label}: CsaSpec::validate must accept"
            );
        }
    }

    #[test]
    fn schedule_finds_haircut() {
        let schedule = EligibleCollateralSchedule::cash_only().expect("registry should load");
        assert_eq!(schedule.haircut_for(&CollateralAssetClass::Cash), Some(0.0));
        assert_eq!(schedule.haircut_for(&CollateralAssetClass::Equity), None);
    }

    #[test]
    fn bcbs_standard_schedule() {
        let schedule = EligibleCollateralSchedule::bcbs_standard().expect("registry should load");
        assert!(schedule.is_eligible(&CollateralAssetClass::Cash));
        assert!(schedule.is_eligible(&CollateralAssetClass::GovernmentBonds));
        assert!(!schedule.is_eligible(&CollateralAssetClass::Equity));
    }

    #[test]
    fn concentration_limit_no_breach() {
        let schedule = EligibleCollateralSchedule {
            eligible: vec![
                CollateralEligibility::cash(),
                CollateralEligibility::corporate_bonds(0.04, "BBB").expect("valid haircut"),
            ],
            default_haircut: None,
        };

        let allocations = vec![
            (CollateralAssetClass::Cash, 80.0),
            (CollateralAssetClass::CorporateBonds, 20.0),
        ];
        let breaches = schedule
            .check_concentration_limits(&allocations)
            .expect("valid allocations");
        assert!(breaches.is_empty());
    }

    #[test]
    fn concentration_limit_breach() {
        let schedule = EligibleCollateralSchedule {
            eligible: vec![
                CollateralEligibility::cash(),
                CollateralEligibility::corporate_bonds(0.04, "BBB").expect("valid haircut"),
            ],
            default_haircut: None,
        };

        let allocations = vec![
            (CollateralAssetClass::Cash, 60.0),
            (CollateralAssetClass::CorporateBonds, 40.0),
        ];
        let breaches = schedule
            .check_concentration_limits(&allocations)
            .expect("valid allocations");
        assert_eq!(breaches.len(), 1);
        assert_eq!(
            breaches[0].asset_class,
            CollateralAssetClass::CorporateBonds
        );
        assert!((breaches[0].fraction - 0.40).abs() < 1e-12);
        assert!((breaches[0].limit - 0.30).abs() < 1e-12);
    }

    #[test]
    fn concentration_limit_aggregates_split_lots_and_preserves_exact_equality() {
        let schedule = EligibleCollateralSchedule {
            eligible: vec![
                CollateralEligibility::cash(),
                CollateralEligibility::corporate_bonds(0.04, "BBB").expect("valid haircut"),
            ],
            default_haircut: None,
        };

        // Split lots totaling 50% breach the 30% corporate bond cap.
        let split_breach = schedule
            .check_concentration_limits(&[
                (CollateralAssetClass::CorporateBonds, 25.0),
                (CollateralAssetClass::Cash, 50.0),
                (CollateralAssetClass::CorporateBonds, 25.0),
            ])
            .expect("valid split lots");
        assert_eq!(split_breach.len(), 1);
        assert!((split_breach[0].fraction - 0.50).abs() < 1e-12);
        assert!((split_breach[0].excess - 0.20).abs() < 1e-12);

        // Permutation invariance across input tuple orders.
        let permuted = schedule
            .check_concentration_limits(&[
                (CollateralAssetClass::Cash, 50.0),
                (CollateralAssetClass::CorporateBonds, 25.0),
                (CollateralAssetClass::CorporateBonds, 25.0),
            ])
            .expect("valid permuted lots");
        assert_eq!(permuted, split_breach);

        // Exact equality (30% == 30%) passes.
        let exact = schedule
            .check_concentration_limits(&[
                (CollateralAssetClass::Cash, 70.0),
                (CollateralAssetClass::CorporateBonds, 15.0),
                (CollateralAssetClass::CorporateBonds, 15.0),
            ])
            .expect("exact equality passes");
        assert!(exact.is_empty());

        // Empty and all-zero allocations pass with no breaches.
        assert!(
            schedule
                .check_concentration_limits(&[])
                .expect("empty")
                .is_empty()
        );
        assert!(
            schedule
                .check_concentration_limits(&[(CollateralAssetClass::Cash, 0.0)])
                .expect("all-zero")
                .is_empty()
        );
    }

    #[test]
    fn concentration_limit_checks_all_matching_entries_and_rejects_invalid_inputs() {
        let mut unconstrained =
            CollateralEligibility::corporate_bonds(0.04, "AA").expect("valid haircut");
        unconstrained.concentration_limit = None;
        let mut cap_40 = CollateralEligibility::corporate_bonds(0.06, "A").expect("valid haircut");
        cap_40.concentration_limit = Some(0.40);
        let mut cap_25 =
            CollateralEligibility::corporate_bonds(0.08, "BBB").expect("valid haircut");
        cap_25.concentration_limit = Some(0.25);

        let schedule = EligibleCollateralSchedule {
            eligible: vec![CollateralEligibility::cash(), unconstrained, cap_40, cap_25],
            default_haircut: None,
        };

        let breaches = schedule
            .check_concentration_limits(&[
                (CollateralAssetClass::Cash, 50.0),
                (CollateralAssetClass::CorporateBonds, 50.0),
            ])
            .expect("multi-entry check");
        assert_eq!(breaches.len(), 2);
        assert_eq!(breaches[0].limit, 0.40);
        assert!((breaches[0].excess - 0.10).abs() < 1e-12);
        assert_eq!(breaches[1].limit, 0.25);
        assert!((breaches[1].excess - 0.25).abs() < 1e-12);

        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
            assert!(
                schedule
                    .check_concentration_limits(&[
                        (CollateralAssetClass::Cash, 100.0),
                        (CollateralAssetClass::CorporateBonds, bad),
                    ])
                    .is_err(),
                "expected error for allocation amount {bad}"
            );
        }

        for bad_limit in [f64::NAN, -0.1, 1.2] {
            let mut bad_entry =
                CollateralEligibility::corporate_bonds(0.04, "BBB").expect("valid haircut");
            bad_entry.concentration_limit = Some(bad_limit);
            let bad_schedule = EligibleCollateralSchedule {
                eligible: vec![bad_entry],
                default_haircut: None,
            };
            assert!(bad_schedule.check_concentration_limits(&[]).is_err());
        }
    }

    #[test]
    fn concentration_limit_rejects_summation_overflow_as_validation_error() {
        let schedule = EligibleCollateralSchedule {
            eligible: vec![
                CollateralEligibility::cash(),
                CollateralEligibility::corporate_bonds(0.04, "BBB").expect("valid haircut"),
            ],
            default_haircut: None,
        };

        let overflow_cases: [(&str, &[(CollateralAssetClass, f64)]); 6] = [
            (
                "cross-class 1e308 + 1e308",
                &[
                    (CollateralAssetClass::Cash, 1e308),
                    (CollateralAssetClass::CorporateBonds, 1e308),
                ],
            ),
            (
                "single-class 1e308 + 1e308",
                &[
                    (CollateralAssetClass::CorporateBonds, 1e308),
                    (CollateralAssetClass::CorporateBonds, 1e308),
                ],
            ),
            (
                "single-class f64::MAX + 1e292",
                &[
                    (CollateralAssetClass::CorporateBonds, f64::MAX),
                    (CollateralAssetClass::CorporateBonds, 1e292),
                ],
            ),
            (
                "single-class multi-lot f64::MAX + 5e291 + 5e291",
                &[
                    (CollateralAssetClass::CorporateBonds, f64::MAX),
                    (CollateralAssetClass::CorporateBonds, 5e291),
                    (CollateralAssetClass::CorporateBonds, 5e291),
                ],
            ),
            (
                "cross-class f64::MAX + 1e292",
                &[
                    (CollateralAssetClass::Cash, f64::MAX),
                    (CollateralAssetClass::CorporateBonds, 1e292),
                ],
            ),
            (
                "cross-class multi-lot f64::MAX + 5e291 + 5e291",
                &[
                    (CollateralAssetClass::Cash, f64::MAX),
                    (CollateralAssetClass::CorporateBonds, 5e291),
                    (CollateralAssetClass::CorporateBonds, 5e291),
                ],
            ),
        ];

        for (label, allocations) in overflow_cases {
            let err = schedule
                .check_concentration_limits(allocations)
                .expect_err("overflow should fail");
            assert!(
                matches!(err, finstack_quant_core::Error::Validation(_)),
                "expected Validation error on {label}, got {err:?}"
            );
            assert!(
                err.to_string().contains("overflow"),
                "expected overflow diagnostic on {label}, got {err}"
            );
        }
    }

    #[test]
    fn concentration_limit_half_ulp_split_lot_is_bit_invariant_across_permutations() {
        // Exact per-class sum for corporate bonds:
        //   1 + 2^-53 + 3 * 2^-106 > 1 + 2^-53  => rounds to 1 + 2^-52 (0x3ff0_0000_0000_0001).
        // Exact grand total with Cash = 1.0:
        //   2 + 2^-52 (exact half-ULP tie for 2.0) => rounds-to-even to 2.0.
        // Exact IEEE-754 fraction:
        //   (1 + 2^-52) / 2 = 0.5 + 2^-53 (0x3fe0_0000_0000_0001).
        let half_ulp = 2.0_f64.powi(-53);
        let tail = 2.0_f64.powi(-106);
        let terms = [1.0, half_ulp, tail, tail, tail];
        let mut fwd: Vec<(CollateralAssetClass, f64)> = terms
            .iter()
            .map(|&v| (CollateralAssetClass::CorporateBonds, v))
            .collect();
        fwd.push((CollateralAssetClass::Cash, 1.0));
        let mut rev = fwd.clone();
        rev.reverse();

        for limit in [0.50, 0.30] {
            let mut corp =
                CollateralEligibility::corporate_bonds(0.04, "BBB").expect("valid haircut");
            corp.concentration_limit = Some(limit);
            let schedule = EligibleCollateralSchedule {
                eligible: vec![CollateralEligibility::cash(), corp],
                default_haircut: None,
            };

            let fwd_breaches = schedule
                .check_concentration_limits(&fwd)
                .expect("valid forward half-ULP split lots");
            let rev_breaches = schedule
                .check_concentration_limits(&rev)
                .expect("valid reversed half-ULP split lots");

            assert_eq!(fwd_breaches.len(), 1, "limit={limit} forward breach count");
            assert_eq!(rev_breaches.len(), 1, "limit={limit} reversed breach count");
            assert_eq!(
                fwd_breaches[0].asset_class,
                CollateralAssetClass::CorporateBonds
            );
            assert_eq!(
                fwd_breaches[0].fraction.to_bits(),
                0x3fe0_0000_0000_0001_u64,
                "limit={limit} forward fraction bits"
            );
            assert_eq!(
                rev_breaches[0].fraction.to_bits(),
                0x3fe0_0000_0000_0001_u64,
                "limit={limit} reversed fraction bits"
            );
            assert_eq!(fwd_breaches, rev_breaches);
        }
    }

    #[test]
    fn maturity_constraints_reject_non_finite_negative_and_inverted_bounds() {
        let zero_min = MaturityConstraints::new(Some(0.0), Some(5.0)).expect("valid bounds");
        assert!(zero_min.is_satisfied(0.0));
        assert!(!zero_min.is_satisfied(-1e-6));
        assert!(!zero_min.is_satisfied(f64::NAN));
        assert!(!zero_min.is_satisfied(f64::INFINITY));
        assert!(!zero_min.is_satisfied(f64::NEG_INFINITY));

        let unconstrained = MaturityConstraints::default();
        assert!(!unconstrained.is_satisfied(-1e-6));
        assert!(!unconstrained.is_satisfied(f64::NAN));

        assert!(MaturityConstraints::max_maturity(-0.01).is_err());
        assert!(MaturityConstraints::max_maturity(f64::NAN).is_err());
        assert!(MaturityConstraints::new(Some(5.0), Some(1.0)).is_err());

        let inverted = MaturityConstraints {
            min_remaining_years: Some(5.0),
            max_remaining_years: Some(1.0),
        };
        assert!(inverted.validate().is_err());
        assert!(!inverted.is_satisfied(3.0));
        assert!(serde_json::to_string(&inverted).is_err());
        assert!(
            serde_json::from_str::<MaturityConstraints>(
                r#"{"min_remaining_years":5.0,"max_remaining_years":1.0}"#
            )
            .is_err()
        );

        let schedule = EligibleCollateralSchedule {
            eligible: vec![CollateralEligibility::government_bonds(0.02).expect("valid haircut")],
            default_haircut: Some(0.10),
        };
        assert_eq!(
            schedule.haircut_for_maturity(&CollateralAssetClass::GovernmentBonds, f64::NAN),
            None
        );
        assert_eq!(
            schedule.haircut_for_maturity(&CollateralAssetClass::GovernmentBonds, -1e-6),
            None
        );
    }
}
