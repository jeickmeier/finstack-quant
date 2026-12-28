//! Forecast configuration, explicit modes, sampling metadata, and result carriers.

use crate::engine::{
    BoundKind, CovenantOutcome, CovenantScope, CovenantValue, HeadroomOverflow,
    IndeterminateReason, ThresholdSource,
};
use crate::wire::{parse_strict_json, to_canonical_json_string};
use finstack_quant_core::dates::Date;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::wire::serde_label;
use finstack_quant_core::{Error, Result};
use serde::{Deserialize, Serialize};

/// Explicit covenant forecast mode (no hidden default mode or seed).
#[derive(Debug, Clone, PartialEq, Serialize, schemars::JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ForecastMode {
    /// Unshocked base-case assessment; no stochastic reference date required.
    Deterministic,
    /// Closed-form mean-preserving lognormal marginal breach probability.
    Analytic {
        /// Finite non-negative annualized log-volatility on the ACT/365.25 basis.
        volatility: f64,
        /// Explicit horizon anchor date (must be on or before all test dates).
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        reference_date: Date,
    },
    /// Path-consistent Brownian Monte Carlo on a shared chronological grid per metric.
    MonteCarlo {
        /// Finite non-negative annualized log-volatility on the ACT/365.25 basis.
        volatility: f64,
        /// Explicit horizon anchor date (must be on or before all test dates).
        #[schemars(with = "finstack_quant_core::wire::DateWire")]
        reference_date: Date,
        /// Exact path count (`>= 2` plain, or even `>= 4` with `antithetic == true`).
        num_paths: usize,
        /// Explicit RNG seed (encoded as a decimal string on JSON wire).
        #[serde(with = "finstack_quant_core::wire::seed")]
        #[schemars(with = "finstack_quant_core::wire::SeedWire")]
        seed: u64,
        /// Simulate `(Z, -Z)` antithetic pairs treated as single sampling units.
        antithetic: bool,
    },
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum ForecastModeWire {
    Deterministic {},
    Analytic {
        volatility: f64,
        reference_date: Date,
    },
    MonteCarlo {
        volatility: f64,
        reference_date: Date,
        num_paths: usize,
        #[serde(with = "finstack_quant_core::wire::seed")]
        seed: u64,
        antithetic: bool,
    },
}

impl<'de> Deserialize<'de> for ForecastMode {
    fn deserialize<D>(deserializer: D) -> std::result::Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Ok(match ForecastModeWire::deserialize(deserializer)? {
            ForecastModeWire::Deterministic {} => Self::Deterministic,
            ForecastModeWire::Analytic {
                volatility,
                reference_date,
            } => Self::Analytic {
                volatility,
                reference_date,
            },
            ForecastModeWire::MonteCarlo {
                volatility,
                reference_date,
                num_paths,
                seed,
                antithetic,
            } => Self::MonteCarlo {
                volatility,
                reference_date,
                num_paths,
                seed,
                antithetic,
            },
        })
    }
}

impl ForecastMode {
    /// Return the explicit stochastic reference date, or `None` for deterministic mode.
    #[must_use]
    pub const fn reference_date(&self) -> Option<Date> {
        match *self {
            Self::Deterministic => None,
            Self::Analytic { reference_date, .. } | Self::MonteCarlo { reference_date, .. } => {
                Some(reference_date)
            }
        }
    }

    /// Return `true` for analytic or Monte Carlo modes.
    #[must_use]
    pub const fn is_stochastic(&self) -> bool {
        !matches!(self, Self::Deterministic)
    }

    /// Return the canonical serde kind string (`deterministic`, `analytic`, `monte_carlo`).
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Deterministic => "deterministic",
            Self::Analytic { .. } => "analytic",
            Self::MonteCarlo { .. } => "monte_carlo",
        }
    }

    /// Return Monte Carlo sampling metadata when in `MonteCarlo` mode.
    #[must_use]
    pub const fn sampling_meta(&self) -> Option<MonteCarloSamplingMeta> {
        match *self {
            Self::MonteCarlo {
                num_paths,
                antithetic,
                ..
            } => Some(MonteCarloSamplingMeta {
                executed_paths: num_paths,
                independent_samples: if antithetic { num_paths / 2 } else { num_paths },
                antithetic,
            }),
            Self::Deterministic | Self::Analytic { .. } => None,
        }
    }

    /// Validate volatility, path counts, and antithetic constraints.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] for non-finite/negative volatility, too few
    /// independent sampling units, or odd antithetic path counts.
    pub fn validate(&self) -> Result<()> {
        match *self {
            Self::Deterministic => Ok(()),
            Self::Analytic { volatility, .. } => {
                if !volatility.is_finite() || volatility < 0.0 {
                    return Err(Error::Validation(
                        "analytic forecast volatility must be finite and non-negative".into(),
                    ));
                }
                Ok(())
            }
            Self::MonteCarlo {
                volatility,
                num_paths,
                antithetic,
                ..
            } => {
                if !volatility.is_finite() || volatility < 0.0 {
                    return Err(Error::Validation(
                        "monte_carlo forecast volatility must be finite and non-negative".into(),
                    ));
                }
                if antithetic && !num_paths.is_multiple_of(2) {
                    return Err(Error::Validation(
                        "antithetic pairing requires an even num_paths".into(),
                    ));
                }
                let units = if antithetic { num_paths / 2 } else { num_paths };
                if units < 2 {
                    return Err(Error::Validation(
                        "Monte Carlo requires at least two independent sampling units (at least 4 paths when antithetic)".into(),
                    ));
                }
                Ok(())
            }
        }
    }
}

