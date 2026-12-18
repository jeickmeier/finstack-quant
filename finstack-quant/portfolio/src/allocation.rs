//! Strategy-level capital allocation schemes with exact capital apportionment.

use std::cmp::Reverse;
use std::collections::BTreeSet;

use crate::error::{Error, Result};
use finstack_quant_core::math::linalg::{
    ScaledFloat, cholesky_correlation, cholesky_decomposition, covariance_to_correlation,
    scaled_float_sum, symmetric_quadratic_form,
};
use finstack_quant_core::math::stats::std_dev;
use finstack_quant_core::math::summation::neumaier_sum;
use finstack_quant_core::wire::{DateWire, DecimalWire};
use num_rational::BigRational;
use num_traits::{Signed, ToPrimitive, Zero};
use rust_decimal::{Decimal, RoundingStrategy};
use serde::{Deserialize, Deserializer, Serialize};

/// Canonical rounding and apportionment rule identifier published on allocation diagnostics.
pub const CAPITAL_ROUNDING_RULE: &str = "half_to_even_largest_remainder_input_order";

/// Maximum allowed decimal scale for allocated capital amounts.
pub const MAX_CAPITAL_DECIMAL_PLACES: u32 = 12;

/// Maximum permitted coordinate-descent sweeps for risk-budget solving.
pub const MAX_RISK_BUDGET_SWEEPS: usize = 10_000;

/// Weight and risk-share sum conservation bound (eight binary64 ULPs around unity).
const SUM_CONSERVATION_TOLERANCE: f64 = 8.0 * f64::EPSILON;

/// Strategy allocation scheme.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AllocationScheme {
    /// Equal weights across all strategies.
    Equal,
    /// Caller-supplied exact fixed weights.
    Fixed,
    /// Inverse sample-volatility weights from aligned strategy returns.
    InverseVolatility,
    /// Target risk-contribution weights from covariance and budgets.
    RiskBudget,
}

/// Ordered return sample provenance required by `inverse_volatility`.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AllocationSampleProvenance {
    /// Strictly increasing actual valuation dates aligned across every sleeve
    /// (`len >= 3`, defining `len - 1 >= 2` return intervals).
    pub dates: Vec<DateWire>,
    /// Return convention and data source label (for example `"daily_simple_total_return"`).
    pub return_basis: String,
    /// Reporting or return currency label (for example `"USD"`).
    pub currency: String,
}

/// Ordered covariance matrix and provenance required by `risk_budget`.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AllocationCovarianceProvenance {
    /// Strategy identifiers matching the request `strategies` in exact length and order.
    pub strategy_ids: Vec<String>,
    /// Symmetric `n × n` covariance matrix values in row-major nested-list form.
    pub values: Vec<Vec<f64>>,
    /// Covariance horizon/frequency label (for example `"annual"` or `"daily_252"`).
    pub horizon: String,
    /// Covariance estimation provenance label (for example `"sample"` or `"shrinkage"`).
    pub source: String,
}

/// Explicit convergence controls required by `risk_budget`.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RiskBudgetControls {
    /// Maximum allowed relative risk-share error `max_i |rc_i / b_i - 1|`, strictly in `(0, 1)`.
    pub tolerance: f64,
    /// Maximum number of cyclic coordinate descent sweeps, in `1..=10_000`.
    pub max_sweeps: usize,
}

/// Per-strategy allocation input row.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StrategyAllocationInput {
    /// Stable strategy identifier.
    pub id: String,
    /// Exact nonnegative fixed weight for the `fixed` scheme; forbidden for other schemes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed_weight: Option<DecimalWire>,
    /// Simple total decimal returns matching `sample.dates` intervals for `inverse_volatility`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub returns: Vec<f64>,
    /// Exact nonnegative target risk-budget fraction for `risk_budget`; forbidden otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk_budget: Option<DecimalWire>,
}

/// JSON specification for strategy-level allocation.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WeightAllocationSpec {
    /// Allocation scheme to apply.
    pub scheme: AllocationScheme,
    /// Exact signed total capital to apportion across strategies.
    pub total_capital: DecimalWire,
    /// Explicit decimal scale for capital apportionment (`0..=12`).
    pub capital_decimal_places: u32,
    /// Ordered strategy input rows (unique non-empty IDs).
    pub strategies: Vec<StrategyAllocationInput>,
    /// Aligned return dates and provenance required for `inverse_volatility`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample: Option<AllocationSampleProvenance>,
    /// Ordered covariance matrix and provenance required for `risk_budget`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub covariance: Option<AllocationCovarianceProvenance>,
    /// Explicit solver convergence controls required for `risk_budget`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk_budget_controls: Option<RiskBudgetControls>,
}

/// Summary of the aligned return sample published on `inverse_volatility` results.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AllocationSampleSummary {
    /// First valuation date in the aligned sample.
    pub start_date: DateWire,
    /// Final valuation date in the aligned sample.
    pub end_date: DateWire,
    /// Number of aligned return intervals (`dates.len() - 1`).
    pub observation_count: usize,
    /// Return convention and data source label.
    pub return_basis: String,
    /// Reporting or return currency label.
    pub currency: String,
}

/// Risk-budget solver and convergence diagnostics published on `risk_budget` results.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RiskBudgetDiagnostics {
    /// Covariance horizon/frequency label from the input provenance.
    pub horizon: String,
    /// Covariance source label from the input provenance.
    pub source: String,
    /// Requested relative risk-share convergence tolerance.
    pub tolerance: f64,
    /// Configured maximum sweep count.
    pub max_sweeps: usize,
    /// Actual cyclic coordinate-descent sweeps performed (`0` when initial point converges).
    pub sweeps: usize,
    /// Number of active sleeves with strictly positive risk budget.
    pub active_count: usize,
    /// Maximum achieved relative risk-share error `max_i |rc_i / b_i - 1|` across active sleeves.
    pub max_relative_error: f64,
    /// Sum of achieved Euler risk contributions across all sleeves.
    pub risk_contributions_sum: f64,
    /// Portfolio volatility `sqrt(wᵀ Σ w)` when representable as finite binary64.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub portfolio_volatility: Option<f64>,
}

/// Per-strategy allocation output row.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct StrategyAllocation {
    /// Strategy identifier.
    pub id: String,
    /// Normalized portfolio allocation weight as finite binary64.
    pub weight: f64,
    /// Exact decimal allocation weight when supplied under the `fixed` scheme.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exact_weight: Option<DecimalWire>,
    /// Exact apportioned capital rounded at `capital_decimal_places`.
    pub capital: DecimalWire,
    /// Binary64 presentation view of `capital`.
    pub capital_f64: f64,
    /// Sample return standard deviation under `inverse_volatility`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volatility: Option<f64>,
    /// Exact target risk-budget fraction under `risk_budget`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_risk_budget: Option<DecimalWire>,
    /// Achieved Euler risk-contribution share under `risk_budget`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk_contribution: Option<f64>,
    /// Absolute risk-contribution residual `rc_i - b_i` under `risk_budget`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk_contribution_residual: Option<f64>,
    /// Relative risk-contribution error `rc_i / b_i - 1` for active `risk_budget` sleeves.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relative_risk_error: Option<f64>,
    /// Whether the sleeve carries positive risk budget under `risk_budget`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_active: Option<bool>,
}

