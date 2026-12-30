//! Historical [Hodrick–Prescott](https://business.columbia.edu/faculty/research/postwar-us-business-cycles-empirical-investigation)
//! smoothing and [fixed-count boosting](https://arxiv.org/abs/1905.00175).

use crate::{
    check_finite, check_work, check_workspace, ensure_finite_computation, scale::scaled_levels,
};
use finstack_quant_core::{Error, Result};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A regular univariate history and the penalty and pass count for HP smoothing.
///
/// Use one iteration for ordinary HP. For a data-dependent pass count see
/// [`crate::boosted_hp()`]. Both use later observations to estimate earlier trends.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HpSpec {
    /// At least three finite levels in chronological order.
    pub y: Vec<f64>,
    /// Consecutive integer periods aligned with the levels. Omit to start at zero.
    pub periods: Option<Vec<i32>>,
    /// Nonnegative finite weight on squared second differences per period.
    /// Zero interpolates the observations. No adjustment for frequency is made.
    pub lambda: f64,
    /// Positive number of passes, including the first ordinary HP fit.
    pub iterations: usize,
}

/// Full-sample two-sided decomposition, including both endpoints.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct HpFit {
    /// Consecutive integer dates shared by both components, in input order.
    pub periods: Vec<i32>,
    /// Smoothed levels after accumulating all passes, in input units.
    pub trend: Vec<f64>,
    /// Residual levels after the last smoothing pass, in input units.
    pub cycle: Vec<f64>,
    /// Weight applied to squared second differences in every pass.
    pub lambda: f64,
    /// Number of smoothing passes used, including the initial fit.
    pub iterations: usize,
}

/// Split a regular history into trend and cycle with the Hodrick–Prescott filter.
///
/// Each pass minimizes squared error plus `lambda` times the sum of squared
/// second differences of the fitted trend. Further passes smooth the previous
/// cycle and add the fitted component to the trend, following
/// fixed-count boosting. Future observations can change any estimate.
/// Use [`crate::boosted_hp()`] to select the pass count from the data.
///
/// # Arguments
///
/// * `spec` - Supply [`crate::HpSpec`] with at least three finite levels, oldest
///   first, and optional consecutive integer dates. Choose a finite, nonnegative
///   second-difference penalty for the sampling frequency. Zero interpolates the
///   data. Request one pass for ordinary HP or a larger count to smooth successive
///   residuals.
///
/// # Returns
///
/// An [`crate::HpFit`] with one trend and cycle value per input date.
/// Their sum recovers the input level up to rounding. Refit on a historical
/// prefix when estimating a trend at an earlier decision date.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::{HpSpec, hp};
///
/// let fit = hp(&HpSpec {
///     y: vec![10., 12., 11., 13., 14.], periods: None,
///     lambda: 1600., iterations: 1,
/// })?;
/// assert_eq!(fit.periods, [0, 1, 2, 3, 4]);
/// assert_eq!(fit.trend.len(), 5);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # Errors
///
/// Returns a validation error for invalid inputs or excessive work or storage,
/// and a computation error for a failed factorization or nonfinite result.
///
/// # References
///
/// - Hodrick and Prescott (1997),
///   [Postwar U.S. Business Cycles: An Empirical Investigation](https://business.columbia.edu/faculty/research/postwar-us-business-cycles-empirical-investigation).
/// - Phillips and Shi (2019, revised 2020),
///   [Boosting: Why You Can Use the HP Filter](https://arxiv.org/abs/1905.00175).
///   This entry point uses a fixed iteration count.
pub fn hp(spec: &HpSpec) -> Result<HpFit> {
    let n = spec.y.len();
    if n < 3 || !spec.lambda.is_finite() || spec.lambda < 0.0 || spec.iterations == 0 {
        return Err(Error::Validation(
            "HP requires at least three levels, finite nonnegative lambda and positive iterations"
                .into(),
        ));
    }
    check_workspace(n.saturating_mul(7))?;
    check_work(n.saturating_mul(spec.iterations), "HP filtering")?;
    if let Some(periods) = &spec.periods
        && (periods.len() != n
            || periods
                .windows(2)
                .any(|p| p[0].checked_add(1) != Some(p[1])))
    {
        return Err(Error::Validation(
            "HP requires consecutive periods aligned with levels".into(),
        ));
    }
    let (trend, cycle) = if spec.lambda == 0.0 {
        check_finite(&spec.y)?;
        (spec.y.clone(), vec![0.0; n])
    } else {
        components(spec)?
    };
    Ok(HpFit {
        periods: spec
            .periods
            .clone()
            .unwrap_or_else(|| (0..n as i32).collect()),
        trend,
        cycle,
        lambda: spec.lambda,
        iterations: spec.iterations,
    })
}