/// Explicit forecast configuration with no hidden defaults.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CovenantForecastConfig {
    /// Maintenance or incurrence scope selected for batch forecasts.
    pub scope: CovenantScope,
    /// Explicit forecast calculation mode (`deterministic`, `analytic`, or `monte_carlo`).
    pub mode: ForecastMode,
    /// Explicit probability-alert cutoff in `[0, 1]` required for stochastic batch
    /// forecasts and forbidden (`None`) for deterministic forecasts.
    ///
    /// Stochastic alerts are admitted only when `p > 0.0 && p >= cutoff`, so
    /// cutoff `0.0` admits all strictly positive probabilities and excludes `0.0`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breach_probability_cutoff: Option<f64>,
}

impl CovenantForecastConfig {
    /// Construct a validated forecast configuration from explicit terms.
    ///
    /// # Arguments
    ///
    /// * `scope` - Maintenance or incurrence scope.
    /// * `mode` - Explicit calculation mode.
    /// * `breach_probability_cutoff` - Alert cutoff in `[0, 1]` for stochastic
    ///   modes, or `None` for deterministic mode.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if `mode` or `breach_probability_cutoff` is invalid.
    pub fn new(
        scope: CovenantScope,
        mode: ForecastMode,
        breach_probability_cutoff: Option<f64>,
    ) -> Result<Self> {
        let cfg = Self {
            scope,
            mode,
            breach_probability_cutoff,
        };
        cfg.validate()?;
        Ok(cfg)
    }

    /// Construct a deterministic forecast configuration.
    ///
    /// # Arguments
    ///
    /// * `scope` - Maintenance or incurrence scope.
    #[must_use]
    pub const fn deterministic(scope: CovenantScope) -> Self {
        Self {
            scope,
            mode: ForecastMode::Deterministic,
            breach_probability_cutoff: None,
        }
    }

    /// Validate mode parameters and stochastic probability-cutoff consistency.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if mode settings are invalid, a stochastic
    /// mode omits `breach_probability_cutoff`, a deterministic mode sets it, or
    /// the cutoff is outside `[0, 1]` or non-finite.
    pub fn validate(&self) -> Result<()> {
        self.mode.validate()?;
        match (self.mode.is_stochastic(), self.breach_probability_cutoff) {
            (true, None) => Err(Error::Validation(
                "stochastic forecast requires an explicit breach_probability_cutoff".into(),
            )),
            (false, Some(_)) => Err(Error::Validation(
                "deterministic forecast must omit breach_probability_cutoff".into(),
            )),
            (true, Some(cutoff)) if !cutoff.is_finite() || !(0.0..=1.0).contains(&cutoff) => Err(
                Error::Validation("breach_probability_cutoff must be finite and in [0, 1]".into()),
            ),
            _ => Ok(()),
        }
    }

    /// Parse and validate a `CovenantForecastConfig` from strict JSON text.
    ///
    /// # Arguments
    ///
    /// * `json` - UTF-8 JSON representation of the forecast configuration.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on duplicate keys, unknown fields, or invalid configuration.
    pub fn from_json(json: &str) -> Result<Self> {
        let cfg: Self = parse_strict_json(json, "CovenantForecastConfig")?;
        cfg.validate()?;
        Ok(cfg)
    }

    /// Serialize this validated configuration to canonical JSON text.
    ///
    /// # Errors
    ///
    /// Returns an error if validation or canonical serialization fails.
    pub fn to_json(&self) -> Result<String> {
        self.validate()?;
        to_canonical_json_string(self)
    }
}

/// Monte Carlo sample count metadata disclosed on forecast outputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MonteCarloSamplingMeta {
    /// Total simulated paths (equals `num_paths`).
    pub executed_paths: usize,
    /// Independent sampling units (`num_paths / 2` when antithetic, else `num_paths`).
    pub independent_samples: usize,
    /// Whether `(Z, -Z)` antithetic pairing was used.
    pub antithetic: bool,
}

/// Discloses whether a Monte Carlo estimate hit an endpoint (zero SE conveys no certainty).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SamplingEndpointFlag {
    /// At least one breach and at least one non-breach occurred across paths.
    Interior,
    /// Zero paths breached (observed SE is 0; does not prove true probability is 0).
    ZeroHit,
    /// Every path breached (observed SE is 0; does not prove true probability is 1).
    AllHit,
}

/// Reason a forecast entry appears in `BatchCovenantForecast::breaches`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BreachInclusionReason {
    /// The unshocked base-case assessment breached on this date.
    BaseCaseBreach,
    /// The modeled stochastic marginal probability met `p > 0 && p >= cutoff`.
    ProbabilityAlert,
}

