//! FRTB Sensitivity-Based Approach types and data structures.
//!
//! Defines the risk class taxonomy, correlation scenarios, sensitivity
//! containers, and result types per BCBS d457.

use finstack_quant_core::FxHashMap;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::types::CurveId;
use std::collections::BTreeMap;

/// FRTB risk classes per BCBS d457.
///
/// These differ from SIMM risk classes: GIRR replaces IR, CSR is split
/// into three sub-types for securitization treatment.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum FrtbRiskClass {
    /// General Interest Rate Risk
    Girr,
    /// Credit Spread Risk -- non-securitization
    CsrNonSec,
    /// Credit Spread Risk -- securitization (Correlation Trading Portfolio)
    CsrSecCtp,
    /// Credit Spread Risk -- securitization (non-CTP)
    CsrSecNonCtp,
    /// Equity risk
    Equity,
    /// Commodity risk
    Commodity,
    /// Foreign exchange risk
    Fx,
}

impl FrtbRiskClass {
    /// All risk classes in canonical order.
    pub const ALL: &'static [FrtbRiskClass] = &[
        FrtbRiskClass::Girr,
        FrtbRiskClass::CsrNonSec,
        FrtbRiskClass::CsrSecCtp,
        FrtbRiskClass::CsrSecNonCtp,
        FrtbRiskClass::Equity,
        FrtbRiskClass::Commodity,
        FrtbRiskClass::Fx,
    ];
}

impl std::fmt::Display for FrtbRiskClass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Girr => write!(f, "GIRR"),
            Self::CsrNonSec => write!(f, "CSR Non-Sec"),
            Self::CsrSecCtp => write!(f, "CSR Sec CTP"),
            Self::CsrSecNonCtp => write!(f, "CSR Sec Non-CTP"),
            Self::Equity => write!(f, "Equity"),
            Self::Commodity => write!(f, "Commodity"),
            Self::Fx => write!(f, "FX"),
        }
    }
}

/// FRTB correlation scenario for capital charge aggregation.
///
/// The final SBA capital charge is max(low, medium, high).
/// Low and high scenarios scale prescribed correlations per BCBS d457,
/// floored/capped by the scenario-specific Basel formulas.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CorrelationScenario {
    /// `rho_low = max(2 * rho_medium - 1, 0.75 * rho_medium)`
    Low,
    /// Prescribed correlation (base case).
    Medium,
    /// `rho_high = min(1.25 * rho_medium, cap)`
    High,
}

impl CorrelationScenario {
    /// All scenarios in canonical order.
    pub const ALL: &'static [CorrelationScenario] = &[
        CorrelationScenario::Low,
        CorrelationScenario::Medium,
        CorrelationScenario::High,
    ];

    /// Scale a base (medium) correlation for this scenario.
    ///
    /// Low: `max(2 * rho - 1, 0.75 * rho)`
    /// Medium: `rho` (unchanged)
    /// High: `min(1.25 * rho, 1)`
    ///
    /// # Arguments
    ///
    /// * `rho` - Base medium-scenario correlation coefficient in `[-1.0, 1.0]`
    ///   scaled according to Basel MAR21.6 Low/Medium/High rules (`NaN` is
    ///   preserved).
    #[must_use]
    pub fn scale_correlation(self, rho: f64) -> f64 {
        match self {
            Self::Low => crate::aggregation::max_or_nan(2.0 * rho - 1.0, 0.75 * rho),
            Self::Medium => rho,
            Self::High => crate::aggregation::min_or_nan(1.25 * rho, 1.0),
        }
    }
}

impl std::fmt::Display for CorrelationScenario {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Low => write!(f, "Low"),
            Self::Medium => write!(f, "Medium"),
            Self::High => write!(f, "High"),
        }
    }
}

#[cfg(test)]
mod correlation_scenario_tests {
    use super::CorrelationScenario;

    #[test]
    fn low_correlation_uses_basel_floor() {
        assert_eq!(CorrelationScenario::Low.scale_correlation(0.5), 0.375);
        assert_eq!(CorrelationScenario::Low.scale_correlation(0.0), 0.0);
        assert!((CorrelationScenario::Low.scale_correlation(0.8) - 0.6).abs() < 1e-12);
    }

    #[test]
    fn scale_correlation_propagates_nan() {
        assert!(
            CorrelationScenario::Low
                .scale_correlation(f64::NAN)
                .is_nan()
        );
        assert!(
            CorrelationScenario::Medium
                .scale_correlation(f64::NAN)
                .is_nan()
        );
        assert!(
            CorrelationScenario::High
                .scale_correlation(f64::NAN)
                .is_nan()
        );
    }
}

/// DRC sector classification.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum DrcSector {
    /// Sovereign entities.
    Sovereign,
    /// Corporate issuers, including financial institutions and equities.
    Corporate,
    /// Local governments and municipalities.
    LocalGovernment,
}

/// DRC seniority for LGD assignment.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    serde::Serialize,
    serde::Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum DrcSeniority {
    /// Covered bonds, 25% loss given default.
    CoveredBond,
    /// Senior unsecured debt.
    SeniorUnsecured,
    /// Subordinated debt.
    Subordinated,
    /// Equity instruments.
    Equity,
}

/// A position subject to the Default Risk Charge.
///
/// Per MAR22.9, gross JTD for a position is:
///
/// ```text
/// long:  gross = max(LGD * notional + P&L, 0)
/// short: gross = min(LGD * notional + P&L, 0)
/// ```
///
/// where the `P&L` term captures any mark-to-market adjustment already
/// reflected in the trading-book valuation (e.g. an underwater long bond
/// has a small negative `P&L` that reduces the exposed JTD). `jtd_amount`
/// represents the signed *notional* (positive = long, negative = short);
/// `FrtbSbaEngine` multiplies by [`DrcSeniority`]
/// LGD and then applies the `pnl_adjustment` and the sign-preserving floor.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DrcPosition {
    /// Residual contractual maturity in years; scaled into [0.25, 1.0] for JTD.
    /// Cash equities use the elected three-month or greater-than-one-year horizon.
    pub maturity_years: f64,
    /// Issuer identifier.
    pub issuer: String,
    /// Signed JTD *notional* (positive = long, negative = short). Does
    /// **not** include the LGD multiplier — `FrtbSbaEngine` applies LGD.
    /// It is not the pricing metric `jump_to_default`, a P&L after recovery.
    pub jtd_amount: f64,
    /// Credit rating bucket (1-based per FRTB specification).
    pub rating_bucket: u8,
    /// Sector for DRC bucket assignment.
    pub sector: DrcSector,
    /// Seniority for LGD determination.
    pub seniority: DrcSeniority,
    /// Mark-to-market / P&L adjustment from MAR22.9. Default 0. Add a
    /// negative value for a long position with unrealised loss so the
    /// gross JTD is correctly floored at zero when the mark-down already
    /// exceeds `LGD * notional`.
    #[serde(default)]
    pub pnl_adjustment: f64,
}

impl DrcPosition {
    /// Validate supported non-securitisation default-risk position terms.
    ///
    /// # Errors
    ///
    /// Rejects a blank issuer, rating outside 1..=9, negative or non-finite
    /// maturity, non-finite amounts, or equity outside the corporate sector.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        if self.issuer.trim().is_empty()
            || !(1..=9).contains(&self.rating_bucket)
            || !self.maturity_years.is_finite()
            || self.maturity_years < 0.0
            || !self.jtd_amount.is_finite()
            || !self.pnl_adjustment.is_finite()
            || (self.seniority == DrcSeniority::Equity && self.sector != DrcSector::Corporate)
        {
            return Err(finstack_quant_core::Error::Validation(
                "invalid DRC issuer, rating, maturity, amounts or equity sector".into(),
            ));
        }
        Ok(())
    }
}

/// A position subject to the Residual Risk Add-On.
///
/// RRAO applies to exotic instruments whose risks are not adequately
/// captured by the delta/vega/curvature framework -- instruments with
/// gap risk, correlation risk, or behavioral risk.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RraoPosition {
    /// Instrument identifier.
    pub instrument_id: String,
    /// Gross notional amount.
    pub notional: f64,
    /// Whether the instrument bears exotic underlying risk (1.0% weight)
    /// or other residual risk (0.1% weight).
    pub is_exotic: bool,
}

