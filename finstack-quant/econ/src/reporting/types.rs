//! Model-specific report inputs, inference choices and output axes.
//!
//! The model determines the meaning of a sample row and whether inference
//! is available. Read each bound pair with its table's band and warnings.
//! An absent interval does not imply zero sampling uncertainty.

use crate::{
    ArdlPredictionSpec, ArdlSpec, ArimaFit, BvarFit, CensoredSpec, ChoiceSpec, CountSpec, FeSpec,
    GarchFit, IvSpec, KalmanSpec, LinearFit, LinearStateSpec, LogitFit, PcaFit, QuantileFit,
    RegimeFit, RobustFit, SarimaSpec, VarFit, VolatilitySpec,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Model-specific evidence for [`crate::report()`].
///
/// When a variant takes a fit and observations, supply the same training
/// rows, units and column order used for estimation. Variants taking a
/// specification rerun the estimator. Only variants with an explicit
/// prediction input accept new observations or conditioning histories.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ReportModel {
    /// Ordinary or analytically weighted linear regression.
    Linear {
        /// Original fit including covariance, interval level and reference degrees of freedom.
        fit: Box<LinearFit>,
        /// Training rows flattened in slope-label order. Exclude the implicit
        /// intercept and use an empty vector for an intercept-only fit.
        x: Vec<f64>,
        /// Original outcomes in retained row order.
        y: Vec<f64>,
        /// Response name used as the equation key in both exported tables.
        response: String,
        /// For a weighted fit, supply the original positive analytic weight
        /// for each retained row in design order. Omit for unweighted fits.
        weights: Option<Vec<f64>>,
        /// New flat predictor rows in fitted order for conditional mean inference.
        /// Exclude the implicit intercept and omit this field for no predictions.
        predict: Option<Vec<f64>>,
    },
    /// Two-stage least squares with one treatment and optional absorbed effects.
    Iv {
        /// Control, treatment and excluded instrument labels, inference and optional panel index.
        spec: Box<IvSpec>,
        /// Original row-major exogenous controls, omitting the constant. Empty for none.
        controls: Vec<f64>,
        /// Original outcomes before any singleton pruning.
        y: Vec<f64>,
        /// Observed endogenous regressor in outcome row order.
        treatment: Vec<f64>,
        /// Original excluded instruments, one row per outcome before
        /// singleton pruning, flattened in the instrument order in `spec`.
        instruments: Vec<f64>,
        /// Label for the structural response equation.
        response: String,
    },
    /// Within regression with entity and optionally period effects.
    FixedEffects {
        /// Predictor labels, panel index, absorption and inference settings.
        spec: Box<FeSpec>,
        /// One predictor row per original outcome before pruning or
        /// demeaning, flattened in `spec.names` order. Exclude absorbed effects.
        x: Vec<f64>,
        /// Original outcomes before any singleton pruning.
        y: Vec<f64>,
        /// Response name used as the equation key in both exported tables.
        response: String,
    },
    /// Binary logistic regression.
    Logit {
        /// Fitted binary model, including estimated probabilities and any ridge penalty.
        fit: Box<LogitFit>,
        /// One row per binary outcome, flattened in fitted slope order,
        /// excluding the implicit constant.
        x: Vec<f64>,
        /// Original outcomes, zero or one in estimation order.
        y: Vec<f64>,
        /// Response name used as the equation key in both exported tables.
        response: String,
        /// New rows flattened in the same slope order for probabilities of
        /// outcome one. Omit for no predictions. Exclude the implicit constant.
        predict: Option<Vec<f64>>,
    },
    /// Fit a count regression including known offsets and exposures.
    Count {
        /// Original counts, regressors, likelihood family and exposure settings.
        spec: Box<CountSpec>,
        /// Outcome label used to identify the fitted response in this report.
        response: String,
        /// Select independent-row HC0 covariance over model-based inference. Defaults to false.
        #[serde(default)]
        robust: bool,
    },
    /// Fit a censored or truncated regression in observed units.
    Censored {
        /// Original sample, latent distribution and observation limits.
        spec: Box<CensoredSpec>,
        /// Outcome label used to identify the fitted response in this report.
        response: String,
    },
    /// Fit binary, ordered or multinomial response probabilities.
    Choice {
        /// Category codes, predictor labels and original choice design.
        spec: Box<ChoiceSpec>,
        /// Outcome label used to identify the fitted response in this report.
        response: String,
    },
    /// Huber regression with optional pairs-bootstrap inference.
    Robust {
        /// Stored Huber estimates, diagnostics and any bootstrap summary.
        fit: Box<RobustFit>,
        /// Outcome label used to identify the fitted response in this report.
        response: String,
        /// New rows flattened in fitted slope order without an implicit
        /// constant. Omit to report only the training fit.
        predict: Option<Vec<f64>>,
    },
    /// Conditional quantiles with one equation per probability.
    Quantile {
        /// Stored estimates and bootstrap summaries in increasing quantile order.
        fit: Box<QuantileFit>,
        /// Outcome label used to identify the fitted response in this report.
        response: String,
        /// New rows flattened in fitted slope order without an implicit
        /// constant. Omit to report only the training fit.
        predict: Option<Vec<f64>>,
    },
    /// Autoregressive distributed lag regression with optional recursive forecasts.
    Ardl {
        /// Candidate lag orders, predictor labels, seasonality and sample start.
        spec: Box<ArdlSpec>,
        /// Original row-major predictors, excluding the implicit constant.
        x: Vec<f64>,
        /// Outcomes aligned with the training dates, with missing values explicit.
        y: Vec<Option<f64>>,
        /// Distinct fiscal quarter ordinals aligned with the outcomes.
        periods: Vec<i32>,
        /// Response name used as the equation key in both exported tables.
        response: String,
        /// Optional future periods and predictors for recursive prediction.
        predict: Option<Box<ArdlPredictionSpec>>,
    },
    /// Seasonal ARIMA using the original sample and model specification.
    Sarima {
        /// Training series, seasonal orders, parameter settings and forecast controls.
        spec: Box<SarimaSpec>,
        /// Response name used as the equation key in both exported tables.
        response: String,
    },
    /// State-space filtering with a fixed measurement matrix.
    Kalman {
        /// System matrices, initial distribution and forecast controls.
        spec: Box<KalmanSpec>,
        /// Observations flattened by time then series, with missing entries explicit.
        y: Vec<Option<f64>>,
        /// One response label per measurement in observation-matrix row order.
        names: Vec<String>,
        /// One label per state in measurement-column order. Exclude the
        /// measurement intercept, which the report labels separately.
        states: Vec<String>,
    },
    /// General linear state-space model with fixed observation loadings.
    LinearState {
        /// Training sample, system matrices, initial distribution and forecast controls.
        /// Leave `observation_path` absent. A single measurement table requires
        /// fixed observation loadings across all dates.
        spec: Box<LinearStateSpec>,
        /// One response label per measurement in observation-matrix row order.
        names: Vec<String>,
        /// One label per state in measurement-column order. Exclude the
        /// measurement intercept, which the report labels separately.
        states: Vec<String>,
    },
    /// Regime-switching estimates with one equation for each state.
    Regime {
        /// Estimated state-specific parameters and probability paths.
        fit: Box<RegimeFit>,
        /// Label for the observed series.
        response: String,
    },
    /// Principal component loadings by series and component.
    Pca {
        /// Stored decomposition with original series labels.
        fit: Box<PcaFit>,
    },
    /// Conditional-sum-of-squares ARIMA with level forecasts.
    Arima {
        /// Differenced equation, scored innovations and original-level forecasts.
        fit: Box<ArimaFit>,
        /// Outcome label used to identify the fitted response in this report.
        response: String,
    },
    /// Conditional variance forecasts from a GARCH family model.
    Garch {
        /// Return model and observed-information errors when available.
        fit: Box<GarchFit>,
        /// Label for variances in squared return units.
        response: String,
        /// Horizon in periods, seed and simulation controls.
        forecast: VolatilitySpec,
    },
    /// Reduced-form vector autoregression with positive lags and forecast horizon.
    Var {
        /// Fitted equations and forecast error covariance matrices.
        fit: Box<VarFit>,
        /// Original time by series values, including the conditioning lags, flattened by date.
        x: Vec<f64>,
        /// Optional replacement forecast origin, exactly p rows by series oldest first.
        /// Omit to retain the fitted forecast. Replacement changes the means while
        /// preserving the fitted parameters and forecast error covariance.
        history: Option<Vec<f64>>,
    },
    /// Conjugate Bayesian VAR.
    Bvar {
        /// Fit with a positive forecast horizon. The stored predictive quantiles
        /// cover 80%. Any other marginal coverage, including a Bonferroni
        /// adjustment that changes it, requires at least two retained draws.
        fit: Box<BvarFit>,
    },
}

