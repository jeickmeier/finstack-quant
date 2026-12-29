//! Weighting schemes, per-position metrics, objective expressions, and internal solver tolerances.

use crate::error::{Error, Result};
use crate::types::{AttributeTest, AttributeValue};
use finstack_quant_valuations::metrics::MetricId;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// How optimization weights are defined.
///
/// # Conventions
///
/// `ValueWeight` and `NotionalWeight` are normalized portfolio shares, whereas
/// `UnitScaling` is a direct multiplier on current quantity for existing
/// positions.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum WeightingScheme {
    /// `w_i` is share of gross portfolio base-currency PV.
    ///
    /// Weights are computed against `gross_pv_base = Σ |pv_i|`, so for a
    /// long-only portfolio `∑ w_i = 1`. When shorts are permitted the sum can
    /// differ from `1` because shorts enter the denominator as absolute value
    /// while contributing negatively to `w_i`.
    ///
    /// Quantity reconstruction converts the target PV share back to
    /// `Position::quantity` via `pv_per_unit`, which is base-currency PV per
    /// 1.0 of [`crate::position::Position::scale_factor`] (a `Percentage`
    /// holding of `50` uses scale `0.5`, not raw `50`). Each candidate must
    /// have non-zero `pv_per_unit`. Zero-PV candidates are rejected at
    /// decision-space construction time under this scheme because their
    /// implied quantity would be undefined.
    /// Held existing positions retain their exact current quantity, including
    /// holdings with zero or negligible PV.
    #[default]
    ValueWeight,

    /// `w_i` is share of signed deal notional; still normalized so `∑ w_i = 1`
    /// on a long-only book (shorts enter the denominator as absolute value).
    ///
    /// Per-position notional is the absolute deal notional converted to portfolio
    /// base currency at the valuation date, multiplied by `scale_factor()`.
    /// Instruments that do not expose `notional()` fail under this scheme —
    /// there is no silent fallback to `scale_factor()` as a dollar proxy.
    /// Quantity reconstruction divides the target notional share by the
    /// instrument deal notional and writes the result back in
    /// `Position::quantity` units (lots, shares, or percentage points).
    NotionalWeight,

    /// `w_i` scales the current quantity (e.g. units or face value).
    ///
    /// Unlike `ValueWeight` and `NotionalWeight`, this is not a PV share.
    /// For existing positions, `w_i = 1.0` means "keep the current quantity",
    /// `w_i = 0.5` means "halve it", and `w_i = 0.0` means "close it".
    /// Existing multipliers are nonnegative by default; an explicit budget
    /// (required: the optimizer does not synthesize `Σ multipliers = 1`) or
    /// weight bound controls increases above one. Turnover is measured as
    /// the sum of absolute changes in these multipliers.
    /// Candidates are rejected under this scheme: they have no live quantity
    /// to scale, and a raw candidate quantity summed with multipliers in one
    /// budget or turnover row has no meaning.
    UnitScaling,
}

/// Where a per‑position scalar metric comes from.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum PerPositionMetric {
    /// Directly from `ValuationResult::get_measures` using a standard `MetricId`.
    ///
    /// Examples:
    /// - `Metric(MetricId::DurationMod)` for modified duration
    /// - `Metric(MetricId::Ytm)` for yield to maturity
    /// - `Metric(MetricId::Dv01)` for DV01
    ///
    /// # Units
    ///
    /// Size-independent measures (`ytm`, `duration_mod`, spreads) enter the
    /// LP as reported. A currency amount (`dv01`, `cs01`, `pv01`, `theta`,
    /// bucketed keys, as the metric registry declares them) is converted to
    /// base currency and expressed per unit of the weighting denominator:
    /// under `ValueWeight` it is the amount per unit of base PV, under
    /// `NotionalWeight` per unit of base notional, so `Σ wᵢ mᵢ` is the
    /// book's amount divided by gross PV (or gross notional). Under
    /// `UnitScaling` it is the position's amount in base currency, so
    /// `Σ wᵢ mᵢ` is the book's amount. A held position whose weight cannot
    /// carry an amount (zero PV under `ValueWeight`) is an error. Measures
    /// that grow with size but are not currency amounts (unqualified Greeks,
    /// factor quantities such as `delta::AAPL`) are rejected.
    ///
    /// Deserialization accepts only standard metric names
    /// ([`MetricId::parse_strict`]): an unknown name would otherwise become a
    /// custom metric that no position reports, and the optimizer would solve
    /// against all-zero coefficients. Custom and composite (bucketed) keys go
    /// through [`PerPositionMetric::CustomKey`].
    Metric(
        #[serde(deserialize_with = "deserialize_standard_metric")]
        #[schemars(with = "MetricId")]
        MetricId,
    ),

    /// From `ValuationResult::get_measures` using a string key (for custom or
    /// bucketed metrics stored by name). The key is classified like
    /// [`PerPositionMetric::Metric`], so currency amounts are normalized the
    /// same way and size-linear non-currency measures are rejected.
    CustomKey(String),

    /// Use the base currency PV of the position (after scaling).
    PvBase,

    /// Numeric attribute value from position attributes.
    Attribute(String),

    /// 1.0 if the attribute test passes, 0.0 otherwise.
    AttributeIndicator(AttributeTest),

    /// Constant scalar for all positions.
    Constant(f64),
}