/// Portfolio-level allocation diagnostics.
#[derive(Clone, Debug, Deserialize, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AllocationDiagnostics {
    /// Exact caller-requested total capital before precision rounding.
    pub requested_total_capital: DecimalWire,
    /// Exact total capital rounded to `capital_decimal_places` (half-to-even).
    pub rounded_total_capital: DecimalWire,
    /// Decimal places applied to capital apportionment.
    pub capital_decimal_places: u32,
    /// Canonical rounding and largest-remainder apportionment rule identifier.
    pub rounding_rule: String,
    /// Sum of allocation weights.
    pub weights_sum: f64,
    /// Gross leverage, equal to sum of absolute weights.
    pub leverage: f64,
    /// Aligned return sample metadata when `scheme == inverse_volatility`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample: Option<AllocationSampleSummary>,
    /// Risk-budget solver summary when `scheme == risk_budget`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk_budget: Option<RiskBudgetDiagnostics>,
}

/// Strategy allocation result.
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WeightAllocationResult {
    /// Allocation scheme applied.
    pub scheme: AllocationScheme,
    /// Per-strategy allocation rows in input order.
    pub allocations: Vec<StrategyAllocation>,
    /// Portfolio-level allocation, rounding, and solver diagnostics.
    pub diagnostics: AllocationDiagnostics,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WeightAllocationResultRaw {
    scheme: AllocationScheme,
    allocations: Vec<StrategyAllocation>,
    diagnostics: AllocationDiagnostics,
}

impl<'de> Deserialize<'de> for WeightAllocationResult {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        let raw = WeightAllocationResultRaw::deserialize(deserializer)?;
        let result = Self {
            scheme: raw.scheme,
            allocations: raw.allocations,
            diagnostics: raw.diagnostics,
        };
        result.validate().map_err(serde::de::Error::custom)?;
        Ok(result)
    }
}

/// Allocate strategy weights and apportion exact capital from a typed specification.
///
/// Capital apportionment uses exact arbitrary-precision rational quotas,
/// half-to-even rounding of `total_capital` to `capital_decimal_places`, and
/// deterministic largest-remainder minor-unit distribution breaking ties in
/// strategy input order.
///
/// # Arguments
///
/// * `spec` - [`WeightAllocationSpec`] selecting the allocation scheme,
///   exact `total_capital`, explicit `capital_decimal_places`, strategy inputs,
///   and scheme-specific sample or covariance metadata.
///
/// # Errors
///
/// - Returns [`Error::InvalidInput`] for schema/scheme mismatches, non-unique
///   IDs, invalid dates/returns, zero-volatility sleeves, non-exact fixed or
///   risk-budget totals, asymmetric/indefinite covariance, or singular active
///   covariance blocks.
/// - Returns [`Error::NumericalRange`] if a positive weight, solver iterate,
///   or apportioned capital overflows or underflows its representable domain.
/// - Returns [`Error::SolverExhausted`] when cyclic coordinate descent fails
///   to satisfy `risk_budget_controls.tolerance` within `max_sweeps`.
pub fn allocate_weights(spec: &WeightAllocationSpec) -> Result<WeightAllocationResult> {
    spec.validate_common()?;

    let mut exact_weights = vec![None; spec.strategies.len()];
    let mut volatilities = vec![None; spec.strategies.len()];
    let mut target_risk_budgets = vec![None; spec.strategies.len()];
    let mut risk_contributions = vec![None; spec.strategies.len()];
    let mut risk_residuals = vec![None; spec.strategies.len()];
    let mut relative_errors = vec![None; spec.strategies.len()];
    let mut active_flags = vec![None; spec.strategies.len()];
    let mut sample_summary = None;
    let mut risk_budget_diagnostics = None;

    let (weights, shares): (Vec<f64>, Vec<BigRational>) = match spec.scheme {
        AllocationScheme::Equal => equal_weights(spec.strategies.len())?,
        AllocationScheme::Fixed => {
            let (weights, decimals, shares) = fixed_weights(&spec.strategies)?;
            exact_weights = decimals.into_iter().map(Some).collect();
            (weights, shares)
        }
        AllocationScheme::InverseVolatility => {
            let sample = spec.sample.as_ref().ok_or_else(|| {
                Error::invalid_input(
                    "allocation sample metadata is required for inverse_volatility",
                )
            })?;
            let (weights, vols, summary) = inverse_volatility_weights(&spec.strategies, sample)?;
            let shares = shares_from_f64_weights(&weights)?;
            volatilities = vols.into_iter().map(Some).collect();
            sample_summary = Some(summary);
            (weights, shares)
        }
        AllocationScheme::RiskBudget => {
            let covariance = spec.covariance.as_ref().ok_or_else(|| {
                Error::invalid_input("allocation covariance is required for risk_budget scheme")
            })?;
            let controls = spec.risk_budget_controls.ok_or_else(|| {
                Error::invalid_input(
                    "allocation risk_budget_controls is required for risk_budget scheme",
                )
            })?;
            let solved = risk_budget_weights(&spec.strategies, covariance, controls)?;
            let shares = shares_from_f64_weights(&solved.weights)?;
            target_risk_budgets = solved.target_budgets.into_iter().map(Some).collect();
            risk_contributions = solved.risk_contributions.into_iter().map(Some).collect();
            risk_residuals = solved.risk_residuals.into_iter().map(Some).collect();
            relative_errors = solved.relative_errors;
            active_flags = solved.active_flags.into_iter().map(Some).collect();
            risk_budget_diagnostics = Some(solved.diagnostics);
            (solved.weights, shares)
        }
    };

    let (capitals, rounded_total) = apportion_capital_from_shares(
        spec.total_capital.0,
        spec.capital_decimal_places,
        &shares,
        &spec.strategies,
    )?;

    let mut allocations = Vec::with_capacity(spec.strategies.len());
    for (idx, strategy) in spec.strategies.iter().enumerate() {
        let capital = capitals[idx];
        let capital_f64 = decimal_to_finite_f64(capital, "allocated capital")?;
        allocations.push(StrategyAllocation {
            id: strategy.id.clone(),
            weight: weights[idx],
            exact_weight: exact_weights[idx],
            capital: DecimalWire(capital),
            capital_f64,
            volatility: volatilities[idx],
            target_risk_budget: target_risk_budgets[idx],
            risk_contribution: risk_contributions[idx],
            risk_contribution_residual: risk_residuals[idx],
            relative_risk_error: relative_errors[idx],
            is_active: active_flags[idx],
        });
    }

    let weights_sum = neumaier_sum(weights.iter().copied())?;
    let leverage = neumaier_sum(weights.iter().map(|w| w.abs()))?;
    let result = WeightAllocationResult {
        scheme: spec.scheme,
        allocations,
        diagnostics: AllocationDiagnostics {
            requested_total_capital: spec.total_capital,
            rounded_total_capital: DecimalWire(rounded_total),
            capital_decimal_places: spec.capital_decimal_places,
            rounding_rule: CAPITAL_ROUNDING_RULE.to_string(),
            weights_sum,
            leverage,
            sample: sample_summary,
            risk_budget: risk_budget_diagnostics,
        },
    };
    result.validate()?;
    Ok(result)
}

impl WeightAllocationSpec {
    /// Parse an allocation specification from its JSON wire form.
    ///
    /// # Arguments
    ///
    /// * `spec_json` - UTF-8 JSON object matching [`WeightAllocationSpec`];
    ///   unknown fields are rejected.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidInput`] when the text is invalid JSON or does
    /// not satisfy the specification schema.
    pub fn from_json(spec_json: &str) -> Result<Self> {
        serde_json::from_str(spec_json)
            .map_err(|err| Error::invalid_input(format!("invalid allocation JSON: {err}")))
    }