/// Single-covenant forecast output with effective terms, provenance, and separate headroom summaries.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CovenantForecast {
    /// Stable covenant instance identifier (`Covenant::label`).
    pub covenant_id: String,
    /// Static covenant description (or default description for non-assessed dates).
    pub covenant_description: String,
    /// Per-date descriptions aligned with the effective threshold on each date.
    pub effective_descriptions: Vec<String>,
    /// Comparison direction (`None` for qualitative covenants).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub comparator: Option<BoundKind>,
    /// Resolved configuration used to generate this forecast.
    pub resolved_config: CovenantForecastConfig,
    /// Monte Carlo sampling counts when generated in Monte Carlo mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sampling_meta: Option<MonteCarloSamplingMeta>,
    /// Strictly increasing forecast test dates.
    #[schemars(with = "Vec<finstack_quant_core::wire::DateWire>")]
    pub test_dates: Vec<Date>,
    /// Explicit evaluation outcome at each test date.
    pub outcomes: Vec<CovenantOutcome>,
    /// Projected metric values when numerically assessed.
    pub projected_values: Vec<Option<CovenantValue>>,
    /// Effective thresholds at each test date (`None` for unassessed/qualitative dates).
    pub thresholds: Vec<Option<CovenantValue>>,
    /// Source of each effective threshold.
    pub threshold_sources: Vec<Option<ThresholdSource>>,
    /// Relative headroom divided by `|threshold|`.
    pub headroom: Vec<Option<f64>>,
    /// Signed absolute headroom in native metric units and precision.
    pub headroom_raw: Vec<Option<CovenantValue>>,
    /// Overflow indicator when headroom arithmetic exceeded representable bounds.
    pub headroom_overflow: Vec<Option<HeadroomOverflow>>,
    /// Invalid ratio reason when applicable.
    pub indeterminate_reasons: Vec<Option<IndeterminateReason>>,
    /// Missing metric ID when `outcome` is `Incomplete`.
    pub missing_metrics: Vec<Option<String>>,
    /// Modeled marginal breach probability (`None` when deterministic-only,
    /// non-positive base under stochastic mode, indeterminate, or unassessed).
    pub breach_probability: Vec<Option<f64>>,
    /// Monte Carlo standard error aligned with `breach_probability` (`Some(0.0)`
    /// for analytic/deterministic-point probabilities; `None` when probability is `None`).
    pub breach_probability_stderr: Vec<Option<f64>>,
    /// Endpoint sampling flag for Monte Carlo probability estimates.
    pub sampling_endpoint_flags: Vec<Option<SamplingEndpointFlag>>,
    /// Earliest date with `outcome == CovenantOutcome::Breached` in base projections.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub first_breach_date: Option<Date>,
    /// Earliest date achieving minimum comparable relative headroom.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub min_headroom_date: Option<Date>,
    /// Minimum finite relative headroom value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_headroom_value: Option<f64>,
    /// Earliest date achieving minimum comparable absolute headroom.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[schemars(with = "Option<finstack_quant_core::wire::DateWire>")]
    pub min_headroom_raw_date: Option<Date>,
    /// Minimum comparable absolute headroom value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_headroom_raw_value: Option<CovenantValue>,
}

