//! Flat initial effects by augmented least squares in innovation coordinates.
//! Integrate out the initial means. A unit auxiliary prior variance keeps
//! exact readings proper and integrates away in every identified direction.

use super::inference::{LinearStateFit, condition};
use crate::{
    KalmanSpec, ensure_finite_computation,
    series::state_space::{Update, gain},
};
use finstack_quant_core::{
    Error, Result,
    math::{elementary, linalg::validate_covariance_matrix, summation::neumaier_sum},
};
use nalgebra::{DMatrix, DVector, SymmetricEigen};

struct Posterior {
    mean: DVector<f64>,
    covariance: DMatrix<f64>,
    null: DMatrix<f64>,
    rank: usize,
    log_det: f64,
}

impl Posterior {
    fn empty(d: usize) -> Self {
        Self {
            mean: DVector::zeros(d),
            covariance: DMatrix::zeros(d, d),
            null: DMatrix::identity(d, d),
            rank: 0,
            log_det: 0.,
        }
    }

    fn solve(info: &DMatrix<f64>, score: &DVector<f64>) -> Result<Self> {
        let d = score.len();
        let eigen = SymmetricEigen::try_new(info.clone(), f64::EPSILON, 1000 * d)
            .ok_or_else(|| Error::Computation("diffuse information eigensolve failed".into()))?;
        let tol = eigen.eigenvalues.amax() * d as f64 * 64. * f64::EPSILON;
        let mut p = Self::empty(d);
        p.null.fill(0.);
        for (j, &v) in eigen.eigenvalues.iter().enumerate() {
            if !v.is_finite() || v < -tol {
                return Err(Error::Computation(
                    "invalid diffuse information spectrum".into(),
                ));
            }
            let axis = eigen.eigenvectors.column(j);
            let projection = axis * axis.transpose();
            if v > tol {
                p.rank += 1;
                p.covariance += projection / v;
                p.log_det += elementary::log(v);
            } else {
                p.null += projection;
            }
        }
        p.mean = &p.covariance * score;
        Ok(p)
    }

    // The finite filter includes a unit covariance on each flat direction.
    // Along unresolved directions it must be removed from the finite part.
    fn correct(
        &self,
        mean: &mut [f64],
        cov: &mut [f64],
        sensitivity: &DMatrix<f64>,
    ) -> Result<DMatrix<f64>> {
        let k = mean.len();
        let shift = sensitivity * &self.mean;
        for (v, x) in mean.iter_mut().zip(shift.iter()) {
            *v = ensure_finite_computation(*v + x, "diffuse state mean overflow")?;
        }
        let diffuse = sensitivity * &self.null * sensitivity.transpose();
        let mut finite = DMatrix::from_row_slice(k, k, cov)
            + sensitivity * &self.covariance * sensitivity.transpose()
            - &diffuse;
        finite.fill_upper_triangle_with_lower_triangle();
        validate_covariance_matrix(finite.as_slice(), k)?;
        cov.copy_from_slice(finite.as_slice());
        Ok(diffuse)
    }
}

fn loading(system: &KalmanSpec, path: Option<&[f64]>, t: usize) -> DMatrix<f64> {
    let k = system.initial_mean.len();
    let m = system.observation_offset.len();
    let rows = path.map_or(system.observation.as_slice(), |all| {
        &all[t * m * k..(t + 1) * m * k]
    });
    DMatrix::from_row_slice(m, k, rows)
}

