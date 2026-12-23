//! Calibration reporting and diagnostics.

use crate::constants::RESIDUAL_PENALTY_ABS_MIN;
use crate::solver::SolverConfig;
use finstack_quant_core::config::ResultsMeta;
use finstack_quant_core::explain::ExplanationTrace;
use finstack_quant_core::math::solver_multi::FiniteDiffError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Numerical procedure that produced a [`CalibrationReport`].
///
/// The wire form is the snake_case variant name (for example
/// `"sequential_bootstrap"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum SolverMethod {
    /// Knots solved one at a time in maturity order, each by a bracketed
    /// one-dimensional root find on its own quote (curve bootstraps and the
    /// piecewise Hull-White volatility bootstrap).
    SequentialBootstrap,
    /// All parameters solved simultaneously by weighted Levenberg-Marquardt
    /// least squares over every quote.
    GlobalFitLmWeightedLsq,
    /// One independent least-squares smile fit per expiry (or per
    /// expiry/tenor bucket), as used by the SABR and SVI surface calibrators.
    PerSliceLeastSquares,
    /// A single scalar parameter solved by a bracketed one-dimensional root
    /// find (Student-t degrees of freedom).
    ScalarRootFind,
    /// A single scalar parameter solved by one-dimensional minimisation of
    /// the sum of squared pricing errors (Hull-White volatility at a fixed
    /// mean reversion).
    ScalarMinimization,
    /// Aggregation of the step reports of a calibration plan; no solver ran
    /// at this level.
    PlanExecution,
}

impl SolverMethod {
    /// Wire name of this method, identical to its serde representation.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SequentialBootstrap => "sequential_bootstrap",
            Self::GlobalFitLmWeightedLsq => "global_fit_lm_weighted_lsq",
            Self::PerSliceLeastSquares => "per_slice_least_squares",
            Self::ScalarRootFind => "scalar_root_find",
            Self::ScalarMinimization => "scalar_minimization",
            Self::PlanExecution => "plan_execution",
        }
    }
}

/// Units of the residuals in [`CalibrationReport::residuals`],
/// [`CalibrationReport::max_residual`] and [`CalibrationReport::rmse`].
///
/// The wire form is the snake_case variant name (for example
/// `"pv_per_unit_notional"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ResidualUnits {
    /// Present value of the quote's calibration instrument on the calibrated
    /// curve, divided by the target's residual notional: a dimensionless
    /// fraction of notional (`1e-4` is one basis point of notional). Used by
    /// the discount, forward, hazard, inflation, cross-currency basis and
    /// parametric curve targets.
    PvPerUnitNotional,
    /// Model-implied volatility minus quoted volatility, in the quote's own
    /// volatility convention and decimal units (`0.01` is one volatility
    /// point for lognormal quotes; normal quotes are in rate units).
    QuotedVolatility,
    /// Discounted tranche present value divided by the tranche notional: the
    /// upfront error as a decimal fraction of tranche notional.
    DiscountedUpfrontFraction,
    /// `|residual| / step_tolerance`, dimensionless. Used by the plan-level
    /// report, whose residual map pools steps with different native units.
    AbsoluteResidualOverStepTolerance,
}

impl ResidualUnits {
    /// Wire name of these units, identical to the serde representation.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PvPerUnitNotional => "pv_per_unit_notional",
            Self::QuotedVolatility => "quoted_volatility",
            Self::DiscountedUpfrontFraction => "discounted_upfront_fraction",
            Self::AbsoluteResidualOverStepTolerance => "absolute_residual_over_step_tolerance",
        }
    }
}

/// Smile-model parameters fitted to one expiry slice of a volatility surface.
///
/// The wire form is externally tagged by model: `{"sabr": {...}}` or
/// `{"svi": {...}}`.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum FittedSliceParameters {
    /// SABR parameters (`alpha`, `beta`, `nu`, `rho` and the optional
    /// displacement `shift`).
    Sabr(finstack_quant_models::volatility::sabr::SabrParameters),
    /// Raw SVI total-variance parameters (`a`, `b`, `rho`, `m`, `sigma`) in
    /// log-moneyness `ln(K / F)`.
    Svi(finstack_quant_models::volatility::svi::SviParams),
}