impl CovenantForecast {
    /// Validate identifiers, configuration, vector alignment, date order, and cross-field ranges.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if any alignment, domain, probability, or
    /// standard-error invariant is violated.
    pub fn validate(&self) -> Result<()> {
        if self.covenant_id.trim().is_empty() || self.covenant_description.trim().is_empty() {
            return Err(Error::Validation(
                "forecast covenant_id and covenant_description must not be empty".into(),
            ));
        }
        self.resolved_config.validate()?;
        if self.sampling_meta != self.resolved_config.mode.sampling_meta() {
            return Err(Error::Validation(
                "forecast sampling_meta does not match resolved_config.mode".into(),
            ));
        }
        let rows = self.test_dates.len();
        for (name, len) in [
            ("effective_descriptions", self.effective_descriptions.len()),
            ("outcomes", self.outcomes.len()),
            ("projected_values", self.projected_values.len()),
            ("thresholds", self.thresholds.len()),
            ("threshold_sources", self.threshold_sources.len()),
            ("headroom", self.headroom.len()),
            ("headroom_raw", self.headroom_raw.len()),
            ("headroom_overflow", self.headroom_overflow.len()),
            ("indeterminate_reasons", self.indeterminate_reasons.len()),
            ("missing_metrics", self.missing_metrics.len()),
            ("breach_probability", self.breach_probability.len()),
            (
                "breach_probability_stderr",
                self.breach_probability_stderr.len(),
            ),
            (
                "sampling_endpoint_flags",
                self.sampling_endpoint_flags.len(),
            ),
        ] {
            if len != rows {
                return Err(Error::Validation(format!(
                    "forecast column '{name}' length {len} does not match test_dates length {rows}"
                )));
            }
        }
        if self.test_dates.windows(2).any(|w| w[1] <= w[0]) {
            return Err(Error::Validation(
                "forecast test_dates must be strictly increasing".into(),
            ));
        }
        if let Some(ref_date) = self.resolved_config.mode.reference_date()
            && self.test_dates.iter().any(|&d| d < ref_date)
        {
            return Err(Error::Validation(
                "forecast test_dates must be on or after resolved_config reference_date".into(),
            ));
        }
        for i in 0..rows {
            if self.effective_descriptions[i].trim().is_empty() {
                return Err(Error::Validation(
                    "forecast effective_descriptions must not be empty".into(),
                ));
            }
            if let Some(v) = &self.projected_values[i] {
                v.validate()?;
            }
            if let Some(t) = &self.thresholds[i] {
                t.validate()?;
            }
            if let Some(hr) = &self.headroom_raw[i] {
                hr.validate()?;
            }
            if self.headroom[i].is_some_and(|v| !v.is_finite()) {
                return Err(Error::Validation(
                    "forecast headroom values must be finite when present".into(),
                ));
            }
            if self.thresholds[i].is_some() != self.threshold_sources[i].is_some() {
                return Err(Error::Validation(
                    "forecast thresholds and threshold_sources must match presence".into(),
                ));
            }
            if let (Some(v), Some(t)) = (&self.projected_values[i], &self.thresholds[i])
                && !v.same_domain(t)
            {
                return Err(Error::Validation(
                    "forecast projected_value and threshold domains do not match".into(),
                ));
            }
            if self.headroom_overflow[i] == Some(HeadroomOverflow::AbsoluteAndRelative)
                && (self.headroom_raw[i].is_some() || self.headroom[i].is_some())
            {
                return Err(Error::Validation(
                    "absolute_and_relative headroom overflow must omit headroom and headroom_raw"
                        .into(),
                ));
            }
            if self.headroom_overflow[i] == Some(HeadroomOverflow::RelativeOnly)
                && (self.headroom_raw[i].is_none() || self.headroom[i].is_some())
            {
                return Err(Error::Validation(
                    "relative_only headroom overflow must retain headroom_raw and omit headroom"
                        .into(),
                ));
            }
            if let Some(p) = self.breach_probability[i]
                && (!p.is_finite() || !(0.0..=1.0).contains(&p))
            {
                return Err(Error::Validation(
                    "forecast breach_probability values must be finite and in [0, 1]".into(),
                ));
            }
            if let Some(se) = self.breach_probability_stderr[i]
                && (!se.is_finite() || se < 0.0)
            {
                return Err(Error::Validation(
                    "forecast breach_probability_stderr values must be finite and non-negative"
                        .into(),
                ));
            }
            if self.breach_probability[i].is_none() && self.breach_probability_stderr[i].is_some() {
                return Err(Error::Validation(
                    "forecast breach_probability_stderr must be omitted when breach_probability is None".into(),
                ));
            }
            match self.outcomes[i] {
                CovenantOutcome::Passed => {
                    if self.projected_values[i].is_none()
                        || self.thresholds[i].is_none()
                        || self.indeterminate_reasons[i].is_some()
                        || self.missing_metrics[i].is_some()
                    {
                        return Err(Error::Validation(
                            "passed forecast date requires projected_value and threshold and must omit indeterminate_reason and missing_metric".into(),
                        ));
                    }
                }
                CovenantOutcome::Breached => {
                    if self.thresholds[i].is_none() || self.missing_metrics[i].is_some() {
                        return Err(Error::Validation(
                            "breached forecast date requires threshold and must omit missing_metric"
                                .into(),
                        ));
                    }
                    if self.indeterminate_reasons[i].is_some() {
                        if self.projected_values[i].is_some()
                            || self.headroom[i].is_some()
                            || self.headroom_raw[i].is_some()
                            || self.headroom_overflow[i].is_some()
                            || self.breach_probability[i].is_some()
                        {
                            return Err(Error::Validation(
                                "indeterminate breach forecast date must omit projected_value, headroom, and breach_probability".into(),
                            ));
                        }
                    } else if self.projected_values[i].is_none() {
                        return Err(Error::Validation(
                            "numeric breached forecast date requires projected_value".into(),
                        ));
                    }
                }
                CovenantOutcome::Indeterminate => {
                    if self.indeterminate_reasons[i].is_none()
                        || self.projected_values[i].is_some()
                        || self.headroom[i].is_some()
                        || self.headroom_raw[i].is_some()
                        || self.headroom_overflow[i].is_some()
                        || self.missing_metrics[i].is_some()
                        || self.breach_probability[i].is_some()
                    {
                        return Err(Error::Validation(
                            "indeterminate forecast date requires indeterminate_reason and must omit projected_value, headroom, missing_metric, and breach_probability".into(),
                        ));
                    }
                }
                CovenantOutcome::Incomplete => {
                    let Some(missing) = self.missing_metrics[i].as_deref() else {
                        return Err(Error::Validation(
                            "incomplete forecast date requires missing_metric".into(),
                        ));
                    };
                    if missing.trim().is_empty()
                        || self.projected_values[i].is_some()
                        || self.headroom[i].is_some()
                        || self.headroom_raw[i].is_some()
                        || self.headroom_overflow[i].is_some()
                        || self.indeterminate_reasons[i].is_some()
                        || self.breach_probability[i].is_some()
                    {
                        return Err(Error::Validation(
                            "incomplete forecast date requires non-blank missing_metric and must omit numeric assessment fields and breach_probability".into(),
                        ));
                    }
                }
                CovenantOutcome::Inactive
                | CovenantOutcome::Waived
                | CovenantOutcome::Untriggered
                | CovenantOutcome::RequiresExternalAssessment => {
                    if self.projected_values[i].is_some()
                        || self.headroom[i].is_some()
                        || self.headroom_raw[i].is_some()
                        || self.headroom_overflow[i].is_some()
                        || self.indeterminate_reasons[i].is_some()
                        || self.missing_metrics[i].is_some()
                        || self.breach_probability[i].is_some()
                    {
                        return Err(Error::Validation(
                            "unassessed forecast date must omit projected_value, headroom, indeterminate_reason, missing_metric, and breach_probability".into(),
                        ));
                    }
                }
            }
        }
        if self.min_headroom_value.is_some_and(|v| !v.is_finite()) {
            return Err(Error::Validation(
                "forecast min_headroom_value must be finite when present".into(),
            ));
        }
        if self.min_headroom_date.is_some() != self.min_headroom_value.is_some() {
            return Err(Error::Validation(
                "forecast min_headroom_date and min_headroom_value must both be present or both absent".into(),
            ));
        }
        if let Some(v) = &self.min_headroom_raw_value {
            v.validate()?;
        }
        if self.min_headroom_raw_date.is_some() != self.min_headroom_raw_value.is_some() {
            return Err(Error::Validation(
                "forecast min_headroom_raw_date and min_headroom_raw_value must both be present or both absent".into(),
            ));
        }
        Ok(())
    }

