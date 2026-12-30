//! Smooth-transition autoregression using separable nonlinear least squares.
//!
//! The auxiliary regressions and nonlinear profile use the same lag-complete
//! sample. Estimate the driver scale once and retain it when applying the
//! transition to supplied or recursively generated forecast triggers.

use super::forecast::{RegimeForecast, RegimeForecastSpec, forecast};
use crate::{
    check_finite, check_work, check_workspace, optimize::minimize_with_gradient, switching::lagged,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{exp, expm1, log},
        special_functions::{chi_squared_survival, f_survival, logistic},
        stats::{LeastSquares, mean, std_dev},
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Smooth weight assigned to equation two on a standardized transition variable.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TransitionFamily {
    /// Select ESTR for the smallest quadratic-test probability and LSTR1 otherwise.
    #[default]
    Auto,
    /// Increasing logistic with equal weight on both equations at its single location.
    Lstr1,
    /// Logistic of the product of distances from two ordered locations.
    Lstr2,
    /// One minus Gaussian-shaped exponential centered on one location.
    Estr,
}

fn default_grid() -> usize {
    7
}

/// Chronological data and profile search settings for a STAR model.
///
/// After removing the larger of the lag order `p` and the self-exciting delay
/// (zero for external drivers), more than `max(4p + 1, 2p + 5)` rows must remain.
/// The driver must vary on those rows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SmoothTransitionSpec {
    /// Consecutive finite outcomes in a common unit, oldest first.
    pub y: Vec<f64>,
    /// Positive autoregressive order, common to both equations.
    pub lags: usize,
    /// Finite transition variable for every date. Omit for a self-exciting model.
    pub driver: Option<Vec<f64>>,
    /// Positive delay in periods, default one. Omit for an external driver.
    pub delay: Option<usize>,
    /// Transition family, defaulting to automatic selection between ESTR and
    /// LSTR1. Request LSTR2 explicitly for two ordered locations.
    #[serde(default)]
    pub family: TransitionFamily,
    /// Initial grid size per axis, 3 to 20 inclusive. Defaults to seven.
    #[serde(default = "default_grid")]
    pub grid: usize,
    /// Optional residual bootstrap predictions. Supply future_driver for
    /// every forecast date when fitting an external transition variable.
    pub forecast: Option<RegimeForecastSpec>,
}

/// Nested auxiliary regression F test for a block of Taylor terms.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TransitionTest {
    /// F ratio of incremental to residual mean square.
    pub statistic: f64,
    /// Numerator and denominator degrees of freedom.
    pub df: [usize; 2],
    /// Upper F tail under the corresponding conditional null.
    pub p_value: f64,
}

/// Profile least-squares estimate with Teräsvirta linearity and selection diagnostics.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SmoothTransitionFit {
    /// Number of response rows retained after lag and delay conditioning.
    pub n_obs: usize,
    /// Zero-based input row corresponding to the first weight and fitted value.
    pub first: usize,
    /// Self-exciting delay in periods, absent for an external transition variable.
    pub delay: Option<usize>,
    /// Fitted family, resolving any automatic choice.
    pub family: TransitionFamily,
    /// Family recommended by the sequential tests, independent of a fixed request.
    pub recommended: TransitionFamily,
    /// Coefficient labels in order, intercept then outcome lags from newest to oldest.
    pub terms: Vec<String>,
    /// Coefficients of equations weighted by one minus G and by G, respectively.
    pub coefficients: [Vec<f64>; 2],
    /// Positive speed on the standardized driver, bounded between 0.01 and 100.
    pub speed: f64,
    /// One location or two ordered locations in original driver units.
    pub locations: Vec<f64>,
    /// Sample standard deviation used to scale the driver.
    pub driver_sd: f64,
    /// Transition weights G at the fitted dates.
    pub weights: Vec<f64>,
    /// Weighted equation predictions in outcome units starting at `first`.
    pub fitted: Vec<f64>,
    /// Observed outcome minus the weighted prediction on each fitted row.
    pub residuals: Vec<f64>,
    /// Sum of squared residuals on the common sample in squared outcome units.
    pub rss: f64,
    /// Homoskedastic Gauss-Newton standard errors for both coefficient vectors,
    /// speed, then locations. Absent for boundary fits or a rank-deficient Jacobian.
    pub standard_errors: Option<Vec<f64>>,
    /// Linear null residual sum of squares.
    pub null_rss: f64,
    /// Third-order Taylor LM statistic with three times the lag count degrees of freedom.
    pub lm3: f64,
    /// Asymptotic chi-square upper tail of LM3.
    pub lm3_p_value: f64,
    /// Joint F version of the third-order test.
    pub joint: TransitionTest,
    /// Conditional tests adding linear, quadratic and cubic terms in that order.
    pub sequential: [TransitionTest; 3],
    /// Profile residual sum of squares at the best initial grid node.
    pub grid_rss: f64,
    /// Accepted BFGS iterations for the nonlinear parameters.
    pub iterations: usize,
    /// Recursive conditional forecasts, absent unless requested in the specification.
    pub forecast: Option<RegimeForecast>,
}