impl ReportModel {
    pub(crate) fn archive_axes(&self) -> (usize, Vec<String>) {
        match self {
            Self::Linear { fit, .. } => (fit.n_obs, fit.names.clone()),
            Self::Iv { spec, y, .. } => {
                let mut names = crate::with_intercept_name(&spec.controls, spec.intercept);
                names.push(spec.treatment.clone());
                (y.len(), names)
            }
            Self::FixedEffects { spec, y, .. } => (y.len(), spec.names.clone()),
            Self::Logit { fit, .. } => (fit.n_obs, fit.names.clone()),
            Self::Var { fit, .. } => (fit.n_obs, fit.spec.names.clone()),
            Self::Bvar { fit } => (fit.nobs, fit.model.names.clone()),
            Self::Count { spec, .. } => {
                (spec.y.len(), crate::with_intercept_name(&spec.names, true))
            }
            Self::Censored { spec, .. } => {
                (spec.y.len(), crate::with_intercept_name(&spec.names, true))
            }
            Self::Choice { spec, response } => (spec.y.len(), vec![response.clone()]),
            Self::Robust { fit, .. } => (fit.n_obs, fit.names.clone()),
            Self::Quantile { fit, .. } => (fit.n_obs, fit.names.clone()),
            Self::Ardl { spec, periods, .. } => (periods.len(), spec.names.clone()),
            Self::Sarima { spec, response } => (spec.y.len(), vec![response.clone()]),
            Self::Kalman { y, names, .. } => (y.len() / names.len().max(1), names.clone()),
            Self::LinearState { spec, names, .. } => {
                (spec.y.len() / names.len().max(1), names.clone())
            }
            Self::Regime { fit, response } => (
                fit.train_rows.saturating_sub(fit.first),
                vec![response.clone()],
            ),
            Self::Pca { fit } => (fit.n_obs, fit.names.clone()),
            Self::Arima { fit, response } => (fit.n_obs, vec![response.clone()]),
            Self::Garch { fit, .. } => (fit.n_obs, fit.names.clone()),
        }
    }
}

