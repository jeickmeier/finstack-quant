//! Conditional innovation laws. A factor F stores covariance F′F, so predictive
//! simulation and the smoothing covariance use the same posterior draw.
use super::{
    states::{State, numerical},
    types::{TvpDrift, TvpVarSpec},
};
use crate::bayesian::{inverse_wishart_factor, normals};
use finstack_quant_core::{Result, math::random::Pcg64Rng};
use nalgebra::DMatrix;

pub(super) struct Walk {
    pub(super) prior: TvpDrift,
    factor: DMatrix<f64>,
}

impl Walk {
    fn new(prior: TvpDrift, dim: usize) -> Self {
        Self {
            prior,
            factor: DMatrix::from_diagonal_element(dim, dim, prior.innovation_sd),
        }
    }

    pub(super) fn covariance(&self) -> Vec<f64> {
        self.factor.tr_mul(&self.factor).as_slice().to_vec()
    }

    pub(super) fn advance(&self, coordinates: &mut [f64], rng: &mut Pcg64Rng) -> Result<()> {
        let shock = self.factor.tr_mul(&normals(rng, coordinates.len(), 1)?);
        for (x, delta) in coordinates.iter_mut().zip(shock.iter()) {
            *x += delta;
        }
        Ok(())
    }

    fn update(
        &mut self,
        path: &[State],
        block: impl Fn(&State) -> &[f64],
        rng: &mut Pcg64Rng,
    ) -> Result<()> {
        let Some(df) = self.prior.innovation_df else {
            return Ok(());
        };
        let d = self.factor.ncols();
        let scale = self.prior.innovation_sd * ((df - d - 1) as f64).sqrt();
        let mut stacked = DMatrix::from_diagonal_element(d + path.len() - 1, d, scale);
        for (t, pair) in path.windows(2).enumerate() {
            let previous = block(&pair[0]);
            let current = block(&pair[1]);
            for j in 0..d {
                stacked[(d + t, j)] = current[j] - previous[j];
            }
        }
        if stacked.iter().any(|x| !x.is_finite()) {
            return Err(numerical());
        }
        self.factor = inverse_wishart_factor(&stacked.qr().unpack_r(), df + path.len() - 1, rng)?;
        if self.factor.column_iter().any(|column| {
            let variance = column.norm_squared();
            !variance.is_finite() || variance <= 0.
        }) {
            return Err(numerical());
        }
        Ok(())
    }
}

pub(super) struct Transitions {
    pub(super) coefficients: Option<Walk>,
    pub(super) loadings: Vec<Walk>,
    pub(super) sigma: Vec<f64>,
}

impl Transitions {
    pub(super) fn new(spec: &TvpVarSpec, prior: &State) -> Self {
        let k = prior.h.len();
        let mut loadings = Vec::new();
        let mut sigma = Vec::new();
        if let Some(vol) = spec.volatility {
            sigma = vec![vol.sigma; k];
            if let Some(drift) = vol.loading_drift {
                loadings.extend((1..k).map(|i| Walk::new(drift, i)));
            }
        }
        Self {
            coefficients: spec.coefficients.map(|d| Walk::new(d, prior.beta.len())),
            loadings,
            sigma,
        }
    }

    pub(super) fn update(
        &mut self,
        spec: &TvpVarSpec,
        prior: &State,
        path: &[State],
        rng: &mut Pcg64Rng,
    ) -> Result<()> {
        if let Some(drift) = &mut self.coefficients {
            drift.update(path, |s| &s.beta, rng)?;
        }
        for (j, drift) in self.loadings.iter_mut().enumerate() {
            drift.update(path, |s| s.loading_row(j + 1), rng)?;
        }
        if let Some(vol) = spec.volatility
            && let Some(df) = vol.sigma_df
        {
            // Include the stationary initial density as one scaled innovation.
            for (i, sigma) in self.sigma.iter_mut().enumerate() {
                let center = prior.h[i];
                let first =
                    (path[0].h[i] - center) * (1. - vol.persistence * vol.persistence).sqrt();
                let mut scale = (df - 2) as f64 * vol.sigma * vol.sigma + first * first;
                for pair in path.windows(2) {
                    let eps = pair[1].h[i] - center - vol.persistence * (pair[0].h[i] - center);
                    scale += eps * eps;
                }
                let root = DMatrix::from_element(1, 1, scale.sqrt());
                *sigma = inverse_wishart_factor(&root, df + path.len(), rng)?[(0, 0)].abs();
                let variance = *sigma * *sigma;
                if !variance.is_finite() || variance <= 0. {
                    return Err(numerical());
                }
            }
        }
        Ok(())
    }
}