fn invalid() -> Error {
    Error::Validation("STAR requires varying finite data and identified regressions with positive residual degrees of freedom".into())
}

fn auxiliary(y: &[f64], x: &[f64], driver: &[f64], p: usize) -> Result<[f64; 4]> {
    let mut losses = [0.; 4];
    let mut rows = Vec::with_capacity(y.len() * 4 * p);
    for (degree, rss) in losses.iter_mut().enumerate() {
        rows.clear();
        for (lags, &z) in x.chunks_exact(p).zip(driver) {
            let mut power = 1.;
            for _ in 0..=degree {
                rows.extend(lags.iter().map(|v| power * v));
                power *= z;
            }
        }
        *rss = LeastSquares::fit(&rows, (degree + 1) * p, y, true, None)?.rss()?;
        if *rss <= 0. {
            return Err(invalid());
        }
    }
    Ok(losses)
}

fn block_test(null: f64, full: f64, q: usize, df: usize) -> Result<TransitionTest> {
    let statistic = (null - full).max(0.) / full * df as f64 / q as f64;
    if !statistic.is_finite() {
        return Err(invalid());
    }
    Ok(TransitionTest {
        statistic,
        df: [q, df],
        p_value: f_survival(statistic, q, df)?,
    })
}

struct Shape {
    family: TransitionFamily,
    speed: f64,
    c1: f64,
    c2: f64,
}

impl Shape {
    // Partial derivatives of the conditional mean holding both linear regimes
    // fixed. Locations use the standardized driver scale.
    fn derivatives(&self, x: &[f64], z: f64, g: f64, a: &[f64], b: &[f64]) -> Result<[f64; 3]> {
        let diff = b[0] - a[0]
            + x.iter()
                .enumerate()
                .map(|(j, v)| v * (b[j + 1] - a[j + 1]))
                .sum::<f64>();
        let d1 = z - self.c1;
        let d2 = z - self.c2;
        let slope = diff
            * (1. - g)
            * if self.family == TransitionFamily::Estr {
                1.
            } else {
                g
            };
        match self.family {
            TransitionFamily::Lstr1 => Ok([slope * d1, -slope * self.speed, 0.]),
            TransitionFamily::Lstr2 => Ok([
                slope * d1 * d2,
                -slope * self.speed * d2,
                -slope * self.speed * d1,
            ]),
            TransitionFamily::Estr => Ok([slope * d1 * d1, -2. * slope * self.speed * d1, 0.]),
            TransitionFamily::Auto => Err(invalid()),
        }
    }

    fn weight(&self, z: f64) -> Result<f64> {
        let scaled = self.speed * (z - self.c1);
        match self.family {
            TransitionFamily::Lstr1 => logistic(scaled),
            TransitionFamily::Lstr2 => logistic(scaled * (z - self.c2)),
            TransitionFamily::Estr => Ok(-expm1(-scaled * (z - self.c1))),
            TransitionFamily::Auto => Err(invalid()),
        }
    }
}

