//! Core types for volatility surface arbitrage detection.
//!
//! Defines the violation taxonomy, coverage, and aggregated report
//! structure used by all arbitrage checks. These types are serializable
//! for audit trails, Python/WASM interop, and downstream reporting.

use std::collections::BTreeMap;

/// A point on the volatility surface where an arbitrage condition is violated.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ViolationLocation {
    /// Strike, log-moneyness, or the secondary-axis coordinate of a volatility bound violation.
    pub strike: f64,
    /// Expiry (years) at which the violation occurs.
    pub expiry: f64,
    /// For calendar spread violations: the adjacent expiry involved.
    pub adjacent_expiry: Option<f64>,
}

/// Classification of the arbitrage condition that was violated.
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
pub enum ArbitrageType {
    /// Call prices not convex in strike: C(K-d) - 2C(K) + C(K+d) < 0.
    /// Equivalently, implied density is negative at this strike.
    Butterfly,
    /// Adjacent call prices increase with strike or exceed vertical-spread payoff bounds.
    VerticalSpread,
    /// A sampled grid volatility falls outside the selected positive-volatility bounds.
    VolatilityBounds,
    /// Sampled call premium is outside the bounds of the quote pricing law.
    PremiumBounds,
    /// Total variance decreases with maturity at fixed log-forward moneyness.
    /// w(k, T2) < w(k, T1) for T2 > T1.
    CalendarSpread,
    /// Nonpositive dimensionless Dupire density factor.
    LocalVolDensity,
    /// Negative total variance derivative per model year at fixed moneyness.
    LocalVolTimeSlope,
}

/// Verdict for a selected check or for a whole surface.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ArbitrageStatus {
    /// A selected pricing or density criterion breached.
    Failed,
    /// Available probes found no breach, but required coverage was missing.
    Incomplete,
    /// All selected probes completed without a breach.
    Passed,
}

/// Coverage and financial verdict for one selected family of probes.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CheckCoverage {
    /// Selected family, such as call_price_spreads or calendar_spread.
    pub check: String,
    /// Number of probe locations actually evaluated.
    pub evaluated: usize,
    /// Number of locations required to complete the selected checks.
    pub required: usize,
    /// Number of criteria breached by this family.
    pub breaches: usize,
    /// Outcome for this family; any criterion breach takes precedence.
    pub status: ArbitrageStatus,
    /// Locations this family could not evaluate, each with the reason. At
    /// most `required - evaluated` entries; empty when every probe ran.
    pub gaps: Vec<String>,
}

impl CheckCoverage {
    pub(crate) fn new(
        check: &str,
        evaluated: usize,
        required: usize,
        violations: &[ArbitrageViolation],
        gaps: Vec<String>,
    ) -> Self {
        let status = if !violations.is_empty() {
            ArbitrageStatus::Failed
        } else if evaluated < required || required == 0 {
            ArbitrageStatus::Incomplete
        } else {
            ArbitrageStatus::Passed
        };
        Self {
            check: check.into(),
            evaluated,
            required,
            breaches: violations.len(),
            status,
            gaps,
        }
    }
}

/// A single arbitrage violation detected on a volatility surface.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ArbitrageViolation {
    /// What type of arbitrage condition was violated.
    pub violation_type: ArbitrageType,
    /// Where on the surface the violation occurs.
    pub location: ViolationLocation,
    /// Magnitude in the units checked. For a SABR smile this is unit forward premium;
    /// for a surface this is annual volatility, undiscounted premium, total variance,
    /// or the relevant density measure, according to the check.
    /// For butterfly: the negative second derivative value.
    /// For calendar spread: the variance decrease (w1 - w2) where w2 < w1.
    /// For local volatility: the magnitude of the negative density or total-variance slope.
    pub magnitude: f64,
    /// Human-readable description of the violation.
    pub description: String,
}

/// Aggregated arbitrage report for a volatility surface.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawArbitrageReport")]
pub struct ArbitrageReport {
    /// Identifier of the volatility surface checked; anonymous SABR smiles use `sabr-smile`.
    pub vol_surface_id: String,
    /// All detected breaches in check and source order.
    pub violations: Vec<ArbitrageViolation>,
    /// Overall verdict; a breach takes precedence over missing coverage.
    pub status: ArbitrageStatus,
    /// One entry per selected family, in evaluation order, with the locations
    /// it could not evaluate.
    pub coverage: Vec<CheckCoverage>,
    /// Count of violations by type.
    pub counts_by_type: BTreeMap<ArbitrageType, usize>,
}

#[derive(serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawArbitrageReport {
    vol_surface_id: String,
    violations: Vec<ArbitrageViolation>,
    status: ArbitrageStatus,
    coverage: Vec<CheckCoverage>,
    counts_by_type: BTreeMap<ArbitrageType, usize>,
}

impl TryFrom<RawArbitrageReport> for ArbitrageReport {
    type Error = finstack_quant_core::Error;