/// Parameters a surface calibrator fitted to the quotes of one expiry.
///
/// The SABR and SVI surface calibrators fit one smile per quoted expiry and
/// then sample those smiles onto the surface's target grid. The gridded
/// surface keeps only the sampled volatilities, so the fitted parameters are
/// recorded here, one entry per quoted expiry in increasing expiry order.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FittedSlice {
    /// Expiry of the quotes this slice was fitted to, as an Act/365F year
    /// fraction from the calibration base date. This is a quoted expiry, not
    /// necessarily a node of the surface's target expiry grid.
    pub expiry: f64,
    /// Fitted model parameters for this expiry.
    pub parameters: FittedSliceParameters,
    /// Solver iterations spent on this slice (all attempted starts for SABR).
    /// The slice iterations sum to [`CalibrationReport::iterations`].
    pub iterations: usize,
    /// Largest `|model − market| / market` volatility error of the fitted
    /// smile over this slice's quotes, as a decimal fraction of the quoted
    /// volatility (`1e-4` is 0.01%). It measures the smile fit itself; the
    /// report's residuals measure the gridded surface instead.
    ///
    /// Present for SABR slices. Absent for SVI slices, whose fit reports no
    /// per-slice error.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_relative_quote_error: Option<f64>,
}

/// Machine-readable reason why a sensitivity derivative or conditioning measure is unavailable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DiagnosticUnavailableReason {
    /// Diagnostics were not computed for this item (for example, `compute_diagnostics` disabled or sequential bootstrap conditioning).
    NotComputed,
    /// One or more finite-difference pricing or curve-build probes returned an error.
    ProbeFailed,
    /// Finite-difference step collapsed in binary64 arithmetic or parameter bounds are fixed (`lower == upper`).
    CollapsedStep,
    /// Some free-column probes succeeded while at least one required entry remained missing.
    IncompleteProbes,
    /// Active weighted Jacobian has fewer positive-weight rows than free columns.
    Underdetermined,
    /// Active weighted Jacobian is identically zero (`sigma_max == 0`).
    ZeroMatrix,
    /// Active weighted Jacobian has numerical rank strictly below its free column count.
    RankDeficient,
    /// Numerical decomposition or output conversion failed finiteness or validation checks.
    NumericalFailure,
}

impl DiagnosticUnavailableReason {
    /// Canonical lowercase snake_case label matching serialized wire output.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotComputed => "not_computed",
            Self::ProbeFailed => "probe_failed",
            Self::CollapsedStep => "collapsed_step",
            Self::IncompleteProbes => "incomplete_probes",
            Self::Underdetermined => "underdetermined",
            Self::ZeroMatrix => "zero_matrix",
            Self::RankDeficient => "rank_deficient",
            Self::NumericalFailure => "numerical_failure",
        }
    }
}

impl From<FiniteDiffError> for DiagnosticUnavailableReason {
    fn from(error: FiniteDiffError) -> Self {
        match error {
            FiniteDiffError::CollapsedStep => Self::CollapsedStep,
            FiniteDiffError::ProbeFailed => Self::ProbeFailed,
            FiniteDiffError::NonFiniteInput | FiniteDiffError::NonFiniteResult => {
                Self::NumericalFailure
            }
        }
    }
}

/// Per-quote quality metrics from a calibration run.
///
/// Captures the market quote, the residual left after calibration, a local
/// signed sensitivity measure, and any typed unavailability reason.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct QuoteQuality {
    /// Human-readable label identifying this quote (e.g., "USD-1Y-SWAP").
    pub quote_label: String,
    /// Market quote the calibration instrument was built from, in the quote's
    /// native units: decimal rate for deposits, FRAs, swaps and inflation
    /// swaps; price for rate futures; basis points for CDS par spreads and
    /// cross-currency basis; decimal fractions for CDS and tranche upfronts.
    ///
    /// Absent when the target's quotes carry no single scalar value or
    /// diagnostics were not computed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote_value: Option<f64>,
    /// Signed calibration error in the report's `residual_units`: typically
    /// instrument PV per unit notional or a decimal volatility difference.
    /// The calibration target is zero.
    pub residual: f64,
    /// Signed residual derivative for the solved bootstrap knot, or the signed
    /// entry `J[i][j*]` with maximum magnitude across free global-fit parameters
    /// (breaking ties by lowest column index). `None` when unavailable rather than
    /// a `NaN` or fabricated `0.0` sentinel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sensitivity: Option<f64>,
    /// Typed reason [`Self::sensitivity`] is `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sensitivity_unavailable_reason: Option<DiagnosticUnavailableReason>,
}