/// Presentation, logging and inference controls. Omitted settings inherit the outer choice.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReportOptions {
    /// Two-sided probability in (0,1). Defaults to the supplied level for linear,
    /// IV, fixed effects, bootstrap and SARIMA fits, 0.90 for other micro models,
    /// 0.80 for Bayesian VAR and 0.68 otherwise.
    pub level: Option<f64>,
    /// Permutation of every coefficient label, shared across equations.
    /// Omit to retain model order. The design columns follow this permutation.
    pub terms: Option<Vec<String>>,
    /// Presentation decimals from zero through 15, default four. CSV always retains precision.
    pub digits: Option<usize>,
    /// Bonferroni coverage across coefficients and separately across predictions.
    /// Defaults to pointwise intervals. Stored bootstrap percentiles, regime
    /// and PCA estimates and zero-horizon state reports reject this adjustment.
    pub simultaneous: Option<bool>,
    /// Include model and estimation details in the presentation, default false.
    pub replication: Option<bool>,
    /// Attach a diagnostic log to this result only, default false.
    pub log: Option<bool>,
}

/// Model and presentation request for [`crate::report()`].
///
/// Resolution proceeds field by field. A supplied `scope` value takes
/// precedence over `options` even when it is `false`. Fields absent from
/// both use model defaults. Neither settings object is modified.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReportSpec {
    /// Checked model-specific fit and additional inputs.
    pub model: ReportModel,
    /// Reusable base settings. An absent field inherits the model default.
    pub options: Option<ReportOptions>,
    /// Call-local overrides. Omit to use the base settings unchanged.
    /// Each unspecified field inherits its corresponding base value.
    pub scope: Option<ReportOptions>,
}

