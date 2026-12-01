//! Core types for volatility surface arbitrage detection.
//!
//! Defines the violation taxonomy, severity model, and aggregated report
//! structure used by all arbitrage checks. These types are serializable
//! for audit trails, Python/WASM interop, and downstream reporting.

use std::collections::BTreeMap;

/// A point on the volatility surface where an arbitrage condition is violated.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ArbitrageType {
    /// Call prices not convex in strike: C(K-d) - 2C(K) + C(K+d) < 0.
    /// Equivalently, implied density is negative at this strike.
    Butterfly,
    /// Adjacent call prices increase with strike or exceed vertical-spread payoff bounds.
    VerticalSpread,
    /// A sampled grid volatility falls outside the selected positive-volatility bounds.
    VolatilityBounds,
    /// Option value decreases with maturity at fixed strike:
    /// w(k, T2) < w(k, T1) for T2 > T1.
    CalendarSpread,
    /// Dupire local variance is non-positive: sigma^2_local(K, T) <= 0.
    /// This is the definitive no-arbitrage condition for a vol surface.
    LocalVolDensity,
    /// SVI-specific: Roger Lee moment formula violated.
    /// Wing slope |dw/dk| > 2 at extreme strikes.
    SviMomentBound,
    /// SVI-specific: Gatheral-Jacquier sufficient conditions for
    /// butterfly-free SVI not satisfied (density g(k) < 0).
    SviButterflyCondition,
    /// SVI-specific: cross-slice total variance ordering violated
    /// (calendar spread between SVI slices).
    SviCalendarSpread,
}

/// Categorical severity of an arbitrage violation.
///
/// Severity is a *function of magnitude relative to tolerance*, not of
/// arbitrage type. The same `Butterfly` violation can be `Negligible` (a
/// rounding artifact at deep wings) or `Critical` (negative density at ATM).
/// Use the `Ord` derive to filter or sort: `Negligible` < `Minor` < `Major`
/// < `Critical`.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ArbitrageSeverity {
    /// Violation is within numerical noise (< tolerance).
    /// Likely a finite-difference artifact, not a real arbitrage.
    Negligible,
    /// Small violation that may not be exploitable in practice
    /// given bid-ask spreads, but indicates surface quality issues.
    Minor,
    /// Material violation that would produce negative density or
    /// negative local vol in a region with meaningful option liquidity.
    Major,
    /// Severe violation: negative prices, negative total variance,
    /// or local vol density failure at ATM strikes.
    Critical,
}

impl std::fmt::Display for ArbitrageSeverity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Negligible => write!(f, "Negligible"),
            Self::Minor => write!(f, "Minor"),
            Self::Major => write!(f, "Major"),
            Self::Critical => write!(f, "Critical"),
        }
    }
}

/// A single arbitrage violation detected on a volatility surface.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ArbitrageViolation {
    /// What type of arbitrage condition was violated.
    pub violation_type: ArbitrageType,
    /// Where on the surface the violation occurs.
    pub location: ViolationLocation,
    /// Categorical severity.
    pub severity: ArbitrageSeverity,
    /// Magnitude in the units checked. For a SABR smile this is discounted premium;
    /// for a surface this is annual volatility, undiscounted premium, total variance,
    /// or the relevant density measure, according to the check.
    /// For butterfly: the negative second derivative value.
    /// For calendar spread: the variance decrease (w1 - w2) where w2 < w1.
    /// For local vol density: the negative local variance value.
    pub magnitude: f64,
    /// Human-readable description of the violation.
    pub description: String,
    /// Suggested adjustment to the implied vol at this point to
    /// remove the violation (in vol units, additive). `None` if no
    /// simple fix is available.
    pub suggested_fix: Option<f64>,
}

/// Aggregated arbitrage report for a volatility surface.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct ArbitrageReport {
    /// Identifier of the volatility surface checked; anonymous SABR smiles use `sabr-smile`.
    pub vol_surface_id: String,
    /// All violations found, sorted by severity (critical first).
    pub violations: Vec<ArbitrageViolation>,
    /// Whether the surface passes all checks (no violations above Negligible).
    pub passed: bool,
    /// Count of violations by type.
    pub counts_by_type: BTreeMap<ArbitrageType, usize>,
    /// Count of violations by severity.
    pub counts_by_severity: BTreeMap<ArbitrageSeverity, usize>,
}

impl ArbitrageReport {
    pub(crate) fn from_violations(
        vol_surface_id: String,
        mut violations: Vec<ArbitrageViolation>,
        min_severity: ArbitrageSeverity,
    ) -> Self {
        violations.retain(|violation| violation.severity >= min_severity);
        violations.sort_by_key(|violation| std::cmp::Reverse(violation.severity));

        let mut counts_by_type = BTreeMap::new();
        let mut counts_by_severity = BTreeMap::new();
        for violation in &violations {
            *counts_by_type.entry(violation.violation_type).or_default() += 1;
            *counts_by_severity.entry(violation.severity).or_default() += 1;
        }
        let passed = !violations
            .iter()
            .any(|violation| violation.severity > ArbitrageSeverity::Negligible);

        Self {
            vol_surface_id,
            violations,
            passed,
            counts_by_type,
            counts_by_severity,
        }
    }
}
