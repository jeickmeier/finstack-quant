//! Single-period return-contribution attribution.

use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const WEIGHT_TOLERANCE: f64 = 1e-9;

/// Fraction of gross market value below which a signed net-MV weighting
/// denominator is considered near-flat: the resulting weights are highly
/// leveraged (|weight| ≫ 1) and a diagnostic warning is emitted.
const NET_MV_LEVERAGE_WARN_FRACTION: f64 = 0.01;

/// Tolerance on `|Σw − 1|` beyond which explicit weights without a benchmark
/// trigger a diagnostic warning. Leveraged or partially-invested books are
/// legitimate, so this is a warning, never an error.
const EXPLICIT_WEIGHT_SUM_WARN_TOLERANCE: f64 = 1e-6;

/// Input weighting mode for market-value positions.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
#[derive(Default)]
pub enum ReturnContributionWeighting {
    /// Normalize by signed net market value: `w_i = MV_i / Σ MV_j`.
    NetMarketValue,
    /// Normalize by gross absolute market value: `w_i = MV_i / Σ |MV_j|`.
    ///
    /// The numerator keeps its sign — a short position gets a negative
    /// weight — only the denominator is absolute.
    #[default]
    Gross,
}

/// JSON specification for single-period return contribution attribution.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReturnContributionSpec {
    /// As-of date or timestamp label for the attribution run.
    pub as_of: String,
    /// Position rows to attribute.
    pub positions: Vec<ReturnContributionPosition>,
    /// Optional factor exposure rows.
    #[serde(default)]
    pub factors: Vec<ReturnContributionFactor>,
    /// Weighting mode used when positions carry market values.
    #[serde(default)]
    pub weighting: ReturnContributionWeighting,
}

/// Position input row for return contribution attribution.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReturnContributionPosition {
    /// Stable instrument identifier.
    pub id: String,
    /// Position market value. Mutually exclusive with `weight`.
    pub market_value: Option<f64>,
    /// Position weight. Mutually exclusive with `market_value`.
    pub weight: Option<f64>,
    /// Period arithmetic return.
    #[serde(rename = "return")]
    pub period_return: f64,
    /// Arbitrary grouping labels.
    #[serde(default)]
    pub groups: BTreeMap<String, String>,
    /// Optional benchmark weight for Brinson-Fachler output.
    pub benchmark_weight: Option<f64>,
    /// Optional benchmark return for Brinson-Fachler output.
    pub benchmark_return: Option<f64>,
}

/// Factor exposure input row.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ReturnContributionFactor {
    /// Factor identifier.
    pub factor: String,
    /// Portfolio exposure to the factor.
    pub exposure: f64,
    /// Factor return over the attribution period.
    pub factor_return: f64,
}

/// Return-contribution attribution result.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct ReturnContributionResult {
    /// Total portfolio return, equal to summed instrument contribution.
    pub portfolio_return: f64,
    /// Per-instrument contribution rows.
    pub instrument_contribution: Vec<InstrumentContribution>,
    /// Contributions by arbitrary group dimension.
    pub group_contribution: BTreeMap<String, Vec<GroupContribution>>,
    /// Factor contribution rows.
    pub factor_contribution: Vec<FactorContribution>,
    /// Idiosyncratic residual when factor rows are supplied:
    /// `portfolio_return − Σ factor contributions`. `None` (and omitted from
    /// JSON — additive schema) when the spec carries no factors.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub specific_return: Option<f64>,
    /// Benchmark-relative attribution, when benchmark fields are supplied.
    pub benchmark_relative: Option<BenchmarkRelativeContribution>,
    /// Diagnostic warnings (e.g. leveraged weights from a near-flat net-MV
    /// book, explicit weights not summing to 1, or Brinson degenerate-group
    /// return substitutions). Omitted from JSON when empty (additive schema).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

