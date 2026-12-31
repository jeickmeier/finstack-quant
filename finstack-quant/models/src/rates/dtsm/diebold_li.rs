//! Diebold-Li (2006) dynamic Nelson-Siegel model.
//!
//! Extends the static Nelson-Siegel framework by treating the three factors
//! (level, slope, curvature) as time-varying and modeling their dynamics
//! via a VAR(1) process. Enables yield curve forecasting and scenario
//! generation.
//!
//! # Model
//!
//! Cross-section (measurement equation):
//! ```text
//! y(t, tau_i) = beta1(t) * 1
//!             + beta2(t) * ((1 - exp(-lambda * tau_i)) / (lambda * tau_i))
//!             + beta3(t) * ((1 - exp(-lambda * tau_i)) / (lambda * tau_i) - exp(-lambda * tau_i))
//!             + epsilon(t, tau_i)
//! ```
//!
//! Dynamics (transition equation):
//! ```text
//! beta(t+1) = intercept + Phi * beta(t) + eta(t)
//! ```
//!
//! where Phi is a 3x3 VAR(1) coefficient matrix and eta ~ N(0, Q).
//!
//! # References
//!
//! - Diebold, F. X., & Li, C. (2006). "Forecasting the Term Structure of
//!   Government Bond Yields." *Journal of Econometrics*, 130(2), 337-364. `docs/REFERENCES.md#diebold-li-2006`
//!
//! - Diebold, F. X., & Rudebusch, G. D. (2013). *Yield Curve Modeling and
//!   Forecasting: The Dynamic Nelson-Siegel Approach*. Princeton UP. `docs/REFERENCES.md#nelson-siegel-1987`

use super::var::{Design, Dynamics};
use finstack_quant_core::Error;
use nalgebra::{DMatrix, DVector};
use serde::{Deserialize, Serialize};

use super::types::{FactorTimeSeries, YieldForecast, YieldPanel, validate_tenors};

/// Diebold-Li (2006) dynamic Nelson-Siegel model.
///
/// See module-level documentation for model details.
#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(try_from = "RawDieboldLi")]
pub struct DieboldLi {
    /// Decay parameter lambda (fixed, not estimated).
    lambda: f64,
    /// Extracted factor time series (populated after `extract_factors`).
    factors: Option<FactorTimeSeries>,
    /// Stable affine VAR dynamics, available after fitting the factor history.
    dynamics: Option<Dynamics>,
    /// Observation interval of the fitted transition.
    cadence: Option<String>,
    /// Tenor grid from the input panel.
    tenors: Vec<f64>,
}

/// Raw deserialization state of [`DieboldLi`].
///
/// Mirrors the serialized field layout exactly; conversion re-applies the
/// builder's lambda validation and rejects unknown fields.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct RawDieboldLi {
    /// Decay parameter lambda.
    lambda: f64,
    /// Extracted factor time series.
    factors: Option<FactorTimeSeries>,
    /// Stable affine VAR dynamics, available after fitting the factor history.
    dynamics: Option<Dynamics>,
    /// Observation interval of the fitted transition.
    cadence: Option<String>,
    /// Tenor grid from the input panel.
    tenors: Vec<f64>,
}

impl TryFrom<RawDieboldLi> for DieboldLi {
    type Error = finstack_quant_core::Error;

    fn try_from(raw: RawDieboldLi) -> finstack_quant_core::Result<Self> {
        let mut model = Self::new(raw.lambda)?;
        if raw.dynamics.is_some() != raw.cadence.is_some() {
            return Err(Error::Validation(
                "Diebold-Li cadence must accompany dynamics".into(),
            ));
        };
        if let Some(factors) = &raw.factors {
            factors.validate()?;
            validate_tenors(&raw.tenors)?;
            if raw.tenors.len() < 3 || factors.residuals.ncols() != raw.tenors.len() {
                return Err(finstack_quant_core::Error::Validation(
                    "DieboldLi tenors must match the extracted factor residual columns".into(),
                ));
            }
            Design::new(ns_loading_matrix(raw.lambda, &raw.tenors))?;
            if let Some(dynamics) = &raw.dynamics {
                if let Some(cadence) = &raw.cadence {
                    super::types::check_cadence(
                        cadence,
                        factors.dates.as_deref(),
                        factors.num_dates(),
                    )?;
                }
                dynamics.validate_restored(&factors.factors)?;
            }
        } else if !raw.tenors.is_empty() || raw.dynamics.is_some() {
            return Err(Error::Validation(
                "Diebold-Li cannot carry tenors or dynamics without extracted factors".into(),
            ));
        }
        model.factors = raw.factors;
        model.dynamics = raw.dynamics;
        model.cadence = raw.cadence;
        model.tenors = raw.tenors;
        Ok(model)
    }
}

