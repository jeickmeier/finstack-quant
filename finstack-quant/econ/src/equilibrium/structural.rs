//! Common-trend impact matrices and structural error-correction responses.
//! Order the permanent block first. Its dimension is the series count
//! less the fitted rank. Transitory columns vanish in the long run.

use super::{
    estimate::{deterministic, vecm_system},
    rank::*,
    types::*,
};
use crate::{ShockHistory, identification::zero_rotation, series::var, shocks::reconstruct};
use finstack_quant_core::{Error, Result};
use std::collections::BTreeSet;

fn cholesky(sigma: Matrix) -> Result<Matrix> {
    sigma
        .cholesky()
        .map(|x| x.l())
        .ok_or_else(|| Error::Validation("Singular structural innovation covariance".into()))
}

fn kpsw(sigma: &Matrix, c: &Matrix, m: usize) -> Result<Matrix> {
    // Recursive permanent shocks ordered by the first independent rows
    // of the long-run response, then analogous impact anchors for the
    // remaining transitory shocks.
    let root = cholesky(sigma.clone())?;
    let (permanent, _) = anchors(&(c * &root), m)?;
    let transitory = &root * complement(&permanent)?;
    let (rotation, _) = anchors(&transitory, transitory.ncols())?;
    let mut impact = Matrix::zeros(root.nrows(), root.ncols());
    impact.columns_mut(0, m).copy_from(&(&root * permanent));
    impact
        .columns_mut(m, transitory.ncols())
        .copy_from(&(transitory * rotation));
    Ok(impact)
}

fn gonzalo_ng(sigma: &Matrix, alpha_perp: &Matrix, beta: &Matrix) -> Result<Matrix> {
    let k = sigma.nrows();
    let mut g = Matrix::zeros(k, k);
    g.rows_mut(0, alpha_perp.ncols())
        .copy_from(&alpha_perp.transpose());
    g.rows_mut(alpha_perp.ncols(), beta.ncols())
        .copy_from(&beta.transpose());
    let h = cholesky(&g * sigma * g.transpose())?;
    solve(&g, &h)
}

fn custom(
    mut impact: Matrix,
    c: &Matrix,
    m: usize,
    zeros: &[SvecZero],
    seed: u32,
) -> Result<Matrix> {
    let k = c.nrows();
    if zeros.is_empty() || zeros.len() > 2 * k * k {
        return Err(Error::Validation(
            "Custom SVEC requires nonempty distinct structural zeros".into(),
        ));
    }
    let mut seen = BTreeSet::new();
    for restriction in zeros {
        let SvecZero {
            equation,
            shock,
            long_run,
        } = *restriction;
        if equation >= k || shock >= k || !seen.insert((equation, shock, long_run)) {
            return Err(Error::Validation(
                "Duplicate or out-of-range structural zero".into(),
            ));
        }
    }
    for (start, end) in [(0, m), (m, k)] {
        if start == end {
            continue;
        }
        let block = impact.columns(start, end - start).into_owned();
        let long = if start == m {
            Matrix::zeros(k, end - start)
        } else {
            c * &block
        };
        let constraints = zeros
            .iter()
            .filter(|z| (start..end).contains(&z.shock) && !(z.long_run && z.shock >= m))
            .map(|z| (z.equation, z.shock - start, z.long_run))
            .collect::<Vec<_>>();
        let rotation = zero_rotation(&block, &long, &constraints, seed.wrapping_add(start as u32))?;
        impact
            .columns_mut(start, end - start)
            .copy_from(&(block * rotation));
    }
    let long = c * &impact;
    for zero in zeros {
        let matrix = if zero.long_run { &long } else { &impact };
        if matrix[(zero.equation, zero.shock)].abs() > 1e-9 * matrix.row(zero.equation).norm() {
            return Err(Error::Validation(
                "Inconsistent structural exclusion".into(),
            ));
        }
    }
    Ok(impact)
}

