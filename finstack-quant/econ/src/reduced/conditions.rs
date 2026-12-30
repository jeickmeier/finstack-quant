//! Waggoner–Zha (1999) fixed-parameter forecast conditions. Project Gaussian
//! innovations onto the hard restrictions before sampling the remaining ranges.
//!
//! Equality restrictions determine analytic conditional moments. For intervals or
//! one-sided bounds, retain only complete proposals satisfying every restriction.
use crate::{SimulationSpec, VarFit, check_finite, check_work, check_workspace};
use finstack_quant_core::{
    Error, Result,
    math::{
        random::Pcg64Rng,
        summation::{neumaier_sum, scaled_dot},
    },
};
use nalgebra::{DMatrix, DVector};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One linear forecast restriction in weighted series units.
///
/// Supply at least one finite endpoint. Equal endpoints impose a hard equality. A single
/// nonzero weight selects a series and horizon while several weights can constrain a
/// spread or cumulative quantity.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VarRestriction {
    /// Exactly one finite weight per horizon and series, flattened by step from one
    /// through H then series in model order. At least one weight must be nonzero.
    pub weights: Vec<f64>,
    /// Inclusive lower bound, absent for no lower limit.
    pub lower: Option<f64>,
    /// Inclusive upper bound, absent for no upper limit. Equal endpoints fix the linear combination.
    pub upper: Option<f64>,
}

/// Joint fixed-parameter guidance on the stacked future observations.
///
/// Apply every restriction to the same path. Range constraints need at least two
/// accepted proposals to estimate the joint covariance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VarConditions {
    /// Nonempty list of equalities or intervals in original forecast units.
    pub restrictions: Vec<VarRestriction>,
    /// Gaussian proposal budget, seed and retention policy. Required for a range. For
    /// equalities alone, omitting this returns analytic moments without draws.
    pub simulation: Option<SimulationSpec>,
}

/// Gaussian conditioning results, with simulation moments for range constraints.
///
/// For `H` steps and `k` series, the mean has `H * k` entries and the covariance has `(H
/// * k)²` entries. Values and residuals instead follow the supplied restrictions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct VarConditionalPath {
    /// Forecast means, step one through H then series.
    pub mean: Vec<f64>,
    /// Full covariance on two stacked step-series axes, row-major.
    pub covariance: Vec<f64>,
    /// Restricted linear combinations of the forecast mean, in input order.
    pub values: Vec<f64>,
    /// Mean combination minus its nearest admissible value, zero inside a range.
    pub residuals: Vec<f64>,
    /// Number of linearly independent hard restrictions.
    pub hard_rank: usize,
    /// True for accepted-draw moments. Pure equality constraints give analytic moments.
    pub simulated_moments: bool,
    /// Gaussian proposals attempted, zero for an analytic-only request.
    pub attempted: usize,
    /// Proposals satisfying every restriction.
    pub accepted: usize,
    /// Accepted paths in proposal order, if requested. Each path uses the mean's layout.
    pub draws: Option<Vec<Vec<f64>>>,
}

impl VarRestriction {
    fn bounds(&self) -> (f64, f64) {
        (
            self.lower.unwrap_or(f64::NEG_INFINITY),
            self.upper.unwrap_or(f64::INFINITY),
        )
    }
    fn exact(&self) -> bool {
        let (lo, hi) = self.bounds();
        lo >= hi
    }
    fn value(&self, x: &[f64]) -> Result<f64> {
        scaled_dot(&self.weights, x)
    }
    fn residual(&self, value: f64) -> f64 {
        let (lo, hi) = self.bounds();
        value - value.clamp(lo, hi)
    }
}

