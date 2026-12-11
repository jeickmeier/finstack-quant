//! Deterministic finite-pool credit-loss simulation.
//!
//! Losses are positive amounts:
//! `loss = Σ 1{default_i} × notional_i × LGD_i`.
//! VaR uses the nearest-rank empirical loss quantile at `confidence`, with
//! index `ceil(confidence × num_paths) - 1`. Expected shortfall is the mean
//! of that VaR observation and every worse loss.

use std::collections::HashSet;

use super::{Copula, CopulaSpec, RecoveryModel, RecoverySpec};
use crate::invalid_input;
use crate::monte_carlo::rng::philox::PhiloxRng;
use crate::monte_carlo::traits::RandomStream;
use finstack_quant_core::math::stats::empirical_upper_tail_mean;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::validation::{validate_f64_non_negative, validate_f64_unit_interval};
use finstack_quant_core::{Error, Result};

/// Maximum number of paths accepted by the portfolio-loss simulation.
///
/// One million paths provides ample precision for interactive Python and
/// library workflows while bounding the loss distribution and its sorting
/// workspace to roughly 16 MiB of raw `f64` storage.
pub const MAX_PORTFOLIO_LOSS_PATHS: usize = 1_000_000;

const FACTOR_NORM_REL_TOLERANCE: f64 = 64.0 * f64::EPSILON;

/// One name in a finite credit portfolio.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct CreditExposure {
    /// Stable exposure identifier.
    pub id: String,
    /// Non-negative exposure notional in one caller-defined unit.
    pub notional: f64,
    /// Unconditional default probability in `[0, 1]`.
    pub default_probability: f64,
    /// Loss given default in `[0, 1]`.
    pub lgd: f64,
    /// Systematic-factor loadings `β`; the squared norm must not exceed one.
    pub factor_loadings: Vec<f64>,
}

/// Portfolio credit-loss simulation settings.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct PortfolioLossConfig {
    /// Number of simulated paths in `1..=MAX_PORTFOLIO_LOSS_PATHS`.
    pub num_paths: usize,
    /// Root seed for path-indexed Philox streams.
    pub seed: u64,
    /// Loss-positive VaR and expected-shortfall confidence in `(0, 1)`.
    pub confidence: f64,
    /// Gaussian or Student-t copula specification.
    pub copula: CopulaSpec,
    /// Zero-based coordinate in the unscaled common Gaussian vector for stochastic
    /// recovery with nonzero systematic loading. All other severities omit it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recovery_factor_index: Option<usize>,
}

/// Portfolio credit-loss distribution and tail statistics.
///
/// # Sign convention
///
/// These are quantiles of a **loss distribution** (`L >= 0`), so `var` and
/// `expected_shortfall` are loss-positive by definition. This deliberately
/// differs from the workspace P&L convention (where VaR/ES follow the P&L
/// sign and losses are negative, e.g. `metrics::risk::VarResult` and the
/// portfolio risk engines): here the random variable is the loss itself,
/// not a P&L.
///
/// # Wire format
///
/// Deserialization is routed through [`PortfolioLossResult::from_losses`]
/// via a private raw wire struct: the losses and confidence are validated
/// and the aggregates are recomputed, and a payload whose aggregates
/// disagree with its losses is rejected. The serialized field set is
/// unchanged.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(try_from = "RawPortfolioLossResult")]
pub struct PortfolioLossResult {
    /// Loss for each path in ascending path-index order.
    pub losses: Vec<f64>,
    /// Arithmetic mean path loss.
    pub expected_loss: f64,
    /// Loss-positive nearest-rank VaR at the configured confidence.
    pub var: f64,
    /// Probability-weighted mean of the worst `1 - confidence` share of losses.
    pub expected_shortfall: f64,
    /// Loss-positive confidence used for [`Self::var`] and
    /// [`Self::expected_shortfall`], in `(0, 1)`.
    pub confidence: f64,
}

/// Unvalidated wire representation of a [`PortfolioLossResult`].
///
/// Exists solely so `#[serde(try_from = ...)]` can funnel deserialization
/// through [`PortfolioLossResult::from_losses`]. Field names and types mirror
/// [`PortfolioLossResult`] exactly, so the JSON representation is identical.
#[derive(Debug, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "json-schema", schemars(rename = "PortfolioLossResult"))]
struct RawPortfolioLossResult {
    /// Loss for each path in ascending path-index order.
    losses: Vec<f64>,
    /// Arithmetic mean path loss.
    expected_loss: f64,
    /// Loss-positive nearest-rank VaR at the configured confidence.
    var: f64,
    /// Probability-weighted mean of the worst `1 - confidence` share of losses.
    expected_shortfall: f64,
    /// Loss-positive confidence used for `var` and `expected_shortfall`, in
    /// `(0, 1)`.
    confidence: f64,
}

