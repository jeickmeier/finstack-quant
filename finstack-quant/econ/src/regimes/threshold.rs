//! Hansen-style fixed-design supremum tests and threshold confidence sets.
//!
//! The robust supremum tests span all admissible delays. Confidence inversion
//! uses only the selected delay. The separate predictive bootstrap conditions
//! on the selected split and resamples residuals within regime.

use super::forecast::{RegimeForecast, RegimeForecastSpec, forecast};
use crate::{
    ThresholdFit, ThresholdSpec, check_level, check_work, check_workspace,
    regression::bootstrap::default_level,
    series::metric::{exceedance_count_with_ties, inclusive_p_value},
    switching::{Split, lagged, search},
};
use finstack_quant_core::math::summation::scaled_dot;
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, log1p},
        random::Pcg64Rng,
        stats::LeastSquares,
    },
};
use nalgebra::{DMatrix, DVector};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Threshold regression with a joint search over cutoffs and delays.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ThresholdTestSpec {
    /// Trim, lag order, observations and full candidate delay set.
    pub model: ThresholdSpec,
    /// Positive number of Gaussian multiplier paths shared across all tested
    /// splits and delays. More paths give finer upper-tail probability resolution.
    pub replications: usize,
    /// PCG seed from zero through 2^53 - 1.
    pub seed: u64,
    /// Confidence probability in (0, 1) for likelihood-ratio inversion,
    /// default 0.95. Forecast coverage is chosen separately.
    #[serde(default = "default_level")]
    pub level: f64,
    /// Positive Gaussian kernel bandwidth in driver units for heteroskedastic LR scaling.
    /// Omit to assume constant innovation variance for confidence sets.
    pub bandwidth: Option<f64>,
    /// Optional recursive simulations conditional on known future exogenous
    /// predictors and any external driver, one row per forecast period.
    pub forecast: Option<RegimeForecastSpec>,
}

/// Full-rank trimmed cutoff cell with both robust tests at that split.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ThresholdCell {
    /// SETAR delay in periods, absent for an external driver.
    pub delay: Option<usize>,
    /// Inclusive left endpoint in driver units.
    pub cutoff: f64,
    /// Exclusive right endpoint in driver units.
    pub next_cutoff: f64,
    /// Combined residual sum of squares across both equations in squared outcome units.
    pub rss: f64,
    /// HC0 statistic using common linear-model residuals.
    pub lm: f64,
    /// HC0 statistic using unrestricted regime residuals.
    pub wald: f64,
    /// Scaled likelihood ratio conditional on the selected delay, absent at other delays.
    pub lr: Option<f64>,
    /// Confidence-set membership of the entire half-open cell. Absent for
    /// other delays, which are outside the conditional inversion.
    pub accepted: Option<bool>,
}

/// Two-equation threshold regression with Gaussian multiplier inference.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ThresholdTestFit {
    /// Dates in the common estimation window.
    pub n_obs: usize,
    /// Selected least squares fit with regime memberships.
    pub fit: ThresholdFit,
    /// Estimated conditional means in chronological order.
    pub fitted: Vec<f64>,
    /// Observed outcome minus selected conditional mean, starting at `fit.first`.
    pub residuals: Vec<f64>,
    /// Pooled linear regression residual sum of squares.
    pub null_rss: f64,
    /// Largest robust Lagrange multiplier statistic across admissible cutoffs and delays.
    pub sup_lm: f64,
    /// Inclusive add-one upper-tail multiplier probability for the supremum LM.
    pub lm_p_value: f64,
    /// Largest robust Wald statistic across admissible cutoffs and delays.
    pub sup_wald: f64,
    /// Inclusive add-one upper-tail multiplier probability for the supremum Wald.
    pub wald_p_value: f64,
    /// Hansen asymptotic critical value on the scaled LR scale.
    pub critical: f64,
    /// Estimated variance ratio dividing the profile LR, or one without a bandwidth.
    pub variance_ratio: f64,
    /// Admissible splits in ascending delay and cutoff order. The union of
    /// cells with accepted equal to true is the conditional confidence set.
    pub profile: Vec<ThresholdCell>,
    /// Recursive forecasts conditional on the selected split, absent without a request.
    pub forecast: Option<RegimeForecast>,
}

fn singular() -> Error {
    Error::Validation(
        "Threshold inference requires nonsingular robust covariance at every split".into(),
    )
}

