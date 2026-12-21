//! Deterministic finite-pool credit-loss simulation.
//!
//! Losses are positive amounts:
//! `loss = Σ 1{default_i} × notional_i × LGD_i`.
//! VaR uses the nearest-rank empirical loss quantile at `confidence`, with
//! index `ceil(confidence × num_paths) - 1`. Expected shortfall averages the
//! worst `1 - confidence` mass with fractional weight at the boundary.

use std::collections::HashSet;

use super::{Copula, CopulaSpec, RecoveryModel, RecoverySpec};
use crate::invalid_input;
use crate::monte_carlo::rng::philox::PhiloxRng;
use crate::monte_carlo::seed::derive_stream_id;
use crate::monte_carlo::traits::RandomStream;
use finstack_quant_core::math::stats::exact::{rational, rational_sqrt, rational_to_f64, sum};
use finstack_quant_core::math::stats::split_dyadic_product;
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::types::TrancheInterval;
use finstack_quant_core::validation::{validate_f64_non_negative, validate_f64_unit_interval};
use finstack_quant_core::{Error, Result};
use num_rational::BigRational;
use num_traits::{One, Signed, ToPrimitive, Zero};

/// Maximum number of paths accepted by the portfolio-loss simulation.
///
/// One million paths provides ample precision for interactive Python and
/// library workflows while bounding the loss distribution and its sorting
/// workspace to roughly 16 MiB of raw `f64` storage.
pub const MAX_PORTFOLIO_LOSS_PATHS: usize = 1_000_000;

/// One name in a finite credit portfolio.
#[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct CreditExposure {
    /// Unique, nonempty literal UTF-8 identifier without leading or trailing whitespace.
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

impl CreditExposure {
    /// One name loading on a single common factor with a given asset correlation.
    ///
    /// In the one-factor model a name's credit quality is
    /// `sqrt(ρ) Z + sqrt(1 - ρ) ε`, so any two names built with the same `ρ`
    /// have asset correlation `ρ`. The single factor loading is `sqrt(ρ)`.
    ///
    /// # Arguments
    ///
    /// * `id` - Unique, nonempty identifier without surrounding whitespace; the
    ///   simulator keys the name's default and recovery streams on it.
    /// * `notional` - Non-negative exposure at default, in the portfolio's loss
    ///   currency.
    /// * `default_probability` - Unconditional default probability over the
    ///   simulation horizon, a decimal in `[0, 1]`.
    /// * `lgd` - Loss given default, a decimal fraction in `[0, 1]`.
    /// * `asset_correlation` - Pairwise asset correlation `ρ` with every other
    ///   name on the same factor, a decimal in `[0, 1]`.
    ///
    /// # Errors
    ///
    /// Returns a validation error when `asset_correlation` is not finite or lies
    /// outside `[0, 1]`. The other inputs are checked by the simulator, as for a
    /// struct built field by field.
    pub fn one_factor(
        id: impl Into<String>,
        notional: f64,
        default_probability: f64,
        lgd: f64,
        asset_correlation: f64,
    ) -> Result<Self> {
        validate_f64_unit_interval(asset_correlation, "asset_correlation")?;
        Ok(Self {
            id: id.into(),
            notional,
            default_probability,
            lgd,
            factor_loadings: vec![asset_correlation.sqrt()],
        })
    }
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(remote = "CreditExposure", deny_unknown_fields)]
struct CreditExposureWire {
    id: String,
    notional: f64,
    default_probability: f64,
    lgd: f64,
    factor_loadings: Vec<f64>,
}

crate::credit::input::finite_credit_input!(
    CreditExposure,
    CreditExposureWire,
    [notional, default_probability, lgd],
    factor_loadings
);