impl DieboldLi {
    /// Create a model with the given decay parameter.
    ///
    /// # Arguments
    ///
    /// * `lambda` - Finite positive decay in inverse maturity years. The
    ///   published monthly 0.0609 corresponds to 0.7308 in these units.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when `lambda` is non-finite or
    /// not strictly positive.
    pub fn new(lambda: f64) -> finstack_quant_core::Result<Self> {
        if !lambda.is_finite() || lambda <= 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Lambda must be positive and finite, got {lambda}"
            )));
        }
        Ok(Self {
            lambda,
            factors: None,
            dynamics: None,
            cadence: None,
            tenors: Vec::new(),
        })
    }

    /// Extract time-varying Nelson-Siegel factors from a yield panel via OLS.
    ///
    /// For each date t, solves the cross-sectional regression:
    ///   y(t) = X * beta(t) + epsilon(t)
    ///
    /// where X is the N x 3 NS loading matrix (fixed given lambda and tenors).
    ///
    /// # Arguments
    ///
    /// * `panel` - Validated yield observations by date and tenor, with decimal yields and tenors in years; at least three tenors are required. The extracted factors replace this model's stored factor history and invalidate previously fitted VAR dynamics; call `fit_var` before forecasting again.
    ///
    /// # Errors
    /// - Panel has fewer than 3 tenors (underdetermined system)
    /// - OLS system is singular
    pub fn extract_factors(mut self, panel: &YieldPanel) -> finstack_quant_core::Result<Self> {
        let n = panel.num_tenors();
        let t = panel.num_dates();

        if n < 3 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Need at least 3 tenors for factor extraction, got {n}"
            )));
        }

        validate_tenors(&panel.tenors)?;
        if panel.yields.ncols() != n || t < 2 {
            return Err(Error::Validation(
                "Yield panel rows and tenor columns must align".into(),
            ));
        }
        self.tenors = panel.tenors.clone();
        let x = ns_loading_matrix(self.lambda, &self.tenors);
        let factors = Design::new(x.clone())?
            .solve(panel.yields.transpose())?
            .transpose();
        let residuals = &panel.yields - &factors * x.transpose();
        let r_squared = panel
            .yields
            .column_iter()
            .zip(residuals.column_iter())
            .map(|(obs, residual)| tenor_score(obs.as_slice(), residual.as_slice()))
            .collect::<finstack_quant_core::Result<Vec<_>>>()?;
        let r_squared_avg = FactorTimeSeries::mean_score(&r_squared)?;

        let history = FactorTimeSeries {
            dates: panel.dates.clone(),
            factors,
            residuals,
            r_squared,
            r_squared_avg,
        };
        history.validate()?;
        self.factors = Some(history);
        self.dynamics = None;
        self.cadence = None;

        Ok(self)
    }

    /// Extract factors from `panel` and fit the VAR(1) dynamics in one step.
    ///
    /// Equivalent to [`Self::extract_factors`] followed by [`Self::fit_var`];
    /// the result is ready for [`Self::forecast`].
    ///
    /// # Arguments
    ///
    /// * `panel` - Yield panel (rows = dates, columns = tenors in years) of
    ///   continuously compounded zero rates in decimal units.
    /// * `cadence` - Equal steps declared as `indexed` for undated rows. Dated
    ///   observations require a Gregorian period kind (daily, weekly, monthly,
    ///   quarterly, semi_annual, annual) or `business:<calendar-id>`.
    ///
    /// # Errors
    ///
    /// Propagates the validation errors of [`Self::extract_factors`] (fewer
    /// than three tenors, singular loading matrix) and [`Self::fit_var`]
    /// (fewer than six observations, rank deficiency or unstable dynamics).
    pub fn fit(self, panel: &YieldPanel, cadence: &str) -> finstack_quant_core::Result<Self> {
        self.extract_factors(panel)?.fit_var(cadence)
    }

    /// Fit the one-step affine VAR(1) to an extracted factor history.
    ///
    /// The four-column design contains an intercept and three lagged factors.
    /// With T dates, the T−1 transitions leave T−5 residual degrees of freedom.
    /// Singular innovation covariance is valid.
    ///
    /// # Arguments
    ///
    /// * `cadence` - Equal steps declared as `indexed` for undated rows. Dated
    ///   observations require a Gregorian period kind (daily, weekly, monthly,
    ///   quarterly, semi_annual, annual) or `business:<calendar-id>`.
    ///
    /// # Errors
    ///
    /// Rejects missing factors, fewer than six dates, rank deficiency, unstable
    /// transitions or numerical failures in the regression or innovation root.
    pub fn fit_var(mut self, cadence: &str) -> finstack_quant_core::Result<Self> {
        let history = self.factors.as_ref().ok_or_else(|| {
            Error::Validation("Factors not extracted -- call extract_factors first".into())
        })?;
        super::types::check_cadence(cadence, history.dates.as_deref(), history.num_dates())?;
        self.cadence = Some(cadence.into());
        self.dynamics = Some(Dynamics::fit(&history.factors)?);
        Ok(self)
    }

    /// Forecast fitted yields and their pointwise 95% Gaussian prediction intervals.
    ///
    /// The intervals reflect factor innovations conditional on the current
    /// factors and fitted parameters. They exclude measurement and estimation error.
    ///
    /// # Arguments
    ///
    /// * `horizon` - Consecutive observation steps from the last row, from 1
    ///   through `u32::MAX`. Each step has the cadence of the fitted history.
    ///
    /// # Errors
    ///
    /// Rejects an unfitted model, invalid horizon or unrepresentable forecast.
    pub fn forecast(&self, horizon: usize) -> finstack_quant_core::Result<YieldForecast> {
        let steps = u32::try_from(horizon)
            .ok()
            .filter(|&n| n > 0)
            .ok_or_else(|| {
                Error::Validation("Forecast horizon must be in 1..=4294967295".into())
            })?;
        let (Some(dynamics), Some(history)) = (&self.dynamics, &self.factors) else {
            return Err(Error::Validation(
                "VAR not fitted -- call fit_var first".into(),
            ));
        };
        let last = history.factors.row(history.num_dates() - 1).transpose();
        let (mean, root) = dynamics.forecast(last, steps)?;
        let x = self.loading_matrix();
        let yields = (&x * &mean).as_slice().to_vec();
        let projected = x * root;
        let mut lower_95 = Vec::with_capacity(yields.len());
        let mut upper_95 = Vec::with_capacity(yields.len());
        for (&y, row) in yields.iter().zip(projected.row_iter()) {
            let sd = row.iter().fold(0.0_f64, |norm, &v| norm.hypot(v));
            let width = 1.959_963_984_540_054 * sd;
            let (lower, upper) = (y - width, y + width);
            if !lower.is_finite()
                || !upper.is_finite()
                || (width > 0.0 && (lower >= y || upper <= y))
            {
                return Err(Error::Internal(
                    "VAR prediction interval is out of range or below yield resolution".into(),
                ));
            }
            lower_95.push(lower);
            upper_95.push(upper);
        }
        Ok(YieldForecast {
            horizon,
            yields,
            tenors: self.tenors.clone(),
            factors: [mean[0], mean[1], mean[2]],
            lower_95,
            upper_95,
        })
    }

    /// Access the extracted factor time series.
    #[must_use]
    pub fn factors(&self) -> Option<&FactorTimeSeries> {
        self.factors.as_ref()
    }

    /// Stable one-step transition matrix in level, slope, curvature order.
    #[must_use]
    pub fn phi(&self) -> Option<&DMatrix<f64>> {
        self.dynamics.as_ref().map(|fit| &fit.phi)
    }

    /// One-step affine intercept in decimal yield units, or `None` before fitting.
    #[must_use]
    pub fn intercept(&self) -> Option<&DVector<f64>> {
        self.dynamics.as_ref().map(|fit| &fit.intercept)
    }

    /// Stationary factor mean solving `(I − Phi) mean = intercept` in decimal yield units.
    ///
    /// # Errors
    ///
    /// Returns `None` before fitting and an error if the solve cannot produce a
    /// finite mean. Forecasts are computed independently of this diagnostic.
    pub fn long_run_mean(&self) -> finstack_quant_core::Result<Option<DVector<f64>>> {
        self.dynamics
            .as_ref()
            .map(Dynamics::long_run_mean)
            .transpose()
    }

    /// One-step innovation covariance in squared decimal yield units.
    ///
    /// # Errors
    ///
    /// Returns `None` before fitting and an error if the covariance cannot be
    /// represented from its stored triangular root.
    pub fn q_cov(&self) -> finstack_quant_core::Result<Option<DMatrix<f64>>> {
        self.dynamics.as_ref().map(Dynamics::covariance).transpose()
    }

    /// Lambda value used for this model.
    #[must_use]
    pub fn lambda(&self) -> f64 {
        self.lambda
    }

    /// Tenor grid (years) recorded by the last [`Self::extract_factors`] call;
    /// empty before extraction.
    #[must_use]
    pub fn tenors(&self) -> &[f64] {
        &self.tenors
    }

    /// Nelson-Siegel loading matrix for the current lambda and tenor grid.
    ///
    /// Returns an N x 3 matrix where column 0 = level loading (all 1s),
    /// column 1 = slope loading, column 2 = curvature loading.
    #[must_use]
    pub fn loading_matrix(&self) -> DMatrix<f64> {
        ns_loading_matrix(self.lambda, &self.tenors)
    }
}