    /// Parse and validate a `CovenantForecast` from strict JSON text.
    ///
    /// # Arguments
    ///
    /// * `json` - UTF-8 JSON representation of the forecast.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on duplicate keys, unknown fields, or inconsistent state.
    pub fn from_json(json: &str) -> Result<Self> {
        let value: Self = parse_strict_json(json, "CovenantForecast")?;
        value.validate()?;
        Ok(value)
    }

    /// Serialize this validated forecast to canonical JSON text.
    ///
    /// # Errors
    ///
    /// Returns an error if validation or canonical serialization fails.
    pub fn to_json(&self) -> Result<String> {
        self.validate()?;
        to_canonical_json_string(self)
    }

    /// Export one row per test date preserving date ordering.
    ///
    /// # Errors
    ///
    /// Returns a validation error if forecast validation or table assembly fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        self.validate()?;
        let outcomes = self
            .outcomes
            .iter()
            .map(serde_label)
            .collect::<Result<Vec<_>>>()?;
        let threshold_sources = self
            .threshold_sources
            .iter()
            .map(|s| s.as_ref().map(serde_label).transpose())
            .collect::<Result<Vec<_>>>()?;
        let projected_values = self
            .projected_values
            .iter()
            .map(|v| v.as_ref().map(CovenantValue::to_f64_checked).transpose())
            .collect::<Result<Vec<_>>>()?;
        let thresholds = self
            .thresholds
            .iter()
            .map(|v| v.as_ref().map(CovenantValue::to_f64_checked).transpose())
            .collect::<Result<Vec<_>>>()?;
        let headroom_raw = self
            .headroom_raw
            .iter()
            .map(|v| v.as_ref().map(CovenantValue::to_f64_checked).transpose())
            .collect::<Result<Vec<_>>>()?;
        let flags = self
            .sampling_endpoint_flags
            .iter()
            .map(|f| f.as_ref().map(serde_label).transpose())
            .collect::<Result<Vec<_>>>()?;
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "test_date",
                    TableColumnData::String(
                        self.test_dates.iter().map(ToString::to_string).collect(),
                    ),
                ),
                TableColumn::new("outcome", TableColumnData::String(outcomes)),
                TableColumn::new(
                    "projected_value",
                    TableColumnData::NullableFloat64(projected_values),
                ),
                TableColumn::new("threshold", TableColumnData::NullableFloat64(thresholds)),
                TableColumn::new(
                    "threshold_source",
                    TableColumnData::NullableString(threshold_sources),
                ),
                TableColumn::new(
                    "headroom",
                    TableColumnData::NullableFloat64(self.headroom.clone()),
                ),
                TableColumn::new(
                    "headroom_raw",
                    TableColumnData::NullableFloat64(headroom_raw),
                ),
                TableColumn::new(
                    "breach_probability",
                    TableColumnData::NullableFloat64(self.breach_probability.clone()),
                ),
                TableColumn::new(
                    "breach_probability_stderr",
                    TableColumnData::NullableFloat64(self.breach_probability_stderr.clone()),
                ),
                TableColumn::new(
                    "sampling_endpoint_flag",
                    TableColumnData::NullableString(flags),
                ),
            ],
            Default::default(),
        )
    }
}