    fn validate_common(&self) -> Result<()> {
        if self.strategies.is_empty() {
            return Err(Error::invalid_input(
                "allocation requires at least one strategy",
            ));
        }
        if self.capital_decimal_places > MAX_CAPITAL_DECIMAL_PLACES {
            return Err(Error::invalid_input(format!(
                "allocation capital_decimal_places must be <= {MAX_CAPITAL_DECIMAL_PLACES}, got {}",
                self.capital_decimal_places
            )));
        }
        let mut ids = BTreeSet::new();
        for strategy in &self.strategies {
            if strategy.id.trim().is_empty() {
                return Err(Error::invalid_input(
                    "allocation strategy id must not be empty",
                ));
            }
            if !ids.insert(strategy.id.as_str()) {
                return Err(Error::invalid_input(format!(
                    "allocation strategy id '{}' is duplicated",
                    strategy.id
                )));
            }
        }
        self.validate_scheme_fields()
    }

    fn validate_scheme_fields(&self) -> Result<()> {
        match self.scheme {
            AllocationScheme::Equal => {
                reject_if_present(self.sample.is_some(), "equal", "sample")?;
                reject_if_present(self.covariance.is_some(), "equal", "covariance")?;
                reject_if_present(
                    self.risk_budget_controls.is_some(),
                    "equal",
                    "risk_budget_controls",
                )?;
                for s in &self.strategies {
                    reject_strategy_field(
                        s.fixed_weight.is_some(),
                        "equal",
                        &s.id,
                        "fixed_weight",
                    )?;
                    reject_strategy_field(!s.returns.is_empty(), "equal", &s.id, "returns")?;
                    reject_strategy_field(s.risk_budget.is_some(), "equal", &s.id, "risk_budget")?;
                }
            }
            AllocationScheme::Fixed => {
                reject_if_present(self.sample.is_some(), "fixed", "sample")?;
                reject_if_present(self.covariance.is_some(), "fixed", "covariance")?;
                reject_if_present(
                    self.risk_budget_controls.is_some(),
                    "fixed",
                    "risk_budget_controls",
                )?;
                for s in &self.strategies {
                    if s.fixed_weight.is_none() {
                        return Err(Error::invalid_input(format!(
                            "allocation strategy '{}' missing fixed_weight",
                            s.id
                        )));
                    }
                    reject_strategy_field(!s.returns.is_empty(), "fixed", &s.id, "returns")?;
                    reject_strategy_field(s.risk_budget.is_some(), "fixed", &s.id, "risk_budget")?;
                }
            }
            AllocationScheme::InverseVolatility => {
                if self.sample.is_none() {
                    return Err(Error::invalid_input(
                        "allocation sample is required for inverse_volatility scheme",
                    ));
                }
                reject_if_present(
                    self.covariance.is_some(),
                    "inverse_volatility",
                    "covariance",
                )?;
                reject_if_present(
                    self.risk_budget_controls.is_some(),
                    "inverse_volatility",
                    "risk_budget_controls",
                )?;
                for s in &self.strategies {
                    reject_strategy_field(
                        s.fixed_weight.is_some(),
                        "inverse_volatility",
                        &s.id,
                        "fixed_weight",
                    )?;
                    if s.returns.is_empty() {
                        return Err(Error::invalid_input(format!(
                            "allocation strategy '{}' missing returns for inverse_volatility",
                            s.id
                        )));
                    }
                    reject_strategy_field(
                        s.risk_budget.is_some(),
                        "inverse_volatility",
                        &s.id,
                        "risk_budget",
                    )?;
                }
            }
            AllocationScheme::RiskBudget => {
                reject_if_present(self.sample.is_some(), "risk_budget", "sample")?;
                if self.covariance.is_none() {
                    return Err(Error::invalid_input(
                        "allocation covariance is required for risk_budget scheme",
                    ));
                }
                if self.risk_budget_controls.is_none() {
                    return Err(Error::invalid_input(
                        "allocation risk_budget_controls is required for risk_budget scheme",
                    ));
                }
                for s in &self.strategies {
                    reject_strategy_field(
                        s.fixed_weight.is_some(),
                        "risk_budget",
                        &s.id,
                        "fixed_weight",
                    )?;
                    reject_strategy_field(!s.returns.is_empty(), "risk_budget", &s.id, "returns")?;
                    if s.risk_budget.is_none() {
                        return Err(Error::invalid_input(format!(
                            "allocation strategy '{}' missing risk_budget",
                            s.id
                        )));
                    }
                }
            }
        }
        Ok(())
    }
}

impl WeightAllocationResult {
    /// Validate internal consistency, conservation invariants, and exact capital apportionment.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidInput`] if any scheme field, strategy uniqueness,
    /// sum conservation, solver diagnostic, or rederived capital apportionment fails.
    pub fn validate(&self) -> Result<()> {
        if self.allocations.is_empty() {
            return Err(Error::invalid_input(
                "allocation result must contain at least one strategy",
            ));
        }
        if self.diagnostics.capital_decimal_places > MAX_CAPITAL_DECIMAL_PLACES {
            return Err(Error::invalid_input(format!(
                "allocation capital_decimal_places must be <= {MAX_CAPITAL_DECIMAL_PLACES}"
            )));
        }
        if self.diagnostics.rounding_rule != CAPITAL_ROUNDING_RULE {
            return Err(Error::invalid_input(format!(
                "unsupported allocation rounding_rule '{}'",
                self.diagnostics.rounding_rule
            )));
        }
        let expected_rounded = self
            .diagnostics
            .requested_total_capital
            .0
            .round_dp_with_strategy(
                self.diagnostics.capital_decimal_places,
                RoundingStrategy::MidpointNearestEven,
            );
        if self.diagnostics.rounded_total_capital.0 != expected_rounded {
            return Err(Error::invalid_input(
                "allocation rounded_total_capital does not match half-to-even rounding of requested_total_capital",
            ));
        }

        let mut ids = BTreeSet::new();
        let mut weights = Vec::with_capacity(self.allocations.len());
        let mut sum_capital = Decimal::ZERO;
        for row in &self.allocations {
            if row.id.trim().is_empty() || !ids.insert(row.id.as_str()) {
                return Err(Error::invalid_input(format!(
                    "allocation result contains invalid or duplicate strategy id '{}'",
                    row.id
                )));
            }
            if !row.weight.is_finite() || row.weight < 0.0 {
                return Err(Error::invalid_input(format!(
                    "allocation weight for '{}' must be finite and nonnegative",
                    row.id
                )));
            }
            let expected_cap_f64 = decimal_to_finite_f64(row.capital.0, "allocated capital")?;
            let normalized_cap_f64 = if row.capital_f64 == 0.0 {
                0.0
            } else {
                row.capital_f64
            };
            if !row.capital_f64.is_finite()
                || normalized_cap_f64.to_bits() != expected_cap_f64.to_bits()
            {
                return Err(Error::invalid_input(format!(
                    "allocation capital_f64 for '{}' does not match exact capital",
                    row.id
                )));
            }
            sum_capital = sum_capital.checked_add(row.capital.0).ok_or_else(|| {
                Error::invalid_input("allocation capitals overflow Decimal during validation")
            })?;
            weights.push(row.weight);
        }
        if sum_capital != self.diagnostics.rounded_total_capital.0 {
            return Err(Error::invalid_input(
                "allocation capitals do not sum to rounded_total_capital",
            ));
        }

        let recomputed_sum = neumaier_sum(weights.iter().copied())?;
        if !self.diagnostics.weights_sum.is_finite()
            || !self.diagnostics.leverage.is_finite()
            || (recomputed_sum - 1.0).abs() > SUM_CONSERVATION_TOLERANCE
            || (self.diagnostics.weights_sum - recomputed_sum).abs() > SUM_CONSERVATION_TOLERANCE
            || (self.diagnostics.leverage - recomputed_sum).abs() > SUM_CONSERVATION_TOLERANCE
        {
            return Err(Error::invalid_input(
                "allocation weights_sum and leverage fail unit conservation",
            ));
        }

        self.validate_scheme_diagnostics(&weights)?;
        let expected_shares = self.effective_shares(&weights)?;
        let dummy_ids: Vec<&str> = self.allocations.iter().map(|a| a.id.as_str()).collect();
        let (recomputed_capitals, _) = apportion_capital_with_ids(
            self.diagnostics.requested_total_capital.0,
            self.diagnostics.capital_decimal_places,
            &expected_shares,
            &dummy_ids,
        )?;
        for (row, expected_cap) in self.allocations.iter().zip(recomputed_capitals) {
            if row.capital.0 != expected_cap {
                return Err(Error::invalid_input(format!(
                    "allocation capital for '{}' does not match exact largest-remainder apportionment",
                    row.id
                )));
            }
        }
        Ok(())
    }