/// Deserialize a standard [`MetricId`], rejecting unknown and custom names.
fn deserialize_standard_metric<'de, D>(deserializer: D) -> std::result::Result<MetricId, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let name = String::deserialize(deserializer)?;
    MetricId::parse_strict(&name).map_err(serde::de::Error::custom)
}

pub(super) fn validate_attribute_test(test: &AttributeTest) -> Result<()> {
    if let AttributeValue::Number(value) = test.value
        && !value.is_finite()
    {
        return Err(Error::invalid_input(format!(
            "attribute test '{}' numeric value must be finite, got {value}",
            test.key
        )));
    }
    Ok(())
}

impl PerPositionMetric {
    /// Validate finite scalar parameters inside this metric specification.
    pub(super) fn validate(&self) -> Result<()> {
        match self {
            Self::Constant(value) if !value.is_finite() => Err(Error::invalid_input(format!(
                "PerPositionMetric::Constant must be finite, got {value}"
            ))),
            Self::AttributeIndicator(test) => validate_attribute_test(test),
            _ => Ok(()),
        }
    }

    /// Resolve a metric against one decision item's values and attributes.
    ///
    /// # Arguments
    ///
    /// * `measures` - Instrument metric values keyed by canonical [`MetricId`].
    /// * `attributes` - Position attributes supplying numeric values or indicator tests.
    /// * `pv_base` - Held present value in the portfolio reporting currency.
    pub(crate) fn resolve(
        &self,
        measures: &IndexMap<MetricId, f64>,
        attributes: &IndexMap<String, AttributeValue>,
        pv_base: f64,
    ) -> Option<f64> {
        match self {
            Self::Metric(id) => measures.get(id).copied(),
            Self::CustomKey(key) => measures.get(key.as_str()).copied(),
            Self::PvBase => Some(pv_base),
            Self::Attribute(key) => attributes.get(key).and_then(AttributeValue::as_number),
            Self::AttributeIndicator(test) => {
                Some(if test.evaluate(attributes) { 1.0 } else { 0.0 })
            }
            Self::Constant(value) => Some(*value),
        }
    }
}

/// How to handle missing metrics for a position.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum MissingMetricPolicy {
    /// Treat missing as 0.0 (default, appropriate for duration‑like metrics).
    #[default]
    Zero,

    /// Freeze the position at its current quantity and drop missing inputs from metric
    /// coefficient vectors (`WeightedSum` and `ValueWeightedAverage` alike).
    ///
    /// Missing metrics are not treated as zero in the objective or in
    /// constraint rows: the coefficient is `0` and the name is omitted from
    /// a `ValueWeightedAverage` denominator, matching “excluded from
    /// constraint evaluation”. This applies to standard metrics, custom keys,
    /// and numeric attributes only where the expression's filter matches.
    Exclude,

    /// Fail with error if any required metric is missing.
    Strict,
}

/// Portfolio‑level scalar metric expressed in terms of position metrics + weights.
///
/// These expressions are intentionally restricted to linear or linearized forms
/// so they can be represented by the LP-based optimizer.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum MetricExpr {
    /// `sum_i w_i * m_i`, where `m_i` comes from a `PerPositionMetric`.
    WeightedSum {
        /// Per‑position metric to aggregate.
        metric: PerPositionMetric,
        /// Optional filter restricting which positions contribute.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        filter: Option<super::universe::PositionFilter>,
    },

    /// Value‑weighted average: `sum_i w_i * m_i`, with implicit `sum_i w_i == 1`.
    /// This is appropriate for duration or yield when weights are `ValueWeight`.
    ValueWeightedAverage {
        /// Per‑position metric to average.
        metric: PerPositionMetric,
        /// Optional filter restricting which positions contribute.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        filter: Option<super::universe::PositionFilter>,
    },
}

impl MetricExpr {
    /// Validate finite scalar parameters inside this expression and its optional filter.
    pub(super) fn validate(&self) -> Result<()> {
        match self {
            Self::WeightedSum { metric, filter }
            | Self::ValueWeightedAverage { metric, filter } => {
                metric.validate()?;
                if let Some(filter) = filter {
                    filter.validate()?;
                }
                Ok(())
            }
        }
    }
}

/// Optimization direction and target.
#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Objective {
    /// Maximize a portfolio‑level metric.
    Maximize(MetricExpr),
    /// Minimize a portfolio‑level metric.
    Minimize(MetricExpr),
}

impl Objective {
    /// Validate finite scalar parameters inside the objective expression.
    pub(super) fn validate(&self) -> Result<()> {
        match self {
            Self::Maximize(expr) | Self::Minimize(expr) => expr.validate(),
        }
    }
}