pub(super) fn integrate(
    fit: &mut LinearStateFit,
    system: &KalmanSpec,
    path: Option<&[f64]>,
    updates: &[Option<Update>],
    observed: &[bool],
    flat: &[usize],
    report: bool,
) -> Result<()> {
    let k = system.initial_mean.len();
    let original = fit.initial_mean.len();
    let m = system.observation_offset.len();
    let n = updates.len();
    let d = flat.len();
    let tmat = DMatrix::from_row_slice(k, k, &system.transition);
    let mut info = DMatrix::zeros(d, d);
    let mut score = DVector::zeros(d);
    let mut a = DMatrix::zeros(k, d);
    for (column, &index) in flat.iter().enumerate() {
        a[(index, column)] = 1.;
    }
    let mut posterior = Posterior::empty(d);
    let mut filtered = Vec::with_capacity(if report { n } else { 0 });
    let mut backward = Vec::with_capacity(if report { n - 1 } else { 0 });
    let states = &mut fit.states;
    for (t, update) in updates.iter().enumerate() {
        let rows = t * k..(t + 1) * k;
        let block = t * k * k..(t + 1) * k * k;
        if report {
            if t + 1 < n {
                // RTS gains use the auxiliary proper model, before adjusting
                // finite covariances for the uncertainty in the unknown effects.
                let p = DMatrix::from_row_slice(k, k, &states.filtered_covariance[block.clone()]);
                let pn = DMatrix::from_row_slice(
                    k,
                    k,
                    &states.predicted_covariance[(t + 1) * k * k..(t + 2) * k * k],
                );
                backward.push(gain(&(p * tmat.transpose()), &pn, None)?.0);
            }
            let diffuse = posterior.correct(
                &mut states.predicted_mean[rows.clone()],
                &mut states.predicted_covariance[block.clone()],
                &a,
            )?;
            fit.predicted_diffuse.extend_from_slice(
                diffuse
                    .view((0, 0), (original, original))
                    .into_owned()
                    .as_slice(),
            );
        }
        let mut current_gain = vec![];
        let mut conditioning = None;
        if let Some(u) = update {
            let indices: Vec<_> = (0..m).filter(|&j| observed[t * m + j]).collect();
            let z = loading(system, path, t).select_rows(&indices);
            let design = &z * &a;
            let weighted = gain(&design.transpose(), &u.variance, None)?.0;
            if report && posterior.rank == d {
                // Before a proper update P includes uncertainty in the
                // estimated initial effects, which changes the finite gain.
                let p = DMatrix::from_row_slice(k, k, &states.predicted_covariance[block.clone()]);
                let f = &u.variance + &design * &posterior.covariance * design.transpose();
                current_gain = gain(&(p * z.transpose()), &f, None)?
                    .0
                    .rows(0, original)
                    .transpose()
                    .as_slice()
                    .to_vec();
                conditioning = Some(condition(&f)?);
            }
            score += &weighted * &u.innovation;
            let next_info = &info + weighted * &design;
            let next = Posterior::solve(&next_info, &score)?;
            if next.rank < posterior.rank {
                return Err(Error::Computation(
                    "lost a previously identified diffuse direction".into(),
                ));
            }
            // Evaluate the change in minimized sum of squares about its
            // updated minimizer, avoiding a subtraction of huge raw squares.
            let delta = &next.mean - &posterior.mean;
            let e = &u.innovation - &design * &next.mean;
            let term = gain(&design.transpose(), &u.variance, Some(&e))?.1;
            fit.log_likelihood_by_date[t] = term
                + 0.5
                    * ((next.rank - posterior.rank) as f64
                        * elementary::log(std::f64::consts::TAU)
                        - next.log_det
                        + posterior.log_det
                        - delta.dot(&(&info * &delta)));
            info = next_info;
            posterior = next;
            a -= &u.gain * design;
        }
        if report {
            fit.gain.push(current_gain);
            fit.innovation_condition.push(conditioning);
            fit.diffuse_rank[t] = d - posterior.rank;
            let diffuse = posterior.correct(
                &mut states.filtered_mean[rows],
                &mut states.filtered_covariance[block],
                &a,
            )?;
            fit.filtered_diffuse.extend_from_slice(
                diffuse
                    .view((0, 0), (original, original))
                    .into_owned()
                    .as_slice(),
            );
            filtered.push(a.clone());
        }
        a = &tmat * a;
    }
    if posterior.rank < d {
        return Err(Error::Validation(
            "diffuse initial directions are not identified by the observed sample".into(),
        ));
    }
    states.log_likelihood = neumaier_sum(fit.log_likelihood_by_date.iter().copied())?;
    if !report {
        return Ok(());
    }
    let mut smoothed = filtered[n - 1].clone();
    for t in (0..n).rev() {
        if t + 1 < n {
            smoothed = &filtered[t] + &backward[t] * (&smoothed - &tmat * &filtered[t]);
        }
        posterior.correct(
            &mut states.smoothed_mean[t * k..(t + 1) * k],
            &mut states.smoothed_covariance[t * k * k..(t + 1) * k * k],
            &smoothed,
        )?;
    }
    for h in 0..system.horizon {
        let sensitivity = loading(system, path, n + h) * &a;
        posterior.correct(
            &mut states.forecast_mean[h * m..(h + 1) * m],
            &mut states.forecast_covariance[h * m * m..(h + 1) * m * m],
            &sensitivity,
        )?;
        a = &tmat * a;
    }
    Ok(())
}