/// FRTB sensitivity inputs organized by risk class.
///
/// Compared to `SimmSensitivities`, this struct adds:
/// - GIRR inflation and cross-currency basis risk factors
/// - CSR securitization sub-type separation
/// - Curvature shock direction (up/down) per risk factor
/// - Bucket assignment metadata required for FRTB aggregation
#[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
#[schemars(with = "super::wire::FrtbSensitivitiesWire")]
pub struct FrtbSensitivities {
    /// Base/reporting currency.
    pub base_currency: Currency,

    /// Ordinary GIRR yield delta by (risk currency, curve identifier, tenor).
    ///
    /// Units: base-currency P&L from an upward one-basis-point quote
    /// reprice at the qualified vertex, multiplied by 100. This matches the
    /// FRTB risk-weight convention (`GIRR_DELTA_RISK_WEIGHTS` are stated
    /// in percent, e.g. `1.7` for 1.7%). See the module-level docs on
    /// sensitivity conventions.
    pub girr_delta: FxHashMap<(Currency, CurveId, String), f64>,
    /// GIRR inflation delta by currency.
    ///
    /// Units: base-currency P&L per 1pp shift in inflation (same
    /// convention as [`Self::girr_delta`]).
    pub girr_inflation_delta: FxHashMap<Currency, f64>,
    /// GIRR cross-currency basis delta by currency.
    ///
    /// Units: base-currency P&L per 1pp shift in the cross-currency
    /// basis (same convention as [`Self::girr_delta`]).
    pub girr_xccy_basis_delta: FxHashMap<Currency, f64>,
    /// GIRR vega by (currency, option_maturity, underlying_tenor).
    pub girr_vega: FxHashMap<(Currency, String, String), f64>,
    /// GIRR curvature: (currency) -> (cvr_up, cvr_down).
    pub girr_curvature: FxHashMap<Currency, (f64, f64)>,

    /// CSR non-sec delta by (issuer, bucket, tenor, basis).
    /// The fourth key is the bond versus CDS curve identifier.
    pub csr_nonsec_delta: FxHashMap<(String, u8, String, String), f64>,
    /// CSR non-sec vega by (issuer, bucket, option_maturity).
    pub csr_nonsec_vega: FxHashMap<(String, u8, String), f64>,
    /// CSR non-sec curvature by (issuer, bucket) -> (cvr_up, cvr_down).
    pub csr_nonsec_curvature: FxHashMap<(String, u8), (f64, f64)>,

    /// CSR sec-CTP delta by (tranche, bucket, tenor, basis).
    /// The fourth key is the bond versus CDS curve identifier.
    pub csr_sec_ctp_delta: FxHashMap<(String, u8, String, String), f64>,
    /// CSR sec-CTP vega by (tranche, bucket, option_maturity).
    pub csr_sec_ctp_vega: FxHashMap<(String, u8, String), f64>,
    /// CSR sec-CTP curvature by (tranche, bucket) -> (cvr_up, cvr_down).
    pub csr_sec_ctp_curvature: FxHashMap<(String, u8), (f64, f64)>,

    /// CSR sec-non-CTP delta by (tranche, bucket, tenor, basis).
    /// The fourth key is the bond versus CDS curve identifier.
    pub csr_sec_nonctp_delta: FxHashMap<(String, u8, String, String), f64>,
    /// CSR sec-non-CTP vega by (tranche, bucket, option_maturity).
    pub csr_sec_nonctp_vega: FxHashMap<(String, u8, String), f64>,
    /// CSR sec-non-CTP curvature by (tranche, bucket) -> (cvr_up, cvr_down).
    pub csr_sec_nonctp_curvature: FxHashMap<(String, u8), (f64, f64)>,

    /// Equity delta by (underlier, bucket).
    pub equity_delta: FxHashMap<(String, u8), f64>,
    /// Equity repo-rate delta by (underlier, bucket), in base currency per one percentage-point rate shift.
    pub equity_repo_delta: FxHashMap<(String, u8), f64>,
    /// Equity vega by (underlier, bucket, option_maturity).
    pub equity_vega: FxHashMap<(String, u8, String), f64>,
    /// Equity curvature by (underlier, bucket) -> (cvr_up, cvr_down).
    pub equity_curvature: FxHashMap<(String, u8), (f64, f64)>,

    /// Commodity delta by (commodity_name, bucket, tenor, location).
    /// The fourth key is the delivery location.
    pub commodity_delta: FxHashMap<(String, u8, String, String), f64>,
    /// Commodity vega by (commodity_name, bucket, option_maturity).
    pub commodity_vega: FxHashMap<(String, u8, String), f64>,
    /// Commodity curvature by (commodity_name, bucket) -> (cvr_up, cvr_down).
    pub commodity_curvature: FxHashMap<(String, u8), (f64, f64)>,

    /// FX delta by currency pair.
    pub fx_delta: FxHashMap<(Currency, Currency), f64>,
    /// FX vega by (currency_pair, option_maturity).
    pub fx_vega: FxHashMap<(Currency, Currency, String), f64>,
    /// FX curvature by currency pair -> (cvr_up, cvr_down).
    pub fx_curvature: FxHashMap<(Currency, Currency), (f64, f64)>,

    /// Default risk positions by (issuer, rating, sector, seniority).
    pub drc_positions: Vec<DrcPosition>,

    /// Notional amounts for exotic instruments subject to RRAO.
    pub rrao_exotic_notionals: Vec<RraoPosition>,
}

impl serde::Serialize for FrtbSensitivities {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        super::wire::serialize(self, serializer)
    }
}

impl<'de> serde::Deserialize<'de> for FrtbSensitivities {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        super::wire::deserialize(deserializer)
    }
}

fn validate_finite(field: &str, value: f64) -> finstack_quant_core::Result<()> {
    finstack_quant_core::validation::validate_f64_finite(value, field)
}

fn validate_identifier(field: &str, value: &str) -> finstack_quant_core::Result<()> {
    finstack_quant_core::validation::validate_non_blank(value, field)
}

fn validate_tenor(field: &str, value: &str, allowed: &[&str]) -> finstack_quant_core::Result<()> {
    if allowed.contains(&value) {
        Ok(())
    } else {
        Err(finstack_quant_core::Error::Validation(format!(
            "FRTB sensitivity {field} has unknown tenor '{value}'; expected one of {}",
            allowed.join(", ")
        )))
    }
}

fn validate_bucket(
    field: &str,
    value: u8,
    allowed: &[(u8, f64)],
) -> finstack_quant_core::Result<()> {
    if allowed.iter().any(|(candidate, _)| *candidate == value) {
        Ok(())
    } else {
        Err(finstack_quant_core::Error::Validation(format!(
            "FRTB sensitivity {field} has unknown bucket {value}"
        )))
    }
}

fn validate_fx_pair(
    field: &str,
    ccy1: Currency,
    ccy2: Currency,
) -> finstack_quant_core::Result<()> {
    if ccy1 == ccy2 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "FRTB sensitivity {field} requires two distinct currencies, got {ccy1}/{ccy2}"
        )));
    }
    Ok(())
}

fn fx_reciprocal_error(field: &str, a: Currency, b: Currency) -> finstack_quant_core::Error {
    finstack_quant_core::Error::Validation(format!(
        "FRTB sensitivity {field} contains conflicting reciprocal currency pairs {a}/{b} and {b}/{a}; express all sensitivities for a currency pair in one consistent quote orientation"
    ))
}

fn checked_add_scalar<K>(
    map: &mut FxHashMap<K, f64>,
    key: K,
    delta: f64,
    field: &str,
) -> finstack_quant_core::Result<()>
where
    K: Eq + std::hash::Hash,
{
    validate_finite(field, delta)?;
    let total = map.get(&key).copied().unwrap_or_default() + delta;
    if !total.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "FRTB {field} sum must be finite"
        )));
    }
    map.insert(key, total);
    Ok(())
}