    fn validate_scheme_diagnostics(&self, weights: &[f64]) -> Result<()> {
        match self.scheme {
            AllocationScheme::Equal => {
                reject_if_present(
                    self.diagnostics.sample.is_some(),
                    "equal",
                    "diagnostics.sample",
                )?;
                reject_if_present(
                    self.diagnostics.risk_budget.is_some(),
                    "equal",
                    "diagnostics.risk_budget",
                )?;
                let expected_w = 1.0 / (self.allocations.len() as f64);
                for row in &self.allocations {
                    if (row.weight - expected_w).abs() > SUM_CONSERVATION_TOLERANCE {
                        return Err(Error::invalid_input(format!(
                            "equal allocation weight for '{}' does not match 1/n",
                            row.id
                        )));
                    }
                    validate_unused_row_fields(row, true, true, true)?;
                }
            }
            AllocationScheme::Fixed => {
                reject_if_present(
                    self.diagnostics.sample.is_some(),
                    "fixed",
                    "diagnostics.sample",
                )?;
                reject_if_present(
                    self.diagnostics.risk_budget.is_some(),
                    "fixed",
                    "diagnostics.risk_budget",
                )?;
                let mut sum_exact = Decimal::ZERO;
                for row in &self.allocations {
                    let exact = row.exact_weight.ok_or_else(|| {
                        Error::invalid_input(format!(
                            "fixed allocation result '{}' missing exact_weight",
                            row.id
                        ))
                    })?;
                    if exact.0 < Decimal::ZERO {
                        return Err(Error::invalid_input(format!(
                            "fixed allocation '{}' has negative exact_weight",
                            row.id
                        )));
                    }
                    sum_exact = sum_exact
                        .checked_add(exact.0)
                        .ok_or_else(|| Error::invalid_input("fixed weights overflow Decimal"))?;
                    validate_unused_row_fields(row, false, true, true)?;
                }
                if sum_exact != Decimal::ONE {
                    return Err(Error::invalid_input("fixed exact_weights must sum to 1"));
                }
            }
            AllocationScheme::InverseVolatility => {
                let sample = self.diagnostics.sample.as_ref().ok_or_else(|| {
                    Error::invalid_input("inverse_volatility result missing sample summary")
                })?;
                if sample.end_date.0 <= sample.start_date.0
                    || sample.observation_count < 2
                    || sample.return_basis.trim().is_empty()
                    || sample.currency.trim().is_empty()
                {
                    return Err(Error::invalid_input(
                        "inverse_volatility result has invalid sample summary",
                    ));
                }
                reject_if_present(
                    self.diagnostics.risk_budget.is_some(),
                    "inverse_volatility",
                    "diagnostics.risk_budget",
                )?;
                for row in &self.allocations {
                    let Some(vol) = row.volatility else {
                        return Err(Error::invalid_input(format!(
                            "inverse_volatility result '{}' missing volatility",
                            row.id
                        )));
                    };
                    if !vol.is_finite() || vol <= 0.0 || row.weight <= 0.0 {
                        return Err(Error::invalid_input(format!(
                            "inverse_volatility result '{}' must have positive weight and volatility",
                            row.id
                        )));
                    }
                    validate_unused_row_fields(row, true, false, true)?;
                }
            }
            AllocationScheme::RiskBudget => {
                reject_if_present(
                    self.diagnostics.sample.is_some(),
                    "risk_budget",
                    "diagnostics.sample",
                )?;
                let rb_diag = self.diagnostics.risk_budget.as_ref().ok_or_else(|| {
                    Error::invalid_input("risk_budget result missing diagnostics.risk_budget")
                })?;
                if rb_diag.horizon.trim().is_empty()
                    || rb_diag.source.trim().is_empty()
                    || !rb_diag.tolerance.is_finite()
                    || rb_diag.tolerance <= 0.0
                    || rb_diag.tolerance >= 1.0
                    || rb_diag.max_sweeps == 0
                    || rb_diag.max_sweeps > MAX_RISK_BUDGET_SWEEPS
                    || rb_diag.sweeps > rb_diag.max_sweeps
                    || !rb_diag.max_relative_error.is_finite()
                    || rb_diag.max_relative_error > rb_diag.tolerance
                    || !rb_diag.risk_contributions_sum.is_finite()
                {
                    return Err(Error::invalid_input(
                        "risk_budget result contains invalid solver diagnostics",
                    ));
                }
                if let Some(vol) = rb_diag.portfolio_volatility
                    && (!vol.is_finite() || vol <= 0.0)
                {
                    return Err(Error::invalid_input(
                        "risk_budget portfolio_volatility must be positive when present",
                    ));
                }
                let mut budget_sum = Decimal::ZERO;
                let mut rc_vals = Vec::with_capacity(self.allocations.len());
                let mut active_count = 0usize;
                for (row, &w) in self.allocations.iter().zip(weights) {
                    validate_unused_row_fields(row, true, true, false)?;
                    let budget = row.target_risk_budget.ok_or_else(|| {
                        Error::invalid_input(format!(
                            "risk_budget result '{}' missing target_risk_budget",
                            row.id
                        ))
                    })?;
                    let rc = row.risk_contribution.ok_or_else(|| {
                        Error::invalid_input(format!(
                            "risk_budget result '{}' missing risk_contribution",
                            row.id
                        ))
                    })?;
                    let res = row.risk_contribution_residual.ok_or_else(|| {
                        Error::invalid_input(format!(
                            "risk_budget result '{}' missing risk_contribution_residual",
                            row.id
                        ))
                    })?;
                    let is_active = row.is_active.ok_or_else(|| {
                        Error::invalid_input(format!(
                            "risk_budget result '{}' missing is_active",
                            row.id
                        ))
                    })?;
                    if budget.0 < Decimal::ZERO
                        || !rc.is_finite()
                        || !res.is_finite()
                        || is_active != !budget.0.is_zero()
                    {
                        return Err(Error::invalid_input(format!(
                            "risk_budget row '{}' has inconsistent risk fields",
                            row.id
                        )));
                    }
                    budget_sum = budget_sum
                        .checked_add(budget.0)
                        .ok_or_else(|| Error::invalid_input("risk budgets overflow Decimal"))?;
                    if is_active {
                        active_count += 1;
                        let rel = row.relative_risk_error.ok_or_else(|| {
                            Error::invalid_input(format!(
                                "active risk_budget row '{}' missing relative_risk_error",
                                row.id
                            ))
                        })?;
                        if !rel.is_finite() || w <= 0.0 || rc <= 0.0 {
                            return Err(Error::invalid_input(format!(
                                "active risk_budget row '{}' must have positive weight and contribution",
                                row.id
                            )));
                        }
                    } else if w != 0.0
                        || rc != 0.0
                        || res != 0.0
                        || row.relative_risk_error.is_some()
                    {
                        return Err(Error::invalid_input(format!(
                            "inactive risk_budget row '{}' must have zero weight and contribution",
                            row.id
                        )));
                    }
                    rc_vals.push(rc);
                }
                if budget_sum != Decimal::ONE || active_count != rb_diag.active_count {
                    return Err(Error::invalid_input(
                        "risk_budget target_risk_budget sum or active_count mismatch",
                    ));
                }
                let rc_sum = neumaier_sum(rc_vals)?;
                if (rc_sum - 1.0).abs() > SUM_CONSERVATION_TOLERANCE
                    || (rb_diag.risk_contributions_sum - rc_sum).abs() > SUM_CONSERVATION_TOLERANCE
                {
                    return Err(Error::invalid_input(
                        "risk_budget risk contributions do not sum to 1",
                    ));
                }
            }
        }
        Ok(())
    }

