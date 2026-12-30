//! Partial cointegration with a diffuse permanent level and stationary AR component.
//! The scalar innovations filter follows by conditioning on observed increments.
//!
//! A formation-only likelihood chooses the hedge and variance split. The state filter then
//! processes observations chronologically under that fit, keeping permanent and transient
//! estimates aligned with the original levels.

use crate::{
    check_finite, check_work, check_workspace, checks::ensure_finite_computation,
    scale::scaled_levels,
};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::{log as ln, powi},
        summation::scaled_dot,
    },
};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Conditional Gaussian fit of a hedged spread with permanent and transient shocks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PartialFit {
    /// Formation levels used, including the initial observation.
    pub training: usize,
    /// Hedge coefficient in dependent units per explanatory unit.
    pub beta: f64,
    /// AR coefficient per observation, reported as zero for a pure random walk.
    pub persistence: f64,
    /// Transient fraction of total shock variance, before AR propagation.
    pub share: f64,
    /// Transient shock standard deviation in spread units per step.
    pub transient_std: f64,
    /// Random-walk shock standard deviation in spread units per step.
    pub permanent_std: f64,
    /// Gaussian log likelihood of training changes conditional on the initial level.
    pub log_likelihood: f64,
    /// Filtered random-walk component in spread units, starting at the first spread.
    pub permanent: Vec<f64>,
    /// Filtered mean-reverting component in spread units, starting at zero.
    pub transient: Vec<f64>,
    /// One-step spread forecast errors in level units, beginning at the second row.
    pub innovations: Vec<f64>,
}

#[derive(Clone, Copy)]
struct Shape {
    rho: f64,
    q: f64,
}

impl Shape {
    // P is Var(M[t-1] | past) in units of total shock variance. In the
    // increment equation the same AR shock enters both measurement and state.
    fn steps(self) -> impl Iterator<Item = (f64, f64)> {
        let Self { rho, q } = self;
        let h = rho - 1.;
        let mut p = q / ((1. - rho) * (1. + rho));
        std::iter::from_fn(move || {
            let f = 1. + h * h * p;
            let gain = (rho * h * p + q) / f;
            p = powi(rho - gain * h, 2) * p + powi(1. - gain, 2) * q + gain * gain * (1. - q);
            Some((f, gain))
        })
    }

    fn profile(self, y: &[f64], x: &[f64]) -> Result<(f64, f64, f64)> {
        let mut a = Vec::with_capacity(x.len() - 1);
        let mut b = Vec::with_capacity(x.len() - 1);
        let (mut mx, mut my, mut logdet) = (0., 0., 0.);
        for ((dx, dy), (f, gain)) in x.windows(2).zip(y.windows(2)).zip(self.steps()) {
            let ex = (dx[1] - dx[0]) - (self.rho - 1.) * mx;
            let ey = (dy[1] - dy[0]) - (self.rho - 1.) * my;
            a.push(ex / f.sqrt());
            b.push(ey / f.sqrt());
            logdet += ln(f);
            mx = self.rho * mx + gain * ex;
            my = self.rho * my + gain * ey;
        }
        let xx = scaled_dot(&a, &a)?;
        if xx <= 0. {
            return Err(Error::Validation(
                "Partial hedge requires varying explanatory levels".into(),
            ));
        }
        let beta = scaled_dot(&a, &b)? / xx;
        let yy = scaled_dot(&b, &b)?;
        for (v, u) in b.iter_mut().zip(a) {
            *v = (-beta).mul_add(u, *v);
        }
        let rss = scaled_dot(&b, &b)?;
        if rss <= 64. * powi(f64::EPSILON, 2) * yy {
            return Err(Error::Validation(
                "Unresolved partial spread variance".into(),
            ));
        }
        let variance = rss / b.len() as f64;
        let loss = logdet + b.len() as f64 * ln(variance);
        Ok((
            ensure_finite_computation(loss, "Partial likelihood")?,
            beta,
            variance,
        ))
    }
}