/// A projected base-case breach or stochastic probability alert.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FutureBreach {
    /// Stable covenant instance identifier.
    pub covenant_id: String,
    /// Effective-threshold-aligned description on `breach_date`.
    pub covenant_description: String,
    /// Test date of the breach or alert.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub breach_date: Date,
    /// Outcome of the base-case assessment on `breach_date`.
    pub outcome: CovenantOutcome,
    /// Projected metric value when numerically assessed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projected_value: Option<CovenantValue>,
    /// Effective threshold on `breach_date`.
    pub threshold: CovenantValue,
    /// Source of `threshold`.
    pub threshold_source: ThresholdSource,
    /// Relative headroom when representable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headroom: Option<f64>,
    /// Signed absolute headroom when representable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headroom_raw: Option<CovenantValue>,
    /// Overflow indicator when headroom calculation overflowed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub headroom_overflow: Option<HeadroomOverflow>,
    /// Indeterminate reason when contractual-breach election triggered the breach.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indeterminate_reason: Option<IndeterminateReason>,
    /// Modeled marginal breach probability (`None` if non-positive/indeterminate).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breach_probability: Option<f64>,
    /// Standard error associated with `breach_probability`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breach_probability_stderr: Option<f64>,
    /// Monte Carlo endpoint flag when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sampling_endpoint_flag: Option<SamplingEndpointFlag>,
    /// Non-empty reasons this record was included in the breach alert list.
    pub inclusion_reasons: Vec<BreachInclusionReason>,
}

impl FutureBreach {
    /// Validate identifiers, values, probability ranges, and inclusion reasons.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if any field is blank, non-finite, out of
    /// range, or inconsistent with `outcome`/`inclusion_reasons`.
    pub fn validate(&self) -> Result<()> {
        if self.covenant_id.trim().is_empty() || self.covenant_description.trim().is_empty() {
            return Err(Error::Validation(
                "future breach covenant_id and covenant_description must not be empty".into(),
            ));
        }
        self.threshold.validate()?;
        if let Some(v) = &self.projected_value {
            v.validate()?;
        }
        if let Some(hr) = &self.headroom_raw {
            hr.validate()?;
        }
        if self.headroom.is_some_and(|v| !v.is_finite()) {
            return Err(Error::Validation(
                "future breach headroom must be finite when present".into(),
            ));
        }
        if let Some(p) = self.breach_probability
            && (!p.is_finite() || !(0.0..=1.0).contains(&p))
        {
            return Err(Error::Validation(
                "future breach breach_probability must be finite and in [0, 1]".into(),
            ));
        }
        if let Some(se) = self.breach_probability_stderr
            && (!se.is_finite() || se < 0.0)
        {
            return Err(Error::Validation(
                "future breach breach_probability_stderr must be finite and non-negative".into(),
            ));
        }
        if self.breach_probability.is_none() && self.breach_probability_stderr.is_some() {
            return Err(Error::Validation(
                "future breach breach_probability_stderr requires breach_probability".into(),
            ));
        }
        if self.indeterminate_reason.is_some() && self.breach_probability.is_some() {
            return Err(Error::Validation(
                "indeterminate future breach must omit modeled breach_probability".into(),
            ));
        }
        if self.inclusion_reasons.is_empty() {
            return Err(Error::Validation(
                "future breach inclusion_reasons must not be empty".into(),
            ));
        }
        if self
            .inclusion_reasons
            .contains(&BreachInclusionReason::ProbabilityAlert)
            && !self.breach_probability.is_some_and(|p| p > 0.0)
        {
            return Err(Error::Validation(
                "probability_alert inclusion requires strictly positive breach_probability".into(),
            ));
        }
        if self
            .inclusion_reasons
            .contains(&BreachInclusionReason::BaseCaseBreach)
            && self.outcome != CovenantOutcome::Breached
        {
            return Err(Error::Validation(
                "base_case_breach inclusion requires outcome == 'breached'".into(),
            ));
        }
        Ok(())
    }

    /// Parse and validate a `FutureBreach` from strict JSON text.
    ///
    /// # Arguments
    ///
    /// * `json` - UTF-8 JSON representation of the future breach.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on duplicate keys, unknown fields, or inconsistent state.
    pub fn from_json(json: &str) -> Result<Self> {
        let value: Self = parse_strict_json(json, "FutureBreach")?;
        value.validate()?;
        Ok(value)
    }

    /// Serialize this validated breach alert to canonical JSON text.
    ///
    /// # Errors
    ///
    /// Returns an error if validation or canonical serialization fails.
    pub fn to_json(&self) -> Result<String> {
        self.validate()?;
        to_canonical_json_string(self)
    }