impl ReturnContributionResult {
    /// Project contributions to the nullable dimension, key, and contribution columns.
    ///
    /// Dimensions are ordered lexicographically. Buckets retain their order
    /// within each dimension. The contribution is a decimal return. A
    /// non-finite value in an externally constructed result produces a null.
    ///
    /// # Errors
    ///
    /// Returns a table validation error if the column data cannot form an envelope.
    pub fn to_group_table(&self) -> Result<TableEnvelope> {
        let mut dimensions = Vec::new();
        let mut keys = Vec::new();
        let mut contributions = Vec::new();
        for (dimension, buckets) in &self.group_contribution {
            for bucket in buckets {
                dimensions.push(Some(dimension.clone()));
                keys.push(Some(bucket.key.clone()));
                contributions.push(
                    bucket
                        .contribution
                        .is_finite()
                        .then_some(bucket.contribution),
                );
            }
        }
        TableEnvelope::new(
            vec![
                TableColumn::new("dimension", TableColumnData::NullableString(dimensions)),
                TableColumn::new("key", TableColumnData::NullableString(keys)),
                TableColumn::new(
                    "contribution",
                    TableColumnData::NullableFloat64(contributions),
                ),
            ],
            Default::default(),
        )
    }
}

/// Per-instrument contribution output row.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct InstrumentContribution {
    /// Stable instrument identifier.
    pub id: String,
    /// Portfolio weight used for contribution.
    pub weight: f64,
    /// Period arithmetic return.
    #[serde(rename = "return")]
    pub period_return: f64,
    /// Weight times return.
    pub contribution: f64,
    /// Active contribution versus benchmark contribution, when benchmark is supplied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_contribution: Option<f64>,
}

/// Group-level contribution row.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct GroupContribution {
    /// Group bucket key.
    pub key: String,
    /// Sum of instrument contributions in the bucket.
    pub contribution: f64,
}

/// Factor contribution output row.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct FactorContribution {
    /// Factor identifier.
    pub factor: String,
    /// Portfolio exposure to the factor.
    pub exposure: f64,
    /// Factor return over the attribution period.
    pub factor_return: f64,
    /// Exposure times factor return.
    pub contribution: f64,
}

/// Benchmark-relative return attribution.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct BenchmarkRelativeContribution {
    /// Benchmark total return.
    pub benchmark_return: f64,
    /// Portfolio return minus benchmark return.
    pub active_return: f64,
    /// Brinson-Fachler allocation effect.
    pub allocation_effect: f64,
    /// Brinson-Fachler selection effect.
    pub selection_effect: f64,
    /// Brinson-Fachler interaction effect.
    pub interaction_effect: f64,
    /// Difference between active return and reconstructed Brinson effects.
    pub residual: f64,
    /// Group dimension the Brinson decomposition collapsed to.
    ///
    /// Multi-dimensional inputs pick one dimension (`sector` when present,
    /// else the first dimension name alphabetically); `None` when positions
    /// carry no groups at all (a single `all` bucket).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group_dimension: Option<String>,
}

#[derive(Clone, Debug)]
struct WeightedPosition<'a> {
    input: &'a ReturnContributionPosition,
    weight: f64,
    contribution: f64,
}

#[derive(Default)]
struct BrinsonGroup {
    portfolio_weight: NeumaierAccumulator,
    portfolio_contribution: NeumaierAccumulator,
    benchmark_weight: NeumaierAccumulator,
    benchmark_contribution: NeumaierAccumulator,
}

