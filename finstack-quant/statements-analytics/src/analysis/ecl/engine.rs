//! ECL calculation engine.
//!
//! Provides the core ECL computation functions:
//!
//! - [`compute_ecl_from_curve`] -- single exposure, single scenario
//! - `measure_weighted` -- single exposure, probability-weighted across
//!   scenarios, behind [`crate::analysis::compute_ecl_weighted`]
//!
//! # ECL Formula
//!
//! For each time bucket \[t_{i-1}, t_i\]:
//!
//! ```text
//! bucket_ECL = [cumPD(t_i) - cumPD(t_{i-1})] * LGD * EAD * DF(t_mid)
//! ```
//!
//! where `cumPD(t)` is the cumulative (unconditional) default probability
//! from origination to `t`, and DF(t) = 1 / (1 + EIR)^t is the IFRS 9
//! effective interest rate discount factor.
//!
//! Using the unconditional marginal `cumPD(t_i) - cumPD(t_{i-1})` is
//! equivalent to integrating the survival-weighted instantaneous loss,
//! i.e. `S(t_{i-1}) * marginal_pd(t_{i-1}, t_i)` where `S(t)=1-cumPD(t)`
//! is the survival probability. The conditional marginal PD returned by
//! [`PdTermStructure::marginal_pd`] is NOT directly summable without the
//! `S(t_{i-1})` weight, so bucket-level ECL must use the unconditional
//! form above. See Duffie & Singleton (2003), *Credit Risk: Pricing,
//! Measurement and Management*, chapter 3.
//!
//! Total ECL = sum of bucket ECLs over the appropriate horizon:
//! - Stage 1: min(1 year, remaining maturity)
//! - Stage 2: remaining maturity
//!
//! # References
//!
//! - IFRS 9 B5.5.28-33 -- Measurement of expected credit losses `docs/REFERENCES.md#ifrs-9-impairment`
//! - IFRS 9 B5.5.44 -- Discount rate (effective interest rate) `docs/REFERENCES.md#ifrs-9-impairment`
//! - IFRS 9 B5.5.42 -- Probability-weighted scenarios `docs/REFERENCES.md#ifrs-9-impairment`

use finstack_quant_core::currency::Currency;
use finstack_quant_core::math::Compounding;
use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
use finstack_quant_core::wire::{DecimalWire, serde_label};
use finstack_quant_core::{Error, Result};
use finstack_quant_models::credit::lgd::DownturnLgd;
use serde::{Deserialize, Serialize};

use super::types::{Exposure, PdTermStructure, Stage};

// Macro scenario

/// A forward-looking macro scenario with a probability weight.
///
/// Used for probability-weighted ECL calculation per IFRS 9 B5.5.42.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MacroScenario {
    /// Scenario identifier (e.g., "base", "upside", "downside").
    pub id: String,

    /// Exact decimal probability in [0, 1]. The scenario set sums to exactly one.
    pub weight: DecimalWire,

    /// Optional LGD override for this scenario (downturn LGD).
    pub lgd_override: Option<f64>,
}

// LGD type