fn validate(spec: &VarConditions, d: usize) -> Result<()> {
    let m = spec.restrictions.len();
    if m == 0 {
        return Err(Error::Validation(
            "provide at least one VAR restriction".into(),
        ));
    }
    let mut ranges = false;
    for r in &spec.restrictions {
        let (lo, hi) = r.bounds();
        if r.weights.len() != d
            || r.weights.iter().all(|w| *w == 0.)
            || lo > hi
            || (r.lower.is_none() && r.upper.is_none())
        {
            return Err(Error::Validation("VAR restrictions need nonzero horizon-by-series weights and at least one ordered bound".into()));
        }
        check_finite(r.weights.iter().chain(r.lower.iter()).chain(r.upper.iter()))?;
        ranges |= !r.exact();
    }
    if ranges && spec.simulation.is_none() {
        return Err(Error::Validation(
            "range restrictions require Gaussian simulation".into(),
        ));
    }
    if let Some(sim) = &spec.simulation {
        sim.validate()?;
    }
    let attempts = spec.simulation.as_ref().map_or(0, |s| s.replications);
    let retained = spec
        .simulation
        .as_ref()
        .filter(|s| s.retain_draws)
        .map_or(0, |s| s.replications);
    check_workspace(
        d.saturating_mul(d)
            .saturating_mul(8)
            .saturating_add(retained.saturating_mul(d.saturating_add(4)))
            .saturating_add(m.saturating_mul(4)),
    )?;
    check_work(
        d.saturating_mul(d)
            .saturating_mul(d.saturating_add(m).saturating_add(attempts))
            .saturating_add(d.saturating_mul(attempts).saturating_mul(m)),
        "VAR forecast conditioning",
    )?;
    Ok(())
}

// A block-Toeplitz loading maps future independent unit normal shocks into
// the stacked forecast error. Work in shock space to avoid squaring the
// condition number of the restriction matrix.
fn loading(fit: &VarFit) -> DMatrix<f64> {
    let k = fit.spec.names.len();
    let d = fit.forecasts.len();
    DMatrix::from_fn(d, d, |i, j| {
        let (t, s) = (i / k, j / k);
        if s > t {
            0.
        } else {
            fit.irf[((t - s) * k + i % k) * k + j % k]
        }
    })
}

// Scale each restriction by its largest weight before projecting. Use
// directional error bounds, so a high-variance series with zero loading
// cannot make a precise restriction on another series look redundant.
fn project(
    mean: &mut DVector<f64>,
    factor: &mut DMatrix<f64>,
    restrictions: &[VarRestriction],
) -> Result<(usize, Vec<usize>)> {
    let mut rank = 0;
    let row_scales: Vec<_> = factor.row_iter().map(|row| row.amax()).collect();
    let origins: Vec<_> = mean
        .iter()
        .zip(&row_scales)
        .map(|(v, s)| v.abs().max(*s))
        .collect();
    let tolerance = 256. * f64::EPSILON * mean.len() as f64;
    let mut ranges = Vec::new();
    for (index, r) in restrictions
        .iter()
        .enumerate()
        .filter(|(_, r)| r.exact())
        .chain(restrictions.iter().enumerate().filter(|(_, r)| !r.exact()))
    {
        let scale = crate::max_abs(&r.weights);
        let w = DVector::from_column_slice(&r.weights) / scale;
        let value = w.dot(mean);
        let (lo, hi) = r.bounds();
        let target = value.clamp(lo / scale, hi / scale);
        let delta = target - value;
        let direction = factor.tr_mul(&w);
        let magnitude = direction.amax();
        let signal = neumaier_sum(w.iter().zip(&row_scales).map(|(a, s)| a.abs() * s))?;
        let level = neumaier_sum(
            w.iter()
                .zip(mean.iter())
                .zip(&origins)
                .map(|((a, x), origin)| a.abs() * x.abs().max(*origin)),
        )?;
        check_finite(&[value, target, delta, magnitude, signal, level])?;
        if magnitude <= tolerance * signal {
            if delta.abs() > tolerance * level + tolerance * target.abs() {
                return Err(Error::Validation(
                    "incompatible VAR forecast restrictions".into(),
                ));
            }
        } else if r.exact() {
            let scaled = direction / magnitude;
            let norm = scaled.norm();
            let unit = scaled / norm;
            let sensitivity = &*factor * &unit;
            *mean += &sensitivity * ((delta / magnitude) / norm);
            *factor -= sensitivity * unit.transpose();
            rank += 1;
        } else {
            ranges.push(index);
        }
    }
    check_finite(mean.iter().chain(factor.iter()))?;
    for r in restrictions.iter().filter(|r| r.exact()) {
        let value = r.value(mean.as_slice())?;
        let level = neumaier_sum(
            r.weights
                .iter()
                .zip(mean.iter())
                .zip(&origins)
                .map(|((a, x), origin)| a.abs() * x.abs().max(*origin)),
        )?;
        if r.residual(value).abs() > tolerance * level + tolerance * r.bounds().0.abs() {
            return Err(Error::Validation(
                "hard VAR forecast restrictions lost precision".into(),
            ));
        }
    }
    Ok((rank, ranges))
}