/// Portfolio credit-loss simulation settings.
#[derive(Debug, Clone, PartialEq, schemars::JsonSchema)]
#[schemars(deny_unknown_fields)]
pub struct PortfolioLossConfig {
    /// Number of simulated paths in `1..=MAX_PORTFOLIO_LOSS_PATHS`.
    pub num_paths: usize,
    /// Root seed for path-indexed Philox streams.
    #[schemars(with = "finstack_quant_core::wire::SeedWire")]
    pub seed: u64,
    /// Loss-positive VaR and expected-shortfall confidence in `(0, 1)`.
    pub confidence: f64,
    /// Gaussian or Student-t copula specification.
    pub copula: CopulaSpec,
    /// Zero-based coordinate in the unscaled common Gaussian vector for stochastic
    /// recovery with nonzero systematic loading. All other severities omit it.
    #[schemars(skip_serializing_if = "Option::is_none")]
    pub recovery_factor_index: Option<usize>,
}

#[derive(serde::Serialize, serde::Deserialize)]
#[serde(remote = "PortfolioLossConfig", deny_unknown_fields)]
struct PortfolioLossConfigWire {
    num_paths: usize,
    #[serde(with = "finstack_quant_core::wire::seed")]
    seed: u64,
    confidence: f64,
    copula: CopulaSpec,
    #[serde(skip_serializing_if = "Option::is_none")]
    recovery_factor_index: Option<usize>,
}

crate::credit::input::finite_credit_input!(
    PortfolioLossConfig,
    PortfolioLossConfigWire,
    [confidence]
);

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
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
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
#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[schemars(rename = "PortfolioLossResult")]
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
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
pub struct TrancheLossStatistics {
    /// Tranche attachment point as a fraction of pool notional, in `[0, 1)`.
    pub attachment: f64,
    /// Tranche detachment point as a fraction of pool notional, in `(0, 1]`.
    pub detachment: f64,
    /// Original pool amount times the exact percentage-point width divided by 100.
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
    /// Share of paths whose loss strictly exceeds the exact attachment amount.
    pub prob_attachment_breached: f64,
    /// Share of paths whose loss reaches or exceeds the exact detachment amount.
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
    /// Returns an error for an empty or oversized distribution, a non-finite
    /// or negative loss, confidence outside `(0, 1)`, or an unrepresentable result.
    ///
    /// # Arguments
    ///
    /// * `losses` - One to [`MAX_PORTFOLIO_LOSS_PATHS`] loss observations in
    ///   portfolio-value units, retained in input order with signed zeros normalized.
    /// * `confidence` - Confidence in `(0, 1)`, for example 0.99 for 99% VaR.
    ///   VaR rank and ES boundary weight use the exact represented binary64
    ///   confidence. ES averages the worst `1 - confidence` probability mass, with fractional
    ///   weight on the boundary observation when necessary.
    pub fn from_losses(mut losses: Vec<f64>, confidence: f64) -> Result<Self> {
        for loss in &mut losses {
            if *loss == 0.0 {
                *loss = 0.0;
            }
        }
        let sorted = sorted_losses(&losses, confidence)?;
        let tail = EmpiricalTail::new(sorted.len(), confidence)?;
        let expected_loss = rational_to_f64(&(sum(&sorted)? / rational(sorted.len() as f64)?))?;
        let var = sorted[tail.rank - 1];
        let expected_shortfall =
            rational_to_f64(&tail.mean(sum(&sorted[tail.rank..])?, &rational(var)?))?;

        Ok(Self {
            losses,
            expected_loss,
            var,
            expected_shortfall,
            confidence,
        })
    }