/// Compute return contribution attribution from a typed specification.
///
/// This is the canonical entry point. Use
/// [`attribute_return_contribution_json`] only at wire boundaries that must
/// exchange JSON documents.
///
/// # Arguments
///
/// * `spec` - Return-contribution positions, weights, returns, and optional
///   benchmark inputs.
///
/// # Errors
///
/// Returns a validation error when a derived weight, contribution, or aggregate
/// cannot be represented as a finite `f64`, or the specification violates the
/// weighting/benchmark invariants, including a Brinson group with zero net weight
/// but nonzero contribution. Split offsetting long/short positions into distinct
/// groups before requesting benchmark-relative attribution.
pub fn attribute_return_contribution(
    spec: &ReturnContributionSpec,
) -> Result<ReturnContributionResult> {
    spec.validate_shape()?;
    let mut warnings = Vec::new();
    let weighted = spec.weighted_positions(&mut warnings)?;
    let benchmark_mode = spec.validate_benchmark_mode()?;

    let mut portfolio_return = NeumaierAccumulator::new();
    for position in &weighted {
        add_finite(
            &mut portfolio_return,
            position.contribution,
            "portfolio return",
        )?;
    }
    let portfolio_return = total_finite(&portfolio_return, "portfolio return")?;

    let benchmark_return = if benchmark_mode {
        Some(total_benchmark_return(&weighted)?)
    } else {
        None
    };

    let factor_contribution = factor_contributions(&spec.factors)?;
    let specific_return = if factor_contribution.is_empty() {
        None
    } else {
        let mut factor_total = NeumaierAccumulator::new();
        for row in &factor_contribution {
            add_finite(
                &mut factor_total,
                row.contribution,
                "total factor contribution",
            )?;
        }
        let factor_total = total_finite(&factor_total, "total factor contribution")?;
        Some(finite(portfolio_return - factor_total, "specific return")?)
    };

    Ok(ReturnContributionResult {
        portfolio_return,
        instrument_contribution: instrument_contributions(&weighted, benchmark_return)?,
        group_contribution: group_contributions(&weighted)?,
        factor_contribution,
        specific_return,
        benchmark_relative: if benchmark_mode {
            Some(benchmark_relative(
                &weighted,
                portfolio_return,
                benchmark_return.ok_or_else(|| {
                    Error::Internal("benchmark mode lost benchmark return".to_string())
                })?,
                &mut warnings,
            )?)
        } else {
            None
        },
        warnings,
    })
}

/// Compute return contribution attribution from a JSON specification.
///
/// Wire-boundary wrapper over [`attribute_return_contribution`].
///
/// # Arguments
///
/// * `spec_json` - UTF-8 JSON document encoding return-contribution positions,
///   weights, returns, and optional benchmark inputs.
///
/// # Errors
///
/// Returns a validation error when the JSON is malformed, a derived weight,
/// contribution, or aggregate is non-finite, or the specification violates the
/// weighting/benchmark invariants, including a Brinson group with zero net weight
/// but nonzero contribution. Split offsetting long/short positions into distinct
/// groups before requesting benchmark-relative attribution.
pub fn attribute_return_contribution_json(spec_json: &str) -> Result<String> {
    let spec = parse_return_contribution_spec(spec_json)?;
    let result = attribute_return_contribution(&spec)?;
    serde_json::to_string(&result)
        .map_err(|err| Error::Internal(format!("failed to serialize return contribution: {err}")))
}

/// Validate a return contribution JSON specification and return its canonical form.
///
/// # Arguments
///
/// * `spec_json` - UTF-8 JSON document to parse and execute for structural and
///   weighting-invariant validation.
///
/// # Errors
///
/// Returns a validation error when the JSON is malformed or cannot be executed.
///
/// # Returns
///
/// The canonical compact JSON re-serialization of the accepted spec.
pub fn validate_return_contribution_json(spec_json: &str) -> Result<String> {
    let spec = parse_return_contribution_spec(spec_json)?;
    attribute_return_contribution(&spec)?;
    serde_json::to_string(&spec).map_err(|err| {
        Error::Validation(format!(
            "failed to canonicalize return contribution spec: {err}"
        ))
    })
}

fn parse_return_contribution_spec(spec_json: &str) -> Result<ReturnContributionSpec> {
    serde_json::from_str(spec_json)
        .map_err(|err| Error::Validation(format!("invalid return contribution JSON: {err}")))
}