impl TryFrom<RawPortfolioLossResult> for PortfolioLossResult {
    type Error = Error;

    fn try_from(raw: RawPortfolioLossResult) -> Result<Self> {
        let result = Self::from_losses(raw.losses, raw.confidence)?;
        let carried = (raw.expected_loss, raw.var, raw.expected_shortfall);
        let rebuilt = (result.expected_loss, result.var, result.expected_shortfall);
        if carried != rebuilt {
            return Err(invalid_input(format!(
                "portfolio loss aggregates (expected_loss, var, expected_shortfall) = \
                 {carried:?} do not match the losses, which give {rebuilt:?}"
            )));
        }
        Ok(result)
    }
}

/// Loss statistics for one attachment/detachment tranche over a simulated pool
/// loss distribution.
///
/// All `*_fraction` members are expressed as a share of the tranche's own
/// notional, so a fully written-down tranche has fraction `1.0`. All `*_amount`
/// members are in the same scalar unit as the pool notional supplied to
/// [`PortfolioLossResult::tranche_loss_statistics`].
///
/// # References
///
/// - O'Kane, D. (2008). *Modelling Single-name and Multi-name Credit
///   Derivatives*. Wiley Finance. Chapter 15 ("Modelling Tranches"), which
///   defines the tranche loss function
///   `min(max(L - A, 0), D - A) / (D - A)` used here. `docs/REFERENCES.md#o-kane-2008`
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct TrancheLossStatistics {
    /// Tranche attachment point as a fraction of pool notional, in `[0, 1)`.
    pub attachment: f64,
    /// Tranche detachment point as a fraction of pool notional, in `(0, 1]`.
    pub detachment: f64,
    /// Tranche notional `(detachment - attachment) * pool_notional`.
    pub tranche_notional: f64,
    /// Mean tranche loss as a fraction of tranche notional, in `[0, 1]`.
    pub expected_loss_fraction: f64,
    /// Mean tranche loss in pool-notional units.
    pub expected_loss_amount: f64,
    /// Nearest-rank tranche loss fraction at the distribution's confidence.
    pub var_fraction: f64,
    /// Nearest-rank tranche loss amount at the distribution's confidence.
    pub var_amount: f64,
    /// Probability-weighted mean tranche loss fraction in the worst confidence tail.
    pub expected_shortfall_fraction: f64,
    /// Probability-weighted mean tranche loss amount in the worst confidence tail.
    pub expected_shortfall_amount: f64,
    /// Share of paths whose pool loss fraction strictly exceeds `attachment`.
    pub prob_attachment_breached: f64,
    /// Share of paths whose pool loss fraction reaches or exceeds `detachment`.
    pub prob_full_writedown: f64,
}

impl TrancheLossStatistics {
    /// Export tranche loss statistics as a single-row table.
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "attachment",
                    TableColumnData::Float64(vec![self.attachment]),
                ),
                TableColumn::new(
                    "detachment",
                    TableColumnData::Float64(vec![self.detachment]),
                ),
                TableColumn::new(
                    "tranche_notional",
                    TableColumnData::Float64(vec![self.tranche_notional]),
                ),
                TableColumn::new(
                    "expected_loss_fraction",
                    TableColumnData::Float64(vec![self.expected_loss_fraction]),
                ),
                TableColumn::new(
                    "expected_loss_amount",
                    TableColumnData::Float64(vec![self.expected_loss_amount]),
                ),
                TableColumn::new(
                    "var_fraction",
                    TableColumnData::Float64(vec![self.var_fraction]),
                ),
                TableColumn::new(
                    "var_amount",
                    TableColumnData::Float64(vec![self.var_amount]),
                ),
                TableColumn::new(
                    "expected_shortfall_fraction",
                    TableColumnData::Float64(vec![self.expected_shortfall_fraction]),
                ),
                TableColumn::new(
                    "expected_shortfall_amount",
                    TableColumnData::Float64(vec![self.expected_shortfall_amount]),
                ),
                TableColumn::new(
                    "prob_attachment_breached",
                    TableColumnData::Float64(vec![self.prob_attachment_breached]),
                ),
                TableColumn::new(
                    "prob_full_writedown",
                    TableColumnData::Float64(vec![self.prob_full_writedown]),
                ),
            ],
            Default::default(),
        )
    }
}

