//! Strategy-level capital allocation schemes with exact capital apportionment.

use finstack_quant_core::math::elementary;

use std::cmp::Reverse;
use std::collections::BTreeSet;

use crate::carino::decimal_to_rational;
use crate::error::{Error, Result};
use finstack_quant_core::decimal::decimal_to_f64_nearest;
use finstack_quant_core::math::MAX_WORKSPACE_BYTES;
use finstack_quant_core::math::linalg::{
    QUADRATIC_BYTES_PER_AXIS, cholesky_correlation, cholesky_decomposition,
    covariance_to_correlation, exact_risk_shares,
};
use finstack_quant_core::math::scaled::ScaledFloat;
use finstack_quant_core::math::stats::{CenterScale, exact};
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
    #[serde(deserialize_with = "bounded_history")]
    pub dates: Vec<DateWire>,
    /// Observation rule on the actual grid, for example "daily".
    pub sampling: String,
    /// Information cutoff, on or after the final valuation date.
    pub cutoff: DateWire,
    /// Fee treatment applied to the supplied returns.
    pub fees: String,
    /// External flow treatment applied to the supplied returns.
    pub flows: String,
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
    #[serde(deserialize_with = "bounded_axis")]
    pub strategy_ids: Vec<String>,
    /// Ordered column identifiers, required to match the row axis exactly.
    #[serde(deserialize_with = "bounded_axis")]
    pub column_ids: Vec<String>,
    /// Total-return convention underlying the covariance estimate.
    pub return_basis: String,
    /// Currency or cross-currency treatment of the covariance inputs.
    pub currency: String,
    /// Last date of information admitted to the covariance estimate.
    pub cutoff: DateWire,
    /// Symmetric `n × n` covariance matrix values in row-major nested-list form.
    #[serde(deserialize_with = "decode_covariance")]
    pub values: Vec<Vec<f64>>,
    /// Covariance horizon/frequency label (for example `"annual"` or `"daily_252"`).
    pub horizon: String,
    /// Covariance estimation provenance label (for example `"sample"` or `"shrinkage"`).
    pub source: String,
}

// All live matrix copies, including wire rows, retained/replayed source,
// Option-valued correlations, both principal blocks and factorization scratch.
const BYTES_PER_COVARIANCE_CELL: usize = 12 * size_of::<f64>();
// See Core's exact quadratic refinement. Also reserve space for model scores,
// exact quotas, allocation records and ordered indexes in every scheme.
const SLEEVE_BYTES: usize = 4096;
const MAX_SWEEP_CELLS: usize = 1_000_000_000;

fn check_bytes(bytes: usize) -> Result<()> {
    if bytes > MAX_WORKSPACE_BYTES {
        return Err(Error::contract_limit_exceeded(
            "allocation workspace bytes",
            bytes,
            MAX_WORKSPACE_BYTES,
        ));
    }
    Ok(())
}

fn square_cells(n: usize) -> Result<usize> {
    n.checked_mul(n).ok_or_else(|| {
        Error::contract_limit_exceeded(
            "allocation square dimension",
            n,
            MAX_WORKSPACE_BYTES.isqrt(),
        )
    })
}

impl AllocationSampleProvenance {
    /// Check total return-history element count against the shared workspace
    /// byte budget before copying host input.
    ///
    /// Accounts for both the inbound wire/source buffer and the retained
    /// replay copy (`total_returns * 2 * size_of::<f64>()`), enforcing
    /// [`finstack_quant_core::math::MAX_WORKSPACE_BYTES`].
    ///
    /// # Arguments
    ///
    /// * `total_returns` - Total number of return observations across all
    ///   strategies (or within one strategy return series) to validate against
    ///   the shared allocation workspace byte limit.
    ///
    /// # Errors
    ///
    /// Returns [`Error::ContractLimitExceeded`] when the return-history byte
    /// footprint exceeds [`finstack_quant_core::math::MAX_WORKSPACE_BYTES`].
    pub fn check_return_history_len(total_returns: usize) -> Result<()> {
        let bytes = history_bytes::<f64>(total_returns);
        if bytes > MAX_WORKSPACE_BYTES {
            return Err(Error::contract_limit_exceeded(
                "allocation return history bytes",
                bytes,
                MAX_WORKSPACE_BYTES,
            ));
        }
        Ok(())
    }
}

impl AllocationCovarianceProvenance {
    /// Check covariance shape and workspace before copying host input.
    ///
    /// # Arguments
    ///
    /// * `rows` - Number of ordered strategy rows, at least one.
    /// * `columns` - Number of strategy columns in the same order, equal to `rows`.
    ///
    /// # Errors
    ///
    /// Rejects empty or nonsquare shapes and dimensions beyond the shared workspace.
    pub fn check_shape(rows: usize, columns: usize) -> Result<()> {
        if rows == 0 || rows != columns {
            return Err(Error::invalid_input(
                "allocation covariance must be nonempty and square",
            ));
        }
        covariance_bytes(rows)
            .and_then(|bytes| check_bytes(bytes.saturating_add(sleeve_bytes(rows))))
    }
}