    fn effective_shares(&self, weights: &[f64]) -> Result<Vec<BigRational>> {
        match self.scheme {
            AllocationScheme::Equal => {
                let n = self.allocations.len() as i128;
                Ok(vec![
                    BigRational::new(1_i128.into(), n.into());
                    self.allocations.len()
                ])
            }
            AllocationScheme::Fixed => self
                .allocations
                .iter()
                .map(|row| {
                    let exact = row.exact_weight.ok_or_else(|| {
                        Error::invalid_input(format!(
                            "fixed allocation '{}' missing exact_weight",
                            row.id
                        ))
                    })?;
                    Ok(decimal_to_rational(exact.0))
                })
                .collect(),
            AllocationScheme::InverseVolatility | AllocationScheme::RiskBudget => {
                shares_from_f64_weights(weights)
            }
        }
    }
}

fn validate_unused_row_fields(
    row: &StrategyAllocation,
    forbid_exact: bool,
    forbid_vol: bool,
    forbid_rb: bool,
) -> Result<()> {
    if forbid_exact && row.exact_weight.is_some() {
        return Err(Error::invalid_input(format!(
            "unexpected exact_weight on strategy '{}'",
            row.id
        )));
    }
    if forbid_vol && row.volatility.is_some() {
        return Err(Error::invalid_input(format!(
            "unexpected volatility on strategy '{}'",
            row.id
        )));
    }
    if forbid_rb
        && (row.target_risk_budget.is_some()
            || row.risk_contribution.is_some()
            || row.risk_contribution_residual.is_some()
            || row.relative_risk_error.is_some()
            || row.is_active.is_some())
    {
        return Err(Error::invalid_input(format!(
            "unexpected risk-budget fields on strategy '{}'",
            row.id
        )));
    }
    Ok(())
}

fn reject_if_present(present: bool, scheme: &str, field: &str) -> Result<()> {
    if present {
        return Err(Error::invalid_input(format!(
            "allocation field '{field}' is not valid for '{scheme}' scheme"
        )));
    }
    Ok(())
}

fn reject_strategy_field(present: bool, scheme: &str, id: &str, field: &str) -> Result<()> {
    if present {
        return Err(Error::invalid_input(format!(
            "allocation strategy '{id}' cannot supply '{field}' under '{scheme}' scheme"
        )));
    }
    Ok(())
}

fn equal_weights(len: usize) -> Result<(Vec<f64>, Vec<BigRational>)> {
    let w_f64 = 1.0 / (len as f64);
    let share = BigRational::new(1_i128.into(), (len as i128).into());
    Ok((vec![w_f64; len], vec![share; len]))
}

fn fixed_weights(
    strategies: &[StrategyAllocationInput],
) -> Result<(Vec<f64>, Vec<DecimalWire>, Vec<BigRational>)> {
    let mut sum = Decimal::ZERO;
    let mut exact = Vec::with_capacity(strategies.len());
    let mut weights = Vec::with_capacity(strategies.len());
    let mut shares = Vec::with_capacity(strategies.len());
    for strategy in strategies {
        let weight = strategy.fixed_weight.ok_or_else(|| {
            Error::invalid_input(format!(
                "allocation strategy '{}' missing fixed_weight",
                strategy.id
            ))
        })?;
        if weight.0 < Decimal::ZERO {
            return Err(Error::invalid_input(format!(
                "allocation strategy '{}' fixed_weight must be nonnegative",
                strategy.id
            )));
        }
        sum = sum.checked_add(weight.0).ok_or_else(|| {
            Error::invalid_input("allocation fixed weights overflow Decimal during summation")
        })?;
        let w_f64 = decimal_to_finite_f64(weight.0, &format!("fixed_weight '{}'", strategy.id))?;
        exact.push(weight);
        weights.push(w_f64);
        shares.push(decimal_to_rational(weight.0));
    }
    if sum != Decimal::ONE {
        return Err(Error::invalid_input(format!(
            "allocation fixed weights must sum exactly to 1, got {sum}"
        )));
    }
    Ok((weights, exact, shares))
}

fn inverse_volatility_weights(
    strategies: &[StrategyAllocationInput],
    sample: &AllocationSampleProvenance,
) -> Result<(Vec<f64>, Vec<f64>, AllocationSampleSummary)> {
    if sample.return_basis.trim().is_empty() {
        return Err(Error::invalid_input(
            "allocation sample return_basis must not be empty",
        ));
    }
    if sample.currency.trim().is_empty() {
        return Err(Error::invalid_input(
            "allocation sample currency must not be empty",
        ));
    }
    if sample.dates.len() < 3 {
        return Err(Error::invalid_input(
            "allocation sample dates require at least 3 dates (2 aligned return intervals)",
        ));
    }
    for pair in sample.dates.windows(2) {
        if pair[1].0 <= pair[0].0 {
            return Err(Error::invalid_input(
                "allocation sample dates must be strictly increasing",
            ));
        }
    }

    let expected_returns = sample.dates.len() - 1;
    let mut volatilities = Vec::with_capacity(strategies.len());
    for strategy in strategies {
        if strategy.returns.len() != expected_returns {
            return Err(Error::invalid_input(format!(
                "allocation strategy '{}' return count {} does not match {} date intervals",
                strategy.id,
                strategy.returns.len(),
                expected_returns
            )));
        }
        for (idx, &ret) in strategy.returns.iter().enumerate() {
            if !ret.is_finite() {
                return Err(Error::invalid_input(format!(
                    "allocation strategy '{}' return at index {idx} must be finite",
                    strategy.id
                )));
            }
            if ret < -1.0 {
                return Err(Error::invalid_input(format!(
                    "allocation strategy '{}' return at index {idx} ({ret}) cannot be less than -1.0",
                    strategy.id
                )));
            }
            if ret.to_bits() == (-1.0_f64).to_bits() && idx + 1 < expected_returns {
                return Err(Error::invalid_input(format!(
                    "allocation strategy '{}' total loss (-1.0) at index {idx} is allowed only on the final interval",
                    strategy.id
                )));
            }
        }
        let sd = std_dev(&strategy.returns)?.ok_or_else(|| {
            Error::invalid_input(format!(
                "allocation strategy '{}' requires at least 2 returns for sample volatility",
                strategy.id
            ))
        })?;
        if !sd.is_finite() {
            return Err(Error::numerical_range(format!(
                "allocation strategy '{}' sample volatility overflows finite binary64",
                strategy.id
            )));
        }
        if sd <= 0.0 {
            return Err(Error::invalid_input(format!(
                "allocation strategy '{}' has zero sample volatility",
                strategy.id
            )));
        }
        volatilities.push(sd);
    }

    let min_sd = volatilities.iter().copied().fold(f64::INFINITY, f64::min);
    let min_scaled = ScaledFloat::new(min_sd);
    let mut ratios = Vec::with_capacity(volatilities.len());
    for &sd in &volatilities {
        ratios.push(min_scaled.div_scaled(ScaledFloat::new(sd)));
    }
    let denom = scaled_float_sum(ratios.iter().copied())?;
    if denom.is_zero() || denom.significand() <= 0.0 {
        return Err(Error::numerical_range(
            "inverse-volatility denominator collapsed to zero",
        ));
    }

    let mut weights = Vec::with_capacity(ratios.len());
    for (strategy, ratio) in strategies.iter().zip(ratios) {
        let weight = ratio.div_scaled(denom).to_f64().map_err(|_| {
            Error::numerical_range(format!(
                "inverse-volatility weight for strategy '{}' overflows binary64",
                strategy.id
            ))
        })?;
        if !weight.is_finite() || weight <= 0.0 {
            return Err(Error::numerical_range(format!(
                "inverse-volatility weight for strategy '{}' underflows or overflows binary64",
                strategy.id
            )));
        }
        weights.push(weight);
    }
    let sum_w = neumaier_sum(weights.iter().copied())?;
    if (sum_w - 1.0).abs() > SUM_CONSERVATION_TOLERANCE {
        return Err(Error::numerical_range(format!(
            "inverse-volatility weights fail unit sum conservation (sum={sum_w})"
        )));
    }

    let summary = AllocationSampleSummary {
        start_date: sample.dates[0],
        end_date: sample.dates[sample.dates.len() - 1],
        observation_count: expected_returns,
        return_basis: sample.return_basis.trim().to_string(),
        currency: sample.currency.trim().to_string(),
    };
    Ok((weights, volatilities, summary))
}