fn checked_add_curvature<K>(
    map: &mut FxHashMap<K, (f64, f64)>,
    key: K,
    cvr_up: f64,
    cvr_down: f64,
    field: &str,
) -> finstack_quant_core::Result<()>
where
    K: Eq + std::hash::Hash,
{
    validate_finite(&format!("{field}.up"), cvr_up)?;
    validate_finite(&format!("{field}.down"), cvr_down)?;
    let (prev_up, prev_down) = map.get(&key).copied().unwrap_or((0.0, 0.0));
    let next_up = prev_up + cvr_up;
    let next_down = prev_down + cvr_down;
    if !next_up.is_finite() || !next_down.is_finite() {
        return Err(finstack_quant_core::Error::Validation(format!(
            "FRTB {field} sum must be finite"
        )));
    }
    map.insert(key, (next_up, next_down));
    Ok(())
}

fn validate_yield_delta(
    curve_id: &CurveId,
    tenor: &str,
    amount: f64,
) -> finstack_quant_core::Result<()> {
    if curve_id.as_str().trim().is_empty() {
        return Err(finstack_quant_core::Error::Validation(
            "FRTB girr_delta curve_id must not be empty".into(),
        ));
    }
    if !super::params::girr::GIRR_DELTA_TENORS.contains(&tenor) {
        return Err(finstack_quant_core::Error::Validation(format!(
            "FRTB girr_delta has unknown tenor '{tenor}'; expected one of {}",
            super::params::girr::GIRR_DELTA_TENORS.join(", ")
        )));
    }
    if !amount.is_finite() {
        return Err(finstack_quant_core::Error::Validation(
            "FRTB girr_delta amount must be finite".into(),
        ));
    }
    Ok(())
}

impl FrtbSensitivities {
    /// Create a new empty sensitivity container.
    ///
    /// # Arguments
    ///
    /// * `base_currency` - Reporting currency in which every sensitivity,
    ///   notional, and computed capital charge is expressed.
    #[must_use]
    pub fn new(base_currency: Currency) -> Self {
        Self {
            base_currency,
            girr_delta: FxHashMap::default(),
            girr_inflation_delta: FxHashMap::default(),
            girr_xccy_basis_delta: FxHashMap::default(),
            girr_vega: FxHashMap::default(),
            girr_curvature: FxHashMap::default(),
            csr_nonsec_delta: FxHashMap::default(),
            csr_nonsec_vega: FxHashMap::default(),
            csr_nonsec_curvature: FxHashMap::default(),
            csr_sec_ctp_delta: FxHashMap::default(),
            csr_sec_ctp_vega: FxHashMap::default(),
            csr_sec_ctp_curvature: FxHashMap::default(),
            csr_sec_nonctp_delta: FxHashMap::default(),
            csr_sec_nonctp_vega: FxHashMap::default(),
            csr_sec_nonctp_curvature: FxHashMap::default(),
            equity_delta: FxHashMap::default(),
            equity_repo_delta: FxHashMap::default(),
            equity_vega: FxHashMap::default(),
            equity_curvature: FxHashMap::default(),
            commodity_delta: FxHashMap::default(),
            commodity_vega: FxHashMap::default(),
            commodity_curvature: FxHashMap::default(),
            fx_delta: FxHashMap::default(),
            fx_vega: FxHashMap::default(),
            fx_curvature: FxHashMap::default(),
            drc_positions: Vec::new(),
            rrao_exotic_notionals: Vec::new(),
        }
    }