/// Statistical interpretation of a bound pair.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReportBand {
    /// Sampling uncertainty of a coefficient or fitted conditional mean.
    #[default]
    Confidence,
    /// Pointwise bootstrap percentiles at the original level. An estimate may
    /// lie outside the interval. More than 5% failed resamples or fewer than
    /// two successes suppress these bounds.
    Percentile,
    /// Posterior probability for a coefficient.
    Credible,
    /// Future outcomes, incorporating innovation uncertainty.
    Prediction,
    /// Point estimates only.
    Unavailable,
}

/// One coefficient in a long-form equation table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReportedCoefficient {
    /// Response variable in original model order.
    pub equation: String,
    /// Regressor label, including the lag for a dynamic term.
    pub term: String,
    /// Original coefficient in fitted units.
    pub estimate: f64,
    /// Sampling standard error or posterior standard deviation when available.
    pub std_error: Option<f64>,
    /// Signed zero-null t or z statistic, absent for Bayesian inference.
    pub statistic: Option<f64>,
    /// Two-sided marginal probability for the zero null, when defined.
    pub p_value: Option<f64>,
    /// Lower confidence, percentile or credible endpoint in coefficient units,
    /// absent when the model cannot supply bounds for this term.
    pub lower: Option<f64>,
    /// Upper endpoint, absent with the lower endpoint.
    pub upper: Option<f64>,
}

/// One out-of-sample conditional mean or forecast.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReportedPrediction {
    /// Response equation in original model order.
    pub equation: String,
    /// One-based predictor row or forecast step.
    pub step: usize,
    /// Prediction in response units, absent outside the verified predictive mean range.
    pub estimate: Option<f64>,
    /// Standard error of the fitted mean or forecast error standard deviation.
    /// May be absent even with stored predictive quantiles.
    pub std_error: Option<f64>,
    /// Lower bound in response units when the prediction admits an interval.
    pub lower: Option<f64>,
    /// Upper bound in response units, absent with the lower bound.
    pub upper: Option<f64>,
}