    /// Export breach alerts in input order using ISO dates and native units.
    ///
    /// # Arguments
    ///
    /// * `breaches` - Ordered forecast breach records.
    ///
    /// # Errors
    ///
    /// Returns a validation error if any record fails validation or table assembly fails.
    pub fn to_table<'a>(breaches: impl IntoIterator<Item = &'a Self>) -> Result<TableEnvelope> {
        let iter = breaches.into_iter();
        let cap = iter.size_hint().0;
        let mut covenant_ids = Vec::with_capacity(cap);
        let mut descriptions = Vec::with_capacity(cap);
        let mut breach_dates = Vec::with_capacity(cap);
        let mut outcomes = Vec::with_capacity(cap);
        let mut projected_values = Vec::with_capacity(cap);
        let mut thresholds = Vec::with_capacity(cap);
        let mut threshold_sources = Vec::with_capacity(cap);
        let mut headrooms = Vec::with_capacity(cap);
        let mut headrooms_raw = Vec::with_capacity(cap);
        let mut breach_probabilities = Vec::with_capacity(cap);
        let mut breach_stderrs = Vec::with_capacity(cap);
        let mut reasons = Vec::with_capacity(cap);
        for breach in iter {
            breach.validate()?;
            covenant_ids.push(breach.covenant_id.clone());
            descriptions.push(breach.covenant_description.clone());
            breach_dates.push(breach.breach_date.to_string());
            outcomes.push(serde_label(&breach.outcome)?);
            projected_values.push(
                breach
                    .projected_value
                    .as_ref()
                    .map(CovenantValue::to_f64_checked)
                    .transpose()?,
            );
            thresholds.push(breach.threshold.to_f64_checked()?);
            threshold_sources.push(serde_label(&breach.threshold_source)?);
            headrooms.push(breach.headroom);
            headrooms_raw.push(
                breach
                    .headroom_raw
                    .as_ref()
                    .map(CovenantValue::to_f64_checked)
                    .transpose()?,
            );
            breach_probabilities.push(breach.breach_probability);
            breach_stderrs.push(breach.breach_probability_stderr);
            let joined = breach
                .inclusion_reasons
                .iter()
                .map(serde_label)
                .collect::<Result<Vec<_>>>()?
                .join(",");
            reasons.push(joined);
        }
        TableEnvelope::new(
            vec![
                TableColumn::new("covenant_id", TableColumnData::String(covenant_ids)),
                TableColumn::new(
                    "covenant_description",
                    TableColumnData::String(descriptions),
                ),
                TableColumn::new("breach_date", TableColumnData::String(breach_dates)),
                TableColumn::new("outcome", TableColumnData::String(outcomes)),
                TableColumn::new(
                    "projected_value",
                    TableColumnData::NullableFloat64(projected_values),
                ),
                TableColumn::new("threshold", TableColumnData::Float64(thresholds)),
                TableColumn::new(
                    "threshold_source",
                    TableColumnData::String(threshold_sources),
                ),
                TableColumn::new("headroom", TableColumnData::NullableFloat64(headrooms)),
                TableColumn::new(
                    "headroom_raw",
                    TableColumnData::NullableFloat64(headrooms_raw),
                ),
                TableColumn::new(
                    "breach_probability",
                    TableColumnData::NullableFloat64(breach_probabilities),
                ),
                TableColumn::new(
                    "breach_probability_stderr",
                    TableColumnData::NullableFloat64(breach_stderrs),
                ),
                TableColumn::new("inclusion_reasons", TableColumnData::String(reasons)),
            ],
            Default::default(),
        )
    }
}

/// Coverage record for every selected `(test_date, covenant_id)` in a batch forecast.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ForecastCoverageEntry {
    /// Covenant instance label.
    pub covenant_id: String,
    /// Test date covered.
    #[schemars(with = "finstack_quant_core::wire::DateWire")]
    pub test_date: Date,
    /// Effective-threshold-aligned description on `test_date`.
    pub covenant_description: String,
    /// Explicit evaluation outcome (`Passed`, `Breached`, `Indeterminate`, `Inactive`,
    /// `Waived`, `Untriggered`, `Incomplete`, or `RequiresExternalAssessment`).
    pub outcome: CovenantOutcome,
    /// Effective threshold when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold: Option<CovenantValue>,
    /// Source of `threshold`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub threshold_source: Option<ThresholdSource>,
    /// Missing metric ID when `outcome` is `Incomplete`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub missing_metric: Option<String>,
    /// Modeled marginal breach probability when defined.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breach_probability: Option<f64>,
    /// Standard error aligned with `breach_probability`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breach_probability_stderr: Option<f64>,
    /// Monte Carlo endpoint flag when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sampling_endpoint_flag: Option<SamplingEndpointFlag>,
}

/// Complete batch forecast separating coverage, base-case breaches, and probability alerts.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BatchCovenantForecast {
    /// Resolved configuration used for this batch forecast.
    pub config: CovenantForecastConfig,
    /// Monte Carlo sampling metadata when run in Monte Carlo mode.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sampling_meta: Option<MonteCarloSamplingMeta>,
    /// Strictly increasing forecast dates.
    #[schemars(with = "Vec<finstack_quant_core::wire::DateWire>")]
    pub test_dates: Vec<Date>,
    /// Full coverage across every selected `(test_date, covenant_id)` pair.
    pub coverage: Vec<ForecastCoverageEntry>,
    /// Sorted base-case breaches and stochastic probability alerts.
    pub breaches: Vec<FutureBreach>,
}