/// LGD methodology selection.
///
/// Selects how the base LGD carried on an [`Exposure`] (or a scenario
/// [`MacroScenario::lgd_override`]) is converted into the effective LGD used
/// in the ECL calculation. Each non-default variant requires a companion
/// [`EclConfig`] field; [`EclConfig::validate`] enforces that the field is
/// present for the selected variant and absent otherwise (a "set but unused"
/// knob is rejected symmetrically with a "used but unset" one), so a
/// misconfigured methodology cannot be silently stamped into results.
///
/// # Variants and formulas
///
/// - [`LgdType::PointInTime`]: `LGD_eff = base`, where `base` is
///   [`Exposure::lgd`] or the scenario [`MacroScenario::lgd_override`] when
///   present. No companion field.
/// - [`LgdType::ThroughTheCycle`]: `LGD_eff = EclConfig::ttc_lgd`, a
///   cycle-average LGD that pins the effective LGD regardless of `base`.
///   Because the pin would silently discard a scenario `lgd_override`,
///   combining `ThroughTheCycle` with any scenario override is a validation
///   error (see [`crate::analysis::compute_ecl_weighted`]).
/// - [`LgdType::Downturn`]: `LGD_eff = EclConfig::downturn_lgd.adjust(base)`,
///   applied via [`DownturnLgd::adjust`] on top of `base` (so a scenario
///   `lgd_override` sets the base and the downturn stress is layered on top
///   of it):
///   - Stressed (`DownturnMethod::StressedApproximation`):
///     `LGD_eff = clamp(base + s·√ρ·Φ⁻¹(q)·√(base·(1−base)), 0, 1)`, core's
///     documented mean-plus-Bernoulli-stdev approximation (see
///     `core/src/credit/lgd/downturn.rs` Methodology Note; Frye & Jacobs
///     (2012) is related literature only, not the formula implemented here).
///   - Regulatory floor (`DownturnMethod::RegulatoryFloor`):
///     `LGD_eff = clamp(max(base + add_on, floor), 0, 1)`.
///
/// # References
///
/// - Basel Framework CRE36.85-36.90 -- downturn LGD requirement and
///   regulatory floors.
/// - Frye, J. & Jacobs, M. (2012). "Credit Loss and Systematic Loss Given
///   Default." *Journal of Credit Risk*, 8(1), 109-140 (related literature
///   only; see [`DownturnLgd`] for the exact formula implemented).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LgdType {
    /// Point-in-time LGD from the exposure (or scenario override). No
    /// companion field required.
    PointInTime,
    /// Through-the-cycle average LGD. Requires [`EclConfig::ttc_lgd`].
    ThroughTheCycle,
    /// Downturn LGD (stressed scenario). Requires
    /// [`EclConfig::downturn_lgd`].
    Downturn,
}

// ECL configuration

/// Configuration for ECL calculation.
///
/// Controls time bucket granularity and LGD methodology. Stage classification
/// takes its own [`StagingConfig`](crate::analysis::StagingConfig) through
/// [`classify_stage`](crate::analysis::classify_stage). Probability-weighted
/// scenarios are supplied once, alongside their PD schedules, to
/// [`compute_ecl_weighted`](crate::analysis::compute_ecl_weighted).
///
/// A supplied policy must state `bucket_width_years` and `lgd_type`; the
/// LGD companion fields are required only by the methodology that uses them.
/// Use [`EclConfig::default`] to select the complete embedded IFRS 9 policy
/// (quarterly buckets, point-in-time LGD) rather than inheriting individual
/// assumptions. Unknown keys are rejected.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EclConfig {
    /// Time bucket width in years for the PD-LGD-EAD integration.
    /// Must be finite and at least 0.0001 years, limiting a 100-year
    /// exposure to one million buckets. Default: quarterly (0.25).
    pub bucket_width_years: f64,

    /// LGD methodology label; see [`LgdType`] for the formulas each variant
    /// applies and the companion field it requires.
    pub lgd_type: LgdType,

    /// Cycle-average LGD used when `lgd_type == `[`LgdType::ThroughTheCycle`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ttc_lgd: Option<f64>,

    /// Downturn LGD adjuster applied when `lgd_type == `[`LgdType::Downturn`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub downturn_lgd: Option<DownturnLgd>,
}

