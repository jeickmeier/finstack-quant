//! Instrumental pilot and strong-shock GMM and likelihood estimation.
//!
//! The pilot supplies a common starting polynomial for regime enumeration.
//! Compare objectives within a method and trim choice. The GMM criterion
//! uses moment means even though an ancillary Student score is also reported.
use super::{SvarmaMethod, SvarmaRegime, SvarmaSpec, filter::score, model::System};
use crate::{
    GmmSpec, GmmWeighting, check_work, check_workspace, ensure_finite_computation, gmm, optimize,
};
use finstack_quant_core::{
    Error, Result,
    math::{stats::LeastSquares, summation::neumaier_sum},
};
use nalgebra::DMatrix;

fn lags(y: &DMatrix<f64>, order: usize, first: usize) -> Vec<f64> {
    let mut rows = Vec::with_capacity((y.ncols() - first) * order * y.nrows());
    for t in first..y.ncols() {
        for j in 1..=order {
            rows.extend_from_slice(y.column(t - j).as_slice());
        }
    }
    rows
}

// Long-AR residuals proxy the unobserved reduced innovations. Instrument
// the lagged outcomes and pilot errors with a common history of outcomes.
pub(super) fn pilot(input: &System, y: &DMatrix<f64>, order: usize) -> Result<System> {
    let (k, n) = y.shape();
    let p = input.ar.len();
    let q = input.ma.len();
    let width = k.saturating_mul(order);
    let first = order.saturating_add(q);
    if order < p + q || n <= first.saturating_add(width) {
        return Err(Error::Validation(
            "SVARMA GMM needs pilot lags >= p+q and more aligned rows than instruments".into(),
        ));
    }
    check_workspace(n.saturating_mul(width).saturating_mul(24))?;
    check_work(
        n.saturating_mul(width)
            .saturating_mul(width)
            .saturating_mul(k),
        "SVARMA long AR",
    )?;
    let history = lags(y, order, order);
    let mut innovations = DMatrix::zeros(k, n - order);
    for j in 0..k {
        let response = y.row(j).iter().skip(order).copied().collect::<Vec<_>>();
        let fit = LeastSquares::fit(&history, width, &response, false, None)?;
        for (t, &e) in fit.residuals().iter().enumerate() {
            innovations[(j, t)] = e;
        }
    }
    let instruments = lags(y, order, first);
    let mut x = Vec::with_capacity((n - first) * (p + q) * k);
    for t in first..n {
        for i in 1..=p {
            x.extend_from_slice(y.column(t - i).as_slice());
        }
        for i in 1..=q {
            x.extend_from_slice(innovations.column(t - order - i).as_slice());
        }
    }
    let config = GmmSpec {
        names: (0..k * (p + q)).map(|j| format!("lag_{j}")).collect(),
        instruments: (0..width).map(|j| format!("instrument_{j}")).collect(),
        intercept: false,
        weighting: GmmWeighting::TwoStage,
    };
    let mut residuals = DMatrix::zeros(k, n - first);
    let mut blocks = vec![DMatrix::zeros(k, k); p + q];
    for i in 0..k {
        let response = y.row(i).iter().skip(first).copied().collect::<Vec<_>>();
        let fitted = gmm(&x, &response, &instruments, &config)?;
        for (j, &beta) in fitted.coefficients.iter().enumerate() {
            blocks[j / k][(i, j % k)] = beta;
        }
        for (t, &e) in fitted.residuals.iter().enumerate() {
            residuals[(i, t)] = e;
        }
    }
    let lower = (&residuals * residuals.transpose() / (n - first) as f64)
        .cholesky()
        .ok_or_else(|| Error::Validation("singular SVARMA pilot residual covariance".into()))?
        .l();
    let anchor = (&input.impact * input.impact.transpose())
        .cholesky()
        .ok_or_else(|| Error::Validation("singular SVARMA impact orientation".into()))?
        .l();
    let rotation = anchor
        .solve_lower_triangular(&input.impact)
        .ok_or_else(|| Error::Validation("singular impact normalization".into()))?;
    let ma = blocks.split_off(p);
    Ok(System {
        ar: blocks,
        ma,
        impact: lower * rotation,
    })
}

// Unit weighting on standardized shock moments. Third and fourth mixed
// moments distinguish roots that second-order moments alone cannot.
fn criterion(shocks: &[Vec<f64>], order: usize) -> Result<f64> {
    let n = shocks.len();
    let k = shocks[0].len();
    let mut total = 0.;
    for i in 0..k {
        let mean = neumaier_sum(shocks.iter().map(|v| v[i]))? / n as f64;
        let variance = neumaier_sum(shocks.iter().map(|v| v[i] * v[i] - 1.))? / n as f64;
        total += mean * mean + variance * variance;
    }
    for lag in 0..=order {
        for i in 0..k {
            for j in 0..k {
                if lag == 0 && j >= i {
                    continue;
                }
                let mut sums = [0.; 6];
                for t in lag..n {
                    let a = shocks[t][i];
                    let b = shocks[t - lag][j];
                    let aa = a * a - 1.;
                    let bb = b * b - 1.;
                    for (sum, v) in sums.iter_mut().zip([
                        a * b,
                        aa * b,
                        a * bb,
                        aa * bb,
                        aa * a * b,
                        a * bb * b,
                    ]) {
                        *sum += v;
                    }
                }
                for s in sums {
                    let m = s / (n - lag) as f64;
                    total += m * m;
                }
            }
        }
    }
    ensure_finite_computation(total, "nonfinite SVARMA shock moments")
}

pub(super) fn estimate(
    start: &System,
    y: &DMatrix<f64>,
    spec: &SvarmaSpec,
) -> Result<SvarmaRegime> {
    let logistic = matches!(spec.method, SvarmaMethod::PseudoLikelihood);
    let initial = score(start, y, spec, logistic)?;
    if matches!(spec.method, SvarmaMethod::Filter) {
        return Ok(initial);
    }
    let mut point = vec![];
    for block in start
        .ar
        .iter()
        .chain(&start.ma)
        .chain(std::iter::once(&start.impact))
    {
        point.extend_from_slice(block.as_slice());
    }
    let k = y.nrows();
    let evaluate = |params: &[f64]| -> Result<SvarmaRegime> {
        let mut trial = start.clone();
        for (block, values) in trial
            .ar
            .iter_mut()
            .chain(&mut trial.ma)
            .chain(std::iter::once(&mut trial.impact))
            .zip(params.chunks_exact(k * k))
        {
            block.as_mut_slice().copy_from_slice(values);
        }
        let mut result = score(&trial, y, spec, logistic)?;
        if result.unstable != initial.unstable {
            return Err(Error::Validation(
                "optimizer crossed an SVARMA root regime".into(),
            ));
        }
        if matches!(spec.method, SvarmaMethod::TwoStageGmm { .. }) {
            result.objective = criterion(&result.shocks, trial.ar.len() + trial.ma.len())?;
        }
        Ok(result)
    };
    let optimum = optimize::minimize(&point, |p| {
        evaluate(p).map_or(f64::INFINITY, |v| v.objective)
    })?;
    let mut result = evaluate(&optimum.point)?;
    result.iterations = optimum.iterations;
    Ok(result)
}