/// Full-precision model diagnostics and presentations. All flat sample
/// matrices are row-major, with equations or terms varying fastest.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReportFit {
    /// Model family identifier corresponding to the request's `kind`.
    pub model: String,
    /// Equation labels in the order used within each prediction step.
    pub equations: Vec<String>,
    /// Coefficient and design column order after the requested permutation.
    pub terms: Vec<String>,
    /// Retained rows after exclusions such as initial VAR lags. Kalman and
    /// linear state reports count all calendar dates including gaps. Their
    /// observed measurement cell count appears in [`Self::warnings`].
    pub n_obs: usize,
    /// Full design rank per equation if identified.
    pub rank: Option<usize>,
    /// Residual degrees of freedom per equation, where defined.
    pub residual_df: Option<usize>,
    /// Reference t degrees of freedom for coefficient inference, absent for normal reference.
    pub reference_df: Option<usize>,
    /// Numerical design rank cutoff if stored.
    pub cutoff: Option<f64>,
    /// Zero-based input indices in report order, empty when unavailable.
    /// For state-space reports these are all calendar positions, even dates
    /// without measurements. Regime reports exclude lag history and holdout.
    pub rows: Vec<usize>,
    /// Flat retained regression design including any explicit constant,
    /// omitting absorbed effects and using observed treatment for IV. PCA
    /// stores component scores. If present, shape is `n_obs × terms.len()`.
    pub design: Option<Vec<f64>>,
    /// Retained outcomes when supplied, flattened by row then equation.
    pub response: Option<Vec<f64>>,
    /// Explicit analytic weights, absent for unweighted fits.
    pub weights: Option<Vec<f64>>,
    /// Fitted values by row then equation when available. These include
    /// absorbed effects in panel regressions, conditional variances for GARCH
    /// and reconstructions for PCA. Linear state models return full-sample
    /// smoothed signals excluding measurement shocks. These can use later
    /// observations. Basic Kalman reports omit this array.
    pub fitted: Option<Vec<f64>>,
    /// Model residuals or innovations, when supplied, by row then equation.
    pub residuals: Option<Vec<f64>>,
    /// Maximized or conditional log likelihood, absent when unsupported or degenerate.
    pub log_likelihood: Option<f64>,
    /// Same-sample intercept-only likelihood, or zero-mean null without an intercept.
    pub null_log_likelihood: Option<f64>,
    /// Akaike criterion using the fitted likelihood parameter count.
    /// Absent when the model lacks a comparable likelihood or parameter count.
    pub aic: Option<f64>,
    /// Schwarz criterion with the log sample-size penalty. Absent when
    /// the model lacks a comparable likelihood or parameter count.
    pub bic: Option<f64>,
    /// Ordinary or analytically weighted R², including absorbed effects
    /// for panel regressions. Absent for unsupported models or undefined
    /// response variation.
    pub r_squared: Option<f64>,
    /// Largest absolute autoregressive companion root, dimensionless.
    /// Absent for models without a reported autoregressive stability measure.
    pub spectral_radius: Option<f64>,
    /// Number of forecast periods, zero for cross-sectional models.
    pub horizon: usize,
    /// Resolved two-sided coverage probability.
    pub level: f64,
    /// Common coefficient critical quantile when available. The posterior
    /// Student t scale can differ from the reported standard deviation.
    pub critical: Option<f64>,
    /// Meaning of supported coefficient intervals.
    pub coefficient_band: ReportBand,
    /// Meaning of supported out-of-sample intervals.
    pub prediction_band: ReportBand,
    /// True for Bonferroni simultaneous coverage within each table.
    pub simultaneous: bool,
    /// Equation-major coefficient rows in the requested term order.
    pub coefficients: Vec<ReportedCoefficient>,
    /// Step-major out-of-sample rows, empty when no predictions were requested.
    pub predictions: Vec<ReportedPrediction>,
    /// Diagnostics, undefined statistics and model-specific limitations.
    pub warnings: Vec<String>,
    /// Summary of sample size, term count and coverage followed by warnings
    /// in report order. Empty when logging is disabled.
    pub log: Vec<String>,
    /// Crate version and model-specific estimation details, absent unless
    /// replication was requested.
    pub replication: Option<String>,
    /// Full-precision coefficient CSV with a header. Missing numbers are empty
    /// fields. CSV quoting preserves original labels. Import untrusted labels
    /// as text to prevent spreadsheet formula evaluation.
    pub csv: String,
    /// Full-precision prediction CSV with the same label and missing-value
    /// conventions as [`Self::csv`]. Header only when there are no predictions.
    pub prediction_csv: String,
    /// Rounded plain-text summary.
    pub text: String,
    /// HTML escaped during rendering. Display saved markup only from
    /// trusted sources. [`Self::validate`] does not verify presentation strings.
    pub html: String,
    /// Escaped LaTeX tables using standard tabular environments.
    pub latex: String,
}