impl PortfolioLossResult {
    /// Export the portfolio loss summary metrics as a single-row table.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the path count overflows `i64` or table construction fails.
    pub fn to_summary_table(&self) -> Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        let num_paths = i64::try_from(self.losses.len())
            .map_err(|e| invalid_input(format!("num_paths overflow: {e}")))?;
        TableEnvelope::new(
            vec![
                TableColumn::new(
                    "expected_loss",
                    TableColumnData::Float64(vec![self.expected_loss]),
                ),
                TableColumn::new("var", TableColumnData::Float64(vec![self.var])),
                TableColumn::new(
                    "expected_shortfall",
                    TableColumnData::Float64(vec![self.expected_shortfall]),
                ),
                TableColumn::new(
                    "confidence",
                    TableColumnData::Float64(vec![self.confidence]),
                ),
                TableColumn::new("num_paths", TableColumnData::Int64(vec![num_paths])),
            ],
            Default::default(),
        )
    }

    /// Export simulated path losses as a single-column (`loss`) table.
    ///
    /// # Errors
    ///
    /// Returns a validation error if table construction fails.
    pub fn to_table(&self) -> Result<finstack_quant_core::table::TableEnvelope> {
        use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
        TableEnvelope::new(
            vec![TableColumn::new(
                "loss",
                TableColumnData::Float64(self.losses.clone()),
            )],
            Default::default(),
        )
    }

    /// Aggregate a finite loss distribution under loss-positive conventions.
    ///
    /// # Errors
    ///
    /// Returns an error for an empty distribution, a non-finite or negative
    /// loss, or confidence outside `(0, 1)`.
    ///
    /// # Arguments
    ///
    /// * `losses` - Loss observations in portfolio-value units used by the risk calculation.
    /// * `confidence` - Confidence in `(0, 1)`, for example 0.99 for 99% VaR.
    ///   ES averages the worst `1 - confidence` probability mass, with fractional
    ///   weight on the boundary observation when necessary.
    pub fn from_losses(losses: Vec<f64>, confidence: f64) -> Result<Self> {
        finstack_quant_core::validation::validate_f64_open_unit_interval(
            confidence,
            "portfolio loss confidence",
        )?;
        if losses.is_empty() {
            return Err(invalid_input(
                "portfolio loss distribution must not be empty",
            ));
        }
        if let Some((index, loss)) = losses
            .iter()
            .copied()
            .enumerate()
            .find(|(_, loss)| !loss.is_finite() || *loss < 0.0)
        {
            return Err(invalid_input(format!(
                "portfolio loss at index {index} must be finite and non-negative, got {loss}"
            )));
        }

        let expected_loss = scaled_mean(&losses, "expected loss")?;
        let mut sorted = Vec::new();
        sorted.try_reserve_exact(losses.len()).map_err(|error| {
            Error::Internal(format!(
                "could not reserve {} losses for tail-statistic sorting: {error}",
                losses.len()
            ))
        })?;
        sorted.extend_from_slice(&losses);
        sorted.sort_unstable_by(f64::total_cmp);
        let var_index = ((confidence * sorted.len() as f64).ceil() as usize)
            .saturating_sub(1)
            .min(sorted.len() - 1);
        let var = sorted[var_index];
        let expected_shortfall = empirical_upper_tail_mean(&sorted, 1.0 - confidence)?;
        if !var.is_finite() || !expected_loss.is_finite() || !expected_shortfall.is_finite() {
            return Err(invalid_input("portfolio loss statistics must be finite"));
        }

        Ok(Self {
            losses,
            expected_loss,
            var,
            expected_shortfall,
            confidence,
        })
    }

    /// Tranche loss statistics for an attachment/detachment pair over this
    /// simulated pool loss distribution.
    ///
    /// Each path's pool loss is converted to a pool loss fraction
    /// `L = loss / pool_notional` and mapped through the standard tranche loss
    /// function
    ///
    /// ```text
    /// tranche_loss_fraction(L) = clamp(L - A, 0, D - A) / (D - A)
    /// ```
    ///
    /// so the tranche absorbs nothing until the pool loss breaches `A` and is
    /// fully written down once it reaches `D`. Expected loss, VaR, and expected
    /// shortfall are then aggregated from that per-path fraction distribution
    /// using the same loss-positive nearest-rank VaR and probability-weighted ES as
    /// [`PortfolioLossResult::from_losses`], evaluated at this result's own
    /// [`Self::confidence`].
    ///
    /// # Units
    ///
    /// `attachment` and `detachment` are **fractions of pool notional in
    /// `[0, 1]`** — a 0–3% equity tranche is `(0.0, 0.03)`, not `(0.0, 3.0)`.
    /// This deliberately differs from
    /// Valuation-instrument tranche allocation may use percentage attachment
    /// points; that product-specific convention is intentionally not reused here.
    ///
    /// # Errors
    ///
    /// Returns `Error::Validation` when `attachment` or `detachment` is outside
    /// `[0, 1]`, when `attachment >= detachment`, when `pool_notional` is not
    /// finite and strictly positive, or when a derived tranche statistic is not
    /// finite.
    ///
    /// # Arguments
    ///
    /// * `attach_pct` - Lower tranche boundary in percentage points of pool notional;
    ///   losses below this point are absorbed by more junior tranches.
    /// * `detach_pct` - Upper tranche boundary in percentage points of pool notional;
    ///   losses above this point are absorbed by more senior tranches.
    /// * `pool_notional` - Total pool notional in the same scalar unit as the
    ///   simulated losses; used to convert path losses to loss fractions.
    ///
    /// # Returns
    ///
    /// [`TrancheLossStatistics`] with fraction-of-tranche-notional and absolute
    /// expected loss, VaR, expected shortfall, and the attachment-breach and
    /// full-write-down probabilities.
    ///
    /// # References
    ///
    /// - O'Kane, D. (2008). *Modelling Single-name and Multi-name Credit
    ///   Derivatives*. Wiley Finance, Chapter 15. `docs/REFERENCES.md#o-kane-2008`
    /// - Gibson, M. S. (2004). "Understanding the Risk of Synthetic CDOs."
    ///   *Finance and Economics Discussion Series* 2004-36, Federal Reserve Board. `docs/REFERENCES.md#gibson-2004-synthetic-cdos`
    pub fn tranche_loss_statistics(
        &self,
        attach_pct: f64,
        detach_pct: f64,
        pool_notional: f64,
    ) -> Result<TrancheLossStatistics> {
        if !(0.0..=100.0).contains(&attach_pct) || !(0.0..=100.0).contains(&detach_pct) {
            return Err(invalid_input(
                "tranche boundaries must be percentages in [0, 100]",
            ));
        }
        if attach_pct >= detach_pct {
            return Err(invalid_input(format!(
                "tranche attachment must be strictly below detachment, got {attach_pct} >= {detach_pct}"
            )));
        }
        if !pool_notional.is_finite() || pool_notional <= 0.0 {
            return Err(invalid_input(format!(
                "tranche pool_notional must be finite and strictly positive, got {pool_notional}"
            )));
        }

        let attachment = attach_pct / 100.0;
        let detachment = detach_pct / 100.0;
        let width = (detach_pct - attach_pct) / 100.0;
        if width <= 0.0 || attachment >= detachment {
            return Err(invalid_input("tranche boundary fractions must be distinct"));
        }
        let tranche_notional = width * pool_notional;
        if !tranche_notional.is_finite() || tranche_notional <= 0.0 {
            return Err(invalid_input(
                "derived tranche notional must be finite and positive",
            ));
        }
        let mut fractions = Vec::new();
        fractions
            .try_reserve_exact(self.losses.len())
            .map_err(|error| {
                Error::Internal(format!(
                    "could not reserve {} tranche loss fractions: {error}",
                    self.losses.len()
                ))
            })?;
        let mut breached = 0_usize;
        let mut written_down = 0_usize;
        for loss in &self.losses {
            let pool_fraction = loss / pool_notional;
            if pool_fraction > attachment {
                breached += 1;
            }
            if pool_fraction >= detachment {
                written_down += 1;
                fractions.push(1.0);
            } else {
                fractions.push((pool_fraction - attachment).clamp(0.0, width) / width);
            }
        }

        let path_count = self.losses.len() as f64;
        let aggregated = Self::from_losses(fractions, self.confidence)?;
        Ok(TrancheLossStatistics {
            attachment,
            detachment,
            tranche_notional,
            expected_loss_fraction: aggregated.expected_loss,
            expected_loss_amount: aggregated.expected_loss * tranche_notional,
            var_fraction: aggregated.var,
            var_amount: aggregated.var * tranche_notional,
            expected_shortfall_fraction: aggregated.expected_shortfall,
            expected_shortfall_amount: aggregated.expected_shortfall * tranche_notional,
            prob_attachment_breached: breached as f64 / path_count,
            prob_full_writedown: written_down as f64 / path_count,
        })
    }
}

