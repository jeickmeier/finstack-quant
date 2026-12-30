//! Semiparametric estimation at the low positive Fourier frequencies.
//! The retained grid starts just above the trimmed bins and ends at the
//! inclusive bandwidth. Boundary optima carry no interior normal test.

use crate::{
    check_work, check_workspace,
    frequency::regular_grid,
    map_core_numeric,
    scale::center_scaled,
    series::spectrum::{root, transform},
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, log, sin},
        special_functions::norm_cdf,
        stats::LeastSquares,
        summation::neumaier_sum,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::f64::consts::{PI, TAU};

/// Low-frequency estimate of the fractional order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MemoryMethod {
    /// Geweke–Porter-Hudak log-periodogram regression with an intercept.
    Gph,
    /// Robinson local Whittle criterion restricted to the closed interval [-0.5, 0.5].
    LocalWhittle,
}

/// Semiparametric test of a proposed fractional order.
///
/// The retained bins run from `trim + 1` through `bandwidth`. Both settings
/// are counts of Fourier bins, independent of the units of the input levels.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MemoryTestSpec {
    /// Equally spaced finite levels in time order.
    pub y: Vec<f64>,
    /// Optional consecutive integer periods aligned with the observations.
    pub periods: Option<Vec<i32>>,
    /// Choice of log-periodogram regression or restricted local Whittle fit.
    pub method: MemoryMethod,
    /// Highest positive Fourier bin to include, strictly below Nyquist.
    pub bandwidth: usize,
    /// Skip this many lowest positive bins. Keep at least three bins.
    pub trim: usize,
    /// Fractional order under the null, strictly between -0.5 and 0.5.
    pub null: f64,
}

/// Fractional order and asymptotic inference, conditional on frequency selection.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MemoryTestFit {
    /// Length of the regular series determining the Fourier grid.
    pub n_obs: usize,
    /// Estimator used to obtain the order and asymptotic standard error.
    pub method: MemoryMethod,
    /// Index of the highest included positive Fourier frequency.
    pub bandwidth: usize,
    /// Number of omitted lowest positive bins.
    pub trim: usize,
    /// Number of frequencies used for the estimate.
    pub retained: usize,
    /// Estimated fractional order. The regression estimate is unrestricted.
    pub d: f64,
    /// True at either endpoint of the local Whittle search.
    pub boundary: bool,
    /// Asymptotic interior standard error, assuming negligible trimming for local Whittle.
    pub std_error: f64,
    /// Conventional least-squares slope standard error for GPH only.
    pub regression_std_error: Option<f64>,
    /// Tested value of the fractional order.
    pub null: f64,
    /// Normal statistic based on the asymptotic standard error, omitted at a boundary.
    pub statistic: Option<f64>,
    /// Two-sided normal probability, omitted at a boundary.
    pub p_value: Option<f64>,
}

