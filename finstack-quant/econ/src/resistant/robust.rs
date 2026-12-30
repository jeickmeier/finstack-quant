//! Redescending M and high-breakdown regression.
use super::common::{controls, design, sandwich};
use crate::{RobustFit, RobustSpec, regression, robust, with_intercept_name};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::powi,
        random::Pcg64Rng,
        stats::{DesignOptions, LeastSquares, NORMAL_MAD, PreparedDesign, median},
        summation::neumaier_sum,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

const S_C: f64 = 1.54764;
const M_C: f64 = 4.685;
const HUBER_C: f64 = 1.345;

/// Resistant regression criterion and initialization.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ResistantMethod {
    /// Huber M with tuning 1.345 and iterated normal-consistent MAD about zero.
    Huber,
    /// Tukey bisquare M with tuning 4.685 and iterated MAD, started at OLS.
    Bisquare,
    /// Two preliminary refinements per elemental start, then refine the best S scale.
    FastS {
        /// PCG64 subsampling seed on stream zero.
        seed: u32,
        /// Positive number of elemental subsets to try.
        starts: usize,
    },
    /// Bisquare M at 4.685 initialized with Fast-S, keeping the fitted S scale.
    Mm {
        /// PCG64 subsampling seed on stream zero.
        seed: u32,
        /// Positive number of elemental subsets to try.
        starts: usize,
    },
}

/// Sample and controls for resistant linear regression.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResistantSpec {
    /// Finite row-major slopes, excluding the implicit constant.
    pub x: Vec<f64>,
    /// Finite responses in observation order.
    pub y: Vec<f64>,
    /// Unique labels in slope order.
    pub names: Vec<String>,
    /// Include a leading constant.
    pub intercept: bool,
    /// Score, scale rule and initialization controls.
    pub method: ResistantMethod,
    /// Relative change threshold in (0,1) for fitted values and scale.
    pub tolerance: f64,
    /// Positive iteration limit for each full refinement.
    pub max_iterations: usize,
}

/// Resistant estimates with independent-observation empirical sandwich uncertainty.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ResistantFit {
    /// Coefficient labels, constant first when included.
    pub names: Vec<String>,
    /// Fitted coefficients in the original units.
    pub coefficients: Vec<f64>,
    /// Robust residual scale in response units.
    pub scale: f64,
    /// Estimated responses in training order.
    pub fitted: Vec<f64>,
    /// Observed minus fitted responses.
    pub residuals: Vec<f64>,
    /// Final IRLS weights in `[0,1]`, zero for rejected points.
    pub weights: Vec<f64>,
    /// Number of observations in the original sample.
    pub n_obs: usize,
    /// Number of full refinement updates, including both S and M for MM.
    pub iterations: usize,
    /// Elemental starts surviving the two preliminary S refinements, zero for M.
    pub usable_starts: usize,
    /// Empirical score covariance sandwich in coefficient order.
    pub covariance: Vec<Vec<f64>>,
    /// Square roots of the covariance diagonal.
    pub std_errors: Vec<f64>,
}

#[derive(Clone, Copy)]
enum Scale {
    Mad,
    S,
    Fixed(f64),
}

fn bisquare(r: f64, scale: f64, c: f64) -> f64 {
    let u = r / scale / c;
    (1. - u * u).max(0.)
}