    /// Allocate portfolio losses to a static tranche and summarize at this
    /// result's confidence using the portfolio's nearest-rank VaR and weighted ES.
    ///
    /// A 0–3% equity tranche takes `(0.0, 3.0)` and returns attachment and
    /// detachment fractions `(0.0, 0.03)`. For each loss `L`, the tranche
    /// absorbs `clamp(L - A, 0, D - A)` in amount units. The exact thresholds
    /// are `A = pool_notional * attach_pct / 100` and
    /// `D = pool_notional * detach_pct / 100`. A breach requires `L > A`
    /// and a full writedown requires `L >= D`, even if a displayed fraction
    /// rounds to zero or one.
    ///
    /// # Errors
    ///
    /// Returns a validation error for invalid or indistinguishable boundaries,
    /// an invalid pool or sample, or any loss outside `[0, pool_notional]`.
    /// Returns a computation error when a nonzero output is unrepresentable
    /// or the sorting workspace cannot be allocated.
    ///
    /// # Arguments
    ///
    /// * `attach_pct` - Lower boundary in percentage points of original pool
    ///   notional in `[0, 100)`. Junior tranches absorb losses up to this point.
    /// * `detach_pct` - Upper boundary in percentage points, strictly above
    ///   `attach_pct` and at most 100. Losses above this point are senior.
    /// * `pool_notional` - Finite positive original pool amount in the same
    ///   unit as every loss in this sample.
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
        let interval = TrancheInterval::from_percent(attach_pct, detach_pct)?;
        if !pool_notional.is_finite() || pool_notional <= 0.0 {
            return Err(invalid_input(format!(
                "tranche pool_notional must be finite and strictly positive, got {pool_notional}"
            )));
        }
        let sorted = sorted_losses(&self.losses, self.confidence)?;
        let n = sorted.len();
        if sorted[n - 1] > pool_notional {
            return Err(invalid_input(
                "portfolio loss exceeds the supplied pool notional",
            ));
        }

        let point = rational(pool_notional)? / rational(100.0)?;
        let lower = &point * rational(interval.attachment_pct())?;
        let upper = &point * rational(interval.detachment_pct())?;
        let width = &upper - &lower;
        let tranche_notional = rational_to_f64(&width)?;

        // The payoff is monotone. Between these two cuts the tranche pays
        // L - A, so one exact slice sum suffices for any set of whole paths.
        let first_loss = first_tranche_hit(&sorted, &lower, false)?;
        let first_full = first_tranche_hit(&sorted, &upper, true)?;
        let sum_from = |start: usize| -> Result<BigRational> {
            let partial = &sorted[start.clamp(first_loss, first_full)..first_full];
            let full_count = n - start.max(first_full);
            Ok(sum(partial)? - &lower * rational(partial.len() as f64)?
                + &width * rational(full_count as f64)?)
        };
        let payoff = |index: usize| -> Result<BigRational> {
            Ok((rational(sorted[index])? - &lower).clamp(BigRational::zero(), width.clone()))
        };
        let mean = sum_from(0)? / rational(n as f64)?;
        let tail = EmpiricalTail::new(n, self.confidence)?;
        let var = payoff(tail.rank - 1)?;
        let es = tail.mean(sum_from(tail.rank)?, &var);

        Ok(TrancheLossStatistics {
            attachment: interval.attachment(),
            detachment: interval.detachment(),
            tranche_notional,
            expected_loss_fraction: rational_to_f64(&(&mean / &width))?,
            expected_loss_amount: rational_to_f64(&mean)?,
            var_fraction: rational_to_f64(&(&var / &width))?,
            var_amount: rational_to_f64(&var)?,
            expected_shortfall_fraction: rational_to_f64(&(&es / &width))?,
            expected_shortfall_amount: rational_to_f64(&es)?,
            prob_attachment_breached: (n - first_loss) as f64 / n as f64,
            prob_full_writedown: (n - first_full) as f64 / n as f64,
        })
    }
}

// Only a loss equal to the rounded threshold needs an exact comparison.
// This also handles a positive attachment smaller than one binary64 unit.
fn first_tranche_hit(sorted: &[f64], threshold: &BigRational, inclusive: bool) -> Result<usize> {
    let rounded = threshold
        .to_f64()
        .ok_or_else(|| Error::Internal("tranche amount boundary is out of range".into()))?;
    let at_boundary = rational(rounded)?;
    let hits = if inclusive {
        &at_boundary >= threshold
    } else {
        &at_boundary > threshold
    };
    Ok(if hits {
        sorted.partition_point(|&loss| loss < rounded)
    } else {
        sorted.partition_point(|&loss| loss <= rounded)
    })
}