impl EclConfig {
    /// Validate finite bucket width and LGD methodology
    /// parameters. Scenario weights are validated
    /// where PD sources are supplied.
    ///
    /// `EclConfig` exposes public fields and can be constructed directly, so
    /// every public entry point that consumes a config —
    /// [`compute_ecl_from_curve`] and the functions that delegate to it —
    /// validates first. A zero `bucket_width_years` would otherwise produce an
    /// unbounded bucket loop.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Validation`] when any invariant is violated.
    pub fn validate(&self) -> Result<()> {
        if !self.bucket_width_years.is_finite() || self.bucket_width_years < 1e-4 {
            return Err(Error::Validation(
                "bucket_width_years must be finite and at least 0.0001 years".to_string(),
            ));
        }
        match self.lgd_type {
            LgdType::PointInTime => {
                if self.ttc_lgd.is_some() {
                    return Err(Error::Validation(
                        "ttc_lgd is only valid with lgd_type = ThroughTheCycle".to_string(),
                    ));
                }
                if self.downturn_lgd.is_some() {
                    return Err(Error::Validation(
                        "downturn_lgd is only valid with lgd_type = Downturn".to_string(),
                    ));
                }
            }
            LgdType::ThroughTheCycle => {
                let lgd = self.ttc_lgd.ok_or_else(|| {
                    Error::Validation("lgd_type = ThroughTheCycle requires ttc_lgd".to_string())
                })?;
                if !lgd.is_finite() || !(0.0..=1.0).contains(&lgd) {
                    return Err(Error::Validation(format!(
                        "ttc_lgd must be a finite value in [0, 1], got {lgd}"
                    )));
                }
                if self.downturn_lgd.is_some() {
                    return Err(Error::Validation(
                        "downturn_lgd is only valid with lgd_type = Downturn".to_string(),
                    ));
                }
            }
            LgdType::Downturn => {
                let downturn_lgd = self.downturn_lgd.as_ref().ok_or_else(|| {
                    Error::Validation("lgd_type = Downturn requires downturn_lgd".to_string())
                })?;
                // `DownturnLgd` derives `Deserialize`, so a config parsed
                // from untrusted JSON can carry parameters that bypass its
                // constructors' invariant checks (e.g. a negative asset
                // correlation, or stress_quantile == 1.0). Without this,
                // such values reach `DownturnLgd::adjust` and silently
                // produce NaN/infinite LGD deep inside ECL computation.
                downturn_lgd.validate().map_err(|e| {
                    Error::Validation(format!("invalid downturn_lgd parameters: {e}"))
                })?;
                if self.ttc_lgd.is_some() {
                    return Err(Error::Validation(
                        "ttc_lgd is only valid with lgd_type = ThroughTheCycle".to_string(),
                    ));
                }
            }
        }
        Ok(())
    }
}

/// ECL result for a single time bucket.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct EclBucket {
    /// Start of the time bucket (years).
    pub t_start: f64,
    /// End of the time bucket (years).
    pub t_end: f64,
    /// Unconditional default probability for the bucket,
    /// `cumPD(t_end) - cumPD(t_start)`. This is the quantity that
    /// multiplies `LGD * EAD * DF` for performing exposures. Stage 3
    /// sets it to one and measures EAD less discounted recoveries.
    pub marginal_pd: f64,
    /// LGD used for this bucket.
    pub lgd: f64,
    /// EAD used for this bucket.
    pub ead: f64,
    /// Discount factor at the bucket midpoint, or at recovery for Stage 3.
    pub discount_factor: f64,
    /// ECL contribution from this bucket.
    pub ecl: f64,
}

/// ECL result for a single exposure under a single scenario.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
pub struct EclResult {
    /// Exposure identifier.
    pub exposure_id: String,
    /// Currency of the exposure and of every amount in this result.
    pub currency: Currency,
    /// Assigned IFRS 9 stage.
    pub stage: Stage,
    /// Total ECL for this exposure under this scenario.
    pub ecl: f64,
    /// ECL horizon in years.
    pub horizon: f64,
    /// Per-bucket breakdown.
    pub buckets: Vec<EclBucket>,
    /// Audit stamp: numeric mode, rounding context, and FX policy in force.
    #[serde(default)]
    pub meta: finstack_quant_core::config::ResultsMeta,
}

/// One admissible macro-scenario row and its measured or missing allowance.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct EclScenarioOutcome {
    /// Explicit scenario identity in the portfolio policy's declared order.
    pub id: String,
    /// Exact scenario probability as supplied, including any zero-weight rows.
    pub weight: DecimalWire,
    /// Elected scenario LGD override as a decimal fraction.
    pub lgd_override: Option<f64>,
    /// Underlying reserve calculation and status.
    pub measurement: EclScenarioMeasurement,
}

impl EclScenarioOutcome {
    /// Probability-weighted allowance contribution of this scenario.
    ///
    /// Returns the measured weighted allowance when measured, `Some(0.0)` when
    /// the scenario carried an exact zero weight, and `None` when a
    /// positive-weight scenario's evidence was unavailable.
    pub fn weighted_allowance(&self) -> Option<f64> {
        match &self.measurement {
            EclScenarioMeasurement::Measured {
                weighted_allowance, ..
            } => Some(*weighted_allowance),
            EclScenarioMeasurement::ZeroWeight => Some(0.0),
            EclScenarioMeasurement::Unavailable { .. } => None,
        }
    }
}