impl BatchCovenantForecast {
    /// Validate config, sampling metadata, date ordering, coverage entries, and breach alerts.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] if any invariant fails.
    pub fn validate(&self) -> Result<()> {
        self.config.validate()?;
        if self.sampling_meta != self.config.mode.sampling_meta() {
            return Err(Error::Validation(
                "batch forecast sampling_meta does not match config.mode".into(),
            ));
        }
        if self.test_dates.windows(2).any(|w| w[1] <= w[0]) {
            return Err(Error::Validation(
                "batch forecast test_dates must be strictly increasing".into(),
            ));
        }
        for entry in &self.coverage {
            if entry.covenant_id.trim().is_empty() || entry.covenant_description.trim().is_empty() {
                return Err(Error::Validation(
                    "coverage covenant_id and covenant_description must not be empty".into(),
                ));
            }
            if let Some(t) = &entry.threshold {
                t.validate()?;
            }
            if entry.threshold.is_some() != entry.threshold_source.is_some() {
                return Err(Error::Validation(
                    "coverage threshold and threshold_source must both be present or both absent"
                        .into(),
                ));
            }
            if let Some(p) = entry.breach_probability
                && (!p.is_finite() || !(0.0..=1.0).contains(&p))
            {
                return Err(Error::Validation(
                    "coverage breach_probability must be finite and in [0, 1]".into(),
                ));
            }
            if let Some(se) = entry.breach_probability_stderr
                && (!se.is_finite() || se < 0.0)
            {
                return Err(Error::Validation(
                    "coverage breach_probability_stderr must be finite and non-negative".into(),
                ));
            }
            if entry.breach_probability.is_none() && entry.breach_probability_stderr.is_some() {
                return Err(Error::Validation(
                    "coverage breach_probability_stderr requires breach_probability".into(),
                ));
            }
        }
        for breach in &self.breaches {
            breach.validate()?;
        }
        Ok(())
    }

    /// Parse and validate a `BatchCovenantForecast` from strict JSON text.
    ///
    /// # Arguments
    ///
    /// * `json` - UTF-8 JSON representation of the batch forecast.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] on duplicate keys, unknown fields, or inconsistent state.
    pub fn from_json(json: &str) -> Result<Self> {
        let value: Self = parse_strict_json(json, "BatchCovenantForecast")?;
        value.validate()?;
        Ok(value)
    }

    /// Serialize this validated batch forecast to canonical JSON text.
    ///
    /// # Errors
    ///
    /// Returns an error if validation or canonical serialization fails.
    pub fn to_json(&self) -> Result<String> {
        self.validate()?;
        to_canonical_json_string(self)
    }

    /// Export `breaches` as a [`TableEnvelope`].
    ///
    /// # Errors
    ///
    /// Returns a validation error if validation or table construction fails.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        self.validate()?;
        FutureBreach::to_table(&self.breaches)
    }

    /// Export `coverage` as a [`TableEnvelope`].
    ///
    /// # Errors
    ///
    /// Returns a validation error if validation or table construction fails.
    pub fn coverage_table(&self) -> Result<TableEnvelope> {
        self.validate()?;
        let outcomes = self
            .coverage
            .iter()
            .map(|c| serde_label(&c.outcome))
            .collect::<Result<Vec<_>>>()?;
        let thresholds = self
            .coverage
            .iter()
            .map(|c| {
                c.threshold
                    .as_ref()
                    .map(CovenantValue::to_f64_checked)
                    .transpose()
            })
            .collect::<Result<Vec<_>>>()?;
        let sources = self
            .coverage
            .iter()
            .map(|c| c.threshold_source.as_ref().map(serde_label).transpose())
            .collect::<Result<Vec<_>>>()?;
        let flags = self
            .coverage
            .iter()
            .map(|c| {
                c.sampling_endpoint_flag
                    .as_ref()
                    .map(serde_label)
                    .transpose()
            })
            .collect::<Result<Vec<_>>>()?;
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "test_date",
                    TableColumnData::String(
                        self.coverage
                            .iter()
                            .map(|c| c.test_date.to_string())
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "covenant_id",
                    TableColumnData::String(
                        self.coverage
                            .iter()
                            .map(|c| c.covenant_id.clone())
                            .collect(),
                    ),
                ),
                TableColumn::new("outcome", TableColumnData::String(outcomes)),
                TableColumn::new("threshold", TableColumnData::NullableFloat64(thresholds)),
                TableColumn::new("threshold_source", TableColumnData::NullableString(sources)),
                TableColumn::new(
                    "missing_metric",
                    TableColumnData::NullableString(
                        self.coverage
                            .iter()
                            .map(|c| c.missing_metric.clone())
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "breach_probability",
                    TableColumnData::NullableFloat64(
                        self.coverage.iter().map(|c| c.breach_probability).collect(),
                    ),
                ),
                TableColumn::new(
                    "breach_probability_stderr",
                    TableColumnData::NullableFloat64(
                        self.coverage
                            .iter()
                            .map(|c| c.breach_probability_stderr)
                            .collect(),
                    ),
                ),
                TableColumn::new(
                    "sampling_endpoint_flag",
                    TableColumnData::NullableString(flags),
                ),
            ],
            Default::default(),
        )
    }
}