fn overflow_error(quantity: &str) -> Error {
    Error::Validation(format!(
        "return contribution {quantity} must remain finite; arithmetic overflow occurred"
    ))
}

fn finite(value: f64, quantity: &str) -> Result<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(overflow_error(quantity))
    }
}

fn add_finite(acc: &mut NeumaierAccumulator, value: f64, quantity: &str) -> Result<()> {
    acc.add(value).map_err(|_| overflow_error(quantity))
}

fn total_finite(acc: &NeumaierAccumulator, quantity: &str) -> Result<f64> {
    acc.get_total()
        .map_err(|_| overflow_error(quantity))
        .and_then(|value| finite(value, quantity))
}

impl ReturnContributionSpec {
    fn validate_shape(&self) -> Result<()> {
        if self.as_of.trim().is_empty() {
            return Err(Error::Validation(
                "return contribution as_of must not be empty".to_string(),
            ));
        }
        if self.positions.is_empty() {
            return Err(Error::Validation(
                "return contribution requires at least one position".to_string(),
            ));
        }

        for position in &self.positions {
            if position.id.trim().is_empty() {
                return Err(Error::Validation(
                    "return contribution position id must not be empty".to_string(),
                ));
            }
            if !position.period_return.is_finite() {
                return Err(Error::Validation(format!(
                    "return contribution position '{}' return must be finite",
                    position.id
                )));
            }
            if let Some(market_value) = position.market_value
                && !market_value.is_finite()
            {
                return Err(Error::Validation(format!(
                    "return contribution position '{}' market_value must be finite",
                    position.id
                )));
            }
            if let Some(weight) = position.weight
                && !weight.is_finite()
            {
                return Err(Error::Validation(format!(
                    "return contribution position '{}' weight must be finite",
                    position.id
                )));
            }
            if position.market_value.is_some() == position.weight.is_some() {
                return Err(Error::Validation(format!(
                    "return contribution position '{}' must supply exactly one of market_value or weight",
                    position.id
                )));
            }
            match (position.benchmark_weight, position.benchmark_return) {
                (Some(weight), Some(ret)) => {
                    if !weight.is_finite() || !ret.is_finite() {
                        return Err(Error::Validation(format!(
                            "return contribution benchmark fields for '{}' must be finite",
                            position.id
                        )));
                    }
                }
                (None, None) => {}
                _ => {
                    return Err(Error::Validation(format!(
                        "return contribution position '{}' must supply both benchmark_weight and benchmark_return or neither",
                        position.id
                    )));
                }
            }
        }

        let has_market_values = self
            .positions
            .iter()
            .any(|position| position.market_value.is_some());
        let has_weights = self
            .positions
            .iter()
            .any(|position| position.weight.is_some());
        if has_market_values && has_weights {
            return Err(Error::Validation(
                "return contribution positions must not mix market_value and weight inputs"
                    .to_string(),
            ));
        }

        for factor in &self.factors {
            if factor.factor.trim().is_empty() {
                return Err(Error::Validation(
                    "return contribution factor id must not be empty".to_string(),
                ));
            }
            if !factor.exposure.is_finite() || !factor.factor_return.is_finite() {
                return Err(Error::Validation(format!(
                    "return contribution factor '{}' exposure and factor_return must be finite",
                    factor.factor
                )));
            }
        }

        Ok(())
    }