struct SolvedRiskBudget {
    weights: Vec<f64>,
    target_budgets: Vec<DecimalWire>,
    risk_contributions: Vec<f64>,
    risk_residuals: Vec<f64>,
    relative_errors: Vec<Option<f64>>,
    active_flags: Vec<bool>,
    diagnostics: RiskBudgetDiagnostics,
}

fn risk_budget_weights(
    strategies: &[StrategyAllocationInput],
    cov_prov: &AllocationCovarianceProvenance,
    controls: RiskBudgetControls,
) -> Result<SolvedRiskBudget> {
    if !controls.tolerance.is_finite() || controls.tolerance <= 0.0 || controls.tolerance >= 1.0 {
        return Err(Error::invalid_input(
            "risk_budget_controls.tolerance must be finite and strictly in (0, 1)",
        ));
    }
    if controls.max_sweeps == 0 || controls.max_sweeps > MAX_RISK_BUDGET_SWEEPS {
        return Err(Error::invalid_input(format!(
            "risk_budget_controls.max_sweeps must be in 1..={MAX_RISK_BUDGET_SWEEPS}, got {}",
            controls.max_sweeps
        )));
    }
    if cov_prov.horizon.trim().is_empty() {
        return Err(Error::invalid_input(
            "allocation covariance horizon must not be empty",
        ));
    }
    if cov_prov.source.trim().is_empty() {
        return Err(Error::invalid_input(
            "allocation covariance source must not be empty",
        ));
    }
    if cov_prov.strategy_ids.len() != strategies.len()
        || cov_prov
            .strategy_ids
            .iter()
            .zip(strategies)
            .any(|(cov_id, strategy)| cov_id != &strategy.id)
    {
        return Err(Error::invalid_input(
            "allocation covariance strategy_ids must match strategies in exact order",
        ));
    }

    let n = strategies.len();
    let mut budgets = Vec::with_capacity(n);
    let mut budget_sum = Decimal::ZERO;
    let mut active_indices = Vec::new();
    for (idx, strategy) in strategies.iter().enumerate() {
        let budget = strategy.risk_budget.ok_or_else(|| {
            Error::invalid_input(format!(
                "allocation strategy '{}' missing risk_budget",
                strategy.id
            ))
        })?;
        if budget.0 < Decimal::ZERO {
            return Err(Error::invalid_input(format!(
                "allocation strategy '{}' risk_budget must be nonnegative",
                strategy.id
            )));
        }
        budget_sum = budget_sum.checked_add(budget.0).ok_or_else(|| {
            Error::invalid_input("allocation risk budgets overflow Decimal during summation")
        })?;
        if !budget.0.is_zero() {
            active_indices.push(idx);
        }
        budgets.push(budget);
    }
    if budget_sum != Decimal::ONE {
        return Err(Error::invalid_input(format!(
            "allocation risk budgets must sum exactly to 1, got {budget_sum}"
        )));
    }

    let flat_cov = validate_covariance_block(&cov_prov.values, n)?;
    for &idx in &active_indices {
        if flat_cov[idx * n + idx] <= 0.0 {
            return Err(Error::invalid_input(format!(
                "active strategy '{}' must have strictly positive covariance diagonal",
                strategies[idx].id
            )));
        }
    }

    // Use Core scaled covariance-to-correlation without forming variance products.
    let corr_options = covariance_to_correlation(&flat_cov, n)?;

    // Whole positive-variance block must be positive semi-definite at zero pivot tolerance.
    let pos_indices: Vec<usize> = (0..n).filter(|&i| flat_cov[i * n + i] > 0.0).collect();
    let m_pos = pos_indices.len();
    let mut r_pos = vec![0.0; m_pos * m_pos];
    for (row_k, &i) in pos_indices.iter().enumerate() {
        for (col_k, &j) in pos_indices.iter().enumerate() {
            r_pos[row_k * m_pos + col_k] = if row_k == col_k {
                1.0
            } else {
                corr_options[i * n + j].ok_or_else(|| {
                    Error::invalid_input("positive-variance axis pair missing correlation")
                })?
            };
        }
    }
    cholesky_correlation(&r_pos, m_pos, 0.0).map_err(|err| {
        Error::invalid_input(format!(
            "Covariance positive-variance block is not positive semi-definite: {err}"
        ))
    })?;

    // Active principal block must be strictly positive definite.
    let m = active_indices.len();
    let mut r_active = vec![0.0; m * m];
    for (row_k, &i) in active_indices.iter().enumerate() {
        for (col_k, &j) in active_indices.iter().enumerate() {
            r_active[row_k * m + col_k] = if row_k == col_k {
                1.0
            } else {
                corr_options[i * n + j].ok_or_else(|| {
                    Error::invalid_input("active risk-budget axis pair missing correlation")
                })?
            };
        }
    }
    cholesky_decomposition(&r_active, m).map_err(|err| {
        Error::invalid_input(format!(
            "Active risk-budget covariance block must be strictly positive definite: {err}"
        ))
    })?;

    let mut b_active = Vec::with_capacity(m);
    let mut b_sqrt = Vec::with_capacity(m);
    let mut sigma_scaled = Vec::with_capacity(m);
    for &idx in &active_indices {
        let b_f64 = decimal_to_finite_f64(budgets[idx].0, "risk_budget")?;
        if b_f64 <= 0.0 {
            return Err(Error::numerical_range(format!(
                "positive risk_budget for '{}' underflows binary64",
                strategies[idx].id
            )));
        }
        b_active.push(b_f64);
        b_sqrt.push(b_f64.sqrt());
        sigma_scaled.push(scaled_sqrt_positive(flat_cov[idx * n + idx])?);
    }

    let mut y = b_sqrt.clone();
    let eval_initial = evaluate_ccd_iterate(
        &flat_cov,
        n,
        &active_indices,
        &budgets,
        &b_active,
        &sigma_scaled,
        &y,
    )?;
    if eval_initial.all_active_positive && eval_initial.max_relative_error <= controls.tolerance {
        return Ok(build_solved_risk_budget(
            eval_initial,
            budgets,
            &active_indices,
            cov_prov,
            controls,
            0,
        ));
    }

    let mut last_rel_err = eval_initial.max_relative_error;
    for sweep in 1..=controls.max_sweeps {
        for i in 0..m {
            let row = &r_active[i * m..(i + 1) * m];
            let mut off_terms = Vec::with_capacity(m.saturating_sub(1));
            for (j, &val) in row.iter().enumerate() {
                if j != i {
                    off_terms.push(val * y[j]);
                }
            }
            let c_i = neumaier_sum(off_terms)?;
            if !c_i.is_finite() {
                return Err(Error::numerical_range(
                    "risk-budget cyclic coordinate iterate c_i overflowed",
                ));
            }
            let h = 0.5 * c_i;
            let d = h.hypot(b_sqrt[i]);
            let y_next = if h >= 0.0 {
                b_active[i] / (d + h)
            } else {
                d - h
            };
            if !y_next.is_finite() || y_next <= 0.0 {
                return Err(Error::numerical_range(
                    "risk-budget cyclic coordinate iterate y_i became non-positive or non-finite",
                ));
            }
            y[i] = y_next;
        }

        let corr_rel_err = correlation_relative_error(&r_active, &b_active, &y)?;
        if corr_rel_err <= controls.tolerance || sweep == controls.max_sweeps {
            let eval = evaluate_ccd_iterate(
                &flat_cov,
                n,
                &active_indices,
                &budgets,
                &b_active,
                &sigma_scaled,
                &y,
            )?;
            last_rel_err = eval.max_relative_error;
            if eval.all_active_positive && eval.max_relative_error <= controls.tolerance {
                return Ok(build_solved_risk_budget(
                    eval,
                    budgets,
                    &active_indices,
                    cov_prov,
                    controls,
                    sweep,
                ));
            }
        }
    }

    Err(Error::solver_exhausted(
        controls.max_sweeps,
        controls.max_sweeps,
        last_rel_err,
        controls.tolerance,
    ))
}