// ── Numerical tolerances ───────────────────────────────────────────────────
//
// The optimizer mixes several different scales (raw quantities, notionals,
// base-currency PVs, fractional weights, constraint slacks) in the same LP.
// Picking a single tolerance for all of them is wrong — a 1e-9 weight is
// genuinely negligible, while a 1e-9 base-currency-PV may not be. The
// constants below name each tolerance by what it gates, so future changes
// are easier to reason about and harder to miss.
//
// # Conventions
//
// - **`PV_PER_UNIT_TOL`**: smallest `|pv_per_unit|` we will divide by when
//   reconstructing implied quantities under `ValueWeight`. Below this we
//   either reject the candidate (decision-space) or set the implied
//   quantity to zero (LP solver) — see the call sites for which. Held existing
//   positions bypass reconstruction and retain their exact current quantity.
// - **`MIN_WEIGHT_TOL`**: smallest `|min_weight|` that we treat as
//   "non-zero" when classifying candidates as long-only or
//   long-short-eligible.
// - **`GROSS_BASE_TOL`**: smallest gross base-currency / notional value
//   below which weight normalization collapses to zero (avoids divide-by-
//   zero on hedged-flat books).
// - **`WEIGHT_TOL`**: smallest absolute weight we treat as a real position
//   when filtering the trade list output.
// - **`SLACK_TOL`**: absolute floor of both post-solve primal feasibility
//   verification and binding-slack clamping in the result envelope.
// - **`REL_FEASIBILITY_TOL`**: relative scale factor paired with `SLACK_TOL`
//   (`SLACK_TOL + REL_FEASIBILITY_TOL * scale`) during both post-solve
//   feasibility verification and binding-slack clamping so exact IEEE-754
//   optimal solutions at large institutional scales (`>= 1e10`) are neither
//   rejected on sub-ULP rounding residuals nor emitted with negative slacks or
//   omitted binding equalities.
//
// These are deliberately *not* a single global tolerance. The PV scale
// (`PV_PER_UNIT_TOL = 1e-12`) and the weight scale (`WEIGHT_TOL = 1e-9`)
// and the constraint-slack scale (`SLACK_TOL = 1e-6`) all live at
// different orders of magnitude because the quantities they gate live at
// different orders of magnitude.

/// Smallest absolute `pv_per_unit` we will divide by when reconstructing
/// implied quantities. Used by both decision-space candidate filtering
/// and LP-solver quantity reconstruction.
pub(super) const PV_PER_UNIT_TOL: f64 = 1e-12;

/// Smallest `|min_weight|` we treat as non-zero when classifying
/// candidates as "long-only-eligible" vs "shortable".
pub(super) const MIN_WEIGHT_TOL: f64 = 1e-12;

/// Smallest absolute gross base-currency PV / notional below which the
/// weight-normalization denominator is treated as effectively zero.
/// Hedged-flat portfolios with cancelling longs and shorts can land here
/// even when individual positions are far from zero.
pub(super) const GROSS_BASE_TOL: f64 = 1e-6;

/// Smallest absolute weight change we report in the post-solve trade list.
/// Candidate additions below this target weight are omitted from the rebalanced
/// portfolio; held existing quantities are preserved regardless of their weight.
pub(super) const WEIGHT_TOL: f64 = 1e-9;

/// Absolute floor of constraint slack tolerance for post-solve primal
/// feasibility verification and binding-slack clamping in the result envelope.
pub(super) const SLACK_TOL: f64 = 1e-6;

/// Relative tolerance factor paired with [`SLACK_TOL`] in both post-solve
/// primal feasibility verification and binding-slack clamping
/// (`SLACK_TOL + REL_FEASIBILITY_TOL * scale`), so exact IEEE-754 optimal
/// solutions at large institutional scales (`>= 1e10`) are neither falsely
/// rejected nor emitted with un-clamped sub-ULP residuals.
pub(super) const REL_FEASIBILITY_TOL: f64 = 1e-10;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn per_position_metric_deserializes_standard_names_only() {
        let dv01: PerPositionMetric =
            serde_json::from_str(r#"{"metric":"dv01"}"#).expect("standard metric");
        assert!(matches!(dv01, PerPositionMetric::Metric(id) if id == MetricId::Dv01));

        // An unknown name must not become a custom metric that solves to a
        // zero objective; composite keys belong in `custom_key`.
        for bad in ["bogus", "dv01x", "bucketed_dv01::USD-OIS::10y"] {
            let json = format!(r#"{{"metric":"{bad}"}}"#);
            assert!(
                serde_json::from_str::<PerPositionMetric>(&json).is_err(),
                "{bad} must be rejected"
            );
        }
        let custom: PerPositionMetric =
            serde_json::from_str(r#"{"custom_key":"bucketed_dv01::USD-OIS::10y"}"#)
                .expect("composite key via custom_key");
        assert!(matches!(custom, PerPositionMetric::CustomKey(_)));
    }
}