// The inverse empirical CDF and the ES boundary must use the same
// unrounded product. For example, binary64 0.9 times 10 is just above 9.
struct EmpiricalTail {
    rank: usize,
    boundary_weight: BigRational,
    mass: BigRational,
}

impl EmpiricalTail {
    fn new(n: usize, confidence: f64) -> Result<Self> {
        let split = split_dyadic_product(n, confidence)?;
        let frac = split.fraction_rational();
        let cut = split.mass_rational();
        let rank = split
            .whole
            .checked_add(usize::from(split.frac_num > 0))
            .ok_or_else(|| Error::Internal("portfolio loss rank is out of range".into()))?;
        let boundary_weight = if split.frac_num == 0 {
            BigRational::zero()
        } else {
            BigRational::one() - frac
        };
        let count = BigRational::from_integer((n as u128).into());
        Ok(Self {
            rank,
            boundary_weight,
            mass: count - cut,
        })
    }

    fn mean(&self, whole_sum: BigRational, var: &BigRational) -> BigRational {
        (whole_sum + &self.boundary_weight * var) / &self.mass
    }
}

fn sorted_losses(losses: &[f64], confidence: f64) -> Result<Vec<f64>> {
    finstack_quant_core::validation::validate_f64_open_unit_interval(
        confidence,
        "portfolio loss confidence",
    )?;
    if losses.len() > MAX_PORTFOLIO_LOSS_PATHS {
        return Err(invalid_input(format!(
            "portfolio loss sample must not exceed {MAX_PORTFOLIO_LOSS_PATHS} losses"
        )));
    }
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
    let mut sorted = Vec::new();
    sorted.try_reserve_exact(losses.len()).map_err(|error| {
        Error::Internal(format!(
            "could not reserve {} losses for tail-statistic sorting: {error}",
            losses.len()
        ))
    })?;
    sorted.extend_from_slice(losses);
    sorted.sort_unstable_by(f64::total_cmp);
    Ok(sorted)
}

/// Simulate portfolio losses using deterministic path-indexed Philox streams.
///
/// Each draw uses block `i` for path `i` in a separate Philox stream per
/// role and literal exposure ID or factor coordinate. Changing recovery or
/// roster order leaves surviving names’ default draws unchanged. Losses
/// accumulate in UTF-8 identifier order on both parallel and serial targets.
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
/// calculated, stream addresses collide, allocation fails, or a positive loss
/// cannot be represented as a finite positive amount. No partial loss
/// distribution is returned.
///
/// # Arguments
///
/// * `exposures` - Same-currency credit exposures with default probabilities,
///   LGDs, notionals, and factor loadings used for every simulated path.
///   For each name, the exact sum of the squared binary64 loadings must be
///   at most one. A unit norm leaves no idiosyncratic default shock.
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

const DEFAULT_ROLE: &str = "portfolio-loss/v1/idiosyncratic-default";
const RECOVERY_ROLE: &str = "portfolio-loss/v1/idiosyncratic-recovery";

fn path_stream(seed: u64, stream: u64, path_index: usize) -> PhiloxRng {
    PhiloxRng::with_stream_u01_offset(seed, stream, 2 * path_index as u64)
}

struct PreparedName<'a> {
    exposure: &'a CreditExposure,
    threshold: f64,
    residual_loading: f64,
    default_stream: u64,
    recovery_stream: u64,
}

struct ValidatedSimulation<'a> {
    names: Vec<PreparedName<'a>>,
    mixing: Option<Box<dyn Copula>>,
    mixing_stream: u64,
    factor_streams: Vec<u64>,
    recovery_factor_index: Option<usize>,
}