/// Scale each norm separately. Center after subtracting a reference so
/// adjacent represented observations retain their dispersion.
fn tenor_score(
    observations: &[f64],
    residuals: &[f64],
) -> finstack_quant_core::Result<Option<f64>> {
    use finstack_quant_core::math::summation::neumaier_sum;
    if observations
        .iter()
        .all(|&v| (v - observations[0]).abs() == 0.0)
    {
        return Ok(None);
    }
    let exponent = |v: &[f64]| libm::frexp(v.iter().fold(0.0_f64, |max, x| max.max(x.abs()))).1;
    let obs_exp = exponent(observations);
    let res_exp = exponent(residuals);
    let origin = libm::ldexp(observations[0], -obs_exp);
    let offsets = || {
        observations
            .iter()
            .map(|&v| libm::ldexp(v, -obs_exp) - origin)
    };
    let mean = neumaier_sum(offsets())? / observations.len() as f64;
    let dispersion = neumaier_sum(offsets().map(|x| (x - mean).powi(2)))?;
    let error = neumaier_sum(residuals.iter().map(|&v| libm::ldexp(v, -res_exp).powi(2)))?;
    let score = 1.0 - libm::ldexp(error / dispersion, 2 * (res_exp - obs_exp));
    if !score.is_finite() {
        return Err(Error::Internal(
            "Diebold-Li tenor R-squared is out of range".into(),
        ));
    }
    Ok(Some(score))
}