struct Profile<'a> {
    family: TransitionFamily,
    y: &'a [f64],
    x: &'a [f64],
    p: usize,
    driver: &'a [f64],
    lo: f64,
    hi: f64,
}

fn logit(q: f64) -> f64 {
    log(q / (1. - q))
}

impl Profile<'_> {
    // Logistic transforms enforce observed support and location ordering.
    // Log-speed spans four decades on a dimensionless scale.
    fn shape(&self, theta: &[f64]) -> Result<Shape> {
        let speed = exp(log(100.) * (2. * logistic(theta[0])? - 1.));
        let c1 = self.lo + (self.hi - self.lo) * logistic(theta[1])?;
        let c2 = if self.family == TransitionFamily::Lstr2 {
            let c = c1 + (self.hi - c1) * logistic(theta[2])?;
            if c <= c1 {
                return Err(invalid());
            }
            c
        } else {
            c1
        };
        Ok(Shape {
            family: self.family,
            speed,
            c1,
            c2,
        })
    }

    fn fit(&self, shape: &Shape) -> Result<LeastSquares> {
        let k = self.p + 1;
        let mut rows = Vec::with_capacity(self.y.len() * 2 * k);
        for (x, &z) in self.x.chunks_exact(self.p).zip(self.driver) {
            let g = shape.weight(z)?;
            for w in [1. - g, g] {
                rows.push(w);
                rows.extend(x.iter().map(|v| w * v));
            }
        }
        LeastSquares::fit(&rows, 2 * k, self.y, false, None)
    }

    // The OLS residual is orthogonal to the design. Consequently the
    // derivatives of the profiled coefficients drop out of d(RSS)/d(theta).
    // Differencing two near-identical SVD residual norms loses this precision.
    fn score(&self, theta: &[f64], shape: &Shape, fit: &LeastSquares) -> Result<Vec<f64>> {
        let (a, b) = fit.coefficients().split_at(self.p + 1);
        let mut partial = [0.; 3];
        for ((x, &z), &e) in self
            .x
            .chunks_exact(self.p)
            .zip(self.driver)
            .zip(fit.residuals())
        {
            let d = shape.derivatives(x, z, shape.weight(z)?, a, b)?;
            for (p, v) in partial.iter_mut().zip(d) {
                *p -= 2. * e * v;
            }
        }
        let [speed, first, last] = partial;
        let u = logistic(theta[0])?;
        let v = logistic(theta[1])?;
        let w = if self.family == TransitionFamily::Lstr2 {
            logistic(theta[2])?
        } else {
            0.
        };
        let mut score = vec![
            speed * shape.speed * 2. * log(100.) * u * (1. - u),
            (first + last * (1. - w)) * (self.hi - self.lo) * v * (1. - v),
        ];
        if self.family == TransitionFamily::Lstr2 {
            score.push(last * (self.hi - shape.c1) * w * (1. - w));
        }
        Ok(score)
    }

    fn estimate(&self, grid: usize) -> Result<(Shape, f64, usize)> {
        let evaluate = |theta: &[f64]| self.fit(&self.shape(theta)?)?.rss();
        let mut start = Vec::new();
        let mut best = f64::INFINITY;
        let node = |i: usize| (i as f64 + 0.5) / grid as f64;
        for speed in 0..grid {
            for i in 0..grid {
                let pairs = if self.family == TransitionFamily::Lstr2 {
                    i + 1..grid
                } else {
                    i..i + 1
                };
                for j in pairs {
                    let mut theta = vec![logit(node(speed)), logit(node(i))];
                    if j > i {
                        theta.push(logit((node(j) - node(i)) / (1. - node(i))));
                    }
                    match evaluate(&theta) {
                        Ok(loss) if loss < best => {
                            best = loss;
                            start = theta;
                        }
                        Ok(_) | Err(Error::Validation(_)) => {}
                        Err(e) => return Err(e),
                    }
                }
            }
        }
        if start.is_empty() {
            return Err(invalid());
        }
        let evaluations = std::cell::Cell::new(0usize);
        let refine = |theta: &[f64]| {
            evaluations.set(evaluations.get() + 1);
            if evaluations.get() > MAX_REFINEMENT {
                return Err(Error::Computation(
                    "STAR refinement exhausted the fit budget".into(),
                ));
            }
            let shape = self.shape(theta)?;
            let fit = self.fit(&shape)?;
            Ok((shape, fit))
        };
        let optimum = minimize_with_gradient(
            &start,
            |theta| {
                refine(theta)
                    .and_then(|(_, fit)| fit.rss())
                    .unwrap_or(f64::INFINITY)
            },
            Some(&|theta| {
                let (shape, fit) = refine(theta)?;
                self.score(theta, &shape, &fit)
            }),
        )?;
        if evaluations.get() > MAX_REFINEMENT || optimum.value > best {
            return Err(Error::Computation(
                "STAR profile refinement failed to converge within budget".into(),
            ));
        }
        Ok((self.shape(&optimum.point)?, best, optimum.iterations))
    }

    fn standard_errors(
        &self,
        shape: &Shape,
        sd: f64,
        fit: &LeastSquares,
    ) -> Result<Option<Vec<f64>>> {
        let second = shape.family == TransitionFamily::Lstr2;
        let k = self.p + 1;
        let width = 2 * k + 2 + usize::from(second);
        let margin = 1e-6 * (self.hi - self.lo);
        if shape.speed <= 0.010001
            || shape.speed >= 99.999
            || shape.c1 - self.lo <= margin
            || self.hi - shape.c2 <= margin
            || (second && shape.c2 - shape.c1 <= margin)
        {
            return Ok(None);
        }
        let (a, b) = fit.coefficients().split_at(k);
        let mut jac = Vec::with_capacity(self.y.len() * width);
        for (x, &z) in self.x.chunks_exact(self.p).zip(self.driver) {
            let g = shape.weight(z)?;
            for w in [1. - g, g] {
                jac.push(w);
                jac.extend(x.iter().map(|v| w * v));
            }
            let [speed, first, last] = shape.derivatives(x, z, g, a, b)?;
            jac.extend([speed, first / sd]);
            if second {
                jac.push(last / sd);
            }
        }
        let projection = match LeastSquares::fit(&jac, width, self.y, false, None) {
            Ok(f) => f,
            Err(Error::Validation(_)) => return Ok(None),
            Err(e) => return Err(e),
        };
        let variance = fit.rss()? / (self.y.len() - width) as f64;
        let se: Vec<_> = projection
            .coefficient_weights()?
            .chunks_exact(self.y.len())
            .map(|row| (variance * row.iter().map(|w| w * w).sum::<f64>()).sqrt())
            .collect();
        check_finite(&se)?;
        Ok(Some(se))
    }
}