    fn weighted_positions(&self, warnings: &mut Vec<String>) -> Result<Vec<WeightedPosition<'_>>> {
        let weights = if self
            .positions
            .iter()
            .all(|position| position.weight.is_some())
        {
            let weights = explicit_weights(&self.positions)?;
            // Audit fix: without a benchmark nothing else checks Σw, so a
            // fat-fingered weight column would pass silently. Benchmark mode
            // already enforces Σw == 1 as a hard error.
            let benchmark_present = self
                .positions
                .iter()
                .any(|position| position.benchmark_weight.is_some());
            if !benchmark_present {
                let mut weight_sum = NeumaierAccumulator::new();
                for weight in &weights {
                    add_finite(&mut weight_sum, *weight, "explicit weight sum")?;
                }
                let weight_sum = total_finite(&weight_sum, "explicit weight sum")?;
                if (weight_sum - 1.0).abs() > EXPLICIT_WEIGHT_SUM_WARN_TOLERANCE {
                    warnings.push(format!(
                        "explicit weights sum to {weight_sum} rather than 1.0; contributions \
                         are reported on the supplied (leveraged or partially invested) \
                         weight basis"
                    ));
                }
            }
            weights
        } else {
            market_value_weights(&self.positions, self.weighting, warnings)?
        };

        self.positions
            .iter()
            .zip(weights)
            .map(|(input, weight)| {
                let contribution = finite(weight * input.period_return, "position contribution")?;
                Ok(WeightedPosition {
                    input,
                    weight,
                    contribution,
                })
            })
            .collect()
    }

    fn validate_benchmark_mode(&self) -> Result<bool> {
        let benchmark_count = self
            .positions
            .iter()
            .filter(|position| position.benchmark_weight.is_some())
            .count();
        if benchmark_count == 0 {
            return Ok(false);
        }
        if benchmark_count != self.positions.len() {
            return Err(Error::Validation(
                "return contribution benchmark fields must be present on every position or none"
                    .to_string(),
            ));
        }
        Ok(true)
    }
}

fn explicit_weights(positions: &[ReturnContributionPosition]) -> Result<Vec<f64>> {
    let mut weights = Vec::with_capacity(positions.len());
    for position in positions {
        weights.push(position.weight.ok_or_else(|| {
            Error::Internal("explicit weight mode encountered missing weight".to_string())
        })?);
    }
    Ok(weights)
}

fn market_value_weights(
    positions: &[ReturnContributionPosition],
    weighting: ReturnContributionWeighting,
    warnings: &mut Vec<String>,
) -> Result<Vec<f64>> {
    let mut denominator = NeumaierAccumulator::new();
    let mut gross = NeumaierAccumulator::new();
    for position in positions {
        let market_value = position.market_value.ok_or_else(|| {
            Error::Internal("market value mode encountered missing market_value".to_string())
        })?;
        add_finite(&mut gross, market_value.abs(), "gross market value")?;
        match weighting {
            ReturnContributionWeighting::Gross => add_finite(
                &mut denominator,
                market_value.abs(),
                "market value weighting denominator",
            )?,
            ReturnContributionWeighting::NetMarketValue => add_finite(
                &mut denominator,
                market_value,
                "market value weighting denominator",
            )?,
        }
    }

    let denominator = total_finite(&denominator, "market value weighting denominator")?;
    let gross = total_finite(&gross, "gross market value")?;
    if denominator.abs() <= WEIGHT_TOLERANCE {
        // Audit fix: an exactly-flat net-MV book has no defined net weights.
        // Silently returning all-zero weights would make a real long/short
        // P&L day indistinguishable from a flat book, so fail loud.
        if matches!(weighting, ReturnContributionWeighting::NetMarketValue) {
            return Err(Error::Validation(
                "return contribution net market value sums to zero (exactly flat \
                 long/short book), so net-MV weights are undefined; use gross \
                 weighting for flat books"
                    .to_string(),
            ));
        }
        return Ok(vec![0.0; positions.len()]);
    }

    // Audit fix: a small-but-nonzero net on a long/short book divides every
    // position by a tiny denominator, producing highly leveraged weights
    // (|weight| ≫ 1). Mathematically correct, but the consumer must be told.
    if matches!(weighting, ReturnContributionWeighting::NetMarketValue)
        && denominator.abs() < NET_MV_LEVERAGE_WARN_FRACTION * gross
    {
        warnings.push(format!(
            "net market value ({denominator:.4}) is below {:.0}% of gross ({gross:.4}); \
             net-MV weights are highly leveraged — consider gross weighting for \
             near-flat long/short books",
            NET_MV_LEVERAGE_WARN_FRACTION * 100.0
        ));
    }

    positions
        .iter()
        .map(|position| {
            let market_value = position.market_value.ok_or_else(|| {
                Error::Internal("market value mode encountered missing market_value".to_string())
            })?;
            // Both modes keep the signed market value in the numerator; only
            // the denominator differs (Σ|MV| for gross, ΣMV for net).
            finite(market_value / denominator, "normalized position weight")
        })
        .collect()
}