/// Estimate fractional memory from the positive bins of the untapered periodogram.
///
/// Both methods remove the sample mean, exclude zero and Nyquist frequencies,
/// and use no padding. Normal inference requires a growing number of low bins
/// whose share of the full sample vanishes. Local Whittle also assumes that
/// the number trimmed is negligible relative to the bandwidth.
///
/// # Arguments
///
/// * `spec` - In [`crate::MemoryTestSpec`], supply finite, equally spaced levels and
///   choose log-periodogram regression or local Whittle estimation. Bandwidth is the
///   last positive Fourier bin below Nyquist to include. After trimming the lowest
///   positive bins, retain at least three. Set a null fractional order strictly
///   between −0.5 and 0.5.
///
/// # Returns
///
/// A [`crate::MemoryTestFit`] over the selected bins. At a local Whittle
/// boundary, the order is retained but the normal statistic and p-value
/// are absent. Only GPH supplies a separate regression standard error.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{memory_test, MemoryMethod, MemoryTestSpec};
///
/// let fit = memory_test(&MemoryTestSpec {
///     y: vec![2., -1., 4., 3., 1., -2., 3., 1., 0., 2., -3., -1.],
///     periods: None, method: MemoryMethod::Gph, bandwidth: 5, trim: 1, null: 0.,
/// })?;
/// assert_eq!(fit.retained, 4);
/// assert!(fit.regression_std_error.is_some());
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Rejects gaps, nonfinite levels, unsupported null values, invalid bin ranges,
/// unresolved power, singular regression and excessive work or storage.
///
/// # References
///
/// - Geweke and Porter-Hudak (1983),
///   [The Estimation and Application of Long Memory Time Series Models](https://doi.org/10.1111/j.1467-9892.1983.tb00371.x).
///   See the log-periodogram estimator.
/// - Robinson (1995),
///   [Gaussian Semiparametric Estimation of Long Range Dependence](https://doi.org/10.1214/aos/1176324317).
///   See the local Whittle estimator.
pub fn memory_test(spec: &MemoryTestSpec) -> Result<MemoryTestFit> {
    let n = spec.y.len();
    regular_grid(&spec.y, spec.periods.as_deref())?;
    let retained = spec.bandwidth.saturating_sub(spec.trim);
    if retained < 3
        || spec.bandwidth > n.saturating_sub(1) / 2
        || !spec.null.is_finite()
        || spec.null.abs() >= 0.5
    {
        return Err(Error::Validation(
            "Require at least three positive bins below Nyquist and a stationary null order".into(),
        ));
    }
    check_workspace(n.saturating_mul(24))?;
    check_work(
        n.saturating_mul(retained)
            .saturating_add(retained.saturating_mul(100)),
        "Memory estimation",
    )?;
    let (y, _, _) = center_scaled(&spec.y)?;
    let roots: Vec<_> = (0..n).map(|k| root(k, n)).collect();
    let mut log_power = Vec::with_capacity(retained);
    let mut regressor = Vec::with_capacity(retained);
    for k in spec.trim + 1..=spec.bandwidth {
        let z = transform(&y, &roots, k)?;
        let power = z.norm_sqr();
        if power <= 0. || !power.is_finite() {
            return Err(Error::Validation(format!(
                "Unresolved periodogram power at bin {k}"
            )));
        }
        // Constant scale factors disappear under intercept fitting or profiling.
        log_power.push(log(power));
        let omega = TAU * k as f64 / n as f64;
        regressor.push(match spec.method {
            MemoryMethod::Gph => -2. * log(2. * sin(omega / 2.)),
            MemoryMethod::LocalWhittle => log(omega),
        });
    }
    let m = retained as f64;
    let center = neumaier_sum(regressor.iter().copied())? / m;
    let (d, std_error, regression_std_error, boundary) = match spec.method {
        MemoryMethod::Gph => {
            let fit = LeastSquares::fit(&regressor, 1, &log_power, true, None)
                .map_err(|e| map_core_numeric("GPH log-periodogram regression", e))?;
            let xx = neumaier_sum(regressor.iter().map(|x| (x - center) * (x - center)))?;
            let rss = neumaier_sum(fit.residuals().iter().map(|u| u * u))?;
            (
                fit.coefficients()[1],
                PI / (6. * xx).sqrt(),
                Some((rss / (m - 2.) / xx).sqrt()),
                false,
            )
        }
        MemoryMethod::LocalWhittle => {
            let (d, boundary) = local_whittle(&regressor, &log_power, center)?;
            (d, 0.5 / m.sqrt(), None, boundary)
        }
    };
    let statistic = (!boundary).then_some((d - spec.null) / std_error);
    let p_value = statistic
        .map(|z| norm_cdf(-z.abs()).map(|p| 2. * p))
        .transpose()?;
    Ok(MemoryTestFit {
        n_obs: n,
        method: spec.method,
        bandwidth: spec.bandwidth,
        trim: spec.trim,
        retained,
        d,
        boundary,
        std_error,
        regression_std_error,
        null: spec.null,
        statistic,
        p_value,
    })
}

// The centered log-frequency score has the sign of the derivative. Its
// denominator is positive. Bisection is safe because the objective is convex.
fn local_whittle(log_freq: &[f64], log_power: &[f64], center: f64) -> Result<(f64, bool)> {
    let score = |d: f64| {
        neumaier_sum(log_freq.iter().zip(log_power).map(|(x, p)| {
            let z = x - center;
            z * exp(p + 2. * d * z)
        }))
    };
    let (mut a, mut b) = (-0.5, 0.5);
    if score(a)? >= 0. {
        return Ok((a, true));
    }
    if score(b)? <= 0. {
        return Ok((b, true));
    }
    for _ in 0..60 {
        let middle = (a + b) / 2.;
        if score(middle)? < 0. {
            a = middle;
        } else {
            b = middle;
        }
    }
    Ok(((a + b) / 2., false))
}