/// Calibration diagnostics providing condition number, residual analysis, and fit quality.
///
/// These diagnostics are only populated when `CalibrationConfig::compute_diagnostics`
/// is set to `true`. They are relatively expensive to compute (requiring Jacobian
/// analysis) and are intended for calibration debugging, auditing, and quality
/// monitoring rather than production hot paths.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CalibrationDiagnostics {
    /// Per-quote quality metrics for each calibration instrument.
    pub per_quote: Vec<QuoteQuality>,
    /// Two-norm condition number `κ₂(W^{1/2} J) = σ_max / σ_min` of the active
    /// weighted Jacobian (positive-weight rows, free parameters) over a
    /// resolved full-rank basis. `W` contains configured residual weights.
    ///
    /// Absent when conditioning is unavailable or the active Jacobian is not full rank.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition_number: Option<f64>,
    /// Numerical rank of the active weighted Jacobian at the explicit relative
    /// singular-value cutoff, when SVD completed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub numerical_rank: Option<usize>,
    /// Typed reason [`Self::condition_number`] is `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conditioning_unavailable_reason: Option<DiagnosticUnavailableReason>,
    /// Finite-difference Jacobian of the residuals evaluated on the final
    /// calibrated artifact.
    ///
    /// `jacobian[i][j]` is the signed derivative of the residual of quote `i` with
    /// respect to parameter `j`: rows follow [`Self::per_quote`] order,
    /// columns follow the parameters in knot order. Entries are unweighted
    /// derivatives in residual units per unit parameter; independently valid
    /// columns remain `Some` even if another column failed.
    ///
    /// Absent (`None`) for sequential bootstraps, which solve one knot per
    /// quote and build no full Jacobian.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jacobian: Option<Vec<Vec<Option<f64>>>>,
    /// Maximum absolute residual across all quotes.
    pub max_residual: f64,
    /// Root mean square residual across all quotes.
    pub rms_residual: f64,
}

impl CalibrationDiagnostics {
    /// Compute basic diagnostics from a vector of residuals.
    ///
    /// This is a lightweight computation that does not require the Jacobian.
    /// The condition number, rank, and Jacobian are left as `None`.
    pub(crate) fn from_residuals(residuals: &[f64]) -> Self {
        let max_residual = residuals.iter().map(|r| r.abs()).fold(0.0_f64, f64::max);
        let rms_residual = finstack_quant_core::math::summation::scaled_rms(residuals)
            .unwrap_or_else(|_| {
                if residuals.is_empty() {
                    0.0
                } else {
                    (residuals.iter().map(|r| r * r).sum::<f64>() / residuals.len() as f64).sqrt()
                }
            });

        Self {
            per_quote: Vec::new(),
            condition_number: None,
            numerical_rank: None,
            conditioning_unavailable_reason: Some(DiagnosticUnavailableReason::NotComputed),
            jacobian: None,
            max_residual,
            rms_residual,
        }
    }
}

/// Diagnostics computed from residual values.
///
/// Provides a statistical summary of the instrument fitting errors.
#[derive(Debug)]
struct ResidualDiagnostics {
    /// Maximum absolute residual across all instruments.
    max_residual: f64,
    /// Root mean square error of all residuals.
    rmse: f64,
    /// Whether any residual was a penalty value (solver failure).
    has_penalty: bool,
}