/// Simulate portfolio losses using deterministic path-indexed Philox streams.
///
/// Native builds evaluate paths in parallel; path `i` always uses Philox
/// substream `i`, so output is bit-identical to serial path evaluation.
/// `wasm32` builds use the serial implementation.
///
/// Each path draws the configured Gaussian or Student-t copula, compares latent
/// variables with the exposures' unconditional default-probability thresholds,
/// and sums `notional * lgd` for defaults. Losses, expected loss, VaR, and
/// expected shortfall are therefore in the same scalar currency/unit as the
/// supplied notionals; callers must not mix currencies in one invocation.
/// `config.seed` and path indexing make the result reproducible across native
/// serial and parallel execution for the same inputs.
///
/// With a `recovery` specification, sampled recovery replaces the stored LGD.
/// Systematic recovery uses the raw Gaussian factor at `config.recovery_factor_index`
/// on each path. Student-t mixing scales only the default latent variables.
///
/// # Errors
///
/// Returns an error if the simulation configuration is invalid (including a
/// zero or excessive path count, invalid confidence, or unsupported copula),
/// any exposure has invalid/heterogeneous factor loadings, probability, LGD,
/// notional, or identifier data, the recovery factor index is missing, extraneous,
/// or outside a nonempty portfolio's factor vector, copula thresholds cannot be
/// calculated, allocation fails, or a path loss overflows. No partial loss
/// distribution is returned.
///
/// # Arguments
///
/// * `exposures` - Same-currency credit exposures with default probabilities,
///   LGDs, notionals, and factor loadings used for every simulated path.
/// * `config` - Copula, confidence, path count, random seed, and simulation
///   policy; its seed produces deterministic path-indexed streams.
/// * `recovery` - Optional common recovery specification sampled for each name.
///   Supply the zero-based factor coordinate for stochastic recovery with nonzero
///   systematic loading. `None` uses each exposure's stored `lgd`.
pub fn simulate_portfolio_loss(
    exposures: &[CreditExposure],
    config: &PortfolioLossConfig,
    recovery: Option<&RecoverySpec>,
) -> Result<PortfolioLossResult> {
    let recovery = recovery.map(RecoverySpec::build).transpose()?;
    simulate(exposures, config, recovery.as_ref())
}