    fn try_from(raw: RawArbitrageReport) -> Result<Self, Self::Error> {
        let invalid = || {
            Self::Error::Validation(
                "inconsistent surface arbitrage report coverage or summary".into(),
            )
        };
        let mut used = std::collections::BTreeSet::new();
        let mut breaches = 0_usize;
        for entry in &raw.coverage {
            let expected = if entry.breaches > 0 {
                ArbitrageStatus::Failed
            } else if entry.evaluated < entry.required || entry.required == 0 {
                ArbitrageStatus::Incomplete
            } else {
                ArbitrageStatus::Passed
            };
            if entry.check.is_empty()
                || (entry.evaluated == 0 && entry.breaches != 0)
                || entry.evaluated > entry.required
                || entry.gaps.len() > entry.required - entry.evaluated
                || entry.status != expected
                || !used.insert(entry.check.as_str())
            {
                return Err(invalid());
            }
            breaches = breaches.checked_add(entry.breaches).ok_or_else(invalid)?;
        }
        if raw.vol_surface_id.trim().is_empty()
            || raw.coverage.is_empty()
            || raw.violations.len() != breaches
        {
            return Err(invalid());
        }
        for finding in &raw.violations {
            let location = &finding.location;
            if !location.expiry.is_finite()
                || location.expiry <= 0.0
                || !location.strike.is_finite()
                || location
                    .adjacent_expiry
                    .is_some_and(|t| !t.is_finite() || t <= 0.0 || t >= location.expiry)
                || (finding.violation_type == ArbitrageType::CalendarSpread)
                    != location.adjacent_expiry.is_some()
                || !finding.magnitude.is_finite()
                || finding.magnitude < 0.0
                || finding.description.trim().is_empty()
            {
                return Err(invalid());
            }
        }
        for (family, kind) in [
            ("dupire_density", ArbitrageType::LocalVolDensity),
            ("dupire_time_slope", ArbitrageType::LocalVolTimeSlope),
        ] {
            let actual = raw
                .violations
                .iter()
                .filter(|v| v.violation_type == kind)
                .count();
            let claimed = raw
                .coverage
                .iter()
                .find(|c| c.check == family)
                .map_or(0, |c| c.breaches);
            if actual != claimed {
                return Err(invalid());
            }
        }
        if raw
            .coverage
            .iter()
            .any(|c| c.gaps.iter().any(|g| g.trim().is_empty()))
        {
            return Err(invalid());
        }
        let report = Self::from_violations(raw.vol_surface_id, raw.violations, raw.coverage);
        if report.status != raw.status || report.counts_by_type != raw.counts_by_type {
            return Err(invalid());
        }
        Ok(report)
    }
}

impl ArbitrageReport {
    pub(crate) fn from_violations(
        vol_surface_id: String,
        violations: Vec<ArbitrageViolation>,
        coverage: Vec<CheckCoverage>,
    ) -> Self {
        let mut counts_by_type = BTreeMap::new();
        for violation in &violations {
            *counts_by_type.entry(violation.violation_type).or_default() += 1;
        }
        let status = if !violations.is_empty() {
            ArbitrageStatus::Failed
        } else if coverage.is_empty()
            || coverage
                .iter()
                .any(|entry| entry.status != ArbitrageStatus::Passed)
        {
            ArbitrageStatus::Incomplete
        } else {
            ArbitrageStatus::Passed
        };
        Self {
            vol_surface_id,
            violations,
            status,
            coverage,
            counts_by_type,
        }
    }

    /// Export arbitrage violations as a columnar [`finstack_quant_core::table::TableEnvelope`].
    ///
    /// Columns are `violation_type`, `strike`, `expiry`, nullable
    /// `adjacent_expiry`, `magnitude`, and `description`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if a violation label or table cannot be represented.
    pub fn to_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        use finstack_quant_core::wire::serde_label;

        let n = self.violations.len();
        let mut violation_type = Vec::with_capacity(n);
        let mut strike = Vec::with_capacity(n);
        let mut expiry = Vec::with_capacity(n);
        let mut adjacent_expiry = Vec::with_capacity(n);
        let mut magnitude = Vec::with_capacity(n);
        let mut description = Vec::with_capacity(n);

        for v in &self.violations {
            violation_type.push(serde_label(&v.violation_type)?);
            strike.push(v.location.strike);
            expiry.push(v.location.expiry);
            adjacent_expiry.push(v.location.adjacent_expiry);
            magnitude.push(v.magnitude);
            description.push(v.description.clone());
        }

        TableEnvelope::new(
            vec![
                TableColumn::new("violation_type", TableColumnData::String(violation_type)),
                TableColumn::float64("strike", strike),
                TableColumn::float64("expiry", expiry),
                TableColumn::new(
                    "adjacent_expiry",
                    TableColumnData::NullableFloat64(adjacent_expiry),
                ),
                TableColumn::float64("magnitude", magnitude),
                TableColumn::new("description", TableColumnData::String(description)),
            ],
            Default::default(),
        )
    }
}