    /// Validate regulatory labels, buckets, identifiers, FX pairs, and numeric inputs.
    ///
    /// This is a structural input check before FRTB-SA aggregation. It verifies
    /// per-risk-class Basel MAR21 tenor grids (10-point GIRR delta, 5-point CSR
    /// delta, 5-point vega across all risk classes, and 11-point commodity delta
    /// including `"0Y"` spot), valid risk-class buckets, non-empty identifiers,
    /// distinct non-conflicting FX currency pairs, finite sensitivity/notional
    /// data, and valid DRC/RRAO records. It does not calculate capital or
    /// determine whether a portfolio is complete.
    ///
    /// # Errors
    ///
    /// Returns an error naming the first invalid field when a label, tenor,
    /// bucket, identifier, FX currency pair, or numeric input is unsupported,
    /// empty, conflicting, or non-finite.
    pub fn validate(&self) -> finstack_quant_core::Result<()> {
        use super::params::{commodity, csr, equity, girr};

        for ((_, curve_id, label), value) in &self.girr_delta {
            validate_yield_delta(curve_id, label, *value)?;
        }
        for value in self
            .girr_inflation_delta
            .values()
            .chain(self.girr_xccy_basis_delta.values())
        {
            validate_finite("delta", *value)?;
        }
        for ((_, option_maturity, underlying_tenor), value) in &self.girr_vega {
            validate_tenor(
                "girr_vega.option_maturity",
                option_maturity,
                girr::FRTB_VEGA_TENORS,
            )?;
            validate_tenor(
                "girr_vega.underlying_tenor",
                underlying_tenor,
                girr::FRTB_VEGA_TENORS,
            )?;
            validate_finite("girr_vega", *value)?;
        }
        for &(up, down) in self.girr_curvature.values() {
            validate_finite("girr_curvature.up", up)?;
            validate_finite("girr_curvature.down", down)?;
        }

        for (entries, allowed, field, label_kind, tenor_kind) in [
            (
                &self.csr_nonsec_vega,
                csr::CSR_NONSEC_RISK_WEIGHTS,
                "csr_nonsec_vega",
                "issuer",
                "maturity",
            ),
            (
                &self.csr_sec_ctp_vega,
                csr::CSR_SEC_CTP_RISK_WEIGHTS,
                "csr_sec_ctp_vega",
                "name",
                "maturity",
            ),
            (
                &self.csr_sec_nonctp_vega,
                csr::CSR_SEC_NONCTP_RISK_WEIGHTS,
                "csr_sec_nonctp_vega",
                "name",
                "maturity",
            ),
            (
                &self.equity_vega,
                equity::EQUITY_RISK_WEIGHTS,
                "equity_vega",
                "underlier",
                "maturity",
            ),
            (
                &self.commodity_vega,
                commodity::COMMODITY_RISK_WEIGHTS,
                "commodity_vega",
                "name",
                "maturity",
            ),
        ] {
            for ((label, bucket_id, tenor_label), value) in entries {
                validate_identifier(&format!("{field}.{label_kind}"), label)?;
                validate_bucket(field, *bucket_id, allowed)?;
                validate_tenor(
                    &format!("{field}.{tenor_kind}"),
                    tenor_label,
                    girr::FRTB_VEGA_TENORS,
                )?;
                validate_finite(field, *value)?;
            }
        }

        for (entries, allowed, field) in [
            (
                &self.csr_nonsec_delta,
                csr::CSR_NONSEC_RISK_WEIGHTS,
                "csr_nonsec_delta",
            ),
            (
                &self.csr_sec_ctp_delta,
                csr::CSR_SEC_CTP_RISK_WEIGHTS,
                "csr_sec_ctp_delta",
            ),
            (
                &self.csr_sec_nonctp_delta,
                csr::CSR_SEC_NONCTP_RISK_WEIGHTS,
                "csr_sec_nonctp_delta",
            ),
        ] {
            for ((label, bucket_id, tenor_label, basis), value) in entries {
                validate_identifier(&format!("{field}.name"), label)?;
                validate_identifier(&format!("{field}.basis"), basis)?;
                validate_bucket(field, *bucket_id, allowed)?;
                validate_tenor(
                    &format!("{field}.tenor"),
                    tenor_label,
                    csr::CSR_DELTA_TENORS,
                )?;
                validate_finite(field, *value)?;
            }
        }

        for ((label, bucket_id, tenor_label, basis), value) in &self.commodity_delta {
            validate_identifier("commodity_delta.name", label)?;
            validate_identifier("commodity_delta.basis", basis)?;
            validate_bucket(
                "commodity_delta",
                *bucket_id,
                commodity::COMMODITY_RISK_WEIGHTS,
            )?;
            validate_tenor(
                "commodity_delta.tenor",
                tenor_label,
                commodity::COMMODITY_DELTA_TENORS,
            )?;
            validate_finite("commodity_delta", *value)?;
        }

        for ((underlier, bucket_id), value) in
            self.equity_delta.iter().chain(&self.equity_repo_delta)
        {
            validate_identifier("equity_delta.underlier", underlier)?;
            validate_bucket("equity_delta", *bucket_id, equity::EQUITY_RISK_WEIGHTS)?;
            validate_finite("equity_delta", *value)?;
        }

        let mut fx_delta_keys: Vec<(Currency, Currency)> = self.fx_delta.keys().copied().collect();
        fx_delta_keys.sort();
        for (ccy1, ccy2) in fx_delta_keys {
            validate_fx_pair("fx_delta", ccy1, ccy2)?;
            if self.fx_delta.contains_key(&(ccy2, ccy1)) {
                return Err(fx_reciprocal_error("fx_delta", ccy1, ccy2));
            }
            if let Some(&value) = self.fx_delta.get(&(ccy1, ccy2)) {
                validate_finite("fx_delta", value)?;
            }
        }

        let mut fx_vega_entries: Vec<((Currency, Currency, &str), f64)> = self
            .fx_vega
            .iter()
            .map(|((a, b, m), &v)| ((*a, *b, m.as_str()), v))
            .collect();
        fx_vega_entries.sort_by_key(|(a, _)| *a);
        let mut fx_vega_orientations: BTreeMap<(Currency, Currency), (Currency, Currency)> =
            BTreeMap::new();
        for ((ccy1, ccy2, maturity), value) in fx_vega_entries {
            validate_fx_pair("fx_vega", ccy1, ccy2)?;
            let unordered = if ccy1 <= ccy2 {
                (ccy1, ccy2)
            } else {
                (ccy2, ccy1)
            };
            if let Some(&(prev1, prev2)) = fx_vega_orientations.get(&unordered) {
                if (prev1, prev2) != (ccy1, ccy2) {
                    return Err(fx_reciprocal_error("fx_vega", prev1, prev2));
                }
            } else {
                fx_vega_orientations.insert(unordered, (ccy1, ccy2));
            }
            validate_tenor("fx_vega.maturity", maturity, girr::FRTB_VEGA_TENORS)?;
            validate_finite("fx_vega", value)?;
        }

        let mut fx_cvr_keys: Vec<(Currency, Currency)> =
            self.fx_curvature.keys().copied().collect();
        fx_cvr_keys.sort();
        for (ccy1, ccy2) in fx_cvr_keys {
            validate_fx_pair("fx_curvature", ccy1, ccy2)?;
            if self.fx_curvature.contains_key(&(ccy2, ccy1)) {
                return Err(fx_reciprocal_error("fx_curvature", ccy1, ccy2));
            }
            if let Some(&(up, down)) = self.fx_curvature.get(&(ccy1, ccy2)) {
                validate_finite("fx_curvature.up", up)?;
                validate_finite("fx_curvature.down", down)?;
            }
        }

        for (entries, allowed, field, label_kind, message_prefix) in [
            (
                &self.csr_nonsec_curvature,
                csr::CSR_NONSEC_RISK_WEIGHTS,
                "csr_nonsec_curvature",
                "name",
                "csr_curvature",
            ),
            (
                &self.csr_sec_ctp_curvature,
                csr::CSR_SEC_CTP_RISK_WEIGHTS,
                "csr_sec_ctp_curvature",
                "name",
                "csr_curvature",
            ),
            (
                &self.csr_sec_nonctp_curvature,
                csr::CSR_SEC_NONCTP_RISK_WEIGHTS,
                "csr_sec_nonctp_curvature",
                "name",
                "csr_curvature",
            ),
            (
                &self.equity_curvature,
                equity::EQUITY_RISK_WEIGHTS,
                "equity_curvature",
                "underlier",
                "equity_curvature",
            ),
            (
                &self.commodity_curvature,
                commodity::COMMODITY_RISK_WEIGHTS,
                "commodity_curvature",
                "name",
                "commodity_curvature",
            ),
        ] {
            for ((label, bucket_id), &(up, down)) in entries {
                validate_identifier(&format!("{message_prefix}.{label_kind}"), label)?;
                validate_bucket(field, *bucket_id, allowed)?;
                validate_finite(&format!("{message_prefix}.up"), up)?;
                validate_finite(&format!("{message_prefix}.down"), down)?;
            }
        }
        for position in &self.drc_positions {
            position.validate()?;
        }
        for position in &self.rrao_exotic_notionals {
            validate_identifier("rrao.instrument_id", &position.instrument_id)?;
            validate_finite("rrao.notional", position.notional)?;
        }
        Ok(())
    }

    /// Add an ordinary GIRR yield delta at one qualified curve vertex.
    ///
    /// # Arguments
    /// * `currency` - Risk currency identifying the GIRR bucket, without converting the supplied value.
    /// * `curve_id` - Exact yield curve identifier, distinguishing OIS, term indices and offshore curves.
    /// * `tenor` - One of the ten regulatory yield vertices (`0.25Y` through `30Y`); matching is case sensitive.
    /// * `amount` - Reporting-currency P&L from the prescribed upward one-basis-point reprice, multiplied by 100.
    ///
    /// # Errors
    /// Rejects empty curve identifiers, unsupported vertices, and non-finite
    /// amounts or sums. A rejected contribution leaves the map unchanged.
    pub fn add_girr_delta(
        &mut self,
        currency: Currency,
        curve_id: impl Into<CurveId>,
        tenor: &str,
        amount: f64,
    ) -> finstack_quant_core::Result<()> {
        let curve_id = curve_id.into();
        validate_yield_delta(&curve_id, tenor, amount)?;
        let key = (currency, curve_id, tenor.to_owned());
        checked_add_scalar(&mut self.girr_delta, key, amount, "girr_delta")
    }

    /// Add a CSR non-sec delta sensitivity.
    ///
    /// # Arguments
    ///
    /// * `issuer` - Issuer or reference-entity identifier.
    /// * `bucket` - Prescribed one-based CSR non-securitisation bucket (`1..=18`).
    /// * `tenor` - One of the five regulatory CSR credit-spread vertices (`0.5Y`, `1Y`, `3Y`, `5Y`, `10Y`).
    /// * `basis` - Bond versus CDS curve identifier; equal labels identify the same basis.
    /// * `delta` - Signed base-currency P&L per percentage-point credit-spread move; repeated complete keys accumulate.
    ///
    /// # Errors
    ///
    /// Rejects blank identifiers, buckets outside `1..=18`, unsupported CSR
    /// tenors, and non-finite amounts or sums, leaving the container unchanged.
    pub fn add_csr_nonsec_delta(
        &mut self,
        issuer: &str,
        bucket: u8,
        tenor: &str,
        basis: &str,
        delta: f64,
    ) -> finstack_quant_core::Result<()> {
        validate_identifier("csr_nonsec_delta.name", issuer)?;
        validate_identifier("csr_nonsec_delta.basis", basis)?;
        validate_bucket(
            "csr_nonsec_delta",
            bucket,
            super::params::csr::CSR_NONSEC_RISK_WEIGHTS,
        )?;
        validate_tenor(
            "csr_nonsec_delta.tenor",
            tenor,
            super::params::csr::CSR_DELTA_TENORS,
        )?;
        checked_add_scalar(
            &mut self.csr_nonsec_delta,
            (
                issuer.to_string(),
                bucket,
                tenor.to_string(),
                basis.to_string(),
            ),
            delta,
            "csr_nonsec_delta",
        )
    }