fn components(spec: &HpSpec) -> Result<(Vec<f64>, Vec<f64>)> {
    let n = spec.y.len();
    let (mut cycle, scale) = scaled_levels(&spec.y)?;
    let mut filter = HpResidual::new(n, spec.lambda)?;
    for _ in 0..spec.iterations {
        filter.apply(&mut cycle)?;
    }
    let mut trend = Vec::with_capacity(n);
    for (&y, c) in spec.y.iter().zip(&mut cycle) {
        *c = ensure_finite_computation(*c * scale, "HP cycle overflow")?;
        trend.push(ensure_finite_computation(y - *c, "HP trend overflow")?);
    }
    Ok((trend, cycle))
}

// The fixed-pass and stopping-rule estimators share this residual operator.
// Reuse the factor and scratch space across all passes and trace probes.
pub(crate) struct HpResidual {
    weight: f64,
    factor: Vec<[f64; 3]>,
    rhs: Vec<f64>,
}

impl HpResidual {
    pub(crate) fn new(n: usize, lambda: f64) -> Result<Self> {
        if n < 3 || !lambda.is_finite() || lambda <= 0. {
            return Err(Error::Validation(
                "HP residuals require three rows and a positive penalty".into(),
            ));
        }
        let weight = lambda.min(1.);
        Ok(Self {
            weight,
            factor: factor_curvature(n - 2, weight, 1. / lambda.max(1.))?,
            rhs: vec![0.; n - 2],
        })
    }

    pub(crate) fn apply(&mut self, cycle: &mut [f64]) -> Result<()> {
        if cycle.len() != self.rhs.len() + 2 {
            return Err(Error::Validation(
                "HP operator and series lengths differ".into(),
            ));
        }
        for (entry, y) in self.rhs.iter_mut().zip(cycle.windows(3)) {
            *entry = self.weight * ((y[0] - y[1]) - (y[1] - y[2]));
        }
        solve(&self.factor, &mut self.rhs);
        // Apply D' with natural boundary rows. No endpoint extrapolation.
        cycle.fill(0.0);
        for (i, &z) in self.rhs.iter().enumerate() {
            cycle[i] += z;
            cycle[i + 1] -= 2.0 * z;
            cycle[i + 2] += z;
        }
        Ok(())
    }
}

// For second difference D, the cycle is D' z where
// (I + lambda D D') z = lambda D y. Divide the system by max(1, lambda).
// D D' has constant bands (6, -4, 1), even on the shortest sample.
// Store just the diagonal and two subdiagonals of the Cholesky factor.
fn factor_curvature(m: usize, weight: f64, shift: f64) -> Result<Vec<[f64; 3]>> {
    let mut rows = vec![[0.0; 3]; m];
    for i in 0..m {
        let second = if i >= 2 { weight / rows[i - 2][0] } else { 0.0 };
        let first = if i >= 1 {
            (-4.0 * weight - second * rows[i - 1][1]) / rows[i - 1][0]
        } else {
            0.0
        };
        let pivot = shift + 6.0 * weight - first * first - second * second;
        if !pivot.is_finite() || pivot <= 0.0 {
            return Err(Error::Computation("unresolved HP curvature pivot".into()));
        }
        rows[i] = [pivot.sqrt(), first, second];
    }
    Ok(rows)
}

fn solve(factor: &[[f64; 3]], rhs: &mut [f64]) {
    for (i, &[diag, first, second]) in factor.iter().enumerate() {
        if i >= 1 {
            rhs[i] -= first * rhs[i - 1];
        }
        if i >= 2 {
            rhs[i] -= second * rhs[i - 2];
        }
        rhs[i] /= diag;
    }
    for (i, &[diag, first, second]) in factor.iter().enumerate().rev() {
        rhs[i] /= diag;
        if i >= 1 {
            rhs[i - 1] -= first * rhs[i];
        }
        if i >= 2 {
            rhs[i - 2] -= second * rhs[i];
        }
    }
}