fn simulate(
    exposures: &[CreditExposure],
    config: &PortfolioLossConfig,
    recovery: Option<&RecoveryModel>,
) -> Result<PortfolioLossResult> {
    let validated = ValidatedSimulation::new(exposures, config, recovery)?;
    let mut losses = allocate_loss_buffer(config.num_paths)?;
    fill_parallel_losses(&mut losses, &validated, config.seed, recovery)?;
    PortfolioLossResult::from_losses(losses, config.confidence)
}

struct PathScratch {
    factors: Vec<f64>,
    draws: Vec<f64>,
}

impl PathScratch {
    fn for_simulation(sim: &ValidatedSimulation) -> Result<Self> {
        let mut factors = Vec::new();
        factors
            .try_reserve_exact(sim.factor_count)
            .map_err(|error| {
                Error::Internal(format!(
                    "could not reserve {} systematic factors: {error}",
                    sim.factor_count
                ))
            })?;
        factors.resize(sim.factor_count, 0.0);
        let draws_per_name = if sim.has_recovery_dispersion { 2 } else { 1 };
        let draw_count = sim.thresholds.len() * draws_per_name;
        let mut draws = Vec::new();
        draws.try_reserve_exact(draw_count).map_err(|error| {
            Error::Internal(format!(
                "could not reserve {draw_count} portfolio simulation draws: {error}"
            ))
        })?;
        draws.resize(draw_count, 0.0);
        Ok(Self { factors, draws })
    }
}

struct ValidatedSimulation {
    copula: Box<dyn Copula>,
    thresholds: Vec<f64>,
    sqrt_1m_rho: Vec<f64>,
    has_systematic: Vec<bool>,
    notionals: Vec<f64>,
    lgds: Vec<f64>,
    loadings: Vec<f64>,
    factor_count: usize,
    recovery_factor_index: Option<usize>,
    is_student_t: bool,
    has_recovery_dispersion: bool,
}