    /// Add an equity delta sensitivity.
    ///
    /// # Arguments
    ///
    /// * `underlier` - Equity issuer or index identifier.
    /// * `bucket` - Prescribed one-based equity bucket (`1..=13`).
    /// * `delta` - Signed base-currency P&L per relative 1% equity price move; repeated keys accumulate.
    ///
    /// # Errors
    ///
    /// Rejects blank identifiers, buckets outside `1..=13`, and non-finite
    /// amounts or sums, leaving the container unchanged.
    pub fn add_equity_delta(
        &mut self,
        underlier: &str,
        bucket: u8,
        delta: f64,
    ) -> finstack_quant_core::Result<()> {
        validate_identifier("equity_delta.underlier", underlier)?;
        validate_bucket(
            "equity_delta",
            bucket,
            super::params::equity::EQUITY_RISK_WEIGHTS,
        )?;
        checked_add_scalar(
            &mut self.equity_delta,
            (underlier.to_string(), bucket),
            delta,
            "equity_delta",
        )
    }

    /// Add an equity repo-rate delta sensitivity.
    ///
    /// # Arguments
    ///
    /// * `underlier` - Equity issuer identifier, shared with its spot sensitivities.
    /// * `bucket` - Prescribed equity bucket (`1..=13`).
    /// * `delta` - Signed base-currency P&L per percentage-point parallel repo-rate shift; repeated keys accumulate.
    ///
    /// # Errors
    ///
    /// Rejects blank identifiers, buckets outside `1..=13`, and non-finite
    /// amounts or sums, leaving the container unchanged.
    pub fn add_equity_repo_delta(
        &mut self,
        underlier: &str,
        bucket: u8,
        delta: f64,
    ) -> finstack_quant_core::Result<()> {
        validate_identifier("equity_delta.underlier", underlier)?;
        validate_bucket(
            "equity_delta",
            bucket,
            super::params::equity::EQUITY_RISK_WEIGHTS,
        )?;
        checked_add_scalar(
            &mut self.equity_repo_delta,
            (underlier.to_string(), bucket),
            delta,
            "equity_repo_delta",
        )
    }

    /// Add an FX delta sensitivity for an ordered currency pair.
    ///
    /// # Arguments
    ///
    /// * `ccy1` - First (base) currency of the quoted FX pair.
    /// * `ccy2` - Second (quote) currency of the quoted FX pair; must differ from `ccy1`.
    /// * `delta` - Signed base-currency P&L per relative 1% upward FX rate shift; repeated identical pairs accumulate.
    ///
    /// # Errors
    ///
    /// Rejects self-pairs (`ccy1 == ccy2`), conflicting reciprocal pairs when
    /// `(ccy2, ccy1)` is already present, and non-finite amounts or sums,
    /// leaving the container unchanged.
    pub fn add_fx_delta(
        &mut self,
        ccy1: Currency,
        ccy2: Currency,
        delta: f64,
    ) -> finstack_quant_core::Result<()> {
        validate_fx_pair("fx_delta", ccy1, ccy2)?;
        if self.fx_delta.contains_key(&(ccy2, ccy1)) {
            return Err(fx_reciprocal_error("fx_delta", ccy2, ccy1));
        }
        checked_add_scalar(&mut self.fx_delta, (ccy1, ccy2), delta, "fx_delta")
    }

    /// Add a commodity delta sensitivity.
    ///
    /// # Arguments
    ///
    /// * `name` - Commodity identifier.
    /// * `bucket` - Prescribed one-based commodity bucket (`1..=11`).
    /// * `tenor` - Regulatory commodity tenor label (`"0Y"` for spot or `"0.25Y"` through `"30Y"`).
    /// * `basis` - Delivery location; equal labels identify the same basis.
    /// * `delta` - Signed base-currency P&L per one percent commodity-price move; repeated complete keys accumulate.
    ///
    /// # Errors
    ///
    /// Rejects blank identifiers, buckets outside `1..=11`, unsupported
    /// commodity tenors, and non-finite amounts or sums, leaving the container
    /// unchanged.
    pub fn add_commodity_delta(
        &mut self,
        name: &str,
        bucket: u8,
        tenor: &str,
        basis: &str,
        delta: f64,
    ) -> finstack_quant_core::Result<()> {
        validate_identifier("commodity_delta.name", name)?;
        validate_identifier("commodity_delta.basis", basis)?;
        validate_bucket(
            "commodity_delta",
            bucket,
            super::params::commodity::COMMODITY_RISK_WEIGHTS,
        )?;
        validate_tenor(
            "commodity_delta.tenor",
            tenor,
            super::params::commodity::COMMODITY_DELTA_TENORS,
        )?;
        checked_add_scalar(
            &mut self.commodity_delta,
            (
                name.to_string(),
                bucket,
                tenor.to_string(),
                basis.to_string(),
            ),
            delta,
            "commodity_delta",
        )
    }

    /// Add a GIRR vega sensitivity.
    ///
    /// # Arguments
    ///
    /// * `ccy` - Risk currency identifying the GIRR bucket.
    /// * `option_maturity` - Option expiry on the 5-point MAR21 vega grid (`0.5Y`, `1Y`, `3Y`, `5Y`, `10Y`).
    /// * `underlying_tenor` - Underlying swap tenor on the 5-point MAR21 vega grid (`0.5Y`, `1Y`, `3Y`, `5Y`, `10Y`).
    /// * `vega` - Volatility-scaled vega (`sigma * dV/dsigma`) in base currency; repeated keys accumulate.
    ///
    /// # Errors
    ///
    /// Rejects unsupported option-maturity or underlying-tenor labels and
    /// non-finite amounts or sums, leaving the container unchanged.
    pub fn add_girr_vega(
        &mut self,
        ccy: Currency,
        option_maturity: &str,
        underlying_tenor: &str,
        vega: f64,
    ) -> finstack_quant_core::Result<()> {
        validate_tenor(
            "girr_vega.option_maturity",
            option_maturity,
            super::params::girr::FRTB_VEGA_TENORS,
        )?;
        validate_tenor(
            "girr_vega.underlying_tenor",
            underlying_tenor,
            super::params::girr::FRTB_VEGA_TENORS,
        )?;
        checked_add_scalar(
            &mut self.girr_vega,
            (
                ccy,
                option_maturity.to_string(),
                underlying_tenor.to_string(),
            ),
            vega,
            "girr_vega",
        )
    }

    /// Add an equity vega sensitivity.
    ///
    /// # Arguments
    ///
    /// * `underlier` - Equity issuer or index identifier.
    /// * `bucket` - Prescribed one-based equity bucket (`1..=13`).
    /// * `maturity` - Option maturity on the 5-point MAR21 vega grid (`0.5Y`, `1Y`, `3Y`, `5Y`, `10Y`).
    /// * `vega` - Volatility-scaled vega (`sigma * dV/dsigma`) in base currency; repeated keys accumulate.
    ///
    /// # Errors
    ///
    /// Rejects blank identifiers, buckets outside `1..=13`, unsupported vega
    /// maturities, and non-finite amounts or sums, leaving the container
    /// unchanged.
    pub fn add_equity_vega(
        &mut self,
        underlier: &str,
        bucket: u8,
        maturity: &str,
        vega: f64,
    ) -> finstack_quant_core::Result<()> {
        validate_identifier("equity_vega.underlier", underlier)?;
        validate_bucket(
            "equity_vega",
            bucket,
            super::params::equity::EQUITY_RISK_WEIGHTS,
        )?;
        validate_tenor(
            "equity_vega.maturity",
            maturity,
            super::params::girr::FRTB_VEGA_TENORS,
        )?;
        checked_add_scalar(
            &mut self.equity_vega,
            (underlier.to_string(), bucket, maturity.to_string()),
            vega,
            "equity_vega",
        )
    }