/// Identify unit-variance innovations with permanent shocks ordered first.
///
/// For KPSW order the independent long-run rows recursively, followed by
/// independent impact rows in the transitory block. Gonzalo–Ng applies a
/// lower Cholesky factor to adjustment-complement and spread innovations.
/// Custom exclusions rotate within these two spaces, retaining a single
/// admissible draw if the restrictions do not uniquely determine direction.
///
/// # Arguments
///
/// * `spec` - [`crate::SvecSpec`] combines the levels and rank policy for
///   [`crate::vecm_system()`] with an identification method. For k series
///   and rank r, the first k − r shocks are permanent. Order the variables
///   to set recursive anchors, or supply distinct zero-based equation and
///   shock indices for custom exclusions. Each exclusion applies on impact
///   or to the limiting response. All transitory shocks already have zero
///   long-run effects. The system horizon counts dates after impact.
///
/// # Returns
///
/// An [`SvecFit`] containing the underlying system, recovered shocks,
/// historical contributions and responses from impact through horizon H.
/// Variance shares start at horizon one, so horizon zero returns the impact
/// response and an empty share array. See [`crate::vecm_system()`] for a
/// worked example of both calls.
///
/// # References
///
/// * King, Plosser, Stock and Watson (1987), [Stochastic Trends and Economic
///   Fluctuations](https://www.nber.org/papers/w2229). The recursive variant
///   here selects independent anchor rows in series order.
/// * Gonzalo and Ng (2001), [A Systematic Framework for Analyzing the Dynamic
///   Effects of Permanent and Transitory Shocks](https://www.columbia.edu/~sn2294/pub/jedc01.pdf),
///   for orthogonalizing the two transformed innovation blocks.
///
/// # Errors
///
/// Rejects unstable transitory dynamics, singular trend or innovation
/// transformations, invalid or incompatible exclusions and nonfinite paths.
pub fn svec(spec: &SvecSpec) -> Result<SvecFit> {
    let system = vecm_system(&spec.system)?;
    if system.unavailable.is_some() {
        return Err(Error::Validation(
            "SVEC requires stable transitory dynamics".into(),
        ));
    }
    let k = spec.system.names.len();
    let r = system.rank;
    let permanent = k - r;
    let alpha = Matrix::from_row_slice(k, r, &system.alpha.concat());
    let beta = Matrix::from_row_slice(k, r, &system.beta[..k].concat());
    let sigma = Matrix::from_row_slice(k, k, &system.covariance.concat());
    let alpha_perp = complement(&alpha)?;
    let beta_perp = complement(&beta)?;
    let mut gamma = Matrix::identity(k, k);
    for (i, row) in system.short_run.iter().enumerate() {
        for (j, x) in row.iter().enumerate() {
            gamma[(i, j % k)] -= x;
        }
    }
    let c = if permanent == 0 {
        Matrix::zeros(k, k)
    } else {
        let middle = alpha_perp.tr_mul(&(gamma * &beta_perp));
        beta_perp * solve(&middle, &alpha_perp.transpose())?
    };
    let impact = match &spec.method {
        SvecMethod::Kpsw => kpsw(&sigma, &c, permanent)?,
        SvecMethod::GonzaloNg => gonzalo_ng(&sigma, &alpha_perp, &beta)?,
        SvecMethod::Custom { zeros, seed } => {
            custom(kpsw(&sigma, &c, permanent)?, &c, permanent, zeros, *seed)?
        }
    };
    let long_run = &c * &impact;
    crate::check_finite(impact.iter().chain(long_run.iter()))?;
    if long_run.columns(permanent, r).norm() > 1e-9 * c.norm() * impact.norm()
        || (&impact * impact.transpose() - &sigma).norm() > 1e-9 * sigma.norm()
    {
        return Err(Error::Computation(
            "SVEC decomposition failed its impact identities".into(),
        ));
    }
    let p = spec.system.lags;
    let var = spec.system.level_var();
    let levels = system.level_coefficients.concat();
    let irf = var::responses(&levels, &impact, &var)?;
    let blocks = |values: &[f64]| {
        values
            .chunks_exact(k * k)
            .map(|block| block.chunks_exact(k).map(<[f64]>::to_vec).collect())
            .collect()
    };
    let fevd = blocks(&var::shares(&irf, &var)?);
    let data = ShockHistory {
        initial: spec.system.levels[..p].concat(),
        periods: (0..system.n_obs as i32).collect(),
        innovations: system.residuals.concat(),
        deterministic: Some(deterministic(
            p,
            system.n_obs,
            &system.intercept,
            &system.trend,
        )),
    };
    let history = reconstruct(
        &var,
        &levels,
        impact.transpose().as_slice(),
        &data,
        Some(&spec.system.levels[p..].concat()),
        &[],
    )?;
    Ok(SvecFit {
        system,
        method: spec.method.clone(),
        permanent,
        impact: rows(&impact),
        long_run: rows(&long_run),
        history,
        responses: blocks(&irf),
        fevd,
    })
}