impl ValidatedSimulation {
    fn new(
        exposures: &[CreditExposure],
        config: &PortfolioLossConfig,
        recovery: Option<&RecoveryModel>,
    ) -> Result<Self> {
        if config.num_paths == 0 {
            return Err(invalid_input("portfolio loss num_paths must be positive"));
        }
        if config.num_paths > MAX_PORTFOLIO_LOSS_PATHS {
            return Err(invalid_input(format!(
                "portfolio loss num_paths must not exceed {MAX_PORTFOLIO_LOSS_PATHS}, got {}",
                config.num_paths
            )));
        }
        finstack_quant_core::validation::validate_f64_open_unit_interval(
            config.confidence,
            "portfolio loss confidence",
        )?;
        let loading_norms = validate_exposures(exposures)?;

        let factor_count = exposures
            .first()
            .map_or(0, |exposure| exposure.factor_loadings.len());
        let has_recovery_dispersion =
            recovery.is_some_and(RecoveryModel::has_idiosyncratic_dispersion);
        let systematic_recovery = matches!(recovery, Some(RecoveryModel::Correlated(model)) if model.uses_systematic_factor());
        match (systematic_recovery, config.recovery_factor_index) {
            (true, None) => {
                return Err(invalid_input(
                    "systematic recovery requires recovery_factor_index",
                ));
            }
            (false, Some(_)) => {
                return Err(invalid_input(
                    "recovery_factor_index requires stochastic recovery with nonzero systematic loading",
                ));
            }
            (true, Some(index)) if !exposures.is_empty() && index >= factor_count => {
                return Err(invalid_input(format!(
                    "recovery_factor_index {index} is outside the {factor_count} systematic factors"
                )));
            }
            _ => {}
        }

        let is_student_t = match &config.copula {
            CopulaSpec::Gaussian => false,
            CopulaSpec::MultiFactor => {
                if !exposures.is_empty() && factor_count != 2 {
                    return Err(invalid_input(format!(
                        "Multi-Factor copula portfolio loss simulation requires 2 factor loadings per exposure, got {factor_count}"
                    )));
                }
                false
            }
            CopulaSpec::StudentT { .. } => true,
            CopulaSpec::RandomFactorLoading { .. } => {
                return Err(invalid_input(
                    "portfolio loss simulation supports Gaussian, Student-t, and Multi-Factor copulas only",
                ));
            }
        };
        let copula = config
            .copula
            .build()
            .map_err(|error| invalid_input(error.to_string()))?;
        let n = exposures.len();
        let mut thresholds = Vec::new();
        thresholds.try_reserve_exact(n).map_err(|error| {
            Error::Internal(format!(
                "could not reserve {n} portfolio default thresholds: {error}"
            ))
        })?;
        let mut sqrt_1m_rho = Vec::new();
        sqrt_1m_rho.try_reserve_exact(n).map_err(|error| {
            Error::Internal(format!(
                "could not reserve {n} portfolio idiosyncratic loadings: {error}"
            ))
        })?;
        let mut has_systematic = Vec::new();
        has_systematic.try_reserve_exact(n).map_err(|error| {
            Error::Internal(format!(
                "could not reserve {n} portfolio systematic flags: {error}"
            ))
        })?;
        let mut notionals = Vec::new();
        notionals.try_reserve_exact(n).map_err(|error| {
            Error::Internal(format!(
                "could not reserve {n} portfolio notionals: {error}"
            ))
        })?;
        let mut lgds = Vec::new();
        lgds.try_reserve_exact(n).map_err(|error| {
            Error::Internal(format!("could not reserve {n} portfolio LGDs: {error}"))
        })?;
        let mut loadings = Vec::new();
        loadings
            .try_reserve_exact(n * factor_count)
            .map_err(|error| {
                Error::Internal(format!(
                    "could not reserve {} portfolio factor loadings: {error}",
                    n * factor_count
                ))
            })?;
        for (exposure, &rho) in exposures.iter().zip(loading_norms.iter()) {
            let threshold = config
                .copula
                .default_threshold(exposure.default_probability)?;
            thresholds.push(threshold);
            sqrt_1m_rho.push((1.0 - rho).sqrt());
            has_systematic.push(rho > 0.0);
            notionals.push(exposure.notional);
            lgds.push(exposure.lgd);
            loadings.extend_from_slice(&exposure.factor_loadings);
        }

        Ok(Self {
            copula,
            thresholds,
            sqrt_1m_rho,
            has_systematic,
            notionals,
            lgds,
            loadings,
            factor_count,
            recovery_factor_index: config.recovery_factor_index,
            is_student_t,
            has_recovery_dispersion,
        })
    }

    fn path_loss(
        &self,
        seed: u64,
        path_index: usize,
        recovery: Option<&RecoveryModel>,
        scratch: &mut PathScratch,
    ) -> Result<f64> {
        let n = self.thresholds.len();
        if n == 0 {
            return Ok(0.0);
        }
        let mut rng = PhiloxRng::with_stream(seed, path_index as u64);
        let sqrt_mixing = if self.is_student_t {
            self.copula.sample_mixing(rng.next_u01())?.sqrt()
        } else {
            1.0
        };
        rng.fill_std_normals(&mut scratch.factors)?;
        let recovery_factor = self
            .recovery_factor_index
            .map_or(0.0, |index| scratch.factors[index]);
        rng.fill_std_normals(&mut scratch.draws)?;

        let factors = &scratch.factors;
        let draws_per_name = if self.has_recovery_dispersion { 2 } else { 1 };
        let mut total_loss = 0.0;
        let factor_count = self.factor_count;

        for i in 0..n {
            let systematic = if !self.has_systematic[i] {
                0.0
            } else if factor_count == 1 {
                self.loadings[i] * factors[0]
            } else if factor_count == 2 {
                let base = 2 * i;
                self.loadings[base] * factors[0] + self.loadings[base + 1] * factors[1]
            } else {
                let row = &self.loadings[i * factor_count..(i + 1) * factor_count];
                let mut dot = NeumaierAccumulator::new();
                for (&loading, &factor) in row.iter().zip(factors.iter()) {
                    dot.add(loading * factor)?;
                }
                dot.get_total()?
            };
            let eps = scratch.draws[i * draws_per_name];
            let gaussian_part = systematic + self.sqrt_1m_rho[i] * eps;
            let latent = if self.is_student_t {
                gaussian_part / sqrt_mixing
            } else {
                gaussian_part
            };
            if !latent.is_finite() {
                return Err(invalid_input(
                    "portfolio copula produced a non-finite latent default variable",
                ));
            }
            if latent <= self.thresholds[i] {
                let lgd = if let Some(model) = recovery {
                    let rec_eps = if self.has_recovery_dispersion {
                        scratch.draws[i * 2 + 1]
                    } else {
                        0.0
                    };
                    1.0 - model.sample_recovery(recovery_factor, rec_eps)?
                } else {
                    self.lgds[i]
                };
                let contribution = self.notionals[i] * lgd;
                let next_loss = total_loss + contribution;
                if !contribution.is_finite() || !next_loss.is_finite() {
                    return Err(invalid_input(
                        "portfolio path loss overflowed finite f64 range",
                    ));
                }
                total_loss = next_loss;
            }
        }
        Ok(total_loss)
    }
}