/// Fit partial cointegration
/// by profiling the hedge and shock scale over a caller-defined Gaussian grid.
///
/// The permanent level absorbs any intercept. The initial transient state has
/// stationary uncertainty and zero mean. Only the first training levels determine
/// parameters. Later observations update the filter in chronological order.
/// Exact likelihood ties favor the first candidate. No test p-value is implied.
///
/// # Arguments
///
/// * `y` - Finite dependent levels observed at consecutive equally spaced dates, oldest
///   first. These units determine the scale of both fitted spread components.
/// * `x` - One finite explanatory level per value of `y` on the same dates. Keep its units
///   fixed and supply variation on the formation prefix to identify the hedge slope.
/// * `training` - Number of leading rows used for likelihood estimation, from four through
///   the full series length. Later rows update only the filter state.
/// * `persistence` - Nonempty grid of one-period transient AR coefficients strictly between
///   −1 and 1. Each is tried with every variance share. Negative coefficients allow
///   alternating deviations.
/// * `shares` - Nonempty grid of transient fractions of total shock variance in `[0, 1]`,
///   before propagation. Zero specifies a pure random walk and makes persistence irrelevant.
///   One specifies a stationary deviation about a fixed level.
///
/// # Returns
///
/// The fitted hedge, shock scales and training likelihood plus full-length permanent and
/// transient paths. Later rows update the filtered components with the formation parameters
/// held fixed.
///
/// # Errors
///
/// Rejects malformed samples, invalid grids, singular hedges, excessive work
/// and unresolved likelihood or filtering arithmetic.
///
/// # Examples
///
/// ```
/// use finstack_quant_econ::partial_cointegration;
///
/// let y = [20., 21., 19., 23., 24., 22., 27., 29., 26., 30.];
/// let x = [10., 11., 9., 12., 13., 11., 14., 15., 13., 16.];
/// let fit = partial_cointegration(&y, &x, 8, &[0.3, 0.7], &[0., 0.5, 1.])?;
/// assert_eq!(fit.training, 8);
/// assert_eq!(fit.transient.len(), 10); // Includes the later filter updates.
/// # Ok::<(), finstack_quant_core::Error>(())
/// ```
///
/// # References
///
/// * Clegg and Krauss (2018). [Pairs Trading with Partial
///   Cointegration](https://doi.org/10.1080/14697688.2017.1370122). Here the caller specifies
///   the persistence and shock-share grid.
pub fn partial_cointegration(
    y: &[f64],
    x: &[f64],
    training: usize,
    persistence: &[f64],
    shares: &[f64],
) -> Result<PartialFit> {
    if x.len() != y.len()
        || !(4..=y.len()).contains(&training)
        || persistence.is_empty()
        || shares.is_empty()
        || persistence.iter().any(|r| !r.is_finite() || r.abs() >= 1.)
        || shares.iter().any(|q| !(0.0..=1.).contains(q))
    {
        return Err(Error::Validation(
            "Invalid partial cointegration sample or grid".into(),
        ));
    }
    check_finite(x)?;
    check_finite(y)?;
    check_workspace(y.len().saturating_mul(8))?;
    check_work(
        training
            .saturating_mul(persistence.len())
            .saturating_mul(shares.len())
            .saturating_mul(10),
        "Partial cointegration",
    )?;
    let (a, sx) = scaled_levels(&x[..training])?;
    let (b, sy) = scaled_levels(&y[..training])?;
    let mut best: Option<(f64, Shape, f64, f64)> = None;
    for &rho in persistence {
        for &q in shares {
            let shape = Shape {
                rho: if q == 0. { 0. } else { rho },
                q,
            };
            let (loss, beta, var) = shape.profile(&b, &a)?;
            if best.as_ref().is_none_or(|&(old, ..)| loss < old) {
                best = Some((loss, shape, beta, var));
            }
        }
    }
    let (loss, shape, slope, var) =
        best.ok_or_else(|| Error::Validation("Empty partial grid".into()))?;
    let beta = slope * (sy / sx);
    let finite = |v| ensure_finite_computation(v, "Unresolved partial cointegration arithmetic");
    finite(beta)?;
    let scale = finite(var.sqrt() * sy)?;
    if scale == 0. || (beta == 0. && slope != 0.) {
        return Err(Error::Computation("Partial estimate underflow".into()));
    }
    let mut out = PartialFit {
        training,
        beta,
        persistence: shape.rho,
        share: shape.q,
        transient_std: scale * shape.q.sqrt(),
        permanent_std: scale * (1. - shape.q).sqrt(),
        log_likelihood: finite(
            -0.5 * (loss + (training - 1) as f64 * (1. + ln(std::f64::consts::TAU) + 2. * ln(sy))),
        )?,
        permanent: vec![finite((-beta).mul_add(x[0], y[0]))?],
        transient: vec![0.],
        innovations: Vec::with_capacity(y.len() - 1),
    };
    let mut m = 0.;
    for (i, (_, gain)) in (1..y.len()).zip(shape.steps()) {
        let change = (-beta).mul_add(x[i] - x[i - 1], y[i] - y[i - 1]);
        let e = finite(change - (shape.rho - 1.) * m)?;
        m = finite(shape.rho * m + gain * e)?;
        out.innovations.push(e);
        out.transient.push(m);
        out.permanent.push(finite((-beta).mul_add(x[i], y[i]) - m)?);
    }
    Ok(out)
}