fn covariance_bytes(rows: usize) -> Result<usize> {
    Ok(square_cells(rows)?
        .saturating_mul(BYTES_PER_COVARIANCE_CELL)
        .saturating_add(rows.saturating_mul(QUADRATIC_BYTES_PER_AXIS)))
}

// Bound each dimension while reading nested rows, before trusting size hints
// or materializing an oversized matrix. The typed path checks dimensions again.
fn decode_covariance<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<Vec<f64>>, D::Error> {
    #[derive(Deserialize)]
    struct Row(#[serde(deserialize_with = "bounded_axis")] Vec<f64>);
    let rows: Vec<Row> = bounded_axis(d)?;
    Ok(rows.into_iter().map(|r| r.0).collect())
}

fn max_covariance_axis() -> usize {
    static MAX_AXIS: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *MAX_AXIS.get_or_init(|| {
        let mut lo = 0usize;
        let mut hi = MAX_WORKSPACE_BYTES.isqrt();
        while lo < hi {
            let mid = lo + (hi - lo).div_ceil(2);
            if AllocationCovarianceProvenance::check_shape(mid, mid).is_ok() {
                lo = mid;
            } else {
                hi = mid - 1;
            }
        }
        lo
    })
}

fn bounded_axis<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> std::result::Result<Vec<T>, D::Error> {
    let limit = max_covariance_axis();
    decode_list(d, |n, _| {
        if n > limit {
            Err(Error::contract_limit_exceeded(
                "allocation covariance axis",
                n,
                limit,
            ))
        } else {
            Ok(())
        }
    })
}

fn bounded_history<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> std::result::Result<Vec<T>, D::Error> {
    decode_list(d, |n, _| check_bytes(history_bytes::<T>(n)))
}

fn bounded_return_history<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<f64>, D::Error> {
    decode_list(d, |n, _| {
        AllocationSampleProvenance::check_return_history_len(n)
    })
}

fn history_bytes<T>(n: usize) -> usize {
    // One wire/source copy and the retained source of the live or replayed result.
    n.saturating_mul(2 * size_of::<T>())
}

fn sleeve_bytes(sleeve_count: usize) -> usize {
    sleeve_count.saturating_mul(SLEEVE_BYTES)
}

fn workspace_bytes(sleeve_count: usize, total_returns: usize) -> usize {
    sleeve_bytes(sleeve_count).saturating_add(history_bytes::<f64>(total_returns))
}

fn bounded_strategies<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<StrategyAllocationInput>, D::Error> {
    let mut id_bytes = 0usize;
    let mut total_returns = 0usize;
    decode_list(d, |count, row: &StrategyAllocationInput| {
        id_bytes = id_bytes.saturating_add(row.id.len().saturating_mul(4));
        total_returns = total_returns.saturating_add(row.returns.len());
        AllocationSampleProvenance::check_return_history_len(total_returns)?;
        check_bytes(workspace_bytes(count, total_returns).saturating_add(id_bytes))
    })
}

fn bounded_reports<'de, D: Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<StrategyAllocation>, D::Error> {
    let mut id_bytes = 0usize;
    decode_list(d, |count, row: &StrategyAllocation| {
        id_bytes = id_bytes.saturating_add(row.id.len());
        check_bytes(sleeve_bytes(count).saturating_add(id_bytes))
    })
}

thread_local! {
    static DECODE_LIMIT_ERR: std::cell::Cell<Option<Error>> = const { std::cell::Cell::new(None) };
}

fn decode_json_preserving_limit<T: for<'de> Deserialize<'de>>(
    input: &str,
    label: &str,
) -> Result<T> {
    DECODE_LIMIT_ERR.with(|slot| slot.set(None));
    let result = serde_json::from_str(input);
    let limit = DECODE_LIMIT_ERR.with(|slot| slot.take());
    result.map_err(|err| {
        if let Some(limit_err) = limit {
            limit_err
        } else {
            Error::invalid_input(format!("{label}: {err}"))
        }
    })
}