impl<'a> ValidatedSimulation<'a> {
    fn new(
        exposures: &'a [CreditExposure],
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

        let factor_count = exposures
            .first()
            .map_or(0, |exposure| exposure.factor_loadings.len());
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

        let mixing = match config.copula {
            CopulaSpec::Gaussian => None,
            CopulaSpec::StudentT { .. } => Some(config.copula.build()?),
            _ => {
                return Err(invalid_input(
                    "portfolio loss simulation supports Gaussian and Student-t copulas only",
                ));
            }
        };
        let mut names = Vec::new();
        names.try_reserve_exact(exposures.len()).map_err(|error| {
            Error::Internal(format!("could not reserve portfolio names: {error}"))
        })?;
        for exposure in exposures {
            let residual_loading = validate_exposure(exposure, factor_count)?;
            names.push(PreparedName {
                exposure,
                threshold: config
                    .copula
                    .default_threshold(exposure.default_probability)?,
                residual_loading,
                default_stream: derive_stream_id(&exposure.id, DEFAULT_ROLE),
                recovery_stream: derive_stream_id(&exposure.id, RECOVERY_ROLE),
            });
        }
        names.sort_unstable_by(|a, b| a.exposure.id.cmp(&b.exposure.id));
        for pair in names.windows(2) {
            if pair[0].exposure.id == pair[1].exposure.id {
                return Err(invalid_input(format!(
                    "duplicate credit exposure id: '{}'",
                    pair[0].exposure.id
                )));
            }
        }

        // Reserve all roles, even when an endpoint or constant recovery
        // will not draw, so collisions never depend on severity selection.
        let mixing_stream = derive_stream_id("", "portfolio-loss/v1/shared-mixing");
        let mut factor_streams = Vec::new();
        factor_streams
            .try_reserve_exact(factor_count)
            .map_err(|error| {
                Error::Internal(format!("could not reserve portfolio factors: {error}"))
            })?;
        for index in 0..factor_count {
            factor_streams.push(derive_stream_id(
                &index.to_string(),
                "portfolio-loss/v1/systematic-factor",
            ));
        }
        let streams = std::iter::once(mixing_stream)
            .chain(factor_streams.iter().copied())
            .chain(
                names
                    .iter()
                    .flat_map(|name| [name.default_stream, name.recovery_stream]),
            );
        let mut seen = HashSet::new();
        seen.try_reserve(1 + factor_count + 2 * names.len())
            .map_err(|error| {
                Error::Internal(format!(
                    "could not reserve portfolio stream addresses: {error}"
                ))
            })?;
        for stream in streams {
            if !seen.insert(stream) {
                return Err(invalid_input("portfolio loss Philox stream collision"));
            }
        }
        Ok(Self {
            names,
            mixing,
            mixing_stream,
            factor_streams,
            recovery_factor_index: config.recovery_factor_index,
        })
    }

