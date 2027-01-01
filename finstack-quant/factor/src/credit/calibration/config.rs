use finstack_quant_core::dates::{Date, DateExt};
use serde::{Deserialize, Serialize};

use crate::credit::hierarchy::{CreditHierarchySpec, IssuerBetaPolicy};

/// Observation frequency of a complete, regular credit history panel.
///
/// Annualization used for sample/EWMA variance and Ledoit-Wolf covariance
/// is derived from this enum (`252` / `12` / `4`). There is no free
/// annualization float.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum PanelFrequency {
    /// One observation per session in the explicit daily calendar.
    /// Annualizes with 252. Missing sessions or observations on closed
    /// dates are invalid, including within short gaps.
    Daily,
    /// One observation per month. Annualizes with 12.
    ///
    /// The regular grid is generated from `dates[0]` with [`DateExt::add_months`].
    /// When the first date is a month-end, subsequent dates stay on month-end
    /// (Jan 31 → Feb 28/29 → Mar 31).
    Monthly,
    /// One observation per quarter (three calendar months). Annualizes with 4.
    ///
    /// Same month-end-preserving step as [`PanelFrequency::Monthly`], advancing
    /// three months at a time.
    Quarterly,
}

impl PanelFrequency {
    /// Periods per year used to annualize per-period variance into bp².
    #[must_use]
    pub const fn annualization_factor(self) -> f64 {
        match self {
            Self::Daily => 252.0,
            Self::Monthly => 12.0,
            Self::Quarterly => 4.0,
        }
    }

    /// Date `steps` periods after `origin` on a monthly or quarterly grid.
    ///
    /// Monthly and quarterly grids are generated from `origin`, not by
    /// walking one step at a time. That keeps a 28th-of-month series on the
    /// 28th even when February is a month-end, and keeps a month-end origin
    /// on month-end (Jan 31 → Feb 28/29 → Mar 31).
    pub(super) fn month_grid_date_after(
        self,
        origin: Date,
        steps: i32,
    ) -> finstack_quant_core::Result<Date> {
        if steps < 0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "CreditCalibrator: panel step count must be >= 0, got {steps}"
            )));
        }
        match self {
            Self::Daily => Err(finstack_quant_core::Error::Validation(
                "CreditCalibrator: Daily grids use the selected business calendar, not month steps"
                    .into(),
            )),
            Self::Monthly => step_months_from_origin(origin, steps),
            Self::Quarterly => step_months_from_origin(
                origin,
                steps.checked_mul(3).ok_or_else(|| {
                    finstack_quant_core::Error::Validation(
                        "quarterly date step exceeds supported range".into(),
                    )
                })?,
            ),
        }
    }
}

fn step_months_from_origin(origin: Date, months: i32) -> finstack_quant_core::Result<Date> {
    let stepped = origin.add_months(months)?;
    Ok(if origin == origin.end_of_month() {
        stepped.end_of_month()
    } else {
        stepped
    })
}

/// Whether the calibrator works in price-difference (return) or raw-level space.
///
/// `Returns` matches the spec's reference math: `r_i(t) =
/// S_i(t) - S_i(t-1)` and the generic factor is differenced the same way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum PanelSpace {
    /// Difference consecutive observations into a return panel before peeling.
    Returns,
    /// Use the raw level panel as-is.
    Levels,
}

/// Estimator for issuer residuals and standalone factor variances.
///
/// Sample variance divides the sum of squared, demeaned changes by n−1.
/// Zero-mean EWMA divides the sum of squared changes weighted by λ^age by
/// the sum of those same finite-window weights. The newest observation
/// has age zero. Both estimators require at least two aligned bp changes.
/// Under [`PanelSpace::Levels`] these are differences of peeled levels.
///
/// The final covariance supplies published marginals and forecasts. They
/// may differ from standalone estimates after ridge or shrinkage.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
#[non_exhaustive]
pub enum VolModelChoice {
    /// Plain sample variance (unbiased, Bessel-corrected); demeans before
    /// squaring.
    Sample,
    /// RiskMetrics exponentially weighted moving-average variance.
    ///
    /// Normalized weighted squares around zero with finite decay in (0, 1).
    ///
    /// # References
    ///
    /// - Longerstaey, J., & Spencer, M. (1996). *RiskMetrics — Technical
    ///   Document* (4th ed.). J.P. Morgan/Reuters. §5.2. `docs/REFERENCES.md#jpmorgan1996RiskMetrics`
    Ewma {
        /// Smoothing parameter λ ∈ (0, 1) (RiskMetrics daily default 0.94).
        #[schemars(extend("exclusiveMinimum" = 0.0, "exclusiveMaximum" = 1.0))]
        lambda: f64,
    },
}

/// Strategy for assembling the factor covariance matrix.
///
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
#[non_exhaustive]
pub enum CovarianceStrategy {
    /// Diagonal Σ = diag(σ²) under identity correlation.
    Diagonal,
    /// Sample correlation (PSD-repaired if needed) plus diagonal ridge:
    /// Σ = D·ρ·D + α·I. Requires `alpha >= 0`. See design spec §4.1.
    Ridge {
        /// Ridge regularisation in annualized **bp²**; must be `>= 0`.
        #[schemars(range(min = 0.0))]
        alpha: f64,
    },
    /// Full sample covariance with PSD repair via nearest-correlation projection:
    /// Σ = D·ρ_repaired·D. See design spec §4.1.
    FullSampleRepaired,
    /// Ledoit-Wolf (2004) identity-target shrinkage over complete-case
    /// observations: `Σ = periods_per_year · (δ*·μ·I + (1 − δ*)·S)` with
    /// the analytic optimal intensity `δ*`, and `ρ` derived from `Σ`.
    ///
    /// Uses the same complete panel of at least two aligned bp changes as
    /// the other strategies. The final covariance determines marginals,
    /// correlations on positive-variance axes and systematic forecasts.
    /// The configured [`VolModelChoice`] still governs issuer residuals.
    ///
    /// Reference: Ledoit, O., & Wolf, M. (2004). "A well-conditioned estimator
    /// for large-dimensional covariance matrices." *Journal of Multivariate
    /// Analysis*, 88(2), 365–411.
    LedoitWolf,
}