fn decode_list<'de, D, T, F>(d: D, admit: F) -> std::result::Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
    F: FnMut(usize, &T) -> Result<()>,
{
    struct List<T, F>(F, std::marker::PhantomData<T>);
    impl<'de, T, F> serde::de::Visitor<'de> for List<T, F>
    where
        T: Deserialize<'de>,
        F: FnMut(usize, &T) -> Result<()>,
    {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str("a bounded allocation input or result sequence")
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(
            mut self,
            mut seq: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut values = Vec::new();
            while let Some(value) = seq.next_element()? {
                if let Err(err) = self.0(values.len() + 1, &value) {
                    if matches!(err, Error::ContractLimitExceeded { .. }) {
                        DECODE_LIMIT_ERR.with(|slot| slot.set(Some(err.clone())));
                    }
                    return Err(serde::de::Error::custom(err));
                }
                values.push(value);
            }
            Ok(values)
        }
    }
    d.deserialize_seq(List(admit, std::marker::PhantomData))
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
    #[serde(deserialize_with = "bounded_return_history")]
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
    #[serde(deserialize_with = "bounded_strategies")]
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
    /// Signed risk-contribution residual `rc_i - b_i` under `risk_budget`.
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
    /// Admitted specification, including histories or ordered covariance, for checked replay.
    pub source: WeightAllocationSpec,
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
    source: WeightAllocationSpec,
    scheme: AllocationScheme,
    #[serde(deserialize_with = "bounded_reports")]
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
            source: raw.source,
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
/// - Returns [`Error::ContractLimitExceeded`] if checked dimensions, memory
///   or cumulative sweep work exceed the allocation limits.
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

    let EffectiveWeights { weights, shares } = match spec.scheme {
        AllocationScheme::Equal => equal_weights(spec.strategies.len()),
        AllocationScheme::Fixed => {
            let (effective, decimals) = fixed_weights(&spec.strategies)?;
            exact_weights = decimals.into_iter().map(Some).collect();
            effective
        }
        AllocationScheme::InverseVolatility => {
            let sample = spec.sample.as_ref().ok_or_else(|| {
                Error::invalid_input(
                    "allocation sample metadata is required for inverse_volatility",
                )
            })?;
            let (effective, vols, summary) = inverse_volatility_weights(&spec.strategies, sample)?;
            volatilities = vols.into_iter().map(Some).collect();
            sample_summary = Some(summary);
            effective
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
            target_risk_budgets = solved.target_budgets.into_iter().map(Some).collect();
            risk_contributions = solved.risk_contributions.into_iter().map(Some).collect();
            risk_residuals = solved.risk_residuals.into_iter().map(Some).collect();
            relative_errors = solved.relative_errors;
            active_flags = solved.active_flags.into_iter().map(Some).collect();
            risk_budget_diagnostics = Some(solved.diagnostics);
            solved.effective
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
        let capital_f64 = decimal_to_f64_nearest(capital);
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
    if (weights_sum - 1.0).abs() > SUM_CONSERVATION_TOLERANCE || weights.iter().any(|w| *w < 0.0) {
        return Err(Error::numerical_range(
            "allocation weights fail unit sum conservation",
        ));
    }
    let result = WeightAllocationResult {
        source: spec.clone(),
        scheme: spec.scheme,
        allocations,
        diagnostics: AllocationDiagnostics {
            requested_total_capital: spec.total_capital,
            rounded_total_capital: DecimalWire(rounded_total),
            capital_decimal_places: spec.capital_decimal_places,
            rounding_rule: CAPITAL_ROUNDING_RULE.to_string(),
            weights_sum,
            leverage: weights_sum,
            sample: sample_summary,
            risk_budget: risk_budget_diagnostics,
        },
    };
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
    /// not satisfy the specification schema. Text exceeding the workspace
    /// budget fails with [`Error::ContractLimitExceeded`].
    pub fn from_json(spec_json: &str) -> Result<Self> {
        check_bytes(spec_json.len())?;
        decode_json_preserving_limit(spec_json, "invalid allocation JSON")
    }

    /// Check strategy or allocation row count against the shared workspace byte
    /// budget before copying or iterating host input.
    ///
    /// Reserves 4,096 bytes of per-sleeve workspace capacity for each strategy
    /// or allocation report row, enforcing
    /// [`finstack_quant_core::math::MAX_WORKSPACE_BYTES`] (up to 125,000 rows).
    ///
    /// # Arguments
    ///
    /// * `sleeve_count` - Number of strategy input rows or allocation report
    ///   rows to validate against the shared allocation workspace byte limit
    ///   before materializing host sequences.
    ///
    /// # Errors
    ///
    /// Returns [`Error::ContractLimitExceeded`] with resource label
    /// `"allocation workspace bytes"` when the reserved sleeve footprint
    /// exceeds [`finstack_quant_core::math::MAX_WORKSPACE_BYTES`].
    pub fn check_sleeve_count(sleeve_count: usize) -> Result<()> {
        check_bytes(sleeve_bytes(sleeve_count))
    }

    /// Check combined sleeve count and total return-history element count
    /// against the shared workspace byte budget before copying host input.
    ///
    /// Validates `total_returns` via
    /// [`AllocationSampleProvenance::check_return_history_len`] first so pure
    /// return-history overflows report `"allocation return history bytes"`,
    /// then checks the combined sleeve and return-history footprint against
    /// [`finstack_quant_core::math::MAX_WORKSPACE_BYTES`].
    ///
    /// # Arguments
    ///
    /// * `sleeve_count` - Number of strategy rows in the allocation request,
    ///   each reserving 4,096 per-sleeve workspace bytes.
    /// * `total_returns` - Cumulative number of return observations across
    ///   the inspected strategy rows, accounting for wire and replay copies.
    ///
    /// # Errors
    ///
    /// Returns [`Error::ContractLimitExceeded`] with resource label
    /// `"allocation return history bytes"` when `total_returns` alone exceeds
    /// [`finstack_quant_core::math::MAX_WORKSPACE_BYTES`], or
    /// `"allocation workspace bytes"` when the combined sleeve and return
    /// footprint exceeds [`finstack_quant_core::math::MAX_WORKSPACE_BYTES`].
    pub fn check_workspace_budget(sleeve_count: usize, total_returns: usize) -> Result<()> {
        AllocationSampleProvenance::check_return_history_len(total_returns)?;
        check_bytes(workspace_bytes(sleeve_count, total_returns))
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
        let n = self.strategies.len();
        let mut bytes = 0usize;
        if let Some(cov) = &self.covariance {
            AllocationCovarianceProvenance::check_shape(n, cov.values.len())?;
            if cov.strategy_ids.len() != n
                || cov.column_ids.len() != n
                || cov.values.iter().any(|row| row.len() != n)
            {
                return Err(Error::invalid_input(
                    "allocation covariance axes or row length disagree with strategy count",
                ));
            }
            bytes = bytes.saturating_add(covariance_bytes(n)?);
            for id in cov.strategy_ids.iter().chain(&cov.column_ids).chain([
                &cov.source,
                &cov.horizon,
                &cov.currency,
                &cov.return_basis,
            ]) {
                bytes = bytes.saturating_add(id.len().saturating_mul(4));
            }
        }
        if let Some(sample) = &self.sample {
            bytes = bytes.saturating_add(history_bytes::<DateWire>(sample.dates.len()));
            for label in [
                &sample.currency,
                &sample.return_basis,
                &sample.fees,
                &sample.flows,
                &sample.sampling,
            ] {
                bytes = bytes.saturating_add(label.len().saturating_mul(4));
            }
        }
        let mut total_returns = 0usize;
        let mut id_bytes = 0usize;
        for row in &self.strategies {
            total_returns = total_returns.saturating_add(row.returns.len());
            id_bytes = id_bytes.saturating_add(row.id.len().saturating_mul(4));
        }
        AllocationSampleProvenance::check_return_history_len(total_returns)?;
        check_bytes(
            bytes
                .saturating_add(workspace_bytes(n, total_returns))
                .saturating_add(id_bytes),
        )?;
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
    /// Decode and replay a persisted allocation, requiring the complete source.
    ///
    /// # Arguments
    ///
    /// * `result_json` - UTF-8 JSON report with the original request, ordered
    ///   allocation rows and diagnostics. Unknown fields are rejected.
    ///
    /// # Errors
    ///
    /// Returns [`Error::ContractLimitExceeded`] for input beyond the workspace
    /// budget and [`Error::InvalidInput`] for malformed or inconsistent reports.
    pub fn from_json(result_json: &str) -> Result<Self> {
        check_bytes(result_json.len())?;
        decode_json_preserving_limit(result_json, "invalid allocation result JSON")
    }

    /// Replay the original bounded allocation once and compare the entire report.
    ///
    /// # Errors
    ///
    /// Returns the original admission or calculation error for an invalid source,
    /// or [`Error::InvalidInput`] for any inconsistent reported value or row order.
    pub fn validate(&self) -> Result<()> {
        if self.scheme != self.source.scheme
            || self.allocations.len() != self.source.strategies.len()
        {
            return Err(Error::invalid_input(
                "allocation scheme or row count differs from source",
            ));
        }
        let expected = allocate_weights(&self.source)?;
        if self.allocations != expected.allocations || self.diagnostics != expected.diagnostics {
            return Err(Error::invalid_input(
                "allocation rows or diagnostics disagree with the checked source",
            ));
        }
        Ok(())
    }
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

fn equal_weights(len: usize) -> EffectiveWeights {
    let w_f64 = 1.0 / (len as f64);
    let share = BigRational::new(1_i128.into(), (len as i128).into());
    EffectiveWeights {
        weights: vec![w_f64; len],
        shares: vec![share; len],
    }
}

fn fixed_weights(
    strategies: &[StrategyAllocationInput],
) -> Result<(EffectiveWeights, Vec<DecimalWire>)> {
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
        let share = decimal_to_rational(weight.0);
        exact.push(weight);
        weights.push(decimal_to_f64_nearest(weight.0.normalize()));
        shares.push(share);
    }
    if sum != Decimal::ONE {
        return Err(Error::invalid_input(format!(
            "allocation fixed weights must sum exactly to 1, got {sum}"
        )));
    }
    Ok((EffectiveWeights { weights, shares }, exact))
}

fn inverse_volatility_weights(
    strategies: &[StrategyAllocationInput],
    sample: &AllocationSampleProvenance,
) -> Result<(EffectiveWeights, Vec<f64>, AllocationSampleSummary)> {
    if [sample.sampling.as_str(), &sample.fees, &sample.flows]
        .iter()
        .any(|v| v.trim().is_empty())
    {
        return Err(Error::invalid_input(
            "allocation sampling, fees and flows must be nonblank",
        ));
    }
    if sample
        .dates
        .last()
        .is_some_and(|date| date.0 > sample.cutoff.0)
    {
        return Err(Error::invalid_input(
            "allocation cutoff precedes the final valuation date",
        ));
    }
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
    let mut scales = Vec::with_capacity(strategies.len());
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
        let fit = CenterScale::fit(&strategy.returns)?;
        let sd = fit.sample_std_scaled().ok_or_else(|| {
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
        scales.push(ScaledFloat::normalize(sd, fit.exponent()));
    }

    let min_sd = scales
        .iter()
        .copied()
        .min_by(|a, b| {
            a.exponent()
                .cmp(&b.exponent())
                .then_with(|| a.significand().total_cmp(&b.significand()))
        })
        .ok_or_else(|| Error::invalid_input("empty volatility sample"))?;
    let scores: Vec<_> = scales.iter().map(|&sd| min_sd.div_scaled(sd)).collect();
    let (effective, _) = normalize_scores(&scores)?;
    let volatilities = scales
        .into_iter()
        .map(|sd| {
            sd.checked_value()
                .map_err(|_| Error::numerical_range("sample volatility outside binary64 range"))
        })
        .collect::<Result<Vec<_>>>()?;

    let summary = AllocationSampleSummary {
        start_date: sample.dates[0],
        end_date: sample.dates[sample.dates.len() - 1],
        observation_count: expected_returns,
        return_basis: sample.return_basis.trim().to_string(),
        currency: sample.currency.trim().to_string(),
    };
    Ok((effective, volatilities, summary))
}

struct SolvedRiskBudget {
    effective: EffectiveWeights,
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
    if cov_prov.column_ids != cov_prov.strategy_ids {
        return Err(Error::invalid_input(
            "covariance column_ids must equal strategy_ids in order",
        ));
    }
    if cov_prov.return_basis.trim().is_empty() || cov_prov.currency.trim().is_empty() {
        return Err(Error::invalid_input(
            "covariance return_basis and currency must be nonblank",
        ));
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
    let r_pos = correlation_block(&corr_options, n, &pos_indices)?;
    cholesky_correlation(&r_pos, m_pos, 0.0).map_err(|err| {
        Error::invalid_input(format!(
            "Covariance positive-variance block is not positive semi-definite: {err}"
        ))
    })?;

    // Active principal block must be strictly positive definite.
    let m = active_indices.len();
    let r_active = if active_indices == pos_indices {
        r_pos
    } else {
        correlation_block(&corr_options, n, &active_indices)?
    };
    cholesky_decomposition(&r_active, m).map_err(|err| {
        Error::invalid_input(format!(
            "Active risk-budget covariance block must be strictly positive definite: {err}"
        ))
    })?;

    let mut b_active = Vec::with_capacity(m);
    let mut b_sqrt = Vec::with_capacity(m);
    let mut sigma_scaled = Vec::with_capacity(m);
    for &idx in &active_indices {
        let b_f64 = decimal_to_f64_nearest(budgets[idx].0);
        if b_f64 <= 0.0 {
            return Err(Error::numerical_range(format!(
                "positive risk_budget for '{}' underflows binary64",
                strategies[idx].id
            )));
        }
        b_active.push(b_f64);
        b_sqrt.push(b_f64.sqrt());
        sigma_scaled.push(ScaledFloat::new(flat_cov[idx * n + idx]).sqrt()?);
    }

    let active_cov_owned = (m < n).then(|| {
        let mut sub = Vec::with_capacity(m * m);
        for &ri in &active_indices {
            for &ci in &active_indices {
                sub.push(flat_cov[ri * n + ci]);
            }
        }
        sub
    });
    let active_cov = active_cov_owned.as_deref().unwrap_or(&flat_cov);

    let mut y = b_sqrt.clone();
    let (mut last_rel_err, initial) = evaluate_ccd_iterate(
        active_cov,
        n,
        &active_indices,
        &budgets,
        controls.tolerance,
        &sigma_scaled,
        &y,
    )?;
    if let Some(eval_initial) = initial {
        return Ok(build_solved_risk_budget(
            eval_initial,
            budgets,
            &active_indices,
            cov_prov,
            controls,
            0,
        ));
    }

    let mut components = vec![0.0; m];
    let cells = square_cells(m)?;
    let mut work = cells;
    let mut best_certified_err: Option<f64> = None;
    let mut stagnant_certifications = 0usize;
    let mut completed_sweeps = 0usize;
    for sweep in 1..=controls.max_sweeps {
        work = charge_sweep(work, cells)?;
        let mut max_delta = 0.0_f64;
        for i in 0..m {
            let row = &r_active[i * m..(i + 1) * m];
            let c_i = neumaier_sum(
                row.iter()
                    .zip(&y)
                    .enumerate()
                    .filter_map(|(j, (&val, &yj))| (j != i).then_some(val * yj)),
            )?;
            if !c_i.is_finite() {
                return Err(Error::numerical_range(
                    "risk-budget cyclic coordinate iterate c_i overflowed",
                ));
            }
            let h = 0.5 * c_i;
            let d = elementary::hypot(h, b_sqrt[i]);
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
            max_delta = max_delta.max((y_next - y[i]).abs());
            y[i] = y_next;
        }
        completed_sweeps = sweep;

        let corr_rel_err = correlation_relative_error(&r_active, &b_active, &y, &mut components)?;
        let stagnated = max_delta == 0.0;
        if stagnated
            || corr_rel_err <= controls.tolerance + SUM_CONSERVATION_TOLERANCE
            || sweep == controls.max_sweeps
        {
            work = charge_sweep(work, cells)?;
            let (error, candidate) = evaluate_ccd_iterate(
                active_cov,
                n,
                &active_indices,
                &budgets,
                controls.tolerance,
                &sigma_scaled,
                &y,
            )?;
            last_rel_err = error;
            if let Some(eval) = candidate {
                return Ok(build_solved_risk_budget(
                    eval,
                    budgets,
                    &active_indices,
                    cov_prov,
                    controls,
                    sweep,
                ));
            }
            if stagnated {
                break;
            }
            if best_certified_err.is_some_and(|prev| error >= prev) {
                stagnant_certifications += 1;
                if stagnant_certifications >= 2 {
                    break;
                }
            } else {
                stagnant_certifications = 0;
                best_certified_err = Some(error);
            }
        }
    }

    Err(Error::solver_exhausted(
        completed_sweeps,
        controls.max_sweeps,
        last_rel_err,
        controls.tolerance,
    ))
}

// Charge the actual active sweeps and full-matrix certifications separately.
// An initially converged large book should not pay for unused sweep capacity.
fn charge_sweep(work: usize, cells: usize) -> Result<usize> {
    let used = work.saturating_add(cells);
    if used > MAX_SWEEP_CELLS {
        return Err(Error::contract_limit_exceeded(
            "risk-budget sweep cells",
            used,
            MAX_SWEEP_CELLS,
        ));
    }
    Ok(used)
}

struct EvaluatedCcd {
    effective: EffectiveWeights,
    risk_contributions: Vec<f64>,
    risk_residuals: Vec<f64>,
    relative_errors: Vec<Option<f64>>,
    max_relative_error: f64,
    risk_contributions_sum: f64,
    portfolio_volatility: Option<f64>,
}

fn evaluate_ccd_iterate(
    active_cov: &[f64],
    n: usize,
    active_indices: &[usize],
    budgets: &[DecimalWire],
    tolerance: f64,
    sigma_scaled: &[ScaledFloat],
    y: &[f64],
) -> Result<(f64, Option<EvaluatedCcd>)> {
    let m = active_indices.len();
    let mut active_scores = Vec::with_capacity(m);
    for k in 0..m {
        active_scores.push(ScaledFloat::new(y[k]).div_scaled(sigma_scaled[k]));
    }
    // Negative intermediate contributions are valid. Project only a certified
    // solution to display weights and diagnostics, so a discarded iterate
    // cannot spuriously fail the final report's binary64 range contract.
    let (shares, variance) = exact_risk_shares(active_cov, &active_scores)?
        .ok_or_else(|| Error::numerical_range("risk budget variance is zero"))?;
    let mut errors = Vec::with_capacity(m);
    let mut worst = BigRational::zero();
    for (k, &idx) in active_indices.iter().enumerate() {
        let budget = decimal_to_rational(budgets[idx].0);
        let residual = &shares[k] - &budget;
        let relative = &residual / budget;
        worst = worst.max(relative.abs());
        errors.push((k, idx, residual, relative));
    }
    // Tolerance is strictly below one, so this exact test also guarantees
    // positive risk contributions on every positive-budget sleeve.
    let accepted = worst <= exact::rational(tolerance)?;
    let report = |x: &BigRational| {
        exact::rational_to_f64(x)
            .map_err(|_| Error::numerical_range("risk-budget diagnostic outside binary64 range"))
    };
    let max_relative_error = report(&worst)?;
    if !accepted {
        return Ok((max_relative_error, None));
    }
    let mut scores = vec![ScaledFloat::new(0.0); n];
    for (k, &idx) in active_indices.iter().enumerate() {
        scores[idx] = active_scores[k];
    }
    let (effective, denom) = normalize_scores(&scores)?;
    let portfolio_volatility = exact::rational_sqrt(&(variance / (&denom * &denom))).ok();
    let mut risk_contributions = vec![0.0; n];
    let mut risk_residuals = vec![0.0; n];
    let mut relative_errors = vec![None; n];
    for (k, idx, residual, relative) in errors {
        risk_contributions[idx] = report(&shares[k])?;
        risk_residuals[idx] = report(&residual)?;
        relative_errors[idx] = Some(report(&relative)?);
    }

    let rc_sum = neumaier_sum(risk_contributions.iter().copied())?;
    if (rc_sum - 1.0).abs() > SUM_CONSERVATION_TOLERANCE {
        return Err(Error::numerical_range(format!(
            "risk-budget contributions fail unit sum conservation (sum={rc_sum})"
        )));
    }

    Ok((
        max_relative_error,
        Some(EvaluatedCcd {
            effective,
            risk_contributions,
            risk_residuals,
            relative_errors,
            max_relative_error,
            risk_contributions_sum: rc_sum,
            portfolio_volatility,
        }),
    ))
}

fn correlation_relative_error(
    r_active: &[f64],
    b_active: &[f64],
    y: &[f64],
    comps: &mut [f64],
) -> Result<f64> {
    let m = b_active.len();
    for (i, comp) in comps.iter_mut().enumerate() {
        let row = &r_active[i * m..(i + 1) * m];
        let ry_i = neumaier_sum(row.iter().zip(y).map(|(a, b)| a * b))?;
        let c_i = y[i] * ry_i;
        if !c_i.is_finite() || c_i <= 0.0 {
            return Ok(f64::INFINITY);
        }
        *comp = c_i;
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
        effective: eval.effective,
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

fn correlation_block(correlations: &[Option<f64>], n: usize, axes: &[usize]) -> Result<Vec<f64>> {
    let mut block = Vec::with_capacity(square_cells(axes.len())?);
    for &i in axes {
        for &j in axes {
            block.push(if i == j {
                1.0
            } else {
                correlations[i * n + j].ok_or_else(|| {
                    Error::invalid_input("positive-variance axis pair missing correlation")
                })?
            });
        }
    }
    Ok(block)
}

fn validate_covariance_block(matrix: &[Vec<f64>], n: usize) -> Result<Vec<f64>> {
    if matrix.len() != n {
        return Err(Error::invalid_input(format!(
            "allocation covariance row count {} does not match strategy count {n}",
            matrix.len()
        )));
    }
    let mut flat = Vec::with_capacity(square_cells(n)?);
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

struct EffectiveWeights {
    weights: Vec<f64>,
    shares: Vec<BigRational>,
}

// Preserve each model score as a dyadic fraction. Each quota and its display
// weight have the same denominator, even if the rounded shares sum differently.
fn normalize_scores(scores: &[ScaledFloat]) -> Result<(EffectiveWeights, BigRational)> {
    let mut shares = scores
        .iter()
        .copied()
        .map(ScaledFloat::to_rational)
        .collect::<finstack_quant_core::Result<Vec<_>>>()?;
    let total: BigRational = shares.iter().sum();
    if !total.is_positive() {
        return Err(Error::numerical_range(
            "non-positive allocation score total",
        ));
    }
    let mut weights = Vec::with_capacity(shares.len());
    for ratio in &mut shares {
        *ratio /= &total;
        weights.push(exact::rational_to_f64(ratio).map_err(|_| {
            Error::numerical_range("positive allocation weight outside binary64 range")
        })?);
    }
    Ok((EffectiveWeights { weights, shares }, total))
}

fn apportion_capital_from_shares(
    requested_total: Decimal,
    capital_decimal_places: u32,
    shares: &[BigRational],
    strategies: &[StrategyAllocationInput],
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

    let mut remaining = exact_total_units.to_integer();
    let is_negative = remaining.is_negative();
    let magnitude = remaining.abs();
    let mut residual = magnitude.clone();
    let mut quotas = Vec::with_capacity(shares.len());
    let mut order = Vec::with_capacity(shares.len());
    for (idx, share) in shares.iter().enumerate() {
        if share.is_negative() {
            return Err(Error::numerical_range("negative allocation share"));
        }
        let numerator = &magnitude * share.numer();
        let floor = &numerator / share.denom();
        let remainder = numerator % share.denom();
        residual -= &floor;
        quotas.push(floor);
        if !remainder.is_zero() {
            order.push((
                Reverse(BigRational::new(remainder, share.denom().clone())),
                idx,
            ));
        }
    }

    let residual_units = residual.to_usize().ok_or_else(|| {
        Error::numerical_range("capital remainder units overflow usize during apportionment")
    })?;
    if residual_units > order.len() {
        return Err(Error::numerical_range(
            "capital largest-remainder residual units exceed nonzero remainders",
        ));
    }
    // The index breaks exact ties. Each non-integral floor can be promoted
    // to its ceiling at most once. Integral and zero quotas never participate.
    order.sort_unstable();
    for (_, idx) in order.into_iter().take(residual_units) {
        quotas[idx] += 1u8;
    }

    let mut capitals = Vec::with_capacity(shares.len());
    for (idx, quota) in quotas.into_iter().enumerate() {
        let mut coefficient = if is_negative { -quota } else { quota };
        remaining -= &coefficient;
        // Minor units may need more than 128 bits even when the amount
        // itself fits Decimal. Remove redundant powers of ten first.
        let mut scale = capital_decimal_places;
        while scale > 0 && (&coefficient % 10_u8).is_zero() {
            coefficient /= 10_u8;
            scale -= 1;
        }
        let mantissa = coefficient.to_i128().ok_or_else(|| {
            Error::numerical_range(format!(
                "apportioned capital for strategy '{}' exceeds i128 range",
                strategies[idx].id
            ))
        })?;
        let capital = Decimal::try_from_i128_with_scale(mantissa, scale)
            .map(|value| value.normalize())
            .map_err(|err| {
                Error::numerical_range(format!(
                    "apportioned capital for strategy '{}' exceeds Decimal range: {err}",
                    strategies[idx].id
                ))
            })?;
        capitals.push(capital);
    }

    if !remaining.is_zero() {
        return Err(Error::numerical_range(
            "capital quotas do not close to the rounded total",
        ));
    }
    Ok((capitals, rounded_total))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weight_allocation_work_and_history_budgets_check_replay_and_saturating_arithmetic() {
        // Exactly 32 million f64 observations fill the shared budget with replay.
        assert!(check_bytes(history_bytes::<f64>(32_000_000)).is_ok());
        assert!(check_bytes(history_bytes::<f64>(32_000_001)).is_err());
        assert!(check_bytes(history_bytes::<f64>(usize::MAX)).is_err());
        assert!(charge_sweep(999_999_999, 1).is_ok());
        assert!(charge_sweep(999_999_999, 2).is_err());
        assert!(charge_sweep(usize::MAX, 1).is_err());
    }

    #[test]
    fn sample_provenance_check_return_history_len_enforces_workspace_boundary() {
        assert!(AllocationSampleProvenance::check_return_history_len(0).is_ok());
        assert!(AllocationSampleProvenance::check_return_history_len(32_000_000).is_ok());

        let one_over = AllocationSampleProvenance::check_return_history_len(32_000_001)
            .expect_err("32_000_001 returns exceed 512_000_000 bytes");
        assert!(
            matches!(
                one_over,
                Error::ContractLimitExceeded {
                    ref what,
                    found: 512_000_016,
                    limit: 512_000_000,
                } if what == "allocation return history bytes"
            ),
            "unexpected error: {one_over:?}"
        );

        let overflow = AllocationSampleProvenance::check_return_history_len(usize::MAX)
            .expect_err("usize::MAX returns must saturate and fail");
        assert!(
            matches!(
                overflow,
                Error::ContractLimitExceeded {
                    ref what,
                    found: usize::MAX,
                    limit: 512_000_000,
                } if what == "allocation return history bytes"
            ),
            "unexpected error: {overflow:?}"
        );
    }

    #[test]
    fn weight_allocation_spec_sleeve_and_workspace_budget_guards_enforce_exact_boundaries() {
        assert!(WeightAllocationSpec::check_sleeve_count(0).is_ok());
        assert!(WeightAllocationSpec::check_sleeve_count(125_000).is_ok());

        for (sleeve_count, expected_found) in [(125_001, 512_004_096), (usize::MAX, usize::MAX)] {
            let err = WeightAllocationSpec::check_sleeve_count(sleeve_count)
                .expect_err("sleeve count above 125_000 must fail");
            assert!(
                matches!(
                    err,
                    Error::ContractLimitExceeded {
                        ref what,
                        found,
                        limit: 512_000_000,
                    } if what == "allocation workspace bytes" && found == expected_found
                ),
                "unexpected error for sleeve_count={sleeve_count}: {err:?}"
            );
        }

        for (sleeves, returns) in [(0, 32_000_000), (1, 31_999_744), (100_000, 6_400_000)] {
            assert!(
                WeightAllocationSpec::check_workspace_budget(sleeves, returns).is_ok(),
                "expected ({sleeves}, {returns}) to fit within 512_000_000 bytes"
            );
        }

        for (sleeves, returns, expected_what, expected_found) in [
            (
                0,
                32_000_001,
                "allocation return history bytes",
                512_000_016,
            ),
            (1, 31_999_745, "allocation workspace bytes", 512_000_016),
            (1, 32_000_000, "allocation workspace bytes", 512_004_096),
            (
                1,
                32_000_001,
                "allocation return history bytes",
                512_000_016,
            ),
            (
                2,
                32_000_001,
                "allocation return history bytes",
                512_000_016,
            ),
            (
                100_000,
                6_400_001,
                "allocation workspace bytes",
                512_000_016,
            ),
            (
                100_000,
                10_000_000,
                "allocation workspace bytes",
                569_600_000,
            ),
            (125_000, 1, "allocation workspace bytes", 512_000_016),
            (usize::MAX, 0, "allocation workspace bytes", usize::MAX),
            (0, usize::MAX, "allocation return history bytes", usize::MAX),
            (
                usize::MAX,
                usize::MAX,
                "allocation return history bytes",
                usize::MAX,
            ),
        ] {
            let err = WeightAllocationSpec::check_workspace_budget(sleeves, returns)
                .expect_err("over-budget workspace pair must fail");
            assert!(
                matches!(
                    err,
                    Error::ContractLimitExceeded {
                        ref what,
                        found,
                        limit: 512_000_000,
                    } if what == expected_what && found == expected_found
                ),
                "unexpected error for ({sleeves}, {returns}): {err:?}"
            );
        }
    }
}
