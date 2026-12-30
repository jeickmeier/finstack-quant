//! Population coefficients from the declared state transition. A lagged
//! reduced innovation is part of the state for an MA term. No inversion
//! of the MA polynomial is needed, even for a nonfundamental process.

use super::VectorLaw;
use crate::{
    VarSpec, check_finite,
    cointegration::decompose,
    generators::{Simulation, invalid},
    linear_states::stationary_covariance,
    series::var::{ROOT_LIMIT, shares},
};
use finstack_quant_core::Result;
use nalgebra::{DMatrix, DVector, linalg::Schur};

pub(super) type Mat = DMatrix<f64>;

pub(super) fn matrix(x: &[Vec<f64>]) -> Mat {
    Mat::from_fn(x.len(), x[0].len(), |i, j| x[i][j])
}
pub(super) fn flat(x: &Mat) -> Vec<f64> {
    x.transpose().as_slice().to_vec()
}
fn roots(x: &Mat) -> Result<Vec<f64>> {
    check_finite(x.as_slice())?;
    let schur = Schur::try_new(x.clone(), f64::EPSILON, 1000 * x.nrows())
        .ok_or_else(|| invalid("unresolved vector companion roots"))?;
    let roots: Vec<_> = schur
        .complex_eigenvalues()
        .iter()
        .map(|z| z.norm())
        .collect();
    check_finite(&roots)?;
    Ok(roots)
}

fn stable(t: &Mat) -> Result<()> {
    if roots(t)?.iter().any(|&x| x >= ROOT_LIMIT) {
        return Err(invalid("expected stationary vector dynamics"));
    }
    Ok(())
}

pub(super) struct System {
    pub transition: Mat,
    pub impact: Mat,
    pub constant: DVector<f64>,
    pub horizon: usize,
}

impl System {
    pub(super) fn from_law(
        law: &VectorLaw,
        ma: &[Vec<Vec<f64>>],
        sim: &mut Simulation,
    ) -> Result<Self> {
        let n = law.impact.len();
        let size = n * law.ar.len().max(1);
        let d = size + n * ma.len();
        let mut transition = Mat::zeros(d, d);
        let mut impact = Mat::zeros(d, n);
        let mut constant = DVector::zeros(d);
        impact.rows_mut(0, n).copy_from(&matrix(&law.impact));
        if let Some(c) = &law.intercept {
            constant.as_mut_slice()[..n].copy_from_slice(c);
        }
        for (i, a) in law.ar.iter().enumerate() {
            transition
                .view_mut((0, n * i), (n, n))
                .copy_from(&matrix(a));
        }
        for i in n..size {
            transition[(i, i - n)] = 1.;
        }
        if !ma.is_empty() {
            let mut inverse = Mat::zeros(d - size, d - size);
            impact.rows_mut(size, n).copy_from(&matrix(&law.impact));
            for (i, b) in ma.iter().enumerate() {
                let theta = matrix(b);
                transition
                    .view_mut((0, size + n * i), (n, n))
                    .copy_from(&theta);
                inverse.view_mut((0, n * i), (n, n)).copy_from(&(-theta));
            }
            for i in n..d - size {
                transition[(size + i, size + i - n)] = 1.;
                inverse[(i, i - n)] = 1.;
            }
            let moduli = roots(&inverse)?;
            if moduli.iter().any(|&x| (x - 1.).abs() < 1e-8) {
                return Err(invalid(
                    "MA companion has a root on the invertibility boundary",
                ));
            }
            sim.push(
                "nonfundamental",
                if moduli.iter().any(|&r| r > 1.) {
                    1.
                } else {
                    0.
                },
            );
            sim.truth.insert("ma_moduli".into(), moduli);
        }
        Ok(Self {
            transition,
            impact,
            constant,
            horizon: law.horizon,
        })
    }