    /// Add an FX vega sensitivity for an ordered currency pair.
    ///
    /// # Arguments
    ///
    /// * `ccy1` - First currency of the quoted FX pair.
    /// * `ccy2` - Second currency of the quoted FX pair; must differ from `ccy1`.
    /// * `maturity` - Option maturity on the 5-point MAR21 vega grid (`0.5Y`, `1Y`, `3Y`, `5Y`, `10Y`).
    /// * `vega` - Volatility-scaled vega (`sigma * dV/dsigma`) in base currency; repeated identical keys accumulate.
    ///
    /// # Errors
    ///
    /// Rejects self-pairs (`ccy1 == ccy2`), conflicting reciprocal pairs when
    /// `(ccy2, ccy1, _)` is already present at any maturity, unsupported vega
    /// maturities, and non-finite amounts or sums, leaving the container
    /// unchanged.
    pub fn add_fx_vega(
        &mut self,
        ccy1: Currency,
        ccy2: Currency,
        maturity: &str,
        vega: f64,
    ) -> finstack_quant_core::Result<()> {
        validate_fx_pair("fx_vega", ccy1, ccy2)?;
        validate_tenor(
            "fx_vega.maturity",
            maturity,
            super::params::girr::FRTB_VEGA_TENORS,
        )?;
        if self.fx_vega.keys().any(|&(a, b, _)| a == ccy2 && b == ccy1) {
            return Err(fx_reciprocal_error("fx_vega", ccy2, ccy1));
        }
        checked_add_scalar(
            &mut self.fx_vega,
            (ccy1, ccy2, maturity.to_string()),
            vega,
            "fx_vega",
        )
    }

    /// Add a GIRR curvature sensitivity.
    ///
    /// # Arguments
    ///
    /// * `ccy` - Risk currency identifying the GIRR bucket.
    /// * `cvr_up` - Loss-positive curvature risk position under the upward rate shock, in base currency.
    /// * `cvr_down` - Loss-positive curvature risk position under the downward rate shock, in base currency.
    ///
    /// # Errors
    ///
    /// Rejects non-finite curvature values or overflowing sums, leaving the
    /// container unchanged.
    pub fn add_girr_curvature(
        &mut self,
        ccy: Currency,
        cvr_up: f64,
        cvr_down: f64,
    ) -> finstack_quant_core::Result<()> {
        checked_add_curvature(
            &mut self.girr_curvature,
            ccy,
            cvr_up,
            cvr_down,
            "girr_curvature",
        )
    }

    /// Add an equity curvature sensitivity.
    ///
    /// # Arguments
    ///
    /// * `underlier` - Equity issuer or index identifier.
    /// * `bucket` - Prescribed one-based equity bucket (`1..=13`).
    /// * `cvr_up` - Loss-positive curvature risk position under the upward price shock, in base currency.
    /// * `cvr_down` - Loss-positive curvature risk position under the downward price shock, in base currency.
    ///
    /// # Errors
    ///
    /// Rejects blank identifiers, buckets outside `1..=13`, and non-finite
    /// values or sums, leaving the container unchanged.
    pub fn add_equity_curvature(
        &mut self,
        underlier: &str,
        bucket: u8,
        cvr_up: f64,
        cvr_down: f64,
    ) -> finstack_quant_core::Result<()> {
        validate_identifier("equity_curvature.underlier", underlier)?;
        validate_bucket(
            "equity_curvature",
            bucket,
            super::params::equity::EQUITY_RISK_WEIGHTS,
        )?;
        checked_add_curvature(
            &mut self.equity_curvature,
            (underlier.to_string(), bucket),
            cvr_up,
            cvr_down,
            "equity_curvature",
        )
    }

    /// Add an FX curvature sensitivity for an ordered currency pair.
    ///
    /// # Arguments
    ///
    /// * `ccy1` - First currency of the quoted FX pair.
    /// * `ccy2` - Second currency of the quoted FX pair; must differ from `ccy1`.
    /// * `cvr_up` - Loss-positive curvature risk position under the upward FX shock, in base currency.
    /// * `cvr_down` - Loss-positive curvature risk position under the downward FX shock, in base currency.
    ///
    /// # Errors
    ///
    /// Rejects self-pairs (`ccy1 == ccy2`), conflicting reciprocal pairs when
    /// `(ccy2, ccy1)` is already present, and non-finite values or sums,
    /// leaving the container unchanged.
    pub fn add_fx_curvature(
        &mut self,
        ccy1: Currency,
        ccy2: Currency,
        cvr_up: f64,
        cvr_down: f64,
    ) -> finstack_quant_core::Result<()> {
        validate_fx_pair("fx_curvature", ccy1, ccy2)?;
        if self.fx_curvature.contains_key(&(ccy2, ccy1)) {
            return Err(fx_reciprocal_error("fx_curvature", ccy2, ccy1));
        }
        checked_add_curvature(
            &mut self.fx_curvature,
            (ccy1, ccy2),
            cvr_up,
            cvr_down,
            "fx_curvature",
        )
    }

    /// Add a GIRR inflation delta sensitivity.
    ///
    /// # Arguments
    ///
    /// * `ccy` - Currency of the inflation curve.
    /// * `delta` - Base-currency P&L per 1 percentage-point shift in
    ///   inflation (same `100 x DV01` convention as [`Self::add_girr_delta`]).
    ///
    /// # Errors
    ///
    /// Rejects non-finite amounts or overflowing sums, leaving the container
    /// unchanged.
    pub fn add_girr_inflation_delta(
        &mut self,
        ccy: Currency,
        delta: f64,
    ) -> finstack_quant_core::Result<()> {
        checked_add_scalar(
            &mut self.girr_inflation_delta,
            ccy,
            delta,
            "girr_inflation_delta",
        )
    }

    /// Add a GIRR cross-currency basis delta sensitivity.
    ///
    /// # Arguments
    ///
    /// * `ccy` - Currency whose basis against the reporting currency moves.
    /// * `delta` - Base-currency P&L per 1 percentage-point shift in the
    ///   cross-currency basis (same convention as [`Self::add_girr_delta`]).
    ///
    /// # Errors
    ///
    /// Rejects non-finite amounts or overflowing sums, leaving the container
    /// unchanged.
    pub fn add_girr_xccy_basis_delta(
        &mut self,
        ccy: Currency,
        delta: f64,
    ) -> finstack_quant_core::Result<()> {
        checked_add_scalar(
            &mut self.girr_xccy_basis_delta,
            ccy,
            delta,
            "girr_xccy_basis_delta",
        )
    }

    /// Add a CSR non-sec vega sensitivity.
    ///
    /// # Arguments
    ///
    /// * `issuer` - Issuer or reference-entity identifier.
    /// * `bucket` - CSR non-securitisation bucket (`1..=18`, MAR21.51).
    /// * `maturity` - Option maturity on the 5-point MAR21 vega grid (`0.5Y`, `1Y`, `3Y`, `5Y`, `10Y`).
    /// * `vega` - Volatility-scaled vega in base currency, sigma times dV/dsigma.
    ///
    /// # Errors
    ///
    /// Rejects blank identifiers, buckets outside `1..=18`, unsupported vega
    /// maturities, and non-finite amounts or sums, leaving the container
    /// unchanged.
    pub fn add_csr_nonsec_vega(
        &mut self,
        issuer: &str,
        bucket: u8,
        maturity: &str,
        vega: f64,
    ) -> finstack_quant_core::Result<()> {
        validate_identifier("csr_nonsec_vega.issuer", issuer)?;
        validate_bucket(
            "csr_nonsec_vega",
            bucket,
            super::params::csr::CSR_NONSEC_RISK_WEIGHTS,
        )?;
        validate_tenor(
            "csr_nonsec_vega.maturity",
            maturity,
            super::params::girr::FRTB_VEGA_TENORS,
        )?;
        checked_add_scalar(
            &mut self.csr_nonsec_vega,
            (issuer.to_string(), bucket, maturity.to_string()),
            vega,
            "csr_nonsec_vega",
        )
    }

    /// Add a CSR non-sec curvature sensitivity.
    ///
    /// # Arguments
    ///
    /// * `issuer` - Issuer or reference-entity identifier.
    /// * `bucket` - CSR non-securitisation bucket (`1..=18`, MAR21.51).
    /// * `cvr_up` - Curvature risk position under the upward spread shock.
    /// * `cvr_down` - Curvature risk position under the downward spread shock.
    ///
    /// # Errors
    ///
    /// Rejects blank identifiers, buckets outside `1..=18`, and non-finite
    /// values or sums, leaving the container unchanged.
    pub fn add_csr_nonsec_curvature(
        &mut self,
        issuer: &str,
        bucket: u8,
        cvr_up: f64,
        cvr_down: f64,
    ) -> finstack_quant_core::Result<()> {
        validate_identifier("csr_curvature.name", issuer)?;
        validate_bucket(
            "csr_nonsec_curvature",
            bucket,
            super::params::csr::CSR_NONSEC_RISK_WEIGHTS,
        )?;
        checked_add_curvature(
            &mut self.csr_nonsec_curvature,
            (issuer.to_string(), bucket),
            cvr_up,
            cvr_down,
            "csr_nonsec_curvature",
        )
    }