/// Availability of one scenario allowance.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum EclScenarioMeasurement {
    /// Weight was exactly zero. No forecast or repricing was run.
    ZeroWeight,
    /// Positive-weight scenario with measured allowance and bucket detail.
    Measured {
        /// Complete same-basis allowance from the admitted PD and LGD.
        result: Box<EclResult>,
        /// Weighted contribution to the total on the same basis.
        weighted_allowance: f64,
    },
    /// Positive-weight scenario whose measurement evidence is incomplete.
    Unavailable {
        /// Explanation of the required source evidence that is missing.
        reason: String,
    },
}

/// Probability-weighted allowance and completeness evidence across named scenarios.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WeightedEclResult {
    /// Exposure identifier.
    pub exposure_id: String,
    /// Currency of the exposure and of every amount in this result.
    pub currency: Currency,
    /// Assigned impairment stage.
    pub stage: Stage,
    /// Aggregate allowance, absent when any positive-probability scenario is missing.
    pub ecl: Option<f64>,
    /// Elected scenarios in caller order, including zero-weight entries.
    pub scenario_breakdown: Vec<EclScenarioOutcome>,
    /// Numeric and reporting provenance of the complete or partial calculation.
    #[serde(default)]
    pub meta: finstack_quant_core::config::ResultsMeta,
}

impl EclResult {
    /// Project the per-bucket loss breakdown in stored bucket order.
    ///
    /// Times are in years, PD and LGD are decimal fractions, and discount
    /// factors are unitless. EAD and ECL are amounts in the exposure currency.
    /// Numeric columns are nullable and non-finite values are omitted as nulls.
    ///
    /// # Errors
    ///
    /// Returns an error if the projected columns fail table-envelope validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        TableEnvelope::new(bucket_columns(self.buckets.iter()), Default::default())
    }
}

impl WeightedEclResult {
    /// Project measured scenario buckets in stored scenario and bucket order.
    ///
    /// Each row carries its scenario name and exact decimal probability string,
    /// followed by the same nullable bucket measures as [`EclResult::to_table`].
    /// Unmeasured and zero-weight scenarios contribute no bucket rows.
    ///
    /// # Errors
    ///
    /// Returns an error if the weight cannot be read as its wire string or the
    /// projected columns fail table-envelope validation.
    pub fn to_table(&self) -> Result<TableEnvelope> {
        let measured =
            self.scenario_breakdown
                .iter()
                .filter_map(|scenario| match &scenario.measurement {
                    EclScenarioMeasurement::Measured { result, .. } => Some((scenario, result)),
                    _ => None,
                });
        let mut scenarios = Vec::new();
        let mut weights = Vec::new();
        for (scenario, result) in measured.clone() {
            let count = result.buckets.len();
            scenarios.extend(std::iter::repeat_n(Some(scenario.id.clone()), count));
            weights.extend(std::iter::repeat_n(
                Some(serde_label(&scenario.weight)?),
                count,
            ));
        }
        let mut columns = vec![
            TableColumn::new("scenario", TableColumnData::NullableString(scenarios)),
            TableColumn::new("weight", TableColumnData::NullableString(weights)),
        ];
        columns.extend(bucket_columns(
            measured.flat_map(|(_, result)| result.buckets.iter()),
        ));
        TableEnvelope::new(columns, Default::default())
    }
}

