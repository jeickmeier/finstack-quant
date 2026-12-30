//! State initialization and reduction of contemporaneously correlated disturbances.
//! Validate the original joint noise covariance before any diagonal adjustment.
//! Augmentation must also extend the forecast blocks of dated loadings.
use crate::{KalmanSpec, check_finite, check_work, check_workspace};
use finstack_quant_core::{Error, Result, math::linalg::validate_covariance_matrix};
use nalgebra::{DMatrix, DVector};

/// Solve P = T P T' + Q by doubling the number of accumulated innovations.
pub(crate) fn stationary_covariance(
    transition: &[f64],
    process_covariance: &[f64],
    k: usize,
) -> Result<Vec<f64>> {
    if k == 0
        || k.checked_mul(k) != Some(transition.len())
        || transition.len() != process_covariance.len()
    {
        return Err(Error::Validation(
            "stationary moments need square state matrices".into(),
        ));
    }
    check_workspace(k.saturating_pow(2).saturating_mul(12))?;
    check_work(
        k.saturating_pow(3).saturating_mul(8),
        "stationary covariance",
    )?;
    check_finite(transition)?;
    validate_covariance_matrix(process_covariance, k)?;
    let t = DMatrix::from_row_slice(k, k, transition);
    let q = DMatrix::from_row_slice(k, k, process_covariance);
    let mut power = t.clone();
    let mut p = q.clone();
    for step in 0..64 {
        check_work(
            k.saturating_pow(3).saturating_mul(2 * step + 3),
            "stationary covariance",
        )?;
        if !power.iter().chain(p.iter()).all(|v| v.is_finite()) {
            break;
        }
        // A singular Q alone cannot establish stability on unexcited dimensions.
        if power.amax() * k as f64 <= f64::EPSILON.sqrt() {
            let residual = &p - &t * &p * t.transpose() - &q;
            if residual.amax() <= 1e-10 * p.amax().max(q.amax())
                && residual.iter().all(|v| v.is_finite())
            {
                crate::series::state_space::checked_projection(&mut p)?;
                return Ok(p.as_slice().to_vec());
            }
        }
        p += &power * &p * power.transpose();
        p.fill_upper_triangle_with_lower_triangle();
        power = &power * &power;
    }
    Err(Error::Validation(
        "stationary initialization requires a stable transition and resolved Lyapunov equation"
            .into(),
    ))
}

pub(super) fn initialize_stationary(system: &mut KalmanSpec) -> Result<()> {
    let k = system.initial_mean.len();
    system.initial_covariance =
        stationary_covariance(&system.transition, &system.process_covariance, k)?;
    let rhs = DVector::from_column_slice(&system.state_offset);
    let a = DMatrix::identity(k, k) - DMatrix::from_row_slice(k, k, &system.transition);
    let mean = a
        .clone()
        .full_piv_lu()
        .solve(&rhs)
        .ok_or_else(|| Error::Validation("unresolved stationary state mean".into()))?;
    let residual = &a * &mean - &rhs;
    if !mean.iter().chain(residual.iter()).all(|v| v.is_finite())
        || residual.amax() > 1e-10 * (rhs.amax() + a.amax() * mean.amax())
    {
        return Err(Error::Computation(
            "stationary state mean residual too large".into(),
        ));
    }
    system.initial_mean = mean.as_slice().to_vec();
    Ok(())
}