    /// Add a CSR securitisation (correlation trading portfolio) delta sensitivity.
    ///
    /// # Arguments
    ///
    /// * `tranche` - Tranche or index identifier.
    /// * `bucket` - Prescribed one-based CSR sec-CTP bucket (`1..=16`).
    /// * `tenor` - One of the five regulatory CSR credit-spread vertices (`0.5Y`, `1Y`, `3Y`, `5Y`, `10Y`).
    /// * `basis` - Bond versus CDS curve identifier; equal labels identify the same basis.
    /// * `delta` - Signed base-currency P&L per percentage-point credit-spread move; repeated complete keys accumulate.
    ///
    /// # Errors
    ///
    /// Rejects blank identifiers, buckets outside `1..=16`, unsupported CSR
    /// tenors, and non-finite amounts or sums, leaving the container unchanged.
    pub fn add_csr_sec_ctp_delta(
        &mut self,
        tranche: &str,
        bucket: u8,
        tenor: &str,
        basis: &str,
        delta: f64,
    ) -> finstack_quant_core::Result<()> {
        validate_identifier("csr_sec_ctp_delta.name", tranche)?;
        validate_identifier("csr_sec_ctp_delta.basis", basis)?;
        validate_bucket(
            "csr_sec_ctp_delta",
            bucket,
            super::params::csr::CSR_SEC_CTP_RISK_WEIGHTS,
        )?;
        validate_tenor(
            "csr_sec_ctp_delta.tenor",
            tenor,
            super::params::csr::CSR_DELTA_TENORS,
        )?;
        checked_add_scalar(
            &mut self.csr_sec_ctp_delta,
            (
                tranche.to_string(),
                bucket,
                tenor.to_string(),
                basis.to_string(),
            ),
            delta,
            "csr_sec_ctp_delta",
        )
    }

    /// Add a CSR sec-CTP vega sensitivity.
    ///
    /// # Arguments
    ///
    /// * `tranche` - Tranche or index identifier.
    /// * `bucket` - CSR sec-CTP bucket (`1..=16`, MAR21.59).
    /// * `maturity` - Option maturity on the 5-point MAR21 vega grid (`0.5Y`, `1Y`, `3Y`, `5Y`, `10Y`).
    /// * `vega` - Volatility-scaled vega in base currency, sigma times dV/dsigma.
    ///
    /// # Errors
    ///
    /// Rejects blank identifiers, buckets outside `1..=16`, unsupported vega
    /// maturities, and non-finite amounts or sums, leaving the container
    /// unchanged.
    pub fn add_csr_sec_ctp_vega(
        &mut self,
        tranche: &str,
        bucket: u8,
        maturity: &str,
        vega: f64,
    ) -> finstack_quant_core::Result<()> {
        validate_identifier("csr_sec_ctp_vega.name", tranche)?;
        validate_bucket(
            "csr_sec_ctp_vega",
            bucket,
            super::params::csr::CSR_SEC_CTP_RISK_WEIGHTS,
        )?;
        validate_tenor(
            "csr_sec_ctp_vega.maturity",
            maturity,
            super::params::girr::FRTB_VEGA_TENORS,
        )?;
        checked_add_scalar(
            &mut self.csr_sec_ctp_vega,
            (tranche.to_string(), bucket, maturity.to_string()),
            vega,
            "csr_sec_ctp_vega",
        )
    }

    /// Add a CSR sec-CTP curvature sensitivity.
    ///
    /// # Arguments
    ///
    /// * `tranche` - Tranche or index identifier.
    /// * `bucket` - CSR sec-CTP bucket (`1..=16`, MAR21.59).
    /// * `cvr_up` - Curvature risk position under the upward spread shock.
    /// * `cvr_down` - Curvature risk position under the downward spread shock.
    ///
    /// # Errors
    ///
    /// Rejects blank identifiers, buckets outside `1..=16`, and non-finite
    /// values or sums, leaving the container unchanged.
    pub fn add_csr_sec_ctp_curvature(
        &mut self,
        tranche: &str,
        bucket: u8,
        cvr_up: f64,
        cvr_down: f64,
    ) -> finstack_quant_core::Result<()> {
        validate_identifier("csr_curvature.name", tranche)?;
        validate_bucket(
            "csr_sec_ctp_curvature",
            bucket,
            super::params::csr::CSR_SEC_CTP_RISK_WEIGHTS,
        )?;
        checked_add_curvature(
            &mut self.csr_sec_ctp_curvature,
            (tranche.to_string(), bucket),
            cvr_up,
            cvr_down,
            "csr_sec_ctp_curvature",
        )
    }

    /// Add a CSR securitisation (non-CTP) delta sensitivity.
    ///
    /// # Arguments
    ///
    /// * `tranche` - Tranche identifier.
    /// * `bucket` - Prescribed one-based CSR sec non-CTP bucket (`1..=25`).
    /// * `tenor` - One of the five regulatory CSR credit-spread vertices (`0.5Y`, `1Y`, `3Y`, `5Y`, `10Y`).
    /// * `basis` - Bond versus CDS curve identifier; equal labels identify the same basis.
    /// * `delta` - Signed base-currency P&L per percentage-point credit-spread move; repeated complete keys accumulate.
    ///
    /// # Errors
    ///
    /// Rejects blank identifiers, buckets outside `1..=25`, unsupported CSR
    /// tenors, and non-finite amounts or sums, leaving the container unchanged.
    pub fn add_csr_sec_nonctp_delta(
        &mut self,
        tranche: &str,
        bucket: u8,
        tenor: &str,
        basis: &str,
        delta: f64,
    ) -> finstack_quant_core::Result<()> {
        validate_identifier("csr_sec_nonctp_delta.name", tranche)?;
        validate_identifier("csr_sec_nonctp_delta.basis", basis)?;
        validate_bucket(
            "csr_sec_nonctp_delta",
            bucket,
            super::params::csr::CSR_SEC_NONCTP_RISK_WEIGHTS,
        )?;
        validate_tenor(
            "csr_sec_nonctp_delta.tenor",
            tenor,
            super::params::csr::CSR_DELTA_TENORS,
        )?;
        checked_add_scalar(
            &mut self.csr_sec_nonctp_delta,
            (
                tranche.to_string(),
                bucket,
                tenor.to_string(),
                basis.to_string(),
            ),
            delta,
            "csr_sec_nonctp_delta",
        )
    }

    /// Add a CSR sec non-CTP vega sensitivity.
    ///
    /// # Arguments
    ///
    /// * `tranche` - Tranche identifier.
    /// * `bucket` - CSR sec non-CTP bucket (`1..=25`, MAR21.64).
    /// * `maturity` - Option maturity on the 5-point MAR21 vega grid (`0.5Y`, `1Y`, `3Y`, `5Y`, `10Y`).
    /// * `vega` - Volatility-scaled vega in base currency, sigma times dV/dsigma.
    ///
    /// # Errors
    ///
    /// Rejects blank identifiers, buckets outside `1..=25`, unsupported vega
    /// maturities, and non-finite amounts or sums, leaving the container
    /// unchanged.
    pub fn add_csr_sec_nonctp_vega(
        &mut self,
        tranche: &str,
        bucket: u8,
        maturity: &str,
        vega: f64,
    ) -> finstack_quant_core::Result<()> {
        validate_identifier("csr_sec_nonctp_vega.name", tranche)?;
        validate_bucket(
            "csr_sec_nonctp_vega",
            bucket,
            super::params::csr::CSR_SEC_NONCTP_RISK_WEIGHTS,
        )?;
        validate_tenor(
            "csr_sec_nonctp_vega.maturity",
            maturity,
            super::params::girr::FRTB_VEGA_TENORS,
        )?;
        checked_add_scalar(
            &mut self.csr_sec_nonctp_vega,
            (tranche.to_string(), bucket, maturity.to_string()),
            vega,
            "csr_sec_nonctp_vega",
        )
    }