// A maps y into the lower-minus-upper coefficient contrast. With restricted
// residuals this is the efficient-score test in different coordinates. With
// unrestricted residuals it is the robust Wald test. Whiten both observed
// and multiplier contrasts by the same HC0 covariance for a given split.
fn statistic(
    contrast: &DVector<f64>,
    mut scores: DMatrix<f64>,
    errors: &[f64],
    multipliers: &DMatrix<f64>,
    maxima: &mut [f64],
) -> Result<f64> {
    for (mut column, &error) in scores.column_iter_mut().zip(errors) {
        column.scale_mut(error);
    }
    let factor = (&scores * scores.transpose())
        .cholesky()
        .ok_or_else(singular)?
        .l();
    let observed = factor
        .solve_lower_triangular(contrast)
        .ok_or_else(singular)?
        .norm_squared();
    let simulated = factor
        .solve_lower_triangular(&scores)
        .ok_or_else(singular)?
        * multipliers;
    for (m, draw) in maxima.iter_mut().zip(simulated.column_iter()) {
        let value = draw.norm_squared();
        if !(value.is_finite() && observed.is_finite()) {
            return Err(singular());
        }
        *m = m.max(value);
    }
    Ok(observed)
}

fn contrast_map(
    split: &Split,
    groups: [&[usize]; 2],
    n: usize,
) -> Result<(DMatrix<f64>, Vec<f64>)> {
    let k = split.equations[0].coefficients().len();
    let mut a = DMatrix::zeros(k, n);
    let mut residuals = vec![0.; n];
    for (i, rows) in groups.into_iter().enumerate() {
        let f = &split.equations[i];
        let weights = f.coefficient_weights()?;
        let sign = if i == 0 { 1. } else { -1. };
        for (j, &row) in rows.iter().enumerate() {
            residuals[row] = f.residuals()[j];
            for r in 0..k {
                a[(r, row)] = sign * weights[r * rows.len() + j];
            }
        }
    }
    Ok((a, residuals))
}

fn lr_scale(
    spec: &ThresholdTestSpec,
    fit: &ThresholdFit,
    x: &[f64],
    residuals: &[f64],
) -> Result<f64> {
    let Some(h) = spec.bandwidth else {
        return Ok(1.);
    };
    let delay = fit.delay.unwrap_or_default();
    let z = spec.model.driver.as_ref().unwrap_or(&spec.model.y);
    let diff: Vec<_> = fit.coefficients[0]
        .iter()
        .zip(&fit.coefficients[1])
        .map(|(a, b)| a - b)
        .collect();
    let p = diff.len() - 1;
    let (mut num, mut den) = (0., 0.);
    for (t, &e) in residuals.iter().enumerate() {
        let u = (z[fit.first + t - delay] - fit.cutoff) / h;
        let d = diff[0] + scaled_dot(&diff[1..], &x[t * p..(t + 1) * p])?;
        let w = exp(-0.5 * u * u) * d * d;
        num += w * e * e;
        den += w;
    }
    let ratio = (num / den) / (fit.rss / residuals.len() as f64);
    if ratio > 0. && ratio.is_finite() {
        Ok(ratio)
    } else {
        Err(Error::Validation(
            "Unidentified kernel variance ratio at the estimated cutoff".into(),
        ))
    }
}