fn validate_exposures(exposures: &[CreditExposure]) -> Result<Vec<f64>> {
    let factor_count = exposures
        .first()
        .map_or(0, |exposure| exposure.factor_loadings.len());
    let mut loading_norms = Vec::new();
    loading_norms
        .try_reserve_exact(exposures.len())
        .map_err(|error| {
            Error::Internal(format!(
                "could not reserve {} factor-loading norms: {error}",
                exposures.len()
            ))
        })?;
    let mut seen_ids = HashSet::new();
    seen_ids.try_reserve(exposures.len()).map_err(|error| {
        Error::Internal(format!(
            "could not reserve {} credit exposure identifiers: {error}",
            exposures.len()
        ))
    })?;
    for exposure in exposures {
        if exposure.id.trim().is_empty() {
            return Err(invalid_input("credit exposure id must not be empty"));
        }
        let trimmed_id = exposure.id.trim();
        if !seen_ids.insert(trimmed_id) {
            return Err(invalid_input(format!(
                "duplicate credit exposure id after trimming: '{trimmed_id}'"
            )));
        }
        validate_f64_non_negative(exposure.notional, "notional")?;
        validate_f64_unit_interval(exposure.default_probability, "default_probability")?;
        validate_f64_unit_interval(exposure.lgd, "lgd")?;
        if exposure.factor_loadings.is_empty() {
            return Err(invalid_input(format!(
                "credit exposure '{}' must have at least one factor loading",
                exposure.id
            )));
        }
        if exposure.factor_loadings.len() != factor_count {
            return Err(invalid_input(format!(
                "credit exposure '{}' has {} factor loadings; expected {factor_count}",
                exposure.id,
                exposure.factor_loadings.len()
            )));
        }
        if exposure
            .factor_loadings
            .iter()
            .any(|loading| !loading.is_finite())
        {
            return Err(invalid_input(format!(
                "credit exposure '{}' factor loadings must be finite",
                exposure.id
            )));
        }
        let mut squared_norm_sum = NeumaierAccumulator::new();
        for loading in &exposure.factor_loadings {
            squared_norm_sum.add(loading * loading).map_err(|_| {
                invalid_input(format!(
                    "credit exposure '{}' squared factor-loading norm must be finite",
                    exposure.id
                ))
            })?;
        }
        let squared_norm = squared_norm_sum.get_total().map_err(|_| {
            invalid_input(format!(
                "credit exposure '{}' squared factor-loading norm must be finite",
                exposure.id
            ))
        })?;
        let tolerance = FACTOR_NORM_REL_TOLERANCE * squared_norm.abs().max(1.0);
        if !squared_norm.is_finite() || squared_norm > 1.0 + tolerance {
            return Err(invalid_input(format!(
                "credit exposure '{}' squared factor-loading norm must be at most 1, got {squared_norm}",
                exposure.id
            )));
        }
        loading_norms.push(squared_norm.clamp(0.0, 1.0));
    }
    Ok(loading_norms)
}

fn scaled_mean(values: &[f64], statistic: &str) -> Result<f64> {
    let scale = values.iter().copied().fold(0.0, f64::max);
    if scale == 0.0 {
        return Ok(0.0);
    }

    let mut scaled_total = NeumaierAccumulator::new();
    for value in values {
        scaled_total.add(*value / scale)?;
    }
    let mean = scale * (scaled_total.get_total()? / values.len() as f64);
    if mean.is_finite() {
        Ok(mean)
    } else {
        Err(invalid_input(format!(
            "portfolio loss {statistic} must be finite"
        )))
    }
}

fn allocate_loss_buffer(num_paths: usize) -> Result<Vec<f64>> {
    let mut losses = Vec::new();
    losses.try_reserve_exact(num_paths).map_err(|error| {
        Error::Internal(format!(
            "could not reserve {num_paths} portfolio loss paths: {error}"
        ))
    })?;
    losses.resize(num_paths, 0.0);
    Ok(losses)
}