fn s_scale(r: &[f64], mad: f64) -> Result<f64> {
    // Monotone normalized bisquare mean, with rho(infinity)=1. Search
    // outward from the MAD so a single huge residual cannot set resolution.
    let mean = |s| -> Result<f64> {
        Ok(neumaier_sum(r.iter().map(|&v| 1. - powi(bisquare(v, s, S_C), 3)))? / r.len() as f64)
    };
    let mut hi = mad;
    while mean(hi)? > 0.5 {
        hi *= 2.;
        if !hi.is_finite() {
            return Err(Error::Computation("S scale overflowed".into()));
        }
    }
    let mut lo = 0.;
    for _ in 0..52 {
        let mid = f64::midpoint(lo, hi);
        if mean(mid)? > 0.5 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    if (mean(hi)? - 0.5).abs() > 1e-10 {
        return Err(Error::Computation("unresolved S scale equation".into()));
    }
    Ok(hi)
}

fn evaluate(spec: &ResistantSpec, rows: &[f64], beta: &[f64], rule: Scale) -> Result<RobustFit> {
    let fitted = regression::fitted(rows, beta)?;
    let residuals: Vec<f64> = spec.y.iter().zip(&fitted).map(|(a, b)| a - b).collect();
    crate::check_finite(&residuals)?;
    let threshold = regression::linear::residual_tolerance(&spec.y, spec.intercept);
    let (scale, c) = match rule {
        Scale::Fixed(s) => (s, M_C),
        Scale::Mad | Scale::S => {
            let absolute = residuals.iter().map(|v| v.abs()).collect::<Vec<_>>();
            let mad = median(&absolute)?
                .ok_or_else(|| Error::Validation("empty robust sample".into()))?
                / NORMAL_MAD;
            if !mad.is_finite() || mad <= threshold {
                return Err(Error::Validation(
                    "zero or unresolved residual scale".into(),
                ));
            }
            if matches!(rule, Scale::S) {
                if absolute.iter().filter(|&&v| v <= threshold).count() * 2 >= absolute.len() {
                    return Err(Error::Validation("zero Fast-S scale".into()));
                }
                (s_scale(&residuals, mad)?, S_C)
            } else {
                (mad, M_C)
            }
        }
    };
    if scale <= threshold {
        return Err(Error::Validation("zero or unresolved S scale".into()));
    }
    let weights = residuals
        .iter()
        .map(|&r| powi(bisquare(r, scale, c), 2))
        .collect();
    Ok(RobustFit {
        names: with_intercept_name(&spec.names, spec.intercept),
        intercept: spec.intercept,
        coefficients: beta.to_vec(),
        fitted,
        residuals,
        scale,
        weights,
        n_obs: spec.y.len(),
        iterations: 0,
        uncertainty: None,
    })
}

fn update(spec: &ResistantSpec, rows: &[f64], fit: &RobustFit, rule: Scale) -> Result<RobustFit> {
    // The core WLS contract requires strictly positive weights. Remove
    // rejected observations only for this solve, then rescore every row.
    let width = spec.names.len();
    let mut x = Vec::with_capacity(spec.x.len());
    let mut y = Vec::new();
    let mut w = Vec::new();
    for (i, &weight) in fit.weights.iter().enumerate() {
        if weight > 0. {
            x.extend_from_slice(&spec.x[i * width..(i + 1) * width]);
            y.push(spec.y[i]);
            w.push(weight);
        }
    }
    let solution = LeastSquares::fit(&x, width, &y, spec.intercept, Some(&w))?;
    evaluate(spec, rows, solution.coefficients(), rule)
}

fn refine(
    spec: &ResistantSpec,
    rows: &[f64],
    mut fit: RobustFit,
    rule: Scale,
) -> Result<RobustFit> {
    for _ in 0..spec.max_iterations {
        let mut next = update(spec, rows, &fit, rule)?;
        next.iterations = fit.iterations + 1;
        let tol = spec.tolerance * fit.scale;
        if (fit.scale - next.scale).abs() <= tol
            && fit
                .fitted
                .iter()
                .zip(&next.fitted)
                .all(|(a, b)| (a - b).abs() <= tol)
        {
            return Ok(next);
        }
        fit = next;
    }
    Err(Error::Computation(
        "bisquare refinement did not converge".into(),
    ))
}

fn fast_s(
    spec: &ResistantSpec,
    rows: &[f64],
    seed: u32,
    starts: usize,
) -> Result<(RobustFit, usize)> {
    let width = spec.names.len();
    let k = width + usize::from(spec.intercept);
    let n = spec.y.len();
    if starts == 0 || n <= 2 * k {
        return Err(Error::Validation(
            "Fast-S requires positive starts and more than twice as many rows as terms".into(),
        ));
    }
    let mut indices = (0..n).collect::<Vec<_>>();
    let mut rng = Pcg64Rng::new(u64::from(seed), 0);
    let mut best: Option<RobustFit> = None;
    let mut usable = 0;
    for _ in 0..starts {
        let mut x = Vec::with_capacity(k * width);
        let mut y = Vec::with_capacity(k);
        for j in 0..k {
            let offset = Pcg64Rng::index_sampler(n - j).sample(&mut rng);
            indices.swap(j, j + offset);
            let i = indices[j];
            x.extend_from_slice(&spec.x[i * width..(i + 1) * width]);
            y.push(spec.y[i]);
        }
        let options = DesignOptions {
            allow_saturated: true,
            ..DesignOptions::core_ols(spec.intercept)
        };
        let elemental = match PreparedDesign::new(&x, k, width, None, options) {
            Ok(design) => design.solve(&y)?,
            Err(Error::Validation(_)) => continue,
            Err(error) => return Err(error),
        };
        let mut candidate = evaluate(spec, rows, elemental.coefficients(), Scale::S)?;
        for _ in 0..2 {
            candidate = update(spec, rows, &candidate, Scale::S)?;
        }
        usable += 1;
        if best.as_ref().is_none_or(|old| candidate.scale < old.scale) {
            best = Some(candidate);
        }
    }
    let initial = best.ok_or_else(|| {
        Error::Validation("no full-rank Fast-S start with resolved positive scale".into())
    })?;
    Ok((refine(spec, rows, initial, Scale::S)?, usable))
}

/// Fit resistant regression with a score sandwich conditional on the final scale.
///
/// Independent rows and conditionally symmetric errors justify dropping the
/// scale cross term. Fast-S is a stochastic search for a local minimum.
///
/// # Arguments
/// * `spec` - Finite sample and score choice. Fast-S and MM require more
///   than twice as many observations as coefficients and seeded starts.
///
/// # Errors
/// Rejects invalid designs or controls, zero scale, exhausted starts, singular
/// score derivatives, nonconvergence and excessive work.
pub fn resistant(spec: &ResistantSpec) -> Result<ResistantFit> {
    controls(spec.tolerance, spec.max_iterations)?;
    let steps = match spec.method {
        ResistantMethod::FastS { starts, .. } | ResistantMethod::Mm { starts, .. } => {
            let preliminary = starts.saturating_mul(3);
            let scale_solves = preliminary.saturating_add(spec.max_iterations);
            crate::check_work(
                scale_solves.saturating_mul(54).saturating_mul(spec.y.len()),
                "Fast-S scale search",
            )?;
            scale_solves.saturating_add(spec.max_iterations)
        }
        _ => spec.max_iterations,
    };
    let rows = design(&spec.x, &spec.y, &spec.names, spec.intercept, steps)?;
    let (fit, usable_starts) = match spec.method {
        ResistantMethod::Huber => (
            robust(
                &spec.x,
                &spec.y,
                &RobustSpec {
                    names: spec.names.clone(),
                    intercept: spec.intercept,
                    tuning: HUBER_C,
                    tolerance: spec.tolerance,
                    max_iterations: spec.max_iterations,
                    bootstrap: None,
                },
            )?,
            0,
        ),
        ResistantMethod::Bisquare => {
            let initial =
                LeastSquares::fit(&spec.x, spec.names.len(), &spec.y, spec.intercept, None)?;
            let start = evaluate(spec, &rows, initial.coefficients(), Scale::Mad)?;
            (refine(spec, &rows, start, Scale::Mad)?, 0)
        }
        ResistantMethod::FastS { seed, starts } => fast_s(spec, &rows, seed, starts)?,
        ResistantMethod::Mm { seed, starts } => {
            let (initial, count) = fast_s(spec, &rows, seed, starts)?;
            let fixed = Scale::Fixed(initial.scale);
            // Rescore the initial residuals at the wider M cutoff before
            // testing convergence. The S weights already solve their own score.
            let mut start = evaluate(spec, &rows, &initial.coefficients, fixed)?;
            start.iterations = initial.iterations;
            (refine(spec, &rows, start, fixed)?, count)
        }
    };
    let derivative: Vec<_> = fit
        .residuals
        .iter()
        .map(|&r| {
            if matches!(spec.method, ResistantMethod::Huber) {
                return f64::from((r / fit.scale).abs() < HUBER_C);
            }
            let c = if matches!(spec.method, ResistantMethod::FastS { .. }) {
                S_C
            } else {
                M_C
            };
            let base = bisquare(r, fit.scale, c);
            base * (5. * base - 4.)
        })
        .collect();
    let score: Vec<_> = fit
        .residuals
        .iter()
        .zip(&fit.weights)
        .map(|(r, w)| r * w)
        .collect();
    let result = sandwich(&rows, &derivative, &score)?;
    Ok(ResistantFit {
        names: fit.names,
        coefficients: fit.coefficients,
        scale: fit.scale,
        fitted: fit.fitted,
        residuals: fit.residuals,
        weights: fit.weights,
        n_obs: fit.n_obs,
        iterations: fit.iterations,
        usable_starts,
        covariance: result.covariance,
        std_errors: result.errors,
    })
}