/// Controls for nearest-correlation PSD projection under
/// [`CovarianceStrategy::FullSampleRepaired`] and [`CovarianceStrategy::Ridge`].
///
/// A computed negative pivot or nonzero residual in a discarded block triggers
/// projection. Both input and projected correlations require zero pivot tolerance.
/// The symmetric eigensolver uses binary64 machine epsilon and a 1,000-iteration
/// budget per projection step. Other numerical failures propagate directly.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CorrelationRepairConfig {
    /// Maximum Higham alternating-projection iterations (must be `>= 1`).
    #[schemars(range(min = 1))]
    pub max_iter: usize,
    /// Frobenius convergence tolerance in `(0, 1)`.
    #[schemars(extend("exclusiveMinimum" = 0.0, "exclusiveMaximum" = 1.0))]
    pub tol: f64,
    /// Maximum allowed Frobenius distance `||rho_repaired - rho_raw||_F`.
    #[schemars(range(min = 0.0))]
    pub max_distance: f64,
}

/// How bucket factor means are weighted across issuers in the bucket.
///
/// DTS (duration-times-spread) is the desk-standard credit-factor weight
/// (Ben Dor / Barclays): it avoids overweighting tight or short-duration
/// names. Position risk exposure remains `β × CS01`; DTS does not replace
/// CS01. [`BucketWeighting::Equal`] is the opt-out for tests and simple
/// equally-weighted books.
///
/// The historical peel weights each date by **contemporaneous** DTS
/// (`SD × begin-of-period spread` in Returns space, `SD × same-date spread`
/// in Levels space), so no as-of information enters historical factor
/// construction. The anchor peel and decomposition use the as-of / current
/// cross-section DTS. Spread durations are a single per-issuer value across
/// the window; duration drift within the window is a documented
/// simplification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum BucketWeighting {
    /// Equal weight on every non-folded issuer in the bucket.
    Equal,
    /// Weight `i` by `SD_i (years) × s_i (bp)`, normalized within the bucket.
    Dts,
}

/// OLS β shrinkage rule.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
#[non_exhaustive]
pub enum BetaShrinkage {
    /// No shrinkage; use the OLS estimate directly.
    None,
    /// Convex shrinkage toward 1.0: `β ← (1 - α) · β_fit + α · 1.0`.
    TowardOne {
        /// Shrinkage weight in `[0, 1]`.
        #[schemars(range(min = 0.0, max = 1.0))]
        alpha: f64,
    },
}

/// Per-level minimum-bucket-size thresholds used to gate fold-up of sparse
/// hierarchy buckets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct BucketSizeThresholds {
    /// One strictly positive membership threshold per hierarchy level, in order.
    #[schemars(inner(range(min = 1)))]
    pub per_level: Vec<usize>,
}

/// Explicit settings for one complete, aligned calibration panel.
/// No fitting, weighting, variance or covariance method is inferred.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CreditCalibrationConfig {
    /// Issuer-beta classification policy.
    pub policy: IssuerBetaPolicy,
    /// Authorize a recorded unit loading only for an unavailable issuer beta fit.
    /// Defaults to false. An arithmetic failure never permits a proxy.
    #[serde(default)]
    pub allow_unit_beta_proxy: bool,
    /// Minimum qualified own-history peers for residual volatility, at least two.
    /// Omission disables peer estimates. Bucket search proceeds deepest first.
    #[schemars(range(min = 2))]
    pub min_residual_peers: Option<usize>,
    /// Permit the historical global pool after all bucket choices fail.
    /// Requires an explicit minimum and applies the same peer count rule.
    #[serde(default)]
    pub allow_global_residual_proxy: bool,
    /// Hierarchy specification (broadest → narrowest).
    pub hierarchy: CreditHierarchySpec,
    /// Per-level minimum-bucket-size thresholds.
    pub min_bucket_size_per_level: BucketSizeThresholds,
    /// Vol-model choice for the per-factor variance forecast (sample or EWMA).
    pub vol_model: VolModelChoice,
    /// Covariance assembly strategy.
    pub covariance_strategy: CovarianceStrategy,
    /// Optional shrinkage applied to OLS β estimates.
    pub beta_shrinkage: BetaShrinkage,
    /// Whether to differentiate the panel before peeling.
    pub use_returns_or_levels: PanelSpace,
    /// Regular observation frequency of the history panel.
    ///
    /// Derives the annualization used for variance and Ledoit-Wolf
    /// (`252` / `12` / `4`). The panel dates must form a complete regular
    /// grid of this frequency from `dates[0]`.
    pub panel_frequency: PanelFrequency,
    /// Registry calendar ID for Daily, including holidays and dated exceptions.
    /// Required for Daily and absent for Monthly or Quarterly.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub daily_calendar: Option<String>,
    /// Bucket-mean weighting on the declared panel.
    ///
    /// [`BucketWeighting::Dts`] requires [`super::inputs::CreditCalibrationInputs::spread_durations`].
    pub bucket_weighting: BucketWeighting,
    /// Nearest-correlation PSD projection limits and maximum distance cap.
    pub correlation_repair: CorrelationRepairConfig,
}