#[cfg(not(target_arch = "wasm32"))]
fn fill_parallel_losses(
    losses: &mut [f64],
    validated: &ValidatedSimulation,
    seed: u64,
    recovery: Option<&RecoveryModel>,
) -> Result<()> {
    use rayon::prelude::*;
    // Every path runs; when several fail, the lowest `path_index` wins, so the
    // error matches the serial (wasm32) loop on every thread count.
    let first_error = losses
        .par_iter_mut()
        .enumerate()
        .map_init(
            || PathScratch::for_simulation(validated),
            |scratch, (path_index, loss)| {
                let scratch = match scratch {
                    Ok(scratch) => scratch,
                    Err(error) => return Some((path_index, error.clone())),
                };
                match validated.path_loss(seed, path_index, recovery, scratch) {
                    Ok(value) => {
                        *loss = value;
                        None
                    }
                    Err(error) => Some((path_index, error)),
                }
            },
        )
        .flatten()
        .min_by_key(|(path_index, _)| *path_index);
    match first_error {
        Some((_, error)) => Err(error),
        None => Ok(()),
    }
}

#[cfg(target_arch = "wasm32")]
fn fill_parallel_losses(
    losses: &mut [f64],
    validated: &ValidatedSimulation,
    seed: u64,
    recovery: Option<&RecoveryModel>,
) -> Result<()> {
    let mut scratch = PathScratch::for_simulation(validated)?;
    for (path_index, loss) in losses.iter_mut().enumerate() {
        *loss = validated.path_loss(seed, path_index, recovery, &mut scratch)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::correlation::CopulaSpec;

    fn simulate_portfolio_loss_serial(
        exposures: &[CreditExposure],
        config: &PortfolioLossConfig,
    ) -> Result<PortfolioLossResult> {
        let validated = ValidatedSimulation::new(exposures, config, None)?;
        let mut scratch = PathScratch::for_simulation(&validated)?;
        let mut losses = allocate_loss_buffer(config.num_paths)?;
        for (path_index, loss) in losses.iter_mut().enumerate() {
            *loss = validated.path_loss(config.seed, path_index, None, &mut scratch)?;
        }
        PortfolioLossResult::from_losses(losses, config.confidence)
    }

    #[test]
    fn parallel_fill_reports_the_lowest_failing_path() {
        let simulate_path = |path_index: usize| {
            if path_index % 13 == 9 {
                Err(invalid_input(format!("path {path_index} failed")))
            } else {
                Ok(path_index as f64)
            }
        };
        #[cfg(not(target_arch = "wasm32"))]
        let collect_lowest = |losses: &mut [f64]| -> Result<()> {
            use rayon::prelude::*;
            let first_error = losses
                .par_iter_mut()
                .enumerate()
                .filter_map(|(path_index, loss)| match simulate_path(path_index) {
                    Ok(value) => {
                        *loss = value;
                        None
                    }
                    Err(error) => Some((path_index, error)),
                })
                .min_by_key(|(path_index, _)| *path_index);
            match first_error {
                Some((_, error)) => Err(error),
                None => Ok(()),
            }
        };
        #[cfg(target_arch = "wasm32")]
        let collect_lowest = |losses: &mut [f64]| -> Result<()> {
            for (path_index, loss) in losses.iter_mut().enumerate() {
                *loss = simulate_path(path_index)?;
            }
            Ok(())
        };
        for _ in 0..30 {
            let mut losses = allocate_loss_buffer(4_096).expect("buffer");
            let error = collect_lowest(&mut losses).expect_err("several paths fail");
            assert_eq!(
                error.to_string(),
                invalid_input("path 9 failed").to_string()
            );
        }
    }

    #[test]
    fn parallel_and_serial_path_indexed_streams_are_bit_identical() {
        let exposures = [
            CreditExposure {
                id: "a".to_string(),
                notional: 100.0,
                default_probability: 0.02,
                lgd: 0.6,
                factor_loadings: vec![0.35, 0.10],
            },
            CreditExposure {
                id: "b".to_string(),
                notional: 80.0,
                default_probability: 0.08,
                lgd: 0.5,
                factor_loadings: vec![0.20, 0.25],
            },
            CreditExposure {
                id: "c".to_string(),
                notional: 120.0,
                default_probability: 0.04,
                lgd: 0.7,
                factor_loadings: vec![0.30, -0.15],
            },
        ];
        let config = PortfolioLossConfig {
            num_paths: 4_096,
            seed: 42,
            confidence: 0.99,
            copula: CopulaSpec::student_t(6.0).expect("valid t copula"),
            recovery_factor_index: None,
        };

        let parallel = simulate_portfolio_loss(&exposures, &config, None).expect("parallel");
        let serial = simulate_portfolio_loss_serial(&exposures, &config).expect("serial");
        assert_eq!(parallel, serial);
    }
}