struct EvaluatedCcd {
    weights: Vec<f64>,
    risk_contributions: Vec<f64>,
    risk_residuals: Vec<f64>,
    relative_errors: Vec<Option<f64>>,
    max_relative_error: f64,
    risk_contributions_sum: f64,
    portfolio_volatility: Option<f64>,
    all_active_positive: bool,
}

fn evaluate_ccd_iterate(
    flat_cov: &[f64],
    n: usize,
    active_indices: &[usize],
    budgets: &[DecimalWire],
    b_active: &[f64],
    sigma_scaled: &[ScaledFloat],
    y: &[f64],
) -> Result<EvaluatedCcd> {
    let m = active_indices.len();
    let mut unscaled = Vec::with_capacity(m);
    for k in 0..m {
        unscaled.push(ScaledFloat::new(y[k]).div_scaled(sigma_scaled[k]));
    }
    let denom = scaled_float_sum(unscaled.iter().copied())?;
    if denom.is_zero() || denom.significand() <= 0.0 {
        return Err(Error::numerical_range(
            "risk-budget weight normalization denominator collapsed to zero",
        ));
    }

    let mut weights = vec![0.0; n];
    for (k, &idx) in active_indices.iter().enumerate() {
        let w = unscaled[k]
            .div_scaled(denom)
            .to_f64()
            .map_err(|_| Error::numerical_range("risk-budget weight overflowed binary64"))?;
        if !w.is_finite() || w <= 0.0 {
            return Err(Error::numerical_range(
                "risk-budget weight underflowed or overflowed binary64",
            ));
        }
        weights[idx] = w;
    }
    let sum_w = neumaier_sum(weights.iter().copied())?;
    if (sum_w - 1.0).abs() > SUM_CONSERVATION_TOLERANCE {
        return Err(Error::numerical_range(format!(
            "risk-budget weights fail unit sum conservation (sum={sum_w})"
        )));
    }

    let qf = symmetric_quadratic_form(flat_cov, &weights)?;
    if qf.is_zero() {
        return Err(Error::numerical_range(
            "active risk-budget portfolio variance collapsed to zero",
        ));
    }
    let portfolio_volatility = qf.volatility_f64().ok();

    let mut risk_contributions = vec![0.0; n];
    let mut risk_residuals = vec![0.0; n];
    let mut relative_errors = vec![None; n];
    let mut max_relative_error = 0.0_f64;
    let mut all_active_positive = true;

    for (k, &idx) in active_indices.iter().enumerate() {
        let share = qf
            .relative_share(idx)?
            .ok_or_else(|| Error::numerical_range("active risk-budget risk share unavailable"))?;
        if !share.is_finite() {
            return Err(Error::numerical_range(
                "active risk-budget sleeve obtained non-finite risk contribution",
            ));
        }
        if share <= 0.0 {
            all_active_positive = false;
        }
        let b_f64 = b_active[k];
        let residual = share - decimal_to_finite_f64(budgets[idx].0, "risk_budget")?;
        let rel_err = share / b_f64 - 1.0;
        if !residual.is_finite() || !rel_err.is_finite() {
            return Err(Error::numerical_range(
                "risk-budget residual or relative error overflowed binary64",
            ));
        }
        max_relative_error = max_relative_error.max(rel_err.abs());
        risk_contributions[idx] = share;
        risk_residuals[idx] = residual;
        relative_errors[idx] = Some(rel_err);
    }

    let rc_sum = neumaier_sum(risk_contributions.iter().copied())?;
    if (rc_sum - 1.0).abs() > SUM_CONSERVATION_TOLERANCE {
        return Err(Error::numerical_range(format!(
            "risk-budget contributions fail unit sum conservation (sum={rc_sum})"
        )));
    }

    Ok(EvaluatedCcd {
        weights,
        risk_contributions,
        risk_residuals,
        relative_errors,
        max_relative_error,
        risk_contributions_sum: rc_sum,
        portfolio_volatility,
        all_active_positive,
    })
}

fn correlation_relative_error(r_active: &[f64], b_active: &[f64], y: &[f64]) -> Result<f64> {
    let m = b_active.len();
    let mut comps = Vec::with_capacity(m);
    for i in 0..m {
        let mut row_dot_terms = Vec::with_capacity(m);
        for j in 0..m {
            row_dot_terms.push(r_active[i * m + j] * y[j]);
        }
        let ry_i = neumaier_sum(row_dot_terms)?;
        let c_i = y[i] * ry_i;
        if !c_i.is_finite() || c_i <= 0.0 {
            return Ok(f64::INFINITY);
        }
        comps.push(c_i);
    }
    let total = neumaier_sum(comps.iter().copied())?;
    if !total.is_finite() || total <= 0.0 {
        return Ok(f64::INFINITY);
    }
    let mut max_err = 0.0_f64;
    for (&comp, &b_i) in comps.iter().zip(b_active) {
        let err = ((comp / total) / b_i - 1.0).abs();
        max_err = max_err.max(err);
    }
    Ok(max_err)
}

fn build_solved_risk_budget(
    eval: EvaluatedCcd,
    target_budgets: Vec<DecimalWire>,
    active_indices: &[usize],
    cov_prov: &AllocationCovarianceProvenance,
    controls: RiskBudgetControls,
    sweeps: usize,
) -> SolvedRiskBudget {
    let active_flags = target_budgets.iter().map(|b| !b.0.is_zero()).collect();
    SolvedRiskBudget {
        weights: eval.weights,
        target_budgets,
        risk_contributions: eval.risk_contributions,
        risk_residuals: eval.risk_residuals,
        relative_errors: eval.relative_errors,
        active_flags,
        diagnostics: RiskBudgetDiagnostics {
            horizon: cov_prov.horizon.trim().to_string(),
            source: cov_prov.source.trim().to_string(),
            tolerance: controls.tolerance,
            max_sweeps: controls.max_sweeps,
            sweeps,
            active_count: active_indices.len(),
            max_relative_error: eval.max_relative_error,
            risk_contributions_sum: eval.risk_contributions_sum,
            portfolio_volatility: eval.portfolio_volatility,
        },
    }
}