    /// Add a CSR sec non-CTP curvature sensitivity.
    ///
    /// # Arguments
    ///
    /// * `tranche` - Tranche identifier.
    /// * `bucket` - CSR sec non-CTP bucket (`1..=25`, MAR21.64).
    /// * `cvr_up` - Curvature risk position under the upward spread shock.
    /// * `cvr_down` - Curvature risk position under the downward spread shock.
    ///
    /// # Errors
    ///
    /// Rejects blank identifiers, buckets outside `1..=25`, and non-finite
    /// values or sums, leaving the container unchanged.
    pub fn add_csr_sec_nonctp_curvature(
        &mut self,
        tranche: &str,
        bucket: u8,
        cvr_up: f64,
        cvr_down: f64,
    ) -> finstack_quant_core::Result<()> {
        validate_identifier("csr_curvature.name", tranche)?;
        validate_bucket(
            "csr_sec_nonctp_curvature",
            bucket,
            super::params::csr::CSR_SEC_NONCTP_RISK_WEIGHTS,
        )?;
        checked_add_curvature(
            &mut self.csr_sec_nonctp_curvature,
            (tranche.to_string(), bucket),
            cvr_up,
            cvr_down,
            "csr_sec_nonctp_curvature",
        )
    }

    /// Add a commodity vega sensitivity.
    ///
    /// # Arguments
    ///
    /// * `name` - Commodity identifier.
    /// * `bucket` - Commodity bucket (`1..=11`, MAR21.82).
    /// * `maturity` - Option maturity on the 5-point MAR21 vega grid (`0.5Y`, `1Y`, `3Y`, `5Y`, `10Y`).
    /// * `vega` - Volatility-scaled vega in base currency, sigma times dV/dsigma.
    ///
    /// # Errors
    ///
    /// Rejects blank identifiers, buckets outside `1..=11`, unsupported vega
    /// maturities, and non-finite amounts or sums, leaving the container
    /// unchanged.
    pub fn add_commodity_vega(
        &mut self,
        name: &str,
        bucket: u8,
        maturity: &str,
        vega: f64,
    ) -> finstack_quant_core::Result<()> {
        validate_identifier("commodity_vega.name", name)?;
        validate_bucket(
            "commodity_vega",
            bucket,
            super::params::commodity::COMMODITY_RISK_WEIGHTS,
        )?;
        validate_tenor(
            "commodity_vega.maturity",
            maturity,
            super::params::girr::FRTB_VEGA_TENORS,
        )?;
        checked_add_scalar(
            &mut self.commodity_vega,
            (name.to_string(), bucket, maturity.to_string()),
            vega,
            "commodity_vega",
        )
    }

    /// Add a commodity curvature sensitivity.
    ///
    /// # Arguments
    ///
    /// * `name` - Commodity identifier.
    /// * `bucket` - Commodity bucket (`1..=11`, MAR21.82).
    /// * `cvr_up` - Curvature risk position under the upward price shock.
    /// * `cvr_down` - Curvature risk position under the downward price shock.
    ///
    /// # Errors
    ///
    /// Rejects blank identifiers, buckets outside `1..=11`, and non-finite
    /// values or sums, leaving the container unchanged.
    pub fn add_commodity_curvature(
        &mut self,
        name: &str,
        bucket: u8,
        cvr_up: f64,
        cvr_down: f64,
    ) -> finstack_quant_core::Result<()> {
        validate_identifier("commodity_curvature.name", name)?;
        validate_bucket(
            "commodity_curvature",
            bucket,
            super::params::commodity::COMMODITY_RISK_WEIGHTS,
        )?;
        checked_add_curvature(
            &mut self.commodity_curvature,
            (name.to_string(), bucket),
            cvr_up,
            cvr_down,
            "commodity_curvature",
        )
    }

    /// Add a Default Risk Charge position.
    ///
    /// Positions are appended, not netted: `FrtbSbaEngine` nets
    /// long and short JTD per issuer at charge time.
    ///
    /// # Arguments
    ///
    /// * `position` - Signed JTD notional plus rating, sector, seniority and
    ///   asset-type classification; see [`DrcPosition`] for the sign and
    ///   LGD conventions.
    ///
    /// # Errors
    ///
    /// Rejects positions failing [`DrcPosition::validate`], leaving the
    /// container unchanged.
    pub fn add_drc_position(&mut self, position: DrcPosition) -> finstack_quant_core::Result<()> {
        position.validate()?;
        self.drc_positions.push(position);
        Ok(())
    }

    /// Add a Residual Risk Add-On position.
    ///
    /// # Arguments
    ///
    /// * `instrument_id` - Instrument identifier.
    /// * `notional` - Gross notional in the base currency.
    /// * `is_exotic` - `true` for an exotic underlying (1.0% weight), `false`
    ///   for other residual risk such as gap, correlation or behavioural
    ///   risk (0.1% weight).
    ///
    /// # Errors
    ///
    /// Rejects blank instrument identifiers and non-finite notionals, leaving
    /// the container unchanged.
    pub fn add_rrao_position(
        &mut self,
        instrument_id: &str,
        notional: f64,
        is_exotic: bool,
    ) -> finstack_quant_core::Result<()> {
        validate_identifier("rrao.instrument_id", instrument_id)?;
        validate_finite("rrao.notional", notional)?;
        self.rrao_exotic_notionals.push(RraoPosition {
            instrument_id: instrument_id.to_string(),
            notional,
            is_exotic,
        });
        Ok(())
    }
}

/// Delta, vega and curvature charges by risk class under one correlation scenario.
///
/// Risk classes whose charge is zero are omitted, as in the top-level
/// [`FrtbSbaResult`] maps. Amounts are in the reporting currency of the
/// sensitivities.
#[derive(
    Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct FrtbScenarioCharges {
    /// Delta risk charge by risk class under this scenario.
    pub delta_by_risk_class: BTreeMap<FrtbRiskClass, f64>,
    /// Vega risk charge by risk class under this scenario.
    pub vega_by_risk_class: BTreeMap<FrtbRiskClass, f64>,
    /// Curvature risk charge by risk class under this scenario.
    pub curvature_by_risk_class: BTreeMap<FrtbRiskClass, f64>,
}

/// Complete FRTB SBA capital charge result.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FrtbSbaResult {
    /// Total capital charge (sum of all components).
    pub total: f64,
    /// Delta risk charge by risk class.
    pub delta_by_risk_class: BTreeMap<FrtbRiskClass, f64>,
    /// Vega risk charge by risk class.
    pub vega_by_risk_class: BTreeMap<FrtbRiskClass, f64>,
    /// Curvature risk charge by risk class.
    pub curvature_by_risk_class: BTreeMap<FrtbRiskClass, f64>,
    /// Default Risk Charge (credit + equity).
    pub drc: f64,
    /// Residual Risk Add-On.
    pub rrao: f64,
    /// Which correlation scenario produced the binding charge for each component.
    pub binding_scenario: CorrelationScenario,
    /// Delta+Vega+Curvature charge under each scenario (for transparency).
    pub scenario_charges: BTreeMap<CorrelationScenario, f64>,
    /// Per-risk-class delta, vega and curvature charges under every evaluated
    /// correlation scenario, in the reporting currency.
    ///
    /// Has one entry per key of `scenario_charges`; the three maps of an
    /// entry sum to that scenario's `scenario_charges` value, and the entry
    /// for `binding_scenario` equals `delta_by_risk_class`,
    /// `vega_by_risk_class` and `curvature_by_risk_class`. Empty only when
    /// deserialized from JSON written before this field existed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub scenario_breakdown: BTreeMap<CorrelationScenario, FrtbScenarioCharges>,
    /// Policy metadata stamped by the computing layer: numeric mode, active
    /// rounding context, any applied FX policy, and the parallel-execution
    /// flag.
    #[serde(default)]
    pub meta: finstack_quant_core::config::ResultsMeta,
}