/// Project the joint path once before sampling. Only the remaining ranges require
/// empirical moments. With equalities alone, retaining a sample of paths must leave
/// the exact conditional mean and covariance unchanged.
pub(super) fn condition(fit: &VarFit, spec: &VarConditions) -> Result<VarConditionalPath> {
    let d = fit.forecasts.len();
    validate(spec, d)?;
    let mut mean = DVector::from_column_slice(&fit.forecasts);
    let mut factor = loading(fit);
    let (hard_rank, active) = project(&mut mean, &mut factor, &spec.restrictions)?;
    let ranges = !active.is_empty();
    let mut covariance = &factor * factor.transpose();
    let mut accepted = 0;
    let mut attempted = 0;
    let mut draws = None;
    if let Some(sim) = &spec.simulation {
        attempted = sim.replications;
        let mut rng = Pcg64Rng::new(sim.seed.into(), 3);
        let mut sample_mean = DVector::zeros(d);
        let mut scatter = DMatrix::zeros(d, d);
        let mut shocks = DVector::zeros(d);
        let mut paths = Vec::new();
        'proposal: for _ in 0..attempted {
            for z in shocks.iter_mut() {
                *z = rng.normal(0., 1.)?;
            }
            let path = &mean + &factor * &shocks;
            check_finite(path.iter())?;
            for &index in &active {
                let r = &spec.restrictions[index];
                if r.residual(r.value(path.as_slice())?) != 0. {
                    continue 'proposal;
                }
            }
            accepted += 1;
            if ranges {
                let delta = &path - &sample_mean;
                sample_mean += &delta / (accepted as f64);
                scatter += &delta * delta.transpose() * ((accepted - 1) as f64 / accepted as f64);
            }
            if sim.retain_draws {
                paths.push(path.as_slice().to_vec());
            }
        }
        if ranges {
            if accepted < 2 {
                return Err(Error::Computation(format!(
                    "VAR restrictions accepted {accepted} of {attempted} proposals, need at least two"
                )));
            }
            mean = sample_mean;
            covariance = scatter / ((accepted - 1) as f64);
        }
        draws = sim.retain_draws.then_some(paths);
    }
    let values = spec
        .restrictions
        .iter()
        .map(|r| r.value(mean.as_slice()))
        .collect::<Result<Vec<_>>>()?;
    let residuals: Vec<_> = spec
        .restrictions
        .iter()
        .zip(&values)
        .map(|(r, &value)| r.residual(value))
        .collect();
    check_finite(mean.iter().chain(covariance.iter()).chain(&residuals))?;
    Ok(VarConditionalPath {
        mean: mean.as_slice().to_vec(),
        covariance: covariance.as_slice().to_vec(),
        values,
        residuals,
        hard_rank,
        simulated_moments: ranges,
        attempted,
        accepted,
        draws,
    })
}