    fn path_loss(
        &self,
        seed: u64,
        path_index: usize,
        recovery: Option<&RecoveryModel>,
        factors: &mut [f64],
    ) -> Result<f64> {
        if self.names.is_empty() {
            return Ok(0.0);
        }
        let draw = |id| path_stream(seed, id, path_index);
        let sqrt_mixing = if let Some(copula) = &self.mixing {
            copula
                .sample_mixing(draw(self.mixing_stream).next_u01())?
                .sqrt()
        } else {
            1.0
        };
        if !sqrt_mixing.is_finite() || sqrt_mixing <= 0.0 {
            return Err(invalid_input(format!(
                "invalid portfolio mixing at path {path_index}"
            )));
        }
        for (z, &stream) in factors.iter_mut().zip(&self.factor_streams) {
            *z = draw(stream).next_std_normal()?;
        }
        let recovery_factor = self
            .recovery_factor_index
            .map_or(0.0, |index| factors[index]);
        let overflow = |_| {
            invalid_input(format!(
                "portfolio path loss overflowed finite f64 range at path {path_index}"
            ))
        };
        let mut total = NeumaierAccumulator::new();
        for name in &self.names {
            let exposure = name.exposure;
            if exposure.default_probability == 0.0 || exposure.notional == 0.0 {
                continue;
            }
            if exposure.default_probability < 1.0 {
                let mut latent = NeumaierAccumulator::new();
                for (&loading, &z) in exposure.factor_loadings.iter().zip(factors.iter()) {
                    latent.add(loading * z)?;
                }
                if name.residual_loading != 0.0 {
                    latent.add(
                        name.residual_loading * draw(name.default_stream).next_std_normal()?,
                    )?;
                }
                if latent.get_total()? > name.threshold * sqrt_mixing {
                    continue;
                }
            }
            let amount = match recovery {
                Some(RecoveryModel::Correlated(model)) => {
                    let residual = if model.has_idiosyncratic_dispersion() {
                        draw(name.recovery_stream).next_std_normal()?
                    } else {
                        0.0
                    };
                    model.sample_loss_amount(exposure.notional, recovery_factor, residual)
                }
                Some(RecoveryModel::Constant(model)) => {
                    super::recovery::fixed_loss_amount(exposure.notional, model.lgd())
                }
                None => super::recovery::fixed_loss_amount(exposure.notional, exposure.lgd),
            }
            .map_err(|error| {
                invalid_input(format!(
                    "portfolio loss for '{}' at path {path_index}: {error}",
                    exposure.id
                ))
            })?;
            total.add(amount).map_err(overflow)?;
        }
        total.get_total().map_err(overflow)
    }
}