/// Identifier and signed residual of the worst-fitting quote in a residual map.
///
/// "Worst" is the largest absolute value; penalty sentinels are preferred
/// over normal residuals so that a step that drove a single quote to a
/// penalty (e.g. a CDS leg that returned NaN) surfaces *that* quote as the
/// worst-fitter rather than the next-largest finite residual.
fn worst_quote(residuals: &BTreeMap<String, f64>) -> Option<(String, f64)> {
    residuals
        .iter()
        .max_by(|(_, a), (_, b)| {
            let ord = |v: f64| {
                if !v.is_finite() {
                    f64::INFINITY
                } else {
                    v.abs()
                }
            };
            ord(**a)
                .partial_cmp(&ord(**b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .map(|(id, r)| (id.clone(), *r))
}

/// Filter out penalty sentinel values and compute common diagnostics.
///
/// Penalties (INFINITY or values >= `PENALTY` * 0.5) are
/// excluded from max/RMSE unless ALL values are penalties.
///
/// # Arguments
/// * `residuals` - Map of instrument identifiers to their final residual values.
///
/// # Returns
/// A [`ResidualDiagnostics`] struct containing max, RMSE, and penalty status.
fn compute_residual_diagnostics(residuals: &BTreeMap<String, f64>) -> ResidualDiagnostics {
    let penalty_abs_min = RESIDUAL_PENALTY_ABS_MIN;

    // PERF: single pass, no allocation. Track both:
    // - "valid" residuals: finite and non-penalty
    // - fallbacks: all residuals (including penalties) if no valid exist
    let mut has_penalty = false;

    let mut max_abs_all = 0.0_f64;
    let mut ssq_all = finstack_quant_core::math::summation::ScaledSumOfSquares::new();
    let mut has_nan_all = false;
    let mut has_inf_all = false;
    let mut n_all = 0usize;

    let mut max_abs_valid = 0.0_f64;
    let mut ssq_valid = finstack_quant_core::math::summation::ScaledSumOfSquares::new();

    for &r in residuals.values() {
        n_all += 1;
        let abs = r.abs();
        if abs > max_abs_all {
            max_abs_all = abs;
        }
        if r.is_nan() {
            has_nan_all = true;
        } else if !r.is_finite() || ssq_all.add(r).is_err() {
            has_inf_all = true;
        }

        let is_penalty = !r.is_finite() || abs >= penalty_abs_min;
        has_penalty |= is_penalty;

        if !is_penalty {
            if abs > max_abs_valid {
                max_abs_valid = abs;
            }
            let _ = ssq_valid.add(r);
        }
    }

    let n_valid = ssq_valid.count();
    let max_residual = if n_valid > 0 {
        max_abs_valid
    } else {
        max_abs_all
    };

    let rmse = if n_all == 0 {
        0.0
    } else if n_valid > 0 {
        ssq_valid.rms().unwrap_or(f64::INFINITY)
    } else if has_nan_all {
        f64::NAN
    } else if has_inf_all {
        f64::INFINITY
    } else {
        ssq_all.rms().unwrap_or(f64::INFINITY)
    };

    ResidualDiagnostics {
        max_residual,
        rmse,
        has_penalty,
    }
}

/// Detailed report of a calibration exercise.
///
/// Consolidates success status, residuals, convergence diagnostics, and optional
/// tracing information. Used by the calibration engine to return results and
/// by risk systems to audit calibration quality.
///
/// # Examples
/// ```rust
/// use finstack_quant_calibration::CalibrationReport;
/// use std::collections::BTreeMap;
///
/// let mut residuals = BTreeMap::new();
/// residuals.insert("1Y".to_string(), 1e-12);
///
/// let report = CalibrationReport::new(residuals, 10, true, "Converged");
/// assert!(report.success);
/// assert!(report.max_residual <= 1e-12);
/// ```
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CalibrationReport {
    /// User-facing success flag. True only if both fitting and validation passed.
    pub success: bool,
    /// Final residuals (fitting errors) by instrument identifier.
    pub residuals: BTreeMap<String, f64>,
    /// Number of solver iterations or function evaluations.
    pub iterations: usize,
    /// Final objective function value (usually RMSE).
    pub objective_value: f64,
    /// Maximum absolute residual across all instruments, in the residual
    /// units of the calibrator that produced this report (raw units for a
    /// step report; the largest step `max_residual` for a plan report).
    pub max_residual: f64,
    /// Root mean square error of all residuals, in the same units as
    /// [`Self::max_residual`].
    pub rmse: f64,
    /// Plan-level only: maximum `|residual| / step_tolerance` ratio across
    /// every quote of every step. `None` on per-step reports.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_residual_ratio: Option<f64>,
    /// Plan-level only: root mean square of `|residual| / step_tolerance`
    /// across every quote of every step. `None` on per-step reports.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rmse_ratio: Option<f64>,
    /// Whether the calibrated market object passed all validation checks.
    #[serde(default = "finstack_quant_core::wire::default_true")]
    pub validation_passed: bool,
    /// Optional details on validation failures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub validation_error: Option<String>,
    /// Human-readable reason for convergence or failure.
    pub convergence_reason: String,
    /// Domain-specific metadata (e.g., "type": "yield_curve").
    pub metadata: BTreeMap<String, String>,
    /// Solver configuration used during this calibration run.
    #[serde(default)]
    pub solver_config: SolverConfig,
    /// Results metadata (timestamp, software version, etc.).
    #[serde(default)]
    pub results_meta: ResultsMeta,
    /// Optional detailed trace of the calibration steps (enabled via config).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub explanation: Option<ExplanationTrace>,
    /// Optional model/methodology version used for this calibration.
    ///
    /// Used for audit trails and regulatory compliance. Examples:
    /// - "ISDA Standard Model v1.8.2" for CDS hazard curve calibration
    /// - "Multi-curve OIS discounting" for discount curve calibration
    /// - "SABR v1.0" for volatility surface calibration
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub model_version: Option<String>,
    /// Optional calibration diagnostics (condition number, per-quote quality, etc.).
    ///
    /// Only populated when `CalibrationConfig::compute_diagnostics` is `true`.
    /// Provides detailed information about the quality and stability of the
    /// calibration for debugging, auditing, and monitoring purposes.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub diagnostics: Option<CalibrationDiagnostics>,

    /// Identifier of the quote with the largest absolute residual.
    ///
    /// Derived from `residuals`. `None` only when `residuals` is empty. This
    /// is the quote a user should look at first when a step fails to
    /// converge — the input most likely to fix.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worst_quote_id: Option<String>,

    /// Signed residual of [`Self::worst_quote_id`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worst_quote_residual: Option<f64>,

    /// Configured tolerance used to determine [`Self::success`] from residuals.
    ///
    /// Set by `Self::for_type_with_tolerance`; `None` for reports built via [`Self::new`]
    /// directly (no tolerance gate applied). This is the typed source of truth for the
    /// success-gate tolerance; it is distinct from `solver_config.tolerance()`, which controls
    /// when the numerical root-finder stops.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub success_tolerance: Option<f64>,

    /// Numerical procedure that produced this report.
    ///
    /// Set by every calibrator in this crate. `None` only on reports built
    /// directly through [`Self::new`] or `Self::for_type_with_tolerance`
    /// without a solver.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solver_method: Option<SolverMethod>,

    /// Units of [`Self::residuals`], [`Self::max_residual`] and [`Self::rmse`].
    ///
    /// Set by every calibrator in this crate. `None` on reports built directly
    /// through [`Self::new`] or `Self::for_type_with_tolerance` without a solver.
    /// Missing units are unknown; metadata does not supply a fallback.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub residual_units: Option<ResidualUnits>,

    /// Smile parameters fitted per quoted expiry, in increasing expiry order.
    ///
    /// Populated by the equity SABR (`vol_surface`) and SVI (`svi_surface`)
    /// surface calibrators, whose gridded output surface does not retain the
    /// fitted parameters. Empty for every other calibrator, including the
    /// swaption SABR cube, which stores its node parameters on the cube.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fitted_slices: Vec<FittedSlice>,
}

fn quote_quality_table(
    rows: &[QuoteQuality],
) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
    use finstack_quant_core::table::{TableColumn, TableColumnData, TableEnvelope};
    let n = rows.len();
    let mut ids = Vec::with_capacity(n);
    let mut quote_values = Vec::with_capacity(n);
    let mut residuals = Vec::with_capacity(n);
    let mut sensitivities = Vec::with_capacity(n);
    for row in rows {
        ids.push(row.quote_label.clone());
        quote_values.push(row.quote_value);
        residuals.push(row.residual);
        sensitivities.push(row.sensitivity);
    }
    TableEnvelope::new(
        vec![
            TableColumn::new("quote_id", TableColumnData::String(ids)),
            TableColumn::new(
                "quote_value",
                TableColumnData::NullableFloat64(quote_values),
            ),
            TableColumn::new("residual", TableColumnData::Float64(residuals)),
            TableColumn::new(
                "sensitivity",
                TableColumnData::NullableFloat64(sensitivities),
            ),
        ],
        Default::default(),
    )
}

impl CalibrationDiagnostics {
    /// Export per-quote calibration diagnostics as a columnar [`finstack_quant_core::table::TableEnvelope`].
    ///
    /// Columns are `quote_id`, nullable `quote_value` (`None` becomes Arrow null
    /// rather than `NaN`), `residual`, and nullable `sensitivity`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        quote_quality_table(&self.per_quote)
    }
}

impl CalibrationReport {
    /// Export per-quote calibration residuals and diagnostics as a columnar [`finstack_quant_core::table::TableEnvelope`].
    ///
    /// Uses [`Self::quote_rows`] and represents missing quote values and unavailable
    /// sensitivities as Arrow nulls (`NullableFloat64`) rather than `NaN`.
    ///
    /// # Errors
    ///
    /// Returns a validation error if the table columns cannot be constructed.
    pub fn to_table(
        &self,
    ) -> finstack_quant_core::Result<finstack_quant_core::table::TableEnvelope> {
        quote_quality_table(&self.quote_rows())
    }

    /// Per-quote fit rows of this report.
    ///
    /// Returns the diagnostic rows (`quote_value`, `residual`, `sensitivity`)
    /// when `CalibrationConfig::compute_diagnostics` populated them. Otherwise
    /// it returns one row per entry of [`Self::residuals`], ordered by quote
    /// id, carrying the signed residual with `None` for quote value and
    /// sensitivity and `NotComputed` as the unavailability reason.
    pub fn quote_rows(&self) -> Vec<QuoteQuality> {
        if let Some(diagnostics) = &self.diagnostics
            && !diagnostics.per_quote.is_empty()
        {
            return diagnostics.per_quote.clone();
        }
        self.residuals
            .iter()
            .map(|(id, residual)| QuoteQuality {
                quote_label: id.clone(),
                quote_value: None,
                residual: *residual,
                sensitivity: None,
                sensitivity_unavailable_reason: Some(DiagnosticUnavailableReason::NotComputed),
            })
            .collect()
    }

    /// Convenience constructor covering the common case of a completed calibration.
    ///
    /// # Arguments
    ///
    /// * `residuals` - Quote identifiers mapped to signed calibration residuals in each quote's native units; consumed to compute residual diagnostics.
    /// * `iterations` - Number of solver iterations performed before this report was created.
    /// * `success` - Whether the caller's calibration success criteria were met; this constructor does not rerun the solver or apply a tolerance gate.
    /// * `convergence_reason` - Human-readable explanation of convergence or failure stored in the report.
    pub fn new(
        residuals: BTreeMap<String, f64>,
        iterations: usize,
        success: bool,
        convergence_reason: impl Into<String>,
    ) -> Self {
        let diag = compute_residual_diagnostics(&residuals);
        let (worst_quote_id, worst_quote_residual) = match worst_quote(&residuals) {
            Some((id, r)) => (Some(id), Some(r)),
            None => (None, None),
        };

        let results_meta = finstack_quant_core::config::results_meta(
            &finstack_quant_core::config::FinstackConfig::default(),
        );

        Self {
            success,
            residuals,
            iterations,
            // Default objective value is RMSE of residuals (penalty residuals excluded).
            // This is a generic, comparable scalar objective across calibrators. Individual
            // calibrators may overwrite this with a domain-specific objective via
            // `with_metadata(...)` or a future explicit objective setter.
            objective_value: diag.rmse,
            max_residual: diag.max_residual,
            rmse: diag.rmse,
            max_residual_ratio: None,
            rmse_ratio: None,
            validation_passed: true,
            validation_error: None,
            convergence_reason: convergence_reason.into(),
            metadata: BTreeMap::new(),
            solver_config: SolverConfig::default(),
            results_meta,
            explanation: None,
            model_version: None,
            diagnostics: None,
            worst_quote_id,
            worst_quote_residual,
            success_tolerance: None,
            solver_method: None,
            residual_units: None,
            fitted_slices: Vec::new(),
        }
    }

    /// Mark this report as a plan-level aggregation over `step_reports`.
    #[must_use]
    pub(crate) fn with_plan_aggregation(
        mut self,
        step_reports: &BTreeMap<String, CalibrationReport>,
    ) -> Self {
        self.max_residual_ratio = Some(self.max_residual);
        self.rmse_ratio = Some(self.rmse);
        let mut max_raw = 0.0_f64;
        let mut ssq = finstack_quant_core::math::summation::ScaledSumOfSquares::new();
        let mut has_nan = false;
        let mut has_inf = false;
        let mut n_total = 0usize;
        for step in step_reports.values() {
            max_raw = max_raw.max(step.max_residual);
            let n = step.residuals.len();
            n_total += n;
            if n > 0 {
                if step.rmse.is_nan() {
                    has_nan = true;
                } else if !step.rmse.is_finite() || ssq.add_repeated(step.rmse, n).is_err() {
                    has_inf = true;
                }
            }
        }
        self.max_residual = max_raw;
        self.rmse = if n_total == 0 {
            0.0
        } else if has_nan {
            f64::NAN
        } else if has_inf {
            f64::INFINITY
        } else {
            ssq.rms().unwrap_or(f64::INFINITY)
        };
        self
    }

    /// Attach an explanation trace to this report.
    #[must_use]
    pub(crate) fn with_explanation(mut self, trace: ExplanationTrace) -> Self {
        self.explanation = Some(trace);
        self
    }

    /// Attach model/methodology version to this report.
    #[must_use]
    pub(crate) fn with_model_version(mut self, version: impl Into<String>) -> Self {
        self.model_version = Some(version.into());
        self
    }

    /// Attach calibration diagnostics to this report.
    #[must_use]
    pub(crate) fn with_diagnostics(mut self, diagnostics: CalibrationDiagnostics) -> Self {
        self.diagnostics = Some(diagnostics);
        self
    }

    /// Add metadata key-value pair to the report (builder pattern).
    #[must_use]
    pub(crate) fn with_metadata(
        mut self,
        key: impl Into<String>,
        value: impl Into<String>,
    ) -> Self {
        self.metadata.insert(key.into(), value.into());
        self
    }

    /// Update metadata key-value pair on an existing report.
    pub(crate) fn update_metadata(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.metadata.insert(key.into(), value.into());
    }

    /// Attach the smile parameters fitted per quoted expiry.
    #[must_use]
    pub(crate) fn with_fitted_slices(mut self, fitted_slices: Vec<FittedSlice>) -> Self {
        self.fitted_slices = fitted_slices;
        self
    }

    /// Record the numerical procedure that produced this report.
    #[must_use]
    pub(crate) fn with_solver_method(mut self, method: SolverMethod) -> Self {
        self.solver_method = Some(method);
        self
    }

    /// Record the units of this report's residuals.
    #[must_use]
    pub(crate) fn with_residual_units(mut self, units: ResidualUnits) -> Self {
        self.residual_units = Some(units);
        self
    }

    /// Attach the typed success-gate tolerance used to determine [`Self::success`].
    #[must_use]
    pub(crate) fn with_success_tolerance(mut self, tolerance: f64) -> Self {
        self.success_tolerance = Some(tolerance);
        self
    }

    /// Attach validation outcome. If validation fails, the report is marked unsuccessful.
    #[must_use]
    pub(crate) fn with_validation_result(mut self, passed: bool, error: Option<String>) -> Self {
        self.validation_passed = passed;
        self.validation_error = error;

        if !self.validation_passed {
            self.success = false;
            if let Some(err) = &self.validation_error {
                if self.convergence_reason.contains("converged") {
                    self.convergence_reason =
                        format!("Converged to tolerance but failed validation: {err}");
                } else if !self.convergence_reason.contains("validation failed") {
                    self.convergence_reason =
                        format!("{}; validation failed: {err}", self.convergence_reason);
                }
            } else if self.convergence_reason.contains("converged") {
                self.convergence_reason =
                    "Converged to tolerance but failed validation".to_string();
            } else if !self.convergence_reason.contains("validation failed") {
                self.convergence_reason = format!("{}; validation failed", self.convergence_reason);
            }
        }

        self
    }

    /// Explicitly mark the report as having encountered penalty residuals during
    /// the solve (provenance-based penalty detection).
    #[must_use]
    pub(crate) fn with_has_penalty_residuals(mut self, has_penalty: bool) -> Self {
        if !has_penalty {
            return self;
        }
        self.success = false;
        if !self.convergence_reason.contains("penalty") {
            if self.convergence_reason.contains("converged") {
                self.convergence_reason = format!(
                    "{}: penalty residuals encountered during solve (bound violations detected)",
                    self.convergence_reason
                );
            } else {
                self.convergence_reason = format!(
                    "{}; penalty residuals encountered during solve (bound violations detected)",
                    self.convergence_reason
                );
            }
        }
        self
    }

    /// Update solver configuration on an existing report.
    pub(crate) fn update_solver_config(&mut self, config: SolverConfig) {
        self.solver_config = config;
        self.metadata.insert(
            "solver_tolerance".to_string(),
            format!("{:.2e}", self.solver_config.tolerance()),
        );
        self.metadata.insert(
            "solver_max_iterations".to_string(),
            self.solver_config.max_iterations().to_string(),
        );
    }

    /// Create a calibration report for a specific calibration type with tolerance checking.
    pub(crate) fn for_type_with_tolerance(
        calibration_type: impl Into<String>,
        residuals: BTreeMap<String, f64>,
        iterations: usize,
        tolerance: f64,
    ) -> Self {
        let type_str = calibration_type.into();

        if residuals.is_empty() {
            return Self::new(
                residuals,
                iterations,
                false,
                format!(
                    "{} calibration failed: no residuals were produced",
                    type_str.replace('_', " ")
                ),
            )
            .with_metadata("type", type_str)
            .with_success_tolerance(tolerance);
        }

        let diag = compute_residual_diagnostics(&residuals);

        let (success, convergence_reason) = if diag.has_penalty {
            let penalty_abs_min = RESIDUAL_PENALTY_ABS_MIN;
            let penalty_instruments: Vec<&str> = residuals
                .iter()
                .filter(|(_, r)| !r.is_finite() || r.abs() >= penalty_abs_min)
                .map(|(k, _)| k.as_str())
                .collect();
            (
                false,
                format!(
                    "{} calibration failed: penalty values detected for instruments: {:?}",
                    type_str.replace('_', " "),
                    penalty_instruments
                ),
            )
        } else if diag.max_residual > tolerance {
            (
                false,
                format!(
                    "{} calibration failed: max_residual ({:.2e}) exceeds tolerance ({:.2e})",
                    type_str.replace('_', " "),
                    diag.max_residual,
                    tolerance
                ),
            )
        } else {
            (
                true,
                format!(
                    "{} calibration converged: max_residual ({:.2e}) within tolerance ({:.2e})",
                    type_str.replace('_', " "),
                    diag.max_residual,
                    tolerance
                ),
            )
        };

        Self::new(residuals, iterations, success, convergence_reason)
            .with_metadata("type", type_str)
            .with_success_tolerance(tolerance)
    }
}

#[cfg(test)]
#[path = "tests/report.rs"]
mod tests;