/// Search a trimmed two-regime model and test the linear null over the entire grid.
///
/// Gaussian multipliers are shared across splits and delays. Confidence
/// inversion conditions on the selected delay, using Hansen's shrinking-effect
/// asymptotic calibration. Its interpretation requires an identified threshold.
///
/// # Arguments
///
/// * `spec` - [`crate::ThresholdTestSpec`] supplies the same chronological
///   design, trim and driver or delays as [`crate::threshold()`]. Set a
///   positive multiplier count and a seed below 2^53 for the linearity tests.
///   Set `level` in (0, 1) for cutoff confidence and supply a positive
///   bandwidth in driver units for heteroskedastic scaling, or omit it
///   for constant variance. Optional forecasts use their own simulation
///   settings and require future predictors and any external triggers.
///
/// # Returns
///
/// The least-squares fit and grid-wide multiplier tests. For the selected
/// delay, union the accepted half-open cutoff cells to read the confidence
/// set. Optional prediction bands hold the selected equations and supplied
/// scenarios fixed, drawing centered residuals from the active regime at
/// each step. The forecast draws are separate from the test multipliers.
///
/// # Errors
///
/// Rejects invalid samples, work exceeding the budget, singular robust score
/// covariance, unidentified residual variance or unsupported forecast inputs.
///
/// # Examples
///
/// Specify future triggers separately from the historical search grid.
///
/// ```
/// use finstack_quant_econ::{RegimeForecastSpec, ThresholdSpec, ThresholdTestSpec, threshold_test};
///
/// let result = threshold_test(&ThresholdTestSpec {
///     model: ThresholdSpec {
///         y: vec![1., 2., 1., 2., 9., 8., 9., 8.],
///         names: vec![], x: vec![], lags: 0,
///         driver: Some(vec![1., 1., 2., 2., 3., 3., 4., 4.]),
///         delays: vec![], trim: 0.2,
///     },
///     replications: 199, seed: 12, level: 0.95, bandwidth: None,
///     forecast: Some(RegimeForecastSpec {
///         horizon: 2, draws: 200, seed: 7, level: 0.9,
///         future_driver: Some(vec![2., 3.]), future_x: vec![],
///     }),
/// })?;
/// assert_eq!(result.forecast.as_ref().map(|f| f.mean.len()), Some(2));
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Hansen (1996), [Inference When a Nuisance Parameter Is Not Identified under the Null Hypothesis](https://users.ssc.wisc.edu/~behansen/papers/ecnmt_96.html).
///   The linearity tests search the full trimmed grid.
/// * Hansen (2000), [Sample Splitting and Threshold Estimation](https://doi.org/10.1111/1468-0262.00124).
///   The confidence set conditions on the selected delay.
pub fn threshold_test(spec: &ThresholdTestSpec) -> Result<ThresholdTestFit> {
    check_level(spec.level)?;
    let m = &spec.model;
    let b = spec.replications;
    if b == 0
        || spec.seed >= 1_u64 << 53
        || spec.bandwidth.is_some_and(|h| !h.is_finite() || h <= 0.)
    {
        return Err(Error::Validation(
            "Check multiplier count, seed and bandwidth".into(),
        ));
    }
    let first = m
        .lags
        .max(m.delays.iter().copied().max().unwrap_or_default());
    let (terms, x) = lagged(&m.y, &m.names, &m.x, m.lags, first)?;
    let y = &m.y[first..];
    let n = y.len();
    let k = terms.len();
    let grids = n.saturating_mul(m.delays.len().max(1));
    check_work(
        grids
            .saturating_mul(n)
            .saturating_mul(k)
            .saturating_mul(k.saturating_add(b))
            .saturating_mul(2),
        "Threshold tests",
    )?;
    check_workspace(
        grids
            .saturating_mul(20)
            .saturating_add(n.saturating_mul(32 * k + 4 * b)),
    )?;
    let null = LeastSquares::fit(&x, k - 1, y, true, None)?;
    let null_rss = null.rss()?;
    let mut rng = Pcg64Rng::new(spec.seed, 0);
    let mut normals = DMatrix::zeros(n, b);
    for v in normals.iter_mut() {
        *v = rng.normal(0., 1.)?;
    }
    let mut lm_draws = vec![0.; b];
    let mut wald_draws = vec![0.; b];
    let mut profile = Vec::new();
    let mut sup_lm = 0_f64;
    let mut sup_wald = 0_f64;
    let mut residuals = Vec::new();
    let mut best = f64::INFINITY;
    let fit = search(m, |split, groups, next_cutoff| {
        let (a, errors) = contrast_map(split, groups, n)?;
        let d = DVector::from_iterator(
            k,
            split.equations[0]
                .coefficients()
                .iter()
                .zip(split.equations[1].coefficients())
                .map(|(l, r)| l - r),
        );
        let lm = statistic(&d, a.clone(), null.residuals(), &normals, &mut lm_draws)?;
        let wald = statistic(&d, a, &errors, &normals, &mut wald_draws)?;
        sup_lm = sup_lm.max(lm);
        sup_wald = sup_wald.max(wald);
        if split.rss < best {
            best = split.rss;
            residuals = errors;
        }
        profile.push(ThresholdCell {
            delay: split.delay,
            cutoff: split.cutoff,
            next_cutoff,
            rss: split.rss,
            lm,
            wald,
            lr: None,
            accepted: None,
        });
        Ok(())
    })?;
    if fit.rss <= f64::EPSILON * f64::EPSILON * null_rss {
        return Err(Error::Validation(
            "Threshold inference needs positive residual variance".into(),
        ));
    }
    let variance_ratio = lr_scale(spec, &fit, &x, &residuals)?;
    let critical = -2. * log1p(-spec.level.sqrt());
    for cell in profile.iter_mut().filter(|cell| cell.delay == fit.delay) {
        let lr = n as f64 * (cell.rss - fit.rss) / fit.rss / variance_ratio;
        if !lr.is_finite() {
            return Err(Error::Computation("Threshold LR overflow".into()));
        }
        cell.lr = Some(lr);
        cell.accepted = Some(lr <= critical);
    }
    let tail = |stat: f64, v: &[f64]| {
        inclusive_p_value(
            exceedance_count_with_ties(stat, v, 64. * f64::EPSILON * stat.max(1.)),
            b,
        )
    };
    let prediction = if let Some(f) = &spec.forecast {
        let mut pools = vec![vec![], vec![]];
        for (&e, &s) in residuals.iter().zip(&fit.states) {
            pools[usize::from(s)].push(e);
        }
        Some(forecast(
            f,
            &m.y,
            fit.delay,
            m.names.len(),
            &fit.coefficients,
            pools,
            |z| Ok(f64::from(z > fit.cutoff)),
        )?)
    } else {
        None
    };
    Ok(ThresholdTestFit {
        n_obs: n,
        fit,
        fitted: y.iter().zip(&residuals).map(|(y, e)| y - e).collect(),
        residuals,
        null_rss,
        sup_lm,
        sup_wald,
        lm_p_value: tail(sup_lm, &lm_draws),
        wald_p_value: tail(sup_wald, &wald_draws),
        critical,
        variance_ratio,
        profile,
        forecast: prediction,
    })
}
