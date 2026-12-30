use crate::{
    ArdlPredictionSpec, ArdlSpec, ArimaFit, BvarFit, CensoredSpec, ChoiceSpec, CountSpec, FeSpec,
    GarchFit, IvSpec, KalmanSpec, LinearFit, LinearStateSpec, LogitFit, PcaFit, QuantileFit,
    RegimeFit, RobustFit, SarimaSpec, VarFit, VolatilitySpec,
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Fitted model and original inputs needed to reconstruct the estimation sample.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ReportModel {
    /// Ordinary or analytically weighted linear regression.
    Linear {
        /// Original fit including covariance, interval level and reference degrees of freedom.
        fit: Box<LinearFit>,
        /// Flat retained observations by slope, without any implicit intercept.
        x: Vec<f64>,
        /// Original outcomes in retained row order.
        y: Vec<f64>,
        /// Label for the response equation.
        response: String,
        /// Original positive analytic weights, required exactly for weighted fits.
        weights: Option<Vec<f64>>,
        /// New flat predictor rows in fitted order for conditional mean inference.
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
        /// Original excluded instruments, flattened by observation then instrument.
        instruments: Vec<f64>,
        /// Label for the structural response equation.
        response: String,
    },
    /// Within regression with entity and optionally period effects.
    FixedEffects {
        /// Predictor labels, panel index, absorption and inference settings.
        spec: Box<FeSpec>,
        /// Original row-major predictors before demeaning, excluding absorbed effects.
        x: Vec<f64>,
        /// Original outcomes before any singleton pruning.
        y: Vec<f64>,
        /// Label for the response equation.
        response: String,
    },
    /// Binary logistic regression.
    Logit {
        /// Fitted binary model, including estimated probabilities and any ridge penalty.
        fit: Box<LogitFit>,
        /// Flat observations by predictor, excluding implicit constant.
        x: Vec<f64>,
        /// Original outcomes, zero or one in estimation order.
        y: Vec<f64>,
        /// Label for the response equation.
        response: String,
        /// New flat predictor rows for probability predictions, without a constant.
        predict: Option<Vec<f64>>,
    },
    /// Fit a count regression including known offsets and exposures.
    Count {
        /// Original counts, regressors, likelihood family and exposure settings.
        spec: Box<CountSpec>,
        /// Original response label.
        response: String,
        /// Select independent-row HC0 covariance over model-based inference. Defaults to false.
        #[serde(default)]
        robust: bool,
    },
    /// Fit a censored or truncated regression in observed units.
    Censored {
        /// Original sample, latent distribution and observation limits.
        spec: Box<CensoredSpec>,
        /// Original response label.
        response: String,
    },
    /// Fit binary, ordered or multinomial response probabilities.
    Choice {
        /// Category codes, predictor labels and original choice design.
        spec: Box<ChoiceSpec>,
        /// Original response label.
        response: String,
    },
    /// Huber regression with optional pairs-bootstrap inference.
    Robust {
        /// Stored Huber estimates, diagnostics and any bootstrap summary.
        fit: Box<RobustFit>,
        /// Original response label.
        response: String,
        /// Optional new predictor rows in fitted order, omitting implicit constants.
        predict: Option<Vec<f64>>,
    },
    /// Conditional quantiles with one equation per probability.
    Quantile {
        /// Stored estimates and bootstrap summaries in increasing quantile order.
        fit: Box<QuantileFit>,
        /// Original response label.
        response: String,
        /// Optional new predictor rows in fitted order, omitting implicit constants.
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
        /// Label for the response equation.
        response: String,
        /// Optional future periods and predictors for recursive prediction.
        predict: Option<Box<ArdlPredictionSpec>>,
    },
    /// Seasonal ARIMA using the original sample and model specification.
    Sarima {
        /// Training series, seasonal orders, parameter settings and forecast controls.
        spec: Box<SarimaSpec>,
        /// Label for the response equation.
        response: String,
    },
    /// State-space filtering with a fixed measurement matrix.
    Kalman {
        /// System matrices, initial distribution and forecast controls.
        spec: Box<KalmanSpec>,
        /// Observations flattened by time then series, with missing entries explicit.
        y: Vec<Option<f64>>,
        /// Response labels in observation order.
        names: Vec<String>,
        /// State labels in measurement-column order.
        states: Vec<String>,
    },
    /// General linear state-space model with fixed observation loadings.
    LinearState {
        /// Training sample, system matrices, initial distribution and forecast controls.
        spec: Box<LinearStateSpec>,
        /// Response labels in observation order.
        names: Vec<String>,
        /// State labels in measurement-column order.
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
        /// Original response label.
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
    /// Reduced-form vector autoregression.
    Var {
        /// Fitted equations and forecast error covariance matrices.
        fit: Box<VarFit>,
        /// Original time by series values, including the conditioning lags, flattened by date.
        x: Vec<f64>,
        /// Optional replacement forecast origin, exactly p rows by series oldest first.
        history: Option<Vec<f64>>,
    },
    /// Conjugate Bayesian VAR.
    Bvar {
        /// Fit including optional posterior draws for changing predictive coverage.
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
    pub terms: Option<Vec<String>>,
    /// Presentation decimals from zero through 15, default four. CSV always retains precision.
    pub digits: Option<usize>,
    /// Bonferroni coverage across coefficients and separately across predictions.
    /// Defaults to pointwise intervals.
    pub simultaneous: Option<bool>,
    /// Include model and estimation details in the presentation, default false.
    pub replication: Option<bool>,
    /// Attach a diagnostic log to this result only, default false.
    pub log: Option<bool>,
}

/// One report request. Settings never mutate a shared context.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReportSpec {
    /// Checked model-specific fit and additional inputs.
    pub model: ReportModel,
    /// Base settings, which may be reused across calls.
    pub options: Option<ReportOptions>,
    /// Call-local overrides. Unspecified properties retain the base settings.
    pub scope: Option<ReportOptions>,
}

/// Statistical interpretation of a bound pair.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReportBand {
    /// Sampling uncertainty of a coefficient or fitted conditional mean.
    #[default]
    Confidence,
    /// Pointwise bootstrap percentiles. An estimate may lie outside the interval.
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
    /// Lower confidence or credible endpoint in coefficient units.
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
    /// Sampling error of the fitted mean or innovation forecast error standard deviation.
    pub std_error: Option<f64>,
    /// Lower endpoint, if supported.
    pub lower: Option<f64>,
    /// Upper endpoint, if supported.
    pub upper: Option<f64>,
}

/// Full-precision model diagnostics and presentations. All flat sample
/// matrices are row-major, with equations or terms varying fastest.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ReportFit {
    /// Fitted estimator family.
    pub model: String,
    /// Original equation order.
    pub equations: Vec<String>,
    /// Coefficient and design column order after the requested permutation.
    pub terms: Vec<String>,
    /// Retained observations, after initial lags for VAR.
    pub n_obs: usize,
    /// Full design rank per equation if identified.
    pub rank: Option<usize>,
    /// Residual degrees of freedom per equation, where defined.
    pub residual_df: Option<usize>,
    /// Reference t degrees of freedom for coefficient inference, absent for normal reference.
    pub reference_df: Option<usize>,
    /// Numerical design rank cutoff if stored.
    pub cutoff: Option<f64>,
    /// Original zero-based retained row indices, if supplied by the estimator.
    pub rows: Vec<usize>,
    /// Flat retained regression design including any explicit constant,
    /// omitting absorbed effects and using observed treatment for IV.
    pub design: Option<Vec<f64>>,
    /// Flat retained outcomes in original units.
    pub response: Option<Vec<f64>>,
    /// Explicit analytic weights, absent for unweighted fits.
    pub weights: Option<Vec<f64>>,
    /// Flat model predictions on the retained data, including any absorbed effects.
    pub fitted: Option<Vec<f64>>,
    /// Observed minus fitted, in original units.
    pub residuals: Option<Vec<f64>>,
    /// Maximized or conditional log likelihood, absent when unsupported or degenerate.
    pub log_likelihood: Option<f64>,
    /// Same-sample intercept-only likelihood, or zero-mean null without an intercept.
    pub null_log_likelihood: Option<f64>,
    /// Akaike criterion counting all fitted likelihood parameters.
    pub aic: Option<f64>,
    /// Schwarz criterion counting all fitted likelihood parameters.
    pub bic: Option<f64>,
    /// Ordinary or analytically weighted R², including absorbed effects for panel regressions.
    pub r_squared: Option<f64>,
    /// Largest absolute autoregressive companion root.
    pub spectral_radius: Option<f64>,
    /// Number of forecast periods, zero for cross-sectional models.
    pub horizon: usize,
    /// Resolved two-sided coverage probability.
    pub level: f64,
    /// Coefficient critical quantile applied to the uncertainty scale.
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
    /// Optional call-local diagnostic messages.
    pub log: Vec<String>,
    /// Replication summary if requested.
    pub replication: Option<String>,
    /// Full-precision coefficient data with a CSV header. Missing numbers are empty fields.
    pub csv: String,
    /// Full-precision prediction data with a CSV header.
    pub prediction_csv: String,
    /// Rounded plain-text summary.
    pub text: String,
    /// Escaped HTML tables.
    pub html: String,
    /// Escaped LaTeX tables using standard tabular environments.
    pub latex: String,
}