impl WeightedEclResult {
    /// Export one row per elected scenario in caller order, including
    /// zero-weight and unavailable scenarios.
    ///
    /// Columns: `scenario`, `weight` (the scenario probability as a decimal
    /// float), `lgd_override` (decimal fraction, null without one), `status`
    /// (`measured`, `zero_weight` or `unavailable`), `ecl` (the scenario's
    /// allowance alone, null unless measured), `weighted_allowance` (its
    /// contribution to the total: zero for a zero weight, null when
    /// unavailable) and `reason` (why an unavailable scenario was not
    /// measured). Amounts are in [`currency`](Self::currency).
    ///
    /// # Errors
    ///
    /// Returns an error if a weight cannot be read as a finite number or the
    /// columns fail table validation.
    pub fn to_scenarios_table(&self) -> Result<TableEnvelope> {
        let rows = &self.scenario_breakdown;
        let weights = rows
            .iter()
            .map(|row| {
                rust_decimal::prelude::ToPrimitive::to_f64(&row.weight.0).ok_or_else(|| {
                    Error::Validation(format!("ECL scenario '{}' weight is not finite", row.id))
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let status = |row: &EclScenarioOutcome| match row.measurement {
            EclScenarioMeasurement::Measured { .. } => "measured",
            EclScenarioMeasurement::ZeroWeight => "zero_weight",
            EclScenarioMeasurement::Unavailable { .. } => "unavailable",
        };
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "scenario",
                    TableColumnData::String(rows.iter().map(|row| row.id.clone()).collect()),
                ),
                TableColumn::new("weight", TableColumnData::Float64(weights)),
                TableColumn::nullable_finite_f64(
                    "lgd_override",
                    rows.iter().map(|row| row.lgd_override),
                ),
                TableColumn::new(
                    "status",
                    TableColumnData::String(
                        rows.iter().map(|row| status(row).to_owned()).collect(),
                    ),
                ),
                TableColumn::nullable_finite_f64(
                    "ecl",
                    rows.iter().map(|row| match &row.measurement {
                        EclScenarioMeasurement::Measured { result, .. } => Some(result.ecl),
                        _ => None,
                    }),
                ),
                TableColumn::nullable_finite_f64(
                    "weighted_allowance",
                    rows.iter().map(EclScenarioOutcome::weighted_allowance),
                ),
                TableColumn::nullable_string(
                    "reason",
                    rows.iter().map(|row| match &row.measurement {
                        EclScenarioMeasurement::Unavailable { reason } => Some(reason.clone()),
                        _ => None,
                    }),
                ),
            ],
            Default::default(),
        )
    }
}

fn bucket_columns<'a>(buckets: impl Iterator<Item = &'a EclBucket> + Clone) -> Vec<TableColumn> {
    let float = |name, read: fn(&EclBucket) -> f64| {
        TableColumn::new(
            name,
            TableColumnData::NullableFloat64(
                buckets
                    .clone()
                    .map(|bucket| {
                        let value = read(bucket);
                        value.is_finite().then_some(value)
                    })
                    .collect(),
            ),
        )
    };
    vec![
        float("t_start", |bucket| bucket.t_start),
        float("t_end", |bucket| bucket.t_end),
        float("marginal_pd", |bucket| bucket.marginal_pd),
        float("lgd", |bucket| bucket.lgd),
        float("ead", |bucket| bucket.ead),
        float("discount_factor", |bucket| bucket.discount_factor),
        float("ecl", |bucket| bucket.ecl),
    ]
}

// Core computation (stateless)

/// Effective LGD after applying the configured [`LgdType`] to the base LGD
/// (the exposure LGD, or a scenario `lgd_override` already applied upstream).
fn effective_lgd(config: &EclConfig, base_lgd: f64) -> Result<f64> {
    match config.lgd_type {
        LgdType::PointInTime => Ok(base_lgd),
        LgdType::ThroughTheCycle => config.ttc_lgd.ok_or_else(|| {
            Error::Validation("lgd_type = ThroughTheCycle requires ttc_lgd".to_string())
        }),
        LgdType::Downturn => {
            let adjuster = config.downturn_lgd.as_ref().ok_or_else(|| {
                Error::Validation("lgd_type = Downturn requires downturn_lgd".to_string())
            })?;
            adjuster.adjust(base_lgd)
        }
    }
}