pub(super) fn validate(
    system: &KalmanSpec,
    cross: Option<&[f64]>,
    regularization: f64,
) -> Result<(usize, usize)> {
    let k = system.initial_mean.len();
    let m = system.observation_offset.len();
    if k == 0
        || m == 0
        || k.checked_mul(k) != Some(system.transition.len())
        || system.state_offset.len() != k
        || m.checked_mul(k) != Some(system.observation.len())
        || system.initial_covariance.len() != system.transition.len()
        || system.process_covariance.len() != system.transition.len()
        || m.checked_mul(m) != Some(system.measurement_covariance.len())
        || cross.is_some_and(|v| v.len() != system.observation.len())
        || !regularization.is_finite()
        || regularization < 0.
    {
        return Err(Error::Validation(
            "invalid linear system dimensions or negative measurement regularization".into(),
        ));
    }
    let dim = k.saturating_mul(2).saturating_add(m);
    check_workspace(dim.saturating_pow(2).saturating_mul(40))?;
    check_work(dim.saturating_pow(3), "linear system dimensions")?;
    check_finite(
        system
            .initial_mean
            .iter()
            .chain(&system.state_offset)
            .chain(&system.transition)
            .chain(&system.observation)
            .chain(&system.observation_offset),
    )?;
    validate_covariance_matrix(&system.initial_covariance, k)?;
    validate_covariance_matrix(&system.process_covariance, k)?;
    validate_covariance_matrix(&system.measurement_covariance, m)?;
    if let Some(c) = cross {
        check_finite(c)?;
        // Validate the original block before adding any requested regularization.
        validate_covariance_matrix(joint_noise(system, c).as_slice(), k + m)?;
    }
    Ok((k, m))
}

pub(super) fn joint_noise(system: &KalmanSpec, cross: &[f64]) -> DMatrix<f64> {
    let k = system.initial_mean.len();
    let m = system.observation_offset.len();
    let c = DMatrix::from_row_slice(k, m, cross);
    let mut noise = DMatrix::zeros(k + m, k + m);
    noise
        .view_mut((0, 0), (k, k))
        .copy_from_slice(&system.process_covariance);
    noise
        .view_mut((k, k), (m, m))
        .copy_from_slice(&system.measurement_covariance);
    noise.view_mut((0, k), (k, m)).copy_from(&c);
    noise.view_mut((k, 0), (m, k)).copy_from(&c.transpose());
    noise
}

pub(super) fn regularize(system: &mut KalmanSpec, regularization: f64) -> Result<()> {
    let m = system.observation_offset.len();
    for i in 0..m {
        let v = &mut system.measurement_covariance[i * m + i];
        let updated = *v + regularization;
        if !updated.is_finite() || (regularization > 0. && updated <= *v) {
            return Err(Error::Validation(
                "unrepresentable measurement regularization".into(),
            ));
        }
        *v = updated;
    }
    Ok(())
}

/// At date t augment x with (w_t,v_t), independent of x conditional on past data.
/// Then the observation is exact and next date's new pair is independent noise.
pub(super) fn augment(system: &mut KalmanSpec, cross: &[f64], path: &mut Option<Vec<f64>>) {
    let k = system.initial_mean.len();
    let m = system.observation_offset.len();
    let d = k + k + m;
    let mut q = DMatrix::zeros(d, d);
    q.view_mut((k, k), (k + m, k + m))
        .copy_from(&joint_noise(system, cross));
    system.process_covariance = q.as_slice().to_vec();
    q.view_mut((0, 0), (k, k))
        .copy_from_slice(&system.initial_covariance);
    system.initial_covariance = q.as_slice().to_vec();
    system.initial_mean.resize(d, 0.);
    system.state_offset.resize(d, 0.);
    let mut t = vec![0.; d * d];
    for (i, row) in system.transition.chunks_exact(k).enumerate() {
        t[i * d..i * d + k].copy_from_slice(row);
        t[i * d + k + i] = 1.;
    }
    system.transition = t;
    let expand = |z: &[f64]| {
        let mut out = vec![0.; z.len() / k * d];
        for (i, row) in z.chunks_exact(k).enumerate() {
            out[i * d..i * d + k].copy_from_slice(row);
            out[i * d + 2 * k + i % m] = 1.;
        }
        out
    };
    system.observation = expand(&system.observation);
    if let Some(values) = path {
        *values = expand(values);
    }
    system.measurement_covariance.fill(0.);
}