fn validate_covariance_block(matrix: &[Vec<f64>], n: usize) -> Result<Vec<f64>> {
    if matrix.len() != n {
        return Err(Error::invalid_input(format!(
            "allocation covariance row count {} does not match strategy count {n}",
            matrix.len()
        )));
    }
    let mut flat = Vec::with_capacity(n * n);
    for (i, row) in matrix.iter().enumerate() {
        if row.len() != n {
            return Err(Error::invalid_input(format!(
                "allocation covariance row {i} length {} does not match strategy count {n}",
                row.len()
            )));
        }
        for (j, &value) in row.iter().enumerate() {
            if !value.is_finite() {
                return Err(Error::invalid_input(format!(
                    "allocation covariance entry ({i}, {j}) must be finite"
                )));
            }
            if i == j && value < 0.0 {
                return Err(Error::invalid_input(format!(
                    "allocation covariance diagonal ({i}, {i}) must be nonnegative, got {value}"
                )));
            }
            flat.push(value);
        }
    }
    for i in 0..n {
        for j in (i + 1)..n {
            let upper = flat[i * n + j];
            let lower = flat[j * n + i];
            if (upper != 0.0 || lower != 0.0) && upper.to_bits() != lower.to_bits() {
                return Err(Error::invalid_input(format!(
                    "allocation covariance matrix must be symmetric at ({i}, {j})"
                )));
            }
            if (flat[i * n + i] == 0.0 || flat[j * n + j] == 0.0) && flat[i * n + j] != 0.0 {
                return Err(Error::invalid_input(format!(
                    "allocation covariance zero-variance axis cannot carry nonzero coupling at ({i}, {j})"
                )));
            }
        }
    }
    Ok(flat)
}

fn scaled_sqrt_positive(value: f64) -> Result<ScaledFloat> {
    if !value.is_finite() || value <= 0.0 {
        return Err(Error::invalid_input(
            "scaled square root requires finite positive value",
        ));
    }
    let s = ScaledFloat::new(value);
    let exp = s.exponent();
    let half = exp.div_euclid(2);
    let sig = if exp.rem_euclid(2) == 0 {
        s.significand().sqrt()
    } else {
        (s.significand() * 2.0).sqrt()
    };
    Ok(ScaledFloat::normalize(sig, half))
}

fn decimal_to_rational(value: Decimal) -> BigRational {
    if value.is_zero() {
        return BigRational::zero();
    }
    let denom = 10_i128.pow(value.scale());
    BigRational::new(value.mantissa().into(), denom.into())
}

fn shares_from_f64_weights(weights: &[f64]) -> Result<Vec<BigRational>> {
    let mut raw = Vec::with_capacity(weights.len());
    let mut total = BigRational::zero();
    for &w in weights {
        if !w.is_finite() || w < 0.0 {
            return Err(Error::invalid_input(
                "allocation weights must be finite and nonnegative for capital apportionment",
            ));
        }
        let rat = BigRational::from_float(w).ok_or_else(|| {
            Error::numerical_range("failed to represent allocation weight as binary rational")
        })?;
        total += &rat;
        raw.push(rat);
    }
    if total.is_zero() {
        return Err(Error::numerical_range(
            "sum of allocation weights cannot be zero",
        ));
    }
    Ok(raw.into_iter().map(|r| r / &total).collect())
}

fn apportion_capital_from_shares(
    requested_total: Decimal,
    capital_decimal_places: u32,
    shares: &[BigRational],
    strategies: &[StrategyAllocationInput],
) -> Result<(Vec<Decimal>, Decimal)> {
    let ids: Vec<&str> = strategies.iter().map(|s| s.id.as_str()).collect();
    apportion_capital_with_ids(requested_total, capital_decimal_places, shares, &ids)
}

fn apportion_capital_with_ids(
    requested_total: Decimal,
    capital_decimal_places: u32,
    shares: &[BigRational],
    ids: &[&str],
) -> Result<(Vec<Decimal>, Decimal)> {
    let rounded_total = requested_total
        .round_dp_with_strategy(
            capital_decimal_places,
            RoundingStrategy::MidpointNearestEven,
        )
        .normalize();
    if rounded_total.is_zero() {
        return Ok((vec![Decimal::ZERO; shares.len()], Decimal::ZERO));
    }

    let unit_scale = 10_i128.pow(capital_decimal_places);
    let exact_total_units =
        decimal_to_rational(rounded_total) * BigRational::from_integer(unit_scale.into());
    if !exact_total_units.is_integer() {
        return Err(Error::numerical_range(
            "rounded_total_capital is not an integer multiple of requested minor units",
        ));
    }

    let is_negative = exact_total_units.is_negative();
    let abs_total_units = exact_total_units.abs();

    let mut floored = Vec::with_capacity(shares.len());
    let mut remainders = Vec::with_capacity(shares.len());
    let mut floor_sum = BigRational::zero();

    for share in shares {
        if share.is_zero() {
            floored.push(BigRational::zero());
            remainders.push(BigRational::zero());
            continue;
        }
        let exact_units = &abs_total_units * share;
        let base_units = exact_units.trunc();
        let rem = exact_units - &base_units;
        floor_sum += &base_units;
        floored.push(base_units);
        remainders.push(rem);
    }

    let residual_units = (&abs_total_units - &floor_sum).to_usize().ok_or_else(|| {
        Error::numerical_range("capital remainder units overflow usize during apportionment")
    })?;
    let mut order: Vec<(Reverse<&BigRational>, usize)> = remainders
        .iter()
        .enumerate()
        .filter(|(_, rem)| !rem.is_zero())
        .map(|(idx, rem)| (Reverse(rem), idx))
        .collect();
    order.sort();

    if residual_units > order.len() {
        return Err(Error::numerical_range(
            "capital largest-remainder residual units exceed nonzero remainders",
        ));
    }
    let mut bump = vec![false; shares.len()];
    for &(_, idx) in order.iter().take(residual_units) {
        bump[idx] = true;
    }

    let one = BigRational::from_integer(1_i128.into());
    let mut capitals = Vec::with_capacity(shares.len());
    for (idx, base_units) in floored.into_iter().enumerate() {
        let magnitude = if bump[idx] {
            base_units + &one
        } else {
            base_units
        };
        let signed_units = if is_negative { -magnitude } else { magnitude };
        let mantissa = signed_units.to_i128().ok_or_else(|| {
            Error::numerical_range(format!(
                "apportioned capital for strategy '{}' exceeds i128 range",
                ids[idx]
            ))
        })?;
        let capital = Decimal::try_from_i128_with_scale(mantissa, capital_decimal_places)
            .map(|value| value.normalize())
            .map_err(|err| {
                Error::numerical_range(format!(
                    "apportioned capital for strategy '{}' exceeds Decimal range: {err}",
                    ids[idx]
                ))
            })?;
        capitals.push(capital);
    }

    Ok((capitals, rounded_total))
}

fn decimal_to_finite_f64(value: Decimal, label: &str) -> Result<f64> {
    let out = value
        .to_f64()
        .ok_or_else(|| Error::numerical_range(format!("{label} overflows binary64")))?;
    if !out.is_finite() {
        return Err(Error::numerical_range(format!(
            "{label} is not finite in binary64"
        )));
    }
    Ok(if out == 0.0 { 0.0 } else { out })
}
