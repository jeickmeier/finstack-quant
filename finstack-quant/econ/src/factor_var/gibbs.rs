//! Joint Gaussian trajectory sampler with an identified leading measurement block.
//!
//! Fix the leading measurement equations to identify latent coordinates
//! across sweeps. Compute forecasts and shocks within each draw before
//! averaging so nonlinear projections retain posterior variation.
use super::{
    common::*,
    model::*,
    regression::combined,
    system::{Map, project},
};
use crate::{
    MinnesotaPrior, VarSpec,
    bayesian_var::minnesota_step,
    series::var::{forecast_path, responses},
};
use finstack_quant_core::{
    Result,
    math::{distributions::chi_squared_quantile, random::Pcg64Rng},
};
use std::ops::{AddAssign, SubAssign};

fn noise(lower: &Mat, rng: &mut Pcg64Rng) -> Result<Vector> {
    let mut z = Vector::zeros(lower.nrows());
    for value in z.iter_mut() {
        *value = rng.normal(0., 1.)?
    }
    lower
        .transpose()
        .solve_upper_triangular(&z)
        .ok_or_else(failed)
}

// Prior beta_j | sigma²_j ~ N(0, sigma²_j I), sigma²_j ~ IG(2,1).
// The first r measurement equations instead fix beta to the identity block.
fn measurement(x: &Mat, states: &Mat, r: usize, rng: &mut Pcg64Rng) -> Result<(Map, Vector)> {
    let z = with_constant(states);
    let k = z.ncols();
    let chol = (z.transpose() * &z + Mat::identity(k, k))
        .cholesky()
        .ok_or_else(failed)?;
    let mut beta = Mat::zeros(x.ncols(), k);
    let mut precisions = Vector::zeros(x.ncols());
    for (j, y) in x.column_iter().enumerate() {
        let (center, ss) = if j < r {
            let mut unit = Vector::zeros(k);
            unit[j + 1] = 1.;
            (unit, (y - states.column(j)).norm_squared())
        } else {
            let mu = chol.solve(&(z.transpose() * y));
            let ss = (y - &z * &mu).norm_squared() + mu.norm_squared();
            (mu, ss)
        };
        let mut u = rng.uniform();
        while u == 0. {
            u = rng.uniform();
        }
        let precision = finite(chi_squared_quantile(u, (4 + x.nrows()) as f64)? / (2. + ss))?;
        if precision <= 0. {
            return Err(failed());
        }
        precisions[j] = precision;
        let draw = if j < r {
            center
        } else {
            center + noise(&chol.l(), rng)? / precision.sqrt()
        };
        beta.row_mut(j).copy_from(&draw.transpose());
    }
    Ok((
        Map {
            probability: None,
            intercept: beta.column(0).into_owned(),
            coefficients: beta.columns(1, k - 1).into_owned(),
            errors: vec![],
            iterations: 1,
            converged: true,
        },
        precisions,
    ))
}

// Condition on all observations, including the observable transition equations.
// At each date the innovation is G [f(t-p), ..., f(t)] - d_t. Add its local
// precision and right-hand side into the joint trajectory posterior.
struct Transition<'a> {
    model: &'a VarSpec,
    beta: &'a [f64],
    covariance: &'a [f64],
}

fn trajectory(
    x: &Mat,
    observed: &Mat,
    map: &Map,
    precision: &Vector,
    law: Transition<'_>,
    rng: &mut Pcg64Rng,
) -> Result<Mat> {
    let t = x.nrows();
    let k = law.model.names.len();
    let m = observed.ncols();
    let r = k - m;
    let p = law.model.lags;
    let width = k * p + 1;
    let beta = Mat::from_row_slice(k, width, law.beta);
    let covariance = Mat::from_row_slice(k, k, law.covariance);
    let mut mat = Mat::zeros(t * r, t * r);
    let mut rhs = Vector::zeros(t * r);
    let a = map.coefficients.columns(0, r);
    let mut weighted = a.transpose();
    for (j, &w) in precision.iter().enumerate() {
        weighted.column_mut(j).scale_mut(w)
    }
    let block = &weighted * a;
    for i in 0..t {
        let y = x.row(i).transpose()
            - &map.intercept
            - map.coefficients.columns(r, m) * observed.row(i).transpose();
        mat.view_mut((i * r, i * r), (r, r)).copy_from(&block);
        rhs.rows_mut(i * r, r).copy_from(&(&weighted * y));
    }
    for j in 0..p * r {
        mat[(j, j)] += 1.
    }
    let size = (p + 1) * r;
    let mut g = Mat::zeros(k, size);
    for j in 0..r {
        g[(j, p * r + j)] = 1.
    }
    for lag in 1..=p {
        g.columns_mut((p - lag) * r, r)
            .copy_from(&(-beta.columns(1 + (lag - 1) * k, r)));
    }
    let wt = covariance
        .cholesky()
        .ok_or_else(failed)?
        .solve(&g)
        .transpose();
    let local = &wt * g;
    for i in p..t {
        let mut target = beta.column(0).into_owned();
        target
            .rows_mut(r, m)
            .sub_assign(observed.row(i).transpose());
        for lag in 1..=p {
            target += beta.columns(1 + (lag - 1) * k + r, m) * observed.row(i - lag).transpose();
        }
        let off = (i - p) * r;
        mat.view_mut((off, off), (size, size)).add_assign(&local);
        rhs.rows_mut(off, size).add_assign(&wt * target);
    }
    let chol = mat.cholesky().ok_or_else(failed)?;
    let f = chol.solve(&rhs) + noise(&chol.l(), rng)?;
    crate::check_finite(f.iter())?;
    Ok(Mat::from_row_slice(t, r, f.as_slice()))
}

