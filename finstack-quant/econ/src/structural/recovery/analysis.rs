//! Innovations representation with contemporaneously correlated state and observation noise.
//!
//! [`crate::recoverability()`] tests the noiseless transfer system and separately
//! tracks variance explained with the requested observation noise and look-ahead.

use super::{
    RecoveryFit, RecoverySpec, RecoverySubset,
    projection::project,
    system::{Matrix, System, TOL, inverse},
};
use crate::{
    check_finite, check_work, check_workspace,
    structural::dynamics::{Linear, flat},
};
use finstack_quant_core::{Error, Result};
use std::collections::BTreeSet;

struct Innovation {
    gain: Matrix,
    covariance: Matrix,
    explained: Vec<Vec<f64>>,
    rank: usize,
    zeros: Option<Vec<f64>>,
    recoverable: bool,
}

fn innovations(s: &System, horizon: usize) -> Result<Innovation> {
    let (rank, zeros) = s.zeros_for(&s.c, &s.d)?;
    // Independent measurement errors cannot help an exact causal inverse.
    // Keep the full observation system for estimation and published zeros.
    // Dropping noisy rows can leave unobserved stable modes in the pencil,
    // which do not change either stability test.
    let clean: Vec<_> = (0..s.noise.nrows())
        .filter(|&i| s.noise[(i, i)] == 0.)
        .collect();
    let restricted;
    let inverse_zeros = if clean.len() == s.d.nrows() {
        zeros.as_deref()
    } else if clean.len() < s.d.ncols() {
        None
    } else {
        restricted = s
            .zeros_for(&s.c.select_rows(&clean), &s.d.select_rows(&clean))?
            .1;
        restricted.as_deref()
    };
    let recoverable = inverse_zeros.is_some_and(|z| z.iter().all(|&r| r < 1. - TOL));
    // A boundary zero has no strictly stable inverse. For a unit circle
    // difference filter the limiting prediction covariance is still zero.
    let exact = inverse_zeros.is_some_and(|z| z.iter().all(|&r| r <= 1. + TOL));
    let mut p = if exact {
        Matrix::zeros(s.a.nrows(), s.a.nrows())
    } else {
        s.covariance()?
    };
    let base = p.amax().max(f64::MIN_POSITIVE);
    let obs = &s.d * s.d.transpose() + &s.noise;
    let shared = &s.b * s.d.transpose();
    for _ in 0..1024 {
        let f = &s.c * &p * s.c.transpose() + &obs;
        let (_, pinv) = inverse(&f)?;
        let gain = (&s.a * &p * s.c.transpose() + &shared) * &pinv;
        let closed = &s.a - &gain * &s.c;
        let loading = &s.b - &gain * &s.d;
        let next = &closed * &p * closed.transpose()
            + &loading * loading.transpose()
            + &gain * &s.noise * gain.transpose();
        check_finite(next.iter().chain(gain.iter()))?;
        if exact || (&next - &p).amax() <= 1e-12 * base {
            let mut explained = Vec::with_capacity(horizon);
            let mut share = Matrix::zeros(s.b.ncols(), s.b.ncols());
            let mut v = s.d.clone();
            let mut u = loading;
            for i in 0..horizon {
                if i > 0 {
                    v = &s.c * &u;
                    u = &closed * u;
                }
                share += v.transpose() * &pinv * &v;
                let diagonal: Vec<_> = share.diagonal().iter().copied().collect();
                if diagonal
                    .iter()
                    .any(|&x| !x.is_finite() || !(-1e-9..=1. + 1e-9).contains(&x))
                {
                    return Err(Error::Computation(
                        "Shock information shares outside variance bounds".into(),
                    ));
                }
                explained.push(diagonal);
            }
            return Ok(Innovation {
                gain,
                covariance: f,
                explained,
                rank,
                zeros,
                recoverable,
            });
        }
        p = next;
    }
    Err(Error::Computation(
        "Unresolved structural innovation covariance after 1024 updates".into(),
    ))
}

fn combinations(n: usize, k: usize) -> Result<usize> {
    if k == 0 || k > n {
        return Err(Error::Validation(
            "Choose a nonempty measurement subset".into(),
        ));
    }
    let mut count = 1usize;
    for i in 1..=k.min(n - k) {
        count = count.saturating_mul(n + 1 - i) / i;
        if count > 2048 {
            return Err(Error::Validation(
                "Too many structural observable subsets".into(),
            ));
        }
    }
    Ok(count)
}