const MAX_REFINEMENT: usize = 1500;

/// Estimate a smooth-transition autoregression using a grid and profiled BFGS.
///
/// Each nonlinear evaluation solves both linear equations simultaneously.
/// The Taylor auxiliary regression interacts each lag with the first three
/// powers of the transition variable, excluding intercept interactions.
///
/// # Arguments
///
/// * `spec` - [`crate::SmoothTransitionSpec`] pairs finite consecutive levels
///   with a positive outcome lag order. Provide a known driver per date
///   and omit the delay, or omit the driver and use a positive delay
///   (default one) on past outcomes. Select the transition family or use
///   automatic testing and specify 3 to 20 grid nodes per axis. Forecasts
///   with an external driver require one future trigger in original units
///   per step. Leave `future_x` empty for these autoregressive equations.
///
/// # Returns
///
/// Two coefficient rows, transition parameters and one weight per fitted
/// response, followed by linearity tests and any requested forecasts. A
/// boundary solution or singular Jacobian can leave standard errors absent.
/// The bootstrap samples the pooled centered residuals at fixed coefficients
/// and holds any external driver scenario fixed.
///
/// # Errors
///
/// Rejects unsupported combinations, singular auxiliary regressions, excessive
/// work, missing transition support, and unsuccessful profile refinement.
///
/// # Examples
///
/// Fit a logistic transition with one observed driver per response.
///
/// ```
/// use finstack_quant_econ::{SmoothTransitionSpec, TransitionFamily, smooth_transition};
///
/// let fit = smooth_transition(&SmoothTransitionSpec {
///     y: vec![
///         2.0, 0.79052, 0.15417, 1.37112, 0.65125, 1.32149, 0.47906, 1.41385, 0.85043,
///         0.14722, -0.27876, -0.43388, 1.57458, 0.68552, 1.27609, 0.49257, 1.39584,
///         0.79796, 0.11854, -0.31178, -0.44134, 1.58536, 0.71169, 1.23456, 0.41002,
///         1.48313, 0.80208, 0.12233, -0.321, -0.4713, 1.58067, 0.69559, 1.26657,
///         0.47463, 1.42812, 0.81183, 0.11543,
///     ],
///     driver: Some(vec![
///         0.0, -2.0, -1.0, 1.0, 0.0, 1.5, -0.5, 2.0, 0.5, -1.5,
///         -2.0, -1.0, 1.0, 0.0, 1.5, -0.5, 2.0, 0.5, -1.5,
///         -2.0, -1.0, 1.0, 0.0, 1.5, -0.5, 2.0, 0.5, -1.5,
///         -2.0, -1.0, 1.0, 0.0, 1.5, -0.5, 2.0, 0.5, -1.5,
///     ]),
///     lags: 1, delay: None, family: TransitionFamily::Lstr1, grid: 9, forecast: None,
/// })?;
/// assert_eq!(fit.first, 1);
/// assert_eq!(fit.weights.len(), 36);
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Teräsvirta (1994), [Specification, Estimation, and Evaluation of Smooth Transition Autoregressive Models](https://doi.org/10.1080/01621459.1994.10476462).
///   Automatic selection compares the sequential Taylor tests for ESTR and LSTR1.
pub fn smooth_transition(spec: &SmoothTransitionSpec) -> Result<SmoothTransitionFit> {
    let p = spec.lags;
    let delay = if let Some(d) = &spec.driver {
        if d.len() != spec.y.len() || spec.delay.is_some() {
            return Err(invalid());
        }
        check_finite(d)?;
        0
    } else {
        let d = spec.delay.unwrap_or(1);
        if d == 0 {
            return Err(invalid());
        }
        d
    };
    let first = p.max(delay);
    let n = spec.y.len().saturating_sub(first);
    if p == 0
        || !(3..=20).contains(&spec.grid)
        || n <= p
            .saturating_mul(4)
            .saturating_add(1)
            .max(p.saturating_mul(2).saturating_add(5))
    {
        return Err(invalid());
    }
    let evals = MAX_REFINEMENT
        + spec.grid.pow(if spec.family == TransitionFamily::Lstr2 {
            3
        } else {
            2
        });
    check_work(
        n.saturating_mul(2 * p + 2)
            .saturating_mul(2 * p + 2)
            .saturating_mul(evals),
        "STAR profile",
    )?;
    check_workspace(n.saturating_mul(64 * (p + 1)))?;
    let (terms, x) = lagged(&spec.y, &[], &[], p, first)?;
    let y = &spec.y[first..];
    let raw = match &spec.driver {
        Some(d) => &d[first..],
        None => &spec.y[first - delay..spec.y.len() - delay],
    };
    let center = mean(raw)?.ok_or_else(invalid)?;
    let sd = std_dev(raw)?.filter(|v| *v > 0.).ok_or_else(invalid)?;
    let scale = |z: f64| (z - center) / sd;
    let driver: Vec<_> = raw.iter().copied().map(scale).collect();
    check_finite(&driver)?;
    let losses = auxiliary(y, &x, &driver, p)?;
    let lm3 = n as f64 * (1. - losses[3] / losses[0]).max(0.);
    let joint = block_test(losses[0], losses[3], 3 * p, n - 4 * p - 1)?;
    let test = |j: usize| block_test(losses[j - 1], losses[j], p, n - (j + 1) * p - 1);
    let sequential = [test(1)?, test(2)?, test(3)?];
    let recommended = if sequential[1].p_value < sequential[0].p_value.min(sequential[2].p_value) {
        TransitionFamily::Estr
    } else {
        TransitionFamily::Lstr1
    };
    let family = if spec.family == TransitionFamily::Auto {
        recommended
    } else {
        spec.family
    };
    let profile = Profile {
        family,
        y,
        x: &x,
        p,
        driver: &driver,
        lo: driver.iter().copied().fold(f64::INFINITY, f64::min),
        hi: driver.iter().copied().fold(f64::NEG_INFINITY, f64::max),
    };
    let (shape, grid_rss, iterations) = profile.estimate(spec.grid)?;
    let fit = profile.fit(&shape)?;
    let (a, b) = fit.coefficients().split_at(p + 1);
    let coefficients = [a.to_vec(), b.to_vec()];
    let residuals = fit.residuals().to_vec();
    let weights = driver
        .iter()
        .map(|&z| shape.weight(z))
        .collect::<Result<_>>()?;
    let mut locations = vec![center + sd * shape.c1];
    if family == TransitionFamily::Lstr2 {
        locations.push(center + sd * shape.c2);
    }
    check_finite(&locations)?;
    let prediction = spec
        .forecast
        .as_ref()
        .map(|f| {
            forecast(
                f,
                &spec.y,
                (delay > 0).then_some(delay),
                0,
                &coefficients,
                vec![residuals.clone()],
                |z| shape.weight(scale(z)),
            )
        })
        .transpose()?;
    Ok(SmoothTransitionFit {
        n_obs: n,
        first,
        delay: (delay > 0).then_some(delay),
        family,
        recommended,
        terms,
        coefficients,
        speed: shape.speed,
        locations,
        driver_sd: sd,
        weights,
        fitted: y.iter().zip(&residuals).map(|(y, e)| y - e).collect(),
        residuals,
        rss: fit.rss()?,
        standard_errors: profile.standard_errors(&shape, sd, &fit)?,
        null_rss: losses[0],
        lm3,
        lm3_p_value: chi_squared_survival(lm3, 3 * p)?,
        joint,
        sequential,
        grid_rss,
        iterations,
        forecast: prediction,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_gradient_matches_independent_qr_stencils() -> Result<()> {
        // Base R lm, five-point derivatives at h=0.0001 in reference/regimes.R.
        let cases: [(TransitionFamily, &[f64], &[f64]); 3] = [
            (
                TransitionFamily::Lstr1,
                &[0.2, -0.5],
                &[-0.36570629623848, 2.95766515935103],
            ),
            (
                TransitionFamily::Lstr2,
                &[0.2, -0.5, 0.1],
                &[8.5540347968223, -0.2578572158766, -1.4954750714313],
            ),
            (
                TransitionFamily::Estr,
                &[0.2, -0.5],
                &[6.1994233698244, -4.0567144449444],
            ),
        ];
        for (family, theta, expected) in cases {
            let profile = Profile {
                family,
                y: &[1., 3., 5., 4., 2., 1., 2., 4., 6., 3.],
                x: &[2., 1., 3., 5., 4., 2., 1., 2., 4., 6.],
                p: 1,
                driver: &[-2., -1., 0., 1., 2., -2., -1., 0., 1., 2.],
                lo: -2.,
                hi: 2.,
            };
            let shape = profile.shape(theta)?;
            let fit = profile.fit(&shape)?;
            let score = profile.score(theta, &shape, &fit)?;
            assert_eq!(score.len(), expected.len());
            for (actual, reference) in score.iter().zip(expected) {
                assert!(
                    (actual - reference).abs() <= 1e-9,
                    "{family:?} {actual} vs {reference}"
                );
            }
        }
        Ok(())
    }
}