fn validate_exposure(exposure: &CreditExposure, factor_count: usize) -> Result<f64> {
    if exposure.id.is_empty() || exposure.id.trim() != exposure.id {
        return Err(invalid_input(
            "credit exposure id must be nonempty and already trimmed",
        ));
    }
    validate_f64_non_negative(exposure.notional, "notional")?;
    validate_f64_unit_interval(exposure.default_probability, "default_probability")?;
    validate_f64_unit_interval(exposure.lgd, "lgd")?;
    if factor_count == 0 || exposure.factor_loadings.len() != factor_count {
        return Err(invalid_input(format!(
            "credit exposure '{}' requires a common positive factor loading dimension",
            exposure.id
        )));
    }
    // Compute once per name. Rounding the squares or their sum can both
    // admit an over-unit vector and erase a positive residual at the boundary.
    let mut residual_variance = BigRational::one();
    for &loading in &exposure.factor_loadings {
        let beta = rational(loading)?;
        residual_variance -= &beta * &beta;
        if residual_variance.is_negative() {
            return Err(invalid_input(format!(
                "credit exposure '{}' squared factor-loading norm must be at most 1",
                exposure.id
            )));
        }
    }
    rational_sqrt(&residual_variance)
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
    validated: &ValidatedSimulation<'_>,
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
            || allocate_loss_buffer(validated.factor_streams.len()),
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
    validated: &ValidatedSimulation<'_>,
    seed: u64,
    recovery: Option<&RecoveryModel>,
) -> Result<()> {
    let mut scratch = allocate_loss_buffer(validated.factor_streams.len())?;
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
        let mut scratch = allocate_loss_buffer(validated.factor_streams.len())?;
        let mut losses = allocate_loss_buffer(config.num_paths)?;
        for (path_index, loss) in losses.iter_mut().enumerate() {
            *loss = validated.path_loss(config.seed, path_index, None, &mut scratch)?;
        }
        PortfolioLossResult::from_losses(losses, config.confidence)
    }

    #[test]
    fn loading_complement_survives_a_squared_norm_that_rounds_to_one() {
        let mut name = CreditExposure {
            id: "unit".to_owned(),
            notional: 1.0,
            default_probability: 0.5,
            lgd: 1.0,
            factor_loadings: vec![0.5; 4],
        };
        assert_eq!(validate_exposure(&name, 4).unwrap(), 0.0);
        name.factor_loadings[0] = 0.5_f64.next_down();
        // (0.5 - 2^-54)^2 + 3/4 leaves 2^-54 - 2^-108 for the residual.
        assert_eq!(validate_exposure(&name, 4).unwrap(), 2.0_f64.powi(-27));
    }

    #[test]
    fn name_and_role_select_the_reference_philox_block() {
        for (role, id, u, normal) in [
            (
                DEFAULT_ROLE,
                0x7fa8_cd3f_945e_ce29,
                0.19450789231914112,
                -0.42808899914695414,
            ),
            (
                RECOVERY_ROLE,
                0x2f05_21a1_80c4_2bab,
                0.3224530722421094,
                0.16367000863808448,
            ),
        ] {
            assert_eq!(derive_stream_id("A", role), id);
            assert_eq!(path_stream(42, id, 1).next_u01(), u);
            assert!((path_stream(42, id, 1).next_std_normal().unwrap() - normal).abs() < 1e-14);
        }
    }

    #[test]
    fn parallel_fill_reports_the_lowest_failing_path() {
        // Find the first joint default at unit notional. With maximal
        // notionals the same paths, and only those paths, must overflow.
        let name = |id: &str| CreditExposure {
            id: id.to_owned(),
            notional: 1.0,
            default_probability: 0.25,
            lgd: 1.0,
            factor_loadings: vec![0.0],
        };
        let mut exposures = [name("a"), name("b")];
        let config = PortfolioLossConfig {
            num_paths: 4096,
            seed: 42,
            confidence: 0.99,
            copula: CopulaSpec::Gaussian,
            recovery_factor_index: None,
        };
        let reference = simulate_portfolio_loss_serial(&exposures, &config).expect("unit losses");
        let mut joint_defaults = reference
            .losses
            .iter()
            .enumerate()
            .filter(|(_, loss)| **loss > 1.0);
        let (first, _) = joint_defaults.next().expect("first joint default");
        assert!(joint_defaults.next().is_some());
        for exposure in &mut exposures {
            exposure.notional = f64::MAX;
        }
        let check = || {
            let error = simulate_portfolio_loss(&exposures, &config, None)
                .expect_err("joint defaults overflow");
            assert_eq!(
                error.to_string(),
                invalid_input(format!(
                    "portfolio path loss overflowed finite f64 range at path {first}"
                ))
                .to_string()
            );
        };
        #[cfg(not(target_arch = "wasm32"))]
        for threads in [1, 2, 4] {
            rayon::ThreadPoolBuilder::new()
                .num_threads(threads)
                .build()
                .expect("test thread pool")
                .install(check);
        }
        #[cfg(target_arch = "wasm32")]
        check();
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

    #[test]
    fn loss_var_and_es_preserve_upper_nearest_rank_and_binary64_boundaries() {
        let res = PortfolioLossResult::from_losses(vec![0.0, 0.0, 10.0, 20.0], 0.75).unwrap();
        assert_eq!(res.var, 10.0);
        assert_eq!(res.expected_shortfall, 20.0);

        // 10 * 0.9_f64 is just above 9, so ceil selects rank 10 (max loss),
        // while 10 * 0.9_f64.next_down() < 9 selects rank 9.
        let ten: Vec<f64> = (1..=10).map(f64::from).collect();
        let exact = PortfolioLossResult::from_losses(ten.clone(), 0.9).unwrap();
        assert_eq!(exact.var, 10.0);
        let up = PortfolioLossResult::from_losses(ten.clone(), 0.9_f64.next_up()).unwrap();
        assert_eq!(up.var, 10.0);
        let down = PortfolioLossResult::from_losses(ten, 0.9_f64.next_down()).unwrap();
        assert_eq!(down.var, 9.0);
    }
}