/// Diagnose left invertibility, delayed shock recovery and finite-lag VAR distortion.
///
/// # Arguments
///
/// * `spec` - [`crate::RecoverySpec`]. Use a unique stationary policy with unit
///   structural innovations and list distinct measured variables in observation order.
///   Optional independent noise variances follow that order in squared measurement units
///   and default to zero. Noise enters after any first differencing. Choose a positive
///   VAR lag count and a positive information horizon including lead zero. Specify a
///   subset size only for ranking. Singular observation covariance is restricted to its
///   numerical support.
///
/// # Returns
///
/// A [`crate::RecoveryFit`] with reduced dynamics, noiseless invertibility diagnostics
/// and shock variance shares by lead. A rank deficiency can leave the finite VAR
/// comparison unavailable. Requested subsets are ranked by their last-lead scores.
///
/// # Errors
///
/// Returns a validation error for unknown or repeated names, invalid noise,
/// unsupported dynamics or work budgets. Returns a computation error if
/// the covariance iteration or transmission-zero calculation is unresolved.
///
/// # References
///
/// - Fernández-Villaverde, Rubio-Ramírez, Sargent and Watson (2007), [ABCs (and Ds)
///   of Understanding VARs](https://doi.org/10.1257/aer.97.3.1021). Motivates
///   comparing structural and observation innovations. This implementation also
///   handles rectangular measurements and computes delayed information shares.
///
/// # Examples
///
/// Observe the published autoregression directly, with no measurement error. Examine
/// the explained shock variance at impact and at two additional leads.
///
/// ```
/// use finstack_quant_core::schema::find_schema_artifact;
/// use finstack_quant_econ::{RecoverySpec, recoverability, schema::ARTIFACTS};
///
/// let document = find_schema_artifact(ARTIFACTS, "policy_spec.schema.json")?.generate()?;
/// let fit = recoverability(&RecoverySpec {
///     policy: serde_json::from_value(document["examples"][0].clone())?,
///     observables: vec!["x".into()], differences: false,
///     measurement_variance: None, subset_size: None, horizon: 3, lags: 1,
/// })?;
/// assert!(fit.recoverable);
/// assert_eq!(fit.explained.len(), 3);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn recoverability(spec: &RecoverySpec) -> Result<RecoveryFit> {
    let m = spec.observables.len();
    let h = spec.horizon;
    if h == 0
        || spec.lags == 0
        || spec.observables.iter().collect::<BTreeSet<_>>().len() != m
        || spec
            .measurement_variance
            .as_ref()
            .is_some_and(|v| v.len() != m || v.iter().any(|&x| !x.is_finite() || x < 0.))
    {
        return Err(Error::Validation(
            "Require unique observables, nonnegative noise, positive horizon and lag order".into(),
        ));
    }
    let count = spec
        .subset_size
        .map(|k| combinations(m, k))
        .transpose()?
        .unwrap_or(0);
    let linear = Linear::solve(&spec.policy)?;
    if !linear.fit.stationary {
        return Err(Error::Validation(
            "Population projection requires a stationary policy".into(),
        ));
    }
    let d = linear
        .a
        .nrows()
        .saturating_add(m)
        .saturating_add(linear.b.ncols());
    let joint = spec.lags.saturating_add(1).saturating_mul(m);
    let columns = d.saturating_pow(2);
    check_work(
        joint.saturating_pow(3).saturating_mul(3).saturating_add(
            d.saturating_pow(3)
                .saturating_mul(1024usize.saturating_add(h.saturating_mul(spec.lags)))
                .saturating_mul(count + 1),
        ),
        "structural recoverability",
    )?;
    let labels = spec
        .observables
        .iter()
        .map(String::len)
        .fold(0usize, usize::saturating_add);
    check_workspace(
        columns
            .saturating_mul(h.saturating_mul(8).saturating_add(48))
            .saturating_add(joint.saturating_pow(2).saturating_mul(10))
            .saturating_add(count.saturating_mul(d.saturating_mul(10).saturating_add(labels))),
    )?;
    let system = System::select(&linear, spec, &(0..m).collect::<Vec<_>>())?;
    let info = innovations(&system, h)?;
    let responses = system.responses(h);
    let projection = project(&system, spec.lags, h, &responses)?;
    let mut ranking = Vec::with_capacity(count);
    if let Some(k) = spec.subset_size {
        let mut ids: Vec<_> = (0..k).collect();
        loop {
            let sub = System::select(&linear, spec, &ids)?;
            let mut test = innovations(&sub, h)?;
            let explained = test
                .explained
                .pop()
                .ok_or_else(|| Error::Internal("Missing final information set".into()))?;
            let score = explained.iter().sum::<f64>() / explained.len() as f64;
            ranking.push(RecoverySubset {
                observables: ids.iter().map(|&i| spec.observables[i].clone()).collect(),
                impact_rank: test.rank,
                explained,
                score,
            });
            let Some(i) = (0..k).rev().find(|&i| ids[i] < m - k + i) else {
                break;
            };
            ids[i] += 1;
            for j in i + 1..k {
                ids[j] = ids[j - 1] + 1;
            }
        }
        ranking.sort_by(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then(a.observables.cmp(&b.observables))
        });
    }
    Ok(RecoveryFit {
        observables: spec.observables.clone(),
        shocks: linear.fit.shocks,
        order: system.a.nrows(),
        a: flat(&system.a),
        b: flat(&system.b),
        c: flat(&system.c),
        d: flat(&system.d),
        impact_rank: info.rank,
        zero_moduli: info.zeros,
        recoverable: info.recoverable,
        innovations: flat(&info.covariance),
        gain: flat(&info.gain),
        explained: info.explained,
        responses,
        projection,
        ranking,
    })
}