/// Build the N x 3 Nelson-Siegel loading matrix for a given lambda and tenor grid.
///
/// Column 0: level = 1
/// Column 1: slope = (1 - exp(-lambda * tau)) / (lambda * tau)
/// Column 2: curvature = slope_loading - exp(-lambda * tau)
pub(crate) fn ns_loading_matrix(lambda: f64, tenors: &[f64]) -> DMatrix<f64> {
    let n = tenors.len();
    let mut x = DMatrix::zeros(n, 3);
    for (i, &tau) in tenors.iter().enumerate() {
        let lt = lambda * tau;
        let exp_lt = (-lt).exp();
        let slope = if lt.abs() < 1e-10 {
            1.0 // limit as lt -> 0
        } else {
            (1.0 - exp_lt) / lt
        };
        x[(i, 0)] = 1.0;
        x[(i, 1)] = slope;
        x[(i, 2)] = slope - exp_lt;
    }
    x
}

/// Evaluate the static Nelson-Siegel yield curve for a given decay parameter,
/// factor triple, and tenor grid.
///
/// This is the cross-sectional (measurement) equation of the Diebold-Li model
/// evaluated for a *single* date — the closed-form Nelson & Siegel (1987)
/// parametric curve:
///
/// ```text
/// y(tau) = beta1
///        + beta2 * ((1 - exp(-lambda * tau)) / (lambda * tau))
///        + beta3 * ((1 - exp(-lambda * tau)) / (lambda * tau) - exp(-lambda * tau))
/// ```
///
/// The three loadings are, in order, the **level** (constant 1, the long-run
/// yield), the **slope** (decays monotonically from 1 at `tau -> 0` to 0 at
/// long maturities, so `beta2` is the negative of the short-minus-long spread)
/// and the **curvature** (hump-shaped, zero at both ends, peaking where
/// `lambda * tau ~= 1.79`). The `tau -> 0` limit of the slope loading is 1 and
/// is handled exactly.
///
/// # Units
///
/// `tenors` are maturities in **years** and `lambda` is a per-year decay rate,
/// matching the workspace-wide tenor convention. Diebold & Li (2006) quote
/// `lambda = 0.0609` for maturities in **months**; because `lambda * tau` is
/// dimensionless the years-equivalent is `12 x 0.0609 = 0.7308`, which is the
/// default used by [`DieboldLi`]. Passing the raw months value alongside year
/// tenors would move the curvature peak from ~2.45 years to ~29 years and
/// distort the level/slope/curvature decomposition. Yields are returned in the
/// same units as the factors (decimals, e.g. `0.045` for 4.5%).
///
/// # Errors
///
/// Returns [`finstack_quant_core::Error::Validation`] if `lambda` is not finite and strictly
/// positive, if any factor is not finite, or if any tenor is not finite or is
/// negative.
///
/// # Arguments
///
/// * `lambda` - Exponential decay parameter per year; must be finite and `> 0`.
/// * `factors` - `[beta1, beta2, beta3]` = `[level, slope, curvature]`, in
///   decimal yield units.
/// * `tenors` - Maturities in years, each finite and `>= 0`. Order is preserved.
///
/// # Returns
///
/// One fitted yield per input tenor, in the same order as `tenors`.
///
/// # Examples
///
/// ```
/// use finstack_quant_models::rates::dtsm::nelson_siegel_yields;
///
/// // Level 6%, slope -2%, curvature +1% with the years-convention default lambda.
/// let ys = nelson_siegel_yields(0.7308, [0.06, -0.02, 0.01], &[0.0, 1.0, 30.0])
///     .expect("valid Nelson-Siegel inputs");
///
/// // At tau -> 0 the slope loading is 1 and the curvature loading is 0,
/// // so the short rate is beta1 + beta2.
/// assert!((ys[0] - 0.04).abs() < 1e-12);
/// // At long maturities both loadings vanish and the yield tends to beta1.
/// assert!((ys[2] - 0.059_543_878_851_351_23).abs() < 1e-12);
/// ```
///
/// # References
///
/// - Nelson, C. R., & Siegel, A. F. (1987). "Parsimonious Modeling of Yield
///   Curves." *Journal of Business*, 60(4), 473-489. `docs/REFERENCES.md#nelson-siegel-1987`
/// - Diebold, F. X., & Li, C. (2006). "Forecasting the Term Structure of
///   Government Bond Yields." *Journal of Econometrics*, 130(2), 337-364. `docs/REFERENCES.md#diebold-li-2006`
pub fn nelson_siegel_yields(
    lambda: f64,
    factors: [f64; 3],
    tenors: &[f64],
) -> finstack_quant_core::Result<Vec<f64>> {
    if !lambda.is_finite() || lambda <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "Nelson-Siegel lambda must be finite and positive, got {lambda}"
        )));
    }
    for (i, &beta) in factors.iter().enumerate() {
        if !beta.is_finite() {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Nelson-Siegel factor {i} must be finite, got {beta}"
            )));
        }
    }
    for (i, &tau) in tenors.iter().enumerate() {
        if !tau.is_finite() || tau < 0.0 {
            return Err(finstack_quant_core::Error::Validation(format!(
                "Nelson-Siegel tenor {i} must be finite and non-negative (years), got {tau}"
            )));
        }
    }

    let loadings = ns_loading_matrix(lambda, tenors);
    let beta = DVector::from_row_slice(&factors);
    Ok((loadings * beta).as_slice().to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;

    use super::super::panel_inputs;

    // Fixed Nelson-Siegel panels in decimal yield units were prepared
    // independently in NumPy. Horizons and bands below use least squares
    // with an intercept and T-5 residual degrees of freedom. Tolerances
    // allow binary64 SVD and regression conditioning error.
    fn standard_tenors() -> Vec<f64> {
        vec![0.25, 0.5, 1.0, 2.0, 3.0, 5.0, 7.0, 10.0, 20.0, 30.0]
    }

    #[test]
    fn constant_tenors_have_no_score_even_with_a_cross_sectional_residual() {
        let first = vec![0.01, 0.02, 0.02, 0.01];
        for (second_yield, has_dispersion) in [(0.02, false), (0.020_000_000_000_000_1, true)] {
            let second = vec![0.01, second_yield, 0.02, 0.01];
            let panel =
                YieldPanel::from_rows(vec![1.0, 2.0, 4.0, 8.0], vec![first.clone(), second], None)
                    .unwrap();
            let model = DieboldLi::new(std::f64::consts::LN_2)
                .unwrap()
                .extract_factors(&panel)
                .unwrap();
            let fit = model.factors().unwrap();
            assert!(fit.residuals.amax() > 8e-5);
            assert_eq!(fit.r_squared[0], None);
            assert_eq!(fit.r_squared_avg, None);
            if has_dispersion {
                assert!(fit.r_squared[1].is_some_and(|r| r < 0.0));
            } else {
                assert!(fit.r_squared.iter().all(Option::is_none));
            }
            assert!(fit.to_table().is_ok());
        }
    }

    #[test]
    fn new_annual_decay() {
        let model = DieboldLi::new(0.7308).unwrap();
        // Annualized example (12 × Diebold-Li's 0.0609 months value).
        assert!((model.lambda() - 0.7308).abs() < 1e-10);
    }

    #[test]
    fn new_custom_lambda() {
        let model = DieboldLi::new(0.05).unwrap();
        assert!((model.lambda() - 0.05).abs() < 1e-10);
    }

    #[test]
    fn new_rejects_invalid_lambda() {
        assert!(DieboldLi::new(0.0).is_err());
        assert!(DieboldLi::new(-0.1).is_err());
        assert!(DieboldLi::new(f64::NAN).is_err());
    }

    fn dated_panel() -> YieldPanel {
        let tenors = standard_tenors();
        // Twelve consecutive observations, annual decay 0.7308.
        let rows = panel_inputs(include_str!("fixtures/dated.csv"));
        let dates = (1..=12)
            .map(|day| {
                finstack_quant_core::dates::Date::from_calendar_date(
                    2025,
                    time::Month::January,
                    day,
                )
                .expect("valid date")
            })
            .collect();
        YieldPanel::from_rows(tenors, rows, Some(dates)).expect("valid panel")
    }

    #[test]
    fn fit_matches_extract_then_fit_var_and_keeps_dates() {
        let panel = dated_panel();
        let fitted = DieboldLi::new(0.7308)
            .unwrap()
            .fit(&panel, "daily")
            .unwrap();
        let stepwise = DieboldLi::new(0.7308)
            .unwrap()
            .extract_factors(&panel)
            .unwrap()
            .fit_var("daily")
            .unwrap();
        assert_eq!(fitted.phi(), stepwise.phi());
        assert_eq!(fitted.tenors(), panel.tenors.as_slice());
        let factors = fitted.factors().unwrap();
        assert_eq!(factors.dates.as_deref(), panel.dates.as_deref());
        assert_eq!(factors.num_dates(), 12);
        assert_eq!(factors.residuals.nrows(), 12);
    }

    #[test]
    fn extracting_new_factors_invalidates_previous_var_fit() {
        let panel = dated_panel();
        let fitted = DieboldLi::new(0.7308)
            .unwrap()
            .fit(&panel, "daily")
            .unwrap();
        assert!(fitted.forecast(1).is_ok());
        let extracted = fitted.extract_factors(&panel).unwrap();
        assert!(extracted.factors().is_some());
        assert!(extracted.intercept().is_none());
        assert!(extracted.long_run_mean().unwrap().is_none());
        assert!(extracted.phi().is_none());
        assert!(extracted.q_cov().unwrap().is_none());
        assert!(extracted.forecast(1).is_err());
        assert!(extracted.fit_var("daily").unwrap().forecast(1).is_ok());
    }

    #[test]
    fn extract_factors_recovers_known_ns() {
        let lambda = 0.0609;
        let tenors = standard_tenors();
        // Twenty dates with a 1 bp level change per date, fixed slope
        // and curvature. The decay here intentionally uses 0.0609.
        let levels = [
            0.06, 0.060_1, 0.060_2, 0.060_3, 0.060_4, 0.060_5, 0.060_6, 0.060_7, 0.060_8, 0.060_9,
            0.061, 0.061_1, 0.061_2, 0.061_3, 0.061_4, 0.061_5, 0.061_6, 0.061_7, 0.061_8, 0.061_9,
        ];
        let rows = panel_inputs(include_str!("fixtures/clean.csv"));
        let panel = YieldPanel::from_rows(tenors, rows, None).unwrap();
        let model = DieboldLi::new(lambda)
            .unwrap()
            .extract_factors(&panel)
            .unwrap();

        let fts = model.factors().unwrap();

        assert_eq!(fts.num_dates(), levels.len());
        for (i, level) in levels.into_iter().enumerate() {
            assert!(
                (fts.factors[(i, 0)] - level).abs() < 1e-10,
                "beta0 mismatch at date {i}"
            );
            assert!(
                (fts.factors[(i, 1)] + 0.02).abs() < 1e-10,
                "beta1 mismatch at date {i}"
            );
            assert!(
                (fts.factors[(i, 2)] - 0.01).abs() < 1e-10,
                "beta2 mismatch at date {i}"
            );
        }

        // Residuals should be effectively zero for clean NS data
        for i in 0..panel.num_dates() {
            for j in 0..panel.num_tenors() {
                assert!(
                    fts.residuals[(i, j)].abs() < 1e-10,
                    "Non-zero residual at ({i}, {j}): {}",
                    fts.residuals[(i, j)]
                );
            }
        }

        assert!((fts.r_squared_avg.expect("nonconstant tenors") - 1.0).abs() < 1e-12);
    }

    #[test]
    fn extract_factors_too_few_tenors() {
        let data = DMatrix::from_row_slice(3, 2, &[0.01, 0.02, 0.01, 0.02, 0.01, 0.02]);
        let panel = YieldPanel::new(data, vec![1.0, 2.0], None).unwrap();
        let model = DieboldLi::new(0.7308).unwrap();
        assert!(model.extract_factors(&panel).is_err());
    }

    #[test]
    fn loading_matrix_shape_and_level() {
        let model = DieboldLi::new(0.7308).unwrap();
        let tenors = standard_tenors();
        let panel = {
            YieldPanel::from_rows(
                tenors,
                vec![
                    vec![
                        0.03, 0.031, 0.032, 0.033, 0.034, 0.035, 0.036, 0.037, 0.038, 0.039
                    ];
                    5
                ],
                None,
            )
            .unwrap()
        };
        let model = model.extract_factors(&panel).unwrap();
        let x = model.loading_matrix();

        // Column 0 should be all 1s (level loading)
        for i in 0..x.nrows() {
            assert!((x[(i, 0)] - 1.0).abs() < 1e-15);
        }

        // Column 1 (slope) should be decreasing
        for i in 1..x.nrows() {
            assert!(x[(i, 1)] <= x[(i - 1, 1)] + 1e-15);
        }
    }

    #[test]
    fn var_fit_and_forecast_basic() {
        let panel = dated_panel();
        let model = DieboldLi::new(0.7308)
            .unwrap()
            .fit(&panel, "daily")
            .unwrap();
        let mean = model.long_run_mean().unwrap().unwrap();
        let transition = model.phi().unwrap();
        let intercept = model.intercept().unwrap();
        let covariance = model.q_cov().unwrap().unwrap();
        let stationary = DVector::from_row_slice(&[
            0.050_209_946_362_510_19,
            -0.020_087_804_238_206_827,
            0.010_005_041_485_942_334,
        ]);
        let drift = DVector::from_row_slice(&[
            0.036_392_235_183_779_95,
            -0.005_974_827_199_746_525,
            0.021_113_159_905_123_472,
        ]);
        let phi = DMatrix::from_row_slice(
            3,
            3,
            &[
                0.275_109_348_633_403_9,
                0.158_610_245_644_842_33,
                0.318_900_937_011_845_74,
                0.021_962_078_422_048_12,
                0.724_774_148_600_594_5,
                -0.065_623_976_168_547_87,
                -0.071_277_777_679_986_6,
                0.090_026_146_555_937_19,
                -0.571_795_471_786_140_4,
            ],
        );
        let q = DMatrix::from_row_slice(
            3,
            3,
            &[
                2.9870445034671693e-06,
                -3.055413570987685e-08,
                1.921882291112648e-07,
                -3.055413570987685e-08,
                2.83890709538021e-07,
                3.362834063407563e-08,
                1.921882291112648e-07,
                3.362834063407563e-08,
                5.887020785648203e-07,
            ],
        );
        assert!((mean - stationary).norm() < 1e-12);
        assert!((intercept - drift).norm() < 1e-12);
        assert!((transition - phi).norm() < 1e-11);
        assert!((covariance - q).norm() < 1e-15);

        // Columns are factors, ten yields, then the lower and upper 95%
        // limits. The independent controls cover every tenor at both horizons.
        let controls = super::super::fixture_rows::<33>(include_str!("fixtures/forecast.csv"));
        assert_eq!(controls.len(), 2);
        for (horizon, reference) in [1, 12].into_iter().zip(controls) {
            let fc = model.forecast(horizon).unwrap();
            assert_eq!(fc.tenors, panel.tenors);
            assert_eq!(fc.horizon, horizon);
            let outputs = fc
                .factors
                .iter()
                .chain(&fc.yields)
                .chain(&fc.lower_95)
                .chain(&fc.upper_95);
            assert_eq!(outputs.clone().count(), reference.len());
            for (value, expected) in outputs.zip(reference) {
                assert!(
                    (value - expected).abs() < 1e-12,
                    "horizon={horizon}, value={value}, expected={expected}"
                );
            }
        }
    }

    #[test]
    fn var_forecast_horizon_zero_rejected() {
        let lambda = 0.0609;
        let tenors = standard_tenors();
        let panel = YieldPanel::from_rows(
            tenors,
            panel_inputs(include_str!("fixtures/long.csv")),
            None,
        )
        .unwrap();
        let model = DieboldLi::new(lambda)
            .unwrap()
            .extract_factors(&panel)
            .unwrap()
            .fit_var("indexed")
            .unwrap();
        assert!(model.forecast(0).is_err());
    }

    #[test]
    fn forecast_without_var_rejected() {
        let tenors = standard_tenors();
        let panel = YieldPanel::from_rows(
            tenors,
            vec![
                vec![
                    0.03, 0.031, 0.032, 0.033, 0.034, 0.035, 0.036, 0.037, 0.038, 0.039
                ];
                20
            ],
            None,
        )
        .unwrap();
        let model = DieboldLi::new(0.7308)
            .unwrap()
            .extract_factors(&panel)
            .unwrap();
        // No fit_var called
        assert!(model.forecast(1).is_err());
    }

    #[test]
    fn nelson_siegel_yields_matches_closed_form() {
        let lambda = 0.7308;
        let tenors = standard_tenors();
        let (b0, b1, b2) = (0.06, -0.02, 0.01);

        let expected = [
            0.042_530_138_518_831_76,
            0.044_684_209_496_649_79,
            0.048_090_122_574_092_45,
            0.052_425_910_774_935_83,
            0.054_831_556_120_214_62,
            0.057_075_246_072_620_98,
            0.057_996_904_809_011_034,
            0.058_625_852_019_425_52,
            0.059_315_814_097_516_78,
            0.059_543_878_851_351_23,
        ];
        let actual = nelson_siegel_yields(lambda, [b0, b1, b2], &tenors).unwrap();

        assert_eq!(actual.len(), tenors.len());
        for (a, e) in actual.iter().zip(expected.iter()) {
            assert!((a - e).abs() < 1e-12, "got {a}, expected {e}");
        }
    }

    #[test]
    fn nelson_siegel_yields_endpoint_limits() {
        let (b0, b1, b2) = (0.06, -0.02, 0.01);
        let ys = nelson_siegel_yields(0.7308, [b0, b1, b2], &[0.0, 200.0]).unwrap();
        // tau -> 0: slope loading 1, curvature loading 0.
        assert!((ys[0] - 0.04).abs() < 1e-12);
        // The 200-year point still has a small residual slope loading.
        assert!((ys[1] - 0.059_931_581_828_133_546).abs() < 1e-12);
    }

    #[test]
    fn nelson_siegel_yields_curvature_peak_is_tenor_convention_consistent() {
        // With the years-convention default the curvature loading peaks at
        // ≈2.45 years (the ≈30-month peak of Diebold & Li's months lambda).
        let peak = nelson_siegel_yields(0.7308, [0.0, 0.0, 1.0], &[2.45]).unwrap()[0];
        assert!((peak - 0.298_425_313_984_801_1).abs() < 1e-12);
        for (tau, target) in [0.5, 1.0, 5.0, 10.0].into_iter().zip([
            0.143_740_994_843_109_1,
            0.227_940_508_454_969_66,
            0.240_700_648_906_483_54,
            0.136_074_486_008_042_4,
        ]) {
            let other = nelson_siegel_yields(0.7308, [0.0, 0.0, 1.0], &[tau]).unwrap()[0];
            assert!((other - target).abs() < 1e-12);
            assert!(
                other < peak,
                "curvature at {tau}y ({other}) should be < peak {peak}"
            );
        }
    }

    #[test]
    fn nelson_siegel_yields_rejects_invalid_inputs() {
        assert!(nelson_siegel_yields(0.0, [0.06, 0.0, 0.0], &[1.0]).is_err());
        assert!(nelson_siegel_yields(-0.5, [0.06, 0.0, 0.0], &[1.0]).is_err());
        assert!(nelson_siegel_yields(f64::NAN, [0.06, 0.0, 0.0], &[1.0]).is_err());
        assert!(nelson_siegel_yields(0.7308, [f64::NAN, 0.0, 0.0], &[1.0]).is_err());
        assert!(nelson_siegel_yields(0.7308, [0.06, 0.0, 0.0], &[-1.0]).is_err());
        assert!(nelson_siegel_yields(0.7308, [0.06, 0.0, 0.0], &[f64::INFINITY]).is_err());
    }

    #[test]
    fn nelson_siegel_yields_empty_tenors_is_empty() {
        let ys = nelson_siegel_yields(0.7308, [0.06, -0.02, 0.01], &[]).unwrap();
        assert!(ys.is_empty());
    }
}