/// Compute ECL for a single exposure under a single scenario.
///
/// Integrates marginal PD x LGD x EAD x DF over time buckets up to the
/// appropriate horizon (12 months for Stage 1, remaining maturity for
/// Stage 2).
///
/// # Arguments
///
/// * `exposure` - Validated credit exposure providing EAD, LGD, EIR, maturity,
///   rating, and any EAD schedule for the expected-loss calculation.
/// * `stage` - Stage 1 selects the 12-month horizon and Stage 2 selects the remaining lifetime.
/// * `pd_source` - Term structure supplying cumulative default probabilities
///   for the exposure's current rating.
/// * `config` - ECL bucketing and LGD methodology.
///
/// # Returns
///
/// An [`EclResult`] with the total ECL, measurement horizon, and bucket-level
/// contribution detail.
///
/// # Errors
///
/// Returns an error if exposure validation fails or if the PD source cannot
/// provide a cumulative PD for the exposure rating and horizon.
///
/// # Examples
///
/// ```rust
/// use finstack_quant_statements_analytics::analysis::{
///     compute_ecl_from_curve, EclConfig, Exposure, PdTermStructure, QualitativeFlags, RawPdCurve,
///     Stage,
/// };
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let exposure = Exposure {
///     id: "loan-1".to_string(),
///     currency: finstack_quant_core::currency::Currency::USD,
///     segments: vec![],
///     ead: 100_000.0,
///     eir: 0.05,
///     remaining_maturity_years: 1.0,
///     lgd: 0.40,
///     days_past_due: 0,
///     current_rating: Some("BBB".to_string()),
///     origination_rating: Some("BBB".to_string()),
///     qualitative_flags: QualitativeFlags::default(),
///     consecutive_performing_periods: 0,
///     previous_stage: None,
///     ead_schedule: None,
///     undrawn: 0.0,
///     ccf: None,
/// };
/// let pd_curve = PdTermStructure::Curve(RawPdCurve::new("BBB", vec![(0.0, 0.0), (1.0, 0.02)])?);
///
/// let result = compute_ecl_from_curve(&exposure, Stage::Stage1, &pd_curve, &EclConfig::default())?;
/// // Four equal quarterly losses of 200, discounted at 5% at midpoints.
/// assert!((result.ecl - 780.7926574140972).abs() < 1e-9);
/// # Ok(())
/// # }
/// ```
///
/// # References
///
/// - IFRS 9 B5.5.28-33 -- Measurement of expected credit losses. `docs/REFERENCES.md#ifrs-9-impairment`
/// - Duffie & Singleton (2003), *Credit Risk: Pricing, Measurement and Management*. `docs/REFERENCES.md#duffie-singleton-1999`
pub fn compute_ecl_from_curve(
    exposure: &Exposure,
    stage: Stage,
    pd_source: &PdTermStructure,
    config: &EclConfig,
) -> Result<EclResult> {
    exposure.validate()?;
    config.validate()?;

    let horizon = match stage {
        Stage::Stage1 => 1.0_f64.min(exposure.remaining_maturity_years),
        Stage::Stage2 => exposure.remaining_maturity_years,
        Stage::Stage3 => return Err(Error::Validation(
            "Stage 3 requires dated carrying and recovery evidence through compute_impaired_ecl"
                .into(),
        )),
    };

    let rating = exposure.current_rating.as_deref().unwrap_or("NR");
    let pd_knots = pd_source.knots(rating).ok_or_else(|| {
        Error::Validation(format!("No cumulative PD curve for rating '{rating}'"))
    })?;
    if !pd_knots.last().is_some_and(|&(time, _)| time >= horizon) {
        return Err(Error::Validation(format!(
            "Cumulative PD curve for rating '{rating}' must cover {horizon} years"
        )));
    }
    let mut edges = measurement_edges(
        horizon,
        config.bucket_width_years,
        [Some(pd_knots), exposure.ead_schedule.as_deref()]
            .into_iter()
            .flatten()
            .flatten()
            .map(|&(time, _)| time),
    );
    edges.dedup_by(|next, previous| {
        // A published knot and a generated edge can represent the same date.
        // Retain the exact final horizon when they differ by rounding only.
        if (*next - *previous).abs() <= 8.0 * f64::EPSILON * next.abs().max(previous.abs()) {
            *previous = *next;
            true
        } else {
            false
        }
    });

    let lgd = effective_lgd(config, exposure.lgd)?;
    let mut ecl = finstack_quant_core::math::summation::NeumaierAccumulator::new();
    let mut bucket_details = Vec::with_capacity(edges.len() - 1);
    for edge in edges.windows(2) {
        let [t_start, t_end] = [edge[0], edge[1]];
        let t_mid = (t_start + t_end) / 2.0;

        // Use the unconditional bucket default probability
        // `cumPD(t_end) - cumPD(t_start)`. This is mathematically
        // equivalent to `S(t_start) * marginal_pd(t_start, t_end)` but
        // avoids losing the survival weight at the bucket boundary,
        // which otherwise systematically overstates ECL on a compound
        // curve (see module-level docs).
        let pd_start = pd_source.cumulative_pd(rating, t_start)?;
        let pd_end = pd_source.cumulative_pd(rating, t_end)?;
        if !(0.0..=1.0).contains(&pd_start) || !(pd_start..=1.0).contains(&pd_end) {
            return Err(Error::Validation(
                "PD source must return finite non-decreasing probabilities in [0, 1]".into(),
            ));
        }
        let uncond_mpd = pd_end - pd_start;
        let ead = exposure.ead_at(t_mid)?;
        let df = Compounding::ANNUAL.df_from_rate(exposure.eir, t_mid)?;

        let bucket_ecl = uncond_mpd * lgd * ead * df;
        ecl.add(bucket_ecl)?;

        bucket_details.push(EclBucket {
            t_start,
            t_end,
            marginal_pd: uncond_mpd,
            lgd,
            ead,
            discount_factor: df,
            ecl: bucket_ecl,
        });
    }

    let ecl = ecl.get_total()?;
    Ok(EclResult {
        exposure_id: exposure.id.clone(),
        currency: exposure.currency,
        stage,
        ecl,
        horizon,
        buckets: bucket_details,
        meta: finstack_quant_core::config::results_meta(
            &finstack_quant_core::config::FinstackConfig::default(),
        ),
    })
}

pub(super) fn measurement_edges(
    horizon: f64,
    width: f64,
    knots: impl IntoIterator<Item = f64>,
) -> Vec<f64> {
    let regular_count = (horizon / width).ceil() as usize;
    let mut edges = Vec::with_capacity(regular_count + 1);
    edges.push(0.0);
    edges.extend(
        (1..regular_count)
            .map(|i| i as f64 * width)
            .filter(|&time| time < horizon),
    );
    edges.extend(
        knots
            .into_iter()
            .filter(|&time| time > 0.0 && time < horizon),
    );
    edges.push(horizon);
    edges.sort_unstable_by(f64::total_cmp);
    edges.dedup_by(|next, previous| next.to_bits() == previous.to_bits());
    edges
}

/// Compute probability-weighted ECL across macro scenarios.
///
/// IFRS 9 B5.5.42 requires that ECL reflects an unbiased and
/// probability-weighted amount determined by evaluating a range of
/// possible outcomes.
///
/// # Arguments
///
/// * `exposure` - Credit exposure to value; scenario LGD overrides apply to a
///   cloned copy and do not mutate this input.
/// * `stage` - Assigned IFRS 9 stage used by every scenario calculation.
/// * `pd_sources` - Non-empty pairs defining each scenario exactly once:
///   its ID, probability weight, optional decimal LGD override in `[0, 1]`,
///   and reporting-date PD curve (`None` when the scenario's evidence is
///   missing, which leaves the weighted total absent). Weights must be
///   finite, non-negative, and sum to 1 within `1e-6`.
/// * `config` - Integration bucket width in years and LGD methodology.
///
/// # LGD methodology interaction
///
/// A scenario `lgd_override`, when present, becomes the *base* LGD that
/// [`LgdType`] is then applied to: under [`LgdType::Downturn`] the stress
/// adjustment is layered **on top of** the scenario override (override sets
/// the base, stress adjusts it). Under [`LgdType::ThroughTheCycle`] the
/// cycle-average LGD pins the effective LGD, so a scenario `lgd_override`
/// would be silently discarded -- combining the two is rejected as a
/// validation error instead.
///
/// # Returns
///
/// A [`WeightedEclResult`] containing the probability-weighted ECL and each
/// scenario's individual result.
///
/// # Errors
///
/// Returns an error if `pd_sources` is empty, if exposure validation fails,
/// if any scenario PD source cannot provide cumulative PDs for the exposure,
/// if scenario weights or LGD overrides are invalid, or if `config.lgd_type ==
/// `[`LgdType::ThroughTheCycle`] and any scenario sets `lgd_override`.
///
/// # References
///
/// - IFRS 9 B5.5.42 -- Probability-weighted scenarios. `docs/REFERENCES.md#ifrs-9-impairment`
pub(super) fn measure_weighted(
    exposure: &Exposure,
    stage: Stage,
    pd_sources: &[(&MacroScenario, Option<&PdTermStructure>)],
    config: &EclConfig,
) -> Result<WeightedEclResult> {
    use finstack_quant_core::math::summation::NeumaierAccumulator;
    if pd_sources.is_empty() {
        return Err(Error::Validation(
            "At least one impairment scenario is required".into(),
        ));
    }
    validate_scenario_weights(pd_sources.iter().map(|(scenario, _)| *scenario))?;
    config.validate()?;
    exposure.validate()?;

    let mut total = NeumaierAccumulator::new();
    let mut complete = true;
    let mut scenario_breakdown = Vec::with_capacity(pd_sources.len());
    for &(scenario, source) in pd_sources {
        let measurement = if scenario.weight.0.is_zero() {
            EclScenarioMeasurement::ZeroWeight
        } else if let Some(source) = source {
            if config.lgd_type == LgdType::ThroughTheCycle && scenario.lgd_override.is_some() {
                return Err(Error::Validation(format!(
                    "Scenario '{}' cannot override the elected through-the-cycle LGD",
                    scenario.id
                )));
            }
            let adjusted = Exposure {
                lgd: scenario.lgd_override.unwrap_or(exposure.lgd),
                ..exposure.clone()
            };
            let result = compute_ecl_from_curve(&adjusted, stage, source, config)?;
            let weighted_allowance = weighted_allowance(scenario.weight, result.ecl)?;
            total.add(weighted_allowance)?;
            EclScenarioMeasurement::Measured {
                result: Box::new(result),
                weighted_allowance,
            }
        } else {
            complete = false;
            EclScenarioMeasurement::Unavailable {
                reason: "missing reporting-date cumulative default curve".into(),
            }
        };
        scenario_breakdown.push(EclScenarioOutcome {
            id: scenario.id.clone(),
            weight: scenario.weight,
            lgd_override: scenario.lgd_override,
            measurement,
        });
    }

    Ok(WeightedEclResult {
        exposure_id: exposure.id.clone(),
        currency: exposure.currency,
        stage,
        ecl: if complete {
            Some(total.get_total()?)
        } else {
            None
        },
        scenario_breakdown,
        meta: finstack_quant_core::config::results_meta(
            &finstack_quant_core::config::FinstackConfig::default(),
        ),
    })
}

/// Admit ordered, distinct scenario probabilities without rounding their sum.
pub(crate) fn validate_scenario_weights<'a>(
    scenarios: impl IntoIterator<Item = &'a MacroScenario>,
) -> Result<()> {
    use rust_decimal::Decimal;

    let mut ids = std::collections::BTreeSet::new();
    let mut remaining = Decimal::ONE;
    for scenario in scenarios {
        if scenario.id.trim().is_empty() || !ids.insert(scenario.id.as_str()) {
            return Err(Error::Validation(format!(
                "Expected one nonempty and unique impairment scenario ID, got '{}'",
                scenario.id
            )));
        }
        let weight = scenario.weight.0;
        if weight < Decimal::ZERO || weight > Decimal::ONE {
            return Err(Error::Validation(format!(
                "Scenario '{}' probability must be in [0, 1]",
                scenario.id
            )));
        }
        if weight > remaining {
            return Err(Error::Validation(
                "Scenario probabilities exceed exactly one".into(),
            ));
        }
        // Each accepted subtraction remains in [0, 1] and preserves the
        // maximum input scale, including 28 fractional digits.
        remaining = remaining.checked_sub(weight).ok_or_else(|| {
            Error::Validation("Scenario probability arithmetic overflowed".into())
        })?;
        if scenario
            .lgd_override
            .is_some_and(|lgd| !(0.0..=1.0).contains(&lgd))
        {
            return Err(Error::Validation(format!(
                "Scenario '{}' LGD must be finite and in [0, 1]",
                scenario.id
            )));
        }
    }
    if remaining != Decimal::ZERO {
        return Err(Error::Validation(format!(
            "Scenario probabilities must sum to exactly one; remainder is {remaining}"
        )));
    }
    Ok(())
}

pub(super) fn weighted_allowance(weight: DecimalWire, allowance: f64) -> Result<f64> {
    use rust_decimal::prelude::ToPrimitive;
    let decimal = weight.0;
    let scalar = decimal.to_f64().ok_or_else(|| {
        Error::Validation(
            "Impairment scenario probability cannot cross the numerical solver boundary".into(),
        )
    })?;
    let product = scalar * allowance;
    if !product.is_finite() || (product == 0.0 && !decimal.is_zero() && allowance != 0.0) {
        return Err(Error::Validation(
            "Weighted allowance exceeds the representable numeric domain".into(),
        ));
    }
    Ok(product)
}

/// Reject arithmetic overflow before publishing an allowance.
pub(super) fn validate_finite_ecl(ecl: f64) -> Result<()> {
    if !ecl.is_finite() {
        return Err(Error::Validation(
            "ECL calculation produced a non-finite allowance".into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "tests/engine.rs"]
mod tests;
