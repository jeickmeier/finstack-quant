//! Full monthly factor VAR. Latent blocks are interleaved with independent
//! idiosyncratic states, so stack lag regressors in factor order explicitly.
use super::{dynamic::System, rank::invalid};
use crate::{
    KalmanFit, VarSpec, check_finite,
    series::var::{companion_radius, reduced_form},
};
use finstack_quant_core::{Result, math::linalg::rows_of};
use nalgebra::{DMatrix, DVector};

fn specification(r: usize, p: usize) -> VarSpec {
    VarSpec {
        names: (0..r).map(|a| format!("factor{a}")).collect(),
        lags: p,
        intercept: false,
        horizon: 1,
    }
}

fn write(sys: &mut System, beta: &DMatrix<f64>, q: &DMatrix<f64>) -> Result<()> {
    check_finite(beta.iter().chain(q.iter()))?;
    let k = sys.model.initial_mean.len();
    let r = beta.nrows();
    let chol = q
        .clone()
        .cholesky()
        .ok_or_else(|| invalid("singular factor innovation covariance"))?;
    let impact = chol.l();
    if (0..r).any(|i| impact[(i, i)] <= (16. * f64::EPSILON * r as f64 * q[(i, i)]).sqrt()) {
        return Err(invalid("unresolved factor innovation covariance"));
    }
    for i in 0..r {
        for j in 0..beta.ncols() {
            let a = (j / r) * sys.width + j % r;
            sys.model.transition[i * k + a] = beta[(i, j)];
        }
        for j in 0..r {
            sys.model.process_covariance[i * k + j] = q[(i, j)]
        }
    }
    Ok(())
}

// Use the standard score VAR, then normalize individual factor scales by
// innovation standard deviations. No mixing of axes with distinct loadings.
pub(super) fn initialize(sys: &mut System, x: &mut DMatrix<f64>, p: usize) -> Result<()> {
    let r = x.ncols();
    let (fit, _) = reduced_form(x.transpose().as_slice(), &specification(r, p), false)?;
    let scale = |j: usize| fit.covariance[j * (r + 1)].sqrt();
    let beta = DMatrix::from_fn(r, p * r, |i, j| {
        fit.coefficients[i * p * r + j] * scale(j % r) / scale(i)
    });
    let q = DMatrix::from_fn(r, r, |i, j| {
        fit.covariance[i * r + j] / (scale(i) * scale(j))
    });
    write(sys, &beta, &q)?;
    for (j, mut col) in x.column_iter_mut().enumerate() {
        col /= scale(j);
    }
    check_finite(x.iter())
}

// The initial lag stack has a fixed prior. From date two onward include
// every transition, including those whose regressors contain presample lags.
pub(super) fn maximize(sys: &mut System, f: &KalmanFit, r: usize, p: usize) -> Result<()> {
    let k = f.states;
    let d = p * r;
    let indices = (0..d + r)
        .map(|j| j / r * sys.width + j % r)
        .collect::<Vec<_>>();
    let mut joint = DMatrix::<f64>::zeros(d + r, d + r);
    for t in 1..f.periods {
        let mu = &f.smoothed_mean[t * k..];
        let cov = &f.smoothed_covariance[t * k * k..];
        for (a, &i) in indices.iter().enumerate() {
            for (b, &j) in indices.iter().enumerate() {
                joint[(a, b)] += cov[i * k + j] + mu[i] * mu[j];
            }
        }
    }
    let xx = joint.view((r, r), (d, d)).into_owned();
    let xy = joint.view((r, 0), (d, r));
    let beta = xx
        .cholesky()
        .ok_or_else(|| invalid("unidentified factor lag coefficients"))?
        .solve(&xy)
        .transpose();
    let q = (joint.view((0, 0), (r, r)) - &beta * xy) / (f.periods - 1) as f64;
    let symmetric = (&q + q.transpose()) * 0.5;
    write(sys, &beta, &symmetric)
}

pub(super) struct Summary {
    pub lags: Vec<Vec<Vec<f64>>>,
    pub covariance: Vec<Vec<f64>>,
    pub radius: f64,
    pub impact: DMatrix<f64>,
    pub forecasts: Vec<Vec<f64>>,
    pub forecast_covariance: Vec<Vec<Vec<f64>>>,
}

pub(super) fn summarize(sys: &System, f: &KalmanFit, r: usize, h: usize) -> Result<Summary> {
    let k = f.states;
    let p = sys.order.unwrap_or(1);
    let transition = DMatrix::from_row_slice(k, k, &sys.model.transition);
    let q = DMatrix::from_row_slice(k, k, &sys.model.process_covariance);
    let lags = (0..p)
        .map(|lag| rows_of(&transition.view((0, lag * sys.width), (r, r)).into_owned()))
        .collect();
    let beta = DMatrix::from_fn(p * r, r, |j, i| transition[(i, j / r * sys.width + j % r)]);
    let covariance = q.view((0, 0), (r, r)).into_owned();
    let radius = companion_radius(beta.as_slice(), covariance.as_slice(), &specification(r, p))?;
    let impact = covariance
        .clone()
        .cholesky()
        .ok_or_else(|| invalid("unresolved factor impact matrix"))?
        .l()
        * &sys.rotation;
    let last = f.periods - 1;
    let mut mean = DVector::from_column_slice(&f.filtered_mean[last * k..]);
    let mut uncertainty = DMatrix::from_row_slice(k, k, &f.filtered_covariance[last * k * k..]);
    let mut forecasts = Vec::with_capacity(h);
    let mut forecast_covariance = Vec::with_capacity(h);
    for _ in 0..h {
        mean = &transition * mean;
        uncertainty = &transition * uncertainty * transition.transpose() + &q;
        check_finite(mean.iter().chain(uncertainty.iter()))?;
        forecasts.push(mean.as_slice()[..r].to_vec());
        forecast_covariance.push(rows_of(&uncertainty.view((0, 0), (r, r)).into_owned()));
    }
    Ok(Summary {
        lags,
        covariance: rows_of(&covariance),
        radius,
        impact,
        forecasts,
        forecast_covariance,
    })
}