fn blend<'a>(
    running: impl Iterator<Item = &'a mut f64>,
    next: impl Iterator<Item = &'a f64>,
    weight: f64,
) -> Result<()> {
    for (v, &y) in running.zip(next) {
        *v = finite((1. - weight).mul_add(*v, weight * y))?
    }
    Ok(())
}

fn average(paths: &[FactorVarPath]) -> Result<FactorVarPath> {
    let mut result = paths[0].clone();
    for (i, new) in paths.iter().enumerate().skip(1) {
        let w = 1. / (i + 1) as f64;
        for (a, b) in [
            (&mut result.states, &new.states),
            (&mut result.coefficients, &new.coefficients),
            (&mut result.covariance, &new.covariance),
            (&mut result.forecasts, &new.forecasts),
        ] {
            blend(a.iter_mut().flatten(), b.iter().flatten(), w)?;
        }
        blend(
            result.responses.iter_mut().flatten().flatten(),
            new.responses.iter().flatten().flatten(),
            w,
        )?;
        let a = &mut result.measurements[0];
        let b = &new.measurements[0];
        blend(a.intercept.iter_mut(), b.intercept.iter(), w)?;
        for (a, b) in [
            (&mut a.loadings, &b.loadings),
            (&mut a.fitted, &b.fitted),
            (&mut a.forecasts, &b.forecasts),
        ] {
            blend(a.iter_mut().flatten(), b.iter().flatten(), w)?;
        }
        blend(
            a.responses.iter_mut().flatten().flatten(),
            b.responses.iter().flatten().flatten(),
            w,
        )?;
    }
    Ok(result)
}

pub(super) fn estimate(
    spec: &FactorVarSpec,
    x: &Mat,
    observed: &Mat,
    model: &VarSpec,
) -> Result<(FactorVarPath, Vec<FactorVarPath>)> {
    let FactorVarMethod::Gibbs {
        burn,
        draws,
        seed,
        tightness,
    } = spec.method
    else {
        return Err(failed());
    };
    let r = spec.panel.rank;
    let k = model.names.len();
    let mut states = combined(&x.columns(0, r).into_owned(), observed);
    let prior = MinnesotaPrior {
        own_lag: vec![0.; k],
        scales: vec![1.; k],
        tightness,
        decay: 1.,
        sum_of_coefficients: None,
        co_persistence: None,
        cross: None,
    };
    let mut rng = Pcg64Rng::new(u64::from(seed), 0);
    let mut retained = Vec::with_capacity(draws);
    for sweep in 0..burn + draws {
        let (map, precision) = measurement(x, &states, r, &mut rng)?;
        let (beta, covariance) =
            minnesota_step(&row_major(&states), model, &prior, None, &mut rng)?;
        let f = trajectory(
            x,
            observed,
            &map,
            &precision,
            Transition {
                model,
                beta: &beta,
                covariance: &covariance,
            },
            &mut rng,
        )?;
        states.columns_mut(0, r).copy_from(&f);
        if sweep >= burn {
            let impact = Mat::from_row_slice(k, k, &covariance)
                .cholesky()
                .ok_or_else(failed)?
                .l();
            let irf = responses(&beta, &impact, model)?;
            let last = row_major(
                &states
                    .rows(states.nrows() - model.lags, model.lags)
                    .into_owned(),
            );
            let forecast = forecast_path(&last, &beta, model, model.horizon, true, &[])?;
            retained.push(project(
                &states,
                vec![map],
                &beta,
                &covariance,
                &forecast,
                &irf,
            )?);
        }
    }
    Ok((average(&retained)?, retained))
}