    // Use (beta' y, delta y, ...) to verify stationary cointegration
    // errors separately from the integrated levels used in simulation.
    pub(super) fn correction(
        alpha: &[Vec<f64>],
        beta: &[Vec<f64>],
        differences: &[Vec<Vec<f64>>],
        impact: &[Vec<f64>],
        intercept: Option<&[f64]>,
        horizon: usize,
    ) -> Result<Self> {
        let n = alpha.len();
        let rank = alpha[0].len();
        let d = n * (differences.len() + 1);
        let b = matrix(beta);
        let a = matrix(alpha);
        decompose(a.clone(), true)?;
        decompose(b.clone(), true)?;
        let short = rank + d - n;
        let mut delta = Mat::zeros(n, short);
        delta.columns_mut(0, rank).copy_from(&a);
        let mut transition = Mat::zeros(d, d);
        transition
            .view_mut((0, 0), (n, n))
            .copy_from(&(Mat::identity(n, n) + &a * b.transpose()));
        for (lag, block) in differences.iter().enumerate() {
            let g = matrix(block);
            delta.columns_mut(rank + n * lag, n).copy_from(&g);
            for i in 0..n {
                for j in 0..n {
                    transition[(i, n * lag + j)] += g[(i, j)];
                    transition[(i, n * (lag + 1) + j)] -= g[(i, j)];
                }
            }
        }
        for i in n..d {
            transition[(i, i - n)] = 1.;
        }
        let mut reduced = Mat::zeros(short, short);
        reduced
            .rows_mut(0, rank)
            .copy_from(&(b.transpose() * &delta));
        for j in 0..rank {
            reduced[(j, j)] += 1.;
        }
        if short > rank {
            reduced.rows_mut(rank, n).copy_from(&delta);
            for j in rank + n..short {
                reduced[(j, j - n)] = 1.;
            }
        }
        stable(&reduced)?;
        let mut driver = Mat::zeros(d, n);
        driver.rows_mut(0, n).copy_from(&matrix(impact));
        let mut constant = DVector::zeros(d);
        if let Some(c) = intercept {
            constant.as_mut_slice()[..n].copy_from_slice(c);
        }
        Ok(Self {
            transition,
            impact: driver,
            constant,
            horizon,
        })
    }

    pub(super) fn population(
        &self,
        sim: &mut Simulation,
        prefix: &str,
        stationary: bool,
    ) -> Result<()> {
        let n = self.impact.ncols();
        let d = self.impact.nrows();
        let spec = VarSpec {
            names: (1..=n).map(|i| format!("x{i}")).collect(),
            intercept: self.constant.amax() != 0.,
            lags: d / n,
            horizon: self.horizon + 1,
        };
        let mut irf = Vec::with_capacity(spec.horizon * n * n);
        let mut response = self.impact.clone();
        for h in 0..spec.horizon {
            if h > 0 {
                response = &self.transition * response;
            }
            for i in 0..n {
                irf.extend(response.row(i).iter().copied());
            }
        }
        let fevd = shares(&irf, &spec)?;
        let noise = &self.impact * self.impact.transpose();
        let mut save = |name: &str, data: Vec<f64>| {
            sim.truth.insert(format!("{prefix}{name}"), data);
        };
        save("irf", irf);
        save("fevd", fevd);
        save(
            "innovation_covariance",
            flat(&noise.view((0, 0), (n, n)).into_owned()),
        );
        if stationary {
            stable(&self.transition)?;
            let covariance = stationary_covariance(&flat(&self.transition), noise.as_slice(), d)?;
            let block: Vec<_> = covariance
                .chunks_exact(d)
                .take(n)
                .flat_map(|row| row[..n].iter().copied())
                .collect();
            save("covariance", block);
            let mean = (Mat::identity(d, d) - &self.transition)
                .full_piv_lu()
                .solve(&self.constant)
                .ok_or_else(|| invalid("singular unconditional mean system"))?;
            save("mean", mean.as_slice()[..n].to_vec());
        }
        Ok(())
    }

    pub(super) fn history(&self, sim: &mut Simulation, shocks: Vec<f64>) -> Result<()> {
        let n = self.impact.ncols();
        let d = self.impact.nrows();
        let mut history = Vec::with_capacity(shocks.len() * n);
        let mut deterministic = Vec::with_capacity(shocks.len());
        let mut components = Mat::zeros(d, n);
        let mut drift = DVector::zeros(d);
        for shock in shocks.chunks_exact(n) {
            components = &self.transition * components;
            drift = &self.transition * drift + &self.constant;
            for (j, &innovation) in shock.iter().enumerate() {
                for i in 0..d {
                    components[(i, j)] += self.impact[(i, j)] * innovation;
                }
            }
            let mut row = Vec::with_capacity(n);
            for i in 0..n {
                history.extend(components.row(i).iter().copied());
                deterministic.push(drift[i]);
                row.push(drift[i] + components.row(i).sum());
            }
            sim.values.push(row);
        }
        // Study::run checks all emitted paths together for finite values.
        sim.truth.insert("historical".into(), history);
        sim.truth.insert("deterministic".into(), deterministic);
        sim.truth.insert("shocks".into(), shocks);
        Ok(())
    }
}