fn instrument_contributions(
    weighted: &[WeightedPosition<'_>],
    benchmark_return: Option<f64>,
) -> Result<Vec<InstrumentContribution>> {
    let mut rows = weighted
        .iter()
        .map(|position| {
            let active_contribution = match (
                benchmark_return,
                position.input.benchmark_weight,
                position.input.benchmark_return,
            ) {
                (Some(_), Some(benchmark_weight), Some(benchmark_period_return)) => {
                    let benchmark_contribution = finite(
                        benchmark_weight * benchmark_period_return,
                        "benchmark position contribution",
                    )?;
                    Some(finite(
                        position.contribution - benchmark_contribution,
                        "active position contribution",
                    )?)
                }
                _ => None,
            };
            Ok(InstrumentContribution {
                id: position.input.id.clone(),
                weight: position.weight,
                period_return: position.input.period_return,
                contribution: position.contribution,
                active_contribution,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    rows.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(rows)
}

fn group_contributions(
    weighted: &[WeightedPosition<'_>],
) -> Result<BTreeMap<String, Vec<GroupContribution>>> {
    let n = weighted.len();
    let mut buckets: BTreeMap<String, BTreeMap<String, NeumaierAccumulator>> = BTreeMap::new();
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let mut total = NeumaierAccumulator::new();
    for position in weighted {
        add_finite(
            &mut total,
            position.contribution,
            "grouped portfolio return",
        )?;
        for (group_name, key) in &position.input.groups {
            add_finite(
                buckets
                    .entry(group_name.clone())
                    .or_default()
                    .entry(key.clone())
                    .or_default(),
                position.contribution,
                "group bucket contribution",
            )?;
            *seen.entry(group_name.clone()).or_insert(0) += 1;
        }
    }
    let total_contrib = total_finite(&total, "grouped portfolio return")?;
    for (group_name, count) in &seen {
        if *count < n {
            let present = if let Some(group) = buckets.get(group_name) {
                let mut present = NeumaierAccumulator::new();
                for value in group.values() {
                    let bucket_total = total_finite(value, "grouped present contribution")?;
                    add_finite(&mut present, bucket_total, "grouped present contribution")?;
                }
                total_finite(&present, "grouped present contribution")?
            } else {
                0.0
            };
            let missing = finite(total_contrib - present, "ungrouped contribution")?;
            add_finite(
                buckets
                    .entry(group_name.clone())
                    .or_default()
                    .entry("unknown".to_string())
                    .or_default(),
                missing,
                "ungrouped contribution",
            )?;
        }
    }
    buckets
        .into_iter()
        .map(|(group_name, group)| {
            let rows = group
                .into_iter()
                .map(|(key, contribution)| {
                    let contribution = total_finite(&contribution, "group bucket contribution")?;
                    Ok(GroupContribution { key, contribution })
                })
                .collect::<Result<Vec<_>>>()?;
            Ok((group_name, rows))
        })
        .collect()
}

fn factor_contributions(factors: &[ReturnContributionFactor]) -> Result<Vec<FactorContribution>> {
    let mut rows = factors
        .iter()
        .map(|factor| {
            let contribution = finite(
                factor.exposure * factor.factor_return,
                "factor contribution",
            )?;
            Ok(FactorContribution {
                factor: factor.factor.clone(),
                exposure: factor.exposure,
                factor_return: factor.factor_return,
                contribution,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    rows.sort_by(|left, right| left.factor.cmp(&right.factor));
    Ok(rows)
}

fn total_benchmark_return(weighted: &[WeightedPosition<'_>]) -> Result<f64> {
    let mut benchmark_return = NeumaierAccumulator::new();
    for position in weighted {
        let weight = position.input.benchmark_weight.ok_or_else(|| {
            Error::Internal("benchmark mode encountered missing benchmark_weight".to_string())
        })?;
        let ret = position.input.benchmark_return.ok_or_else(|| {
            Error::Internal("benchmark mode encountered missing benchmark_return".to_string())
        })?;
        add_finite(
            &mut benchmark_return,
            finite(weight * ret, "benchmark position contribution")?,
            "benchmark return",
        )?;
    }
    total_finite(&benchmark_return, "benchmark return")
}

fn benchmark_relative(
    weighted: &[WeightedPosition<'_>],
    portfolio_return: f64,
    benchmark_return: f64,
    warnings: &mut Vec<String>,
) -> Result<BenchmarkRelativeContribution> {
    validate_benchmark_weights(weighted)?;
    let group_dimension = brinson_group_dimension(weighted);
    let mut groups: BTreeMap<String, BrinsonGroup> = BTreeMap::new();
    for position in weighted {
        let key = match &group_dimension {
            Some(name) => position
                .input
                .groups
                .get(name)
                .cloned()
                .unwrap_or_else(|| "unknown".to_string()),
            None => "all".to_string(),
        };
        let group = groups.entry(key).or_default();
        add_finite(
            &mut group.portfolio_weight,
            position.weight,
            "group portfolio weight",
        )?;
        add_finite(
            &mut group.portfolio_contribution,
            position.contribution,
            "group portfolio contribution",
        )?;
        let benchmark_weight = position.input.benchmark_weight.ok_or_else(|| {
            Error::Internal("benchmark mode encountered missing benchmark_weight".to_string())
        })?;
        add_finite(
            &mut group.benchmark_weight,
            benchmark_weight,
            "group benchmark weight",
        )?;
        let bench_ret = position.input.benchmark_return.ok_or_else(|| {
            Error::Internal("benchmark mode encountered missing benchmark_return".to_string())
        })?;
        add_finite(
            &mut group.benchmark_contribution,
            benchmark_weight * bench_ret,
            "group benchmark contribution",
        )?;
    }

    let mut allocation = NeumaierAccumulator::new();
    let mut selection = NeumaierAccumulator::new();
    let mut interaction = NeumaierAccumulator::new();

    for (key, group) in &groups {
        let portfolio_weight = total_finite(&group.portfolio_weight, "group portfolio weight")?;
        let benchmark_weight = total_finite(&group.benchmark_weight, "group benchmark weight")?;
        let portfolio_contribution = total_finite(
            &group.portfolio_contribution,
            "group portfolio contribution",
        )?;
        let benchmark_contribution = total_finite(
            &group.benchmark_contribution,
            "group benchmark contribution",
        )?;
        for (side, weight, contribution) in [
            ("portfolio", portfolio_weight, portfolio_contribution),
            ("benchmark", benchmark_weight, benchmark_contribution),
        ] {
            if weight.abs() <= WEIGHT_TOLERANCE && contribution.abs() > WEIGHT_TOLERANCE {
                return Err(Error::Validation(format!(
                    "Brinson group '{key}' has zero net {side} weight but nonzero return contribution; \
                     separate long and short positions into distinct groups"
                )));
            }
        }
        // Degenerate-group conventions (Bacon, Practical Portfolio Performance
        // Measurement and Attribution, 2e, Ch. 5): a group absent from the
        // benchmark takes the total benchmark return as its benchmark group
        // return, and a group absent from the portfolio takes the benchmark
        // group return as its portfolio group return. Forcing either to zero
        // preserves the active total but mislabels allocation vs selection vs
        // interaction.
        let benchmark_group_return = if benchmark_weight.abs() <= WEIGHT_TOLERANCE {
            warnings.push(format!(
                "group '{key}' has zero benchmark weight; using total benchmark \
                 return as its benchmark group return for Brinson attribution"
            ));
            benchmark_return
        } else {
            finite(
                benchmark_contribution / benchmark_weight,
                "benchmark group return",
            )?
        };
        let portfolio_group_return = if portfolio_weight.abs() <= WEIGHT_TOLERANCE {
            warnings.push(format!(
                "group '{key}' has zero portfolio weight; using its benchmark group return \
                 as its portfolio group return for Brinson attribution"
            ));
            benchmark_group_return
        } else {
            finite(
                portfolio_contribution / portfolio_weight,
                "portfolio group return",
            )?
        };

        let weight_delta = finite(portfolio_weight - benchmark_weight, "group active weight")?;
        let return_delta = finite(
            portfolio_group_return - benchmark_group_return,
            "group active return",
        )?;
        add_finite(
            &mut allocation,
            finite(
                weight_delta * (benchmark_group_return - benchmark_return),
                "group allocation effect",
            )?,
            "allocation effect",
        )?;
        add_finite(
            &mut selection,
            finite(benchmark_weight * return_delta, "group selection effect")?,
            "selection effect",
        )?;
        add_finite(
            &mut interaction,
            finite(weight_delta * return_delta, "group interaction effect")?,
            "interaction effect",
        )?;
    }

    let allocation_effect = total_finite(&allocation, "allocation effect")?;
    let selection_effect = total_finite(&selection, "selection effect")?;
    let interaction_effect = total_finite(&interaction, "interaction effect")?;
    let active_return = finite(portfolio_return - benchmark_return, "active return")?;
    let residual = finite(
        active_return - allocation_effect - selection_effect - interaction_effect,
        "benchmark-relative residual",
    )?;

    Ok(BenchmarkRelativeContribution {
        benchmark_return,
        active_return,
        allocation_effect,
        selection_effect,
        interaction_effect,
        residual,
        group_dimension,
    })
}

fn validate_benchmark_weights(weighted: &[WeightedPosition<'_>]) -> Result<()> {
    let mut portfolio_weight = NeumaierAccumulator::new();
    let mut benchmark_weight = NeumaierAccumulator::new();
    for position in weighted {
        add_finite(
            &mut portfolio_weight,
            position.weight,
            "benchmark-mode portfolio weight sum",
        )?;
        add_finite(
            &mut benchmark_weight,
            position.input.benchmark_weight.ok_or_else(|| {
                Error::Internal("benchmark mode encountered missing benchmark_weight".to_string())
            })?,
            "benchmark weight sum",
        )?;
    }

    let portfolio_weight = total_finite(&portfolio_weight, "benchmark-mode portfolio weight sum")?;
    if (portfolio_weight - 1.0).abs() > WEIGHT_TOLERANCE {
        return Err(Error::Validation(format!(
            "return contribution portfolio weights must sum to 1.0 for benchmark-relative attribution (got {portfolio_weight})"
        )));
    }

    let benchmark_weight = total_finite(&benchmark_weight, "benchmark weight sum")?;
    if (benchmark_weight - 1.0).abs() > WEIGHT_TOLERANCE {
        return Err(Error::Validation(format!(
            "return contribution benchmark weights must sum to 1.0 for benchmark-relative attribution (got {benchmark_weight})"
        )));
    }

    Ok(())
}

fn brinson_group_dimension(weighted: &[WeightedPosition<'_>]) -> Option<String> {
    let mut names = BTreeSet::new();
    let mut has_sector = false;
    for position in weighted {
        if position.input.groups.contains_key("sector") {
            has_sector = true;
        }
        for name in position.input.groups.keys() {
            names.insert(name.clone());
        }
    }
    if has_sector {
        Some("sector".to_string())
    } else {
        names.into_iter().next()
    }
}
