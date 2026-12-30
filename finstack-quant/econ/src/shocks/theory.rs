//! Gaussian delta bands. Factor the parameter covariance first and propagate
//! one independent direction at a time through the finite VAR recursion.
//!
//! Differentiate normalized impulses with their scale factors. Variance
//! shares use the original, uncumulated impulse sequence.

use super::{
    model::ShockSpec,
    paths::{invalid, transform},
};
use crate::{IdentificationMethod, IdentificationSpec, check_finite, check_work, series::var};
use finstack_quant_core::{
    Error, Result,
    math::{
        elementary::hypot,
        stats::{DesignOptions, PreparedDesign},
        summation::neumaier_sum,
    },
};
use nalgebra::DMatrix;

struct Delta<'a> {
    request: &'a ShockSpec,
    beta: &'a [f64],
    raw: Vec<f64>,
    multipliers: Vec<f64>,
    shares: Vec<f64>,
    response_se: Vec<f64>,
    share_se: Vec<f64>,
}

impl Delta<'_> {
    fn accumulate(&mut self, dbeta: &[f64], impact: &[f64]) -> Result<()> {
        let spec = &self.request.spec;
        let k = spec.names.len();
        let first = usize::from(spec.intercept);
        let terms = k * spec.lags + first;
        let mut dr = Vec::with_capacity(self.raw.len());
        dr.extend_from_slice(impact);
        // dR_h = sum_l (dA_l R_{h-l} + A_l dR_{h-l}).
        for h in 1..=spec.horizon {
            for i in 0..k {
                for j in 0..k {
                    let value = neumaier_sum((0..k * spec.lags.min(h)).map(|a| {
                        let b = i * terms + first + a;
                        let r = ((h - 1 - a / k) * k + a % k) * k + j;
                        dbeta[b] * self.raw[r] + self.beta[b] * dr[r]
                    }))?;
                    dr.push(value);
                }
            }
        }
        // FEVD uses the unmodified impulse path. For each response, normalize
        // both the squared sums and their differentials by a common scale.
        let mut energy = vec![0.; k * k];
        let mut derivative = vec![0.; k * k];
        let scales = (0..k)
            .map(|i| crate::max_abs(&self.raw[i * k..(i + 1) * k]))
            .collect::<Vec<_>>();
        for h in 0..spec.horizon {
            let start = h * k * k;
            for (i, &scale) in scales.iter().enumerate() {
                let block = i * k;
                for j in block..block + k {
                    let r = self.raw[start + j] / scale;
                    energy[j] += r * r;
                    derivative[j] += 2. * r * (dr[start + j] / scale);
                }
                let total = neumaier_sum(energy[block..block + k].iter().copied())?;
                let change = neumaier_sum(derivative[block..block + k].iter().copied())?;
                for (j, &value) in derivative[block..block + k].iter().enumerate() {
                    let a = start + block + j;
                    let effect = (value - self.shares[a] * change) / total;
                    self.share_se[a] = hypot(self.share_se[a], effect);
                }
            }
        }
        // Differentiate the normalization denominator too. The target cell
        // itself has zero uncertainty, even when the raw impact is estimated.
        let mut relative = vec![0.; k];
        for scale in &self.request.scales {
            let a = scale.response * k + scale.shock;
            relative[scale.shock] = impact[a] / self.raw[a];
        }
        for i in 0..dr.len() {
            let j = i % k;
            dr[i] = self.multipliers[j] * (dr[i] - self.raw[i] * relative[j]);
            if self.request.cumulative && i >= k * k {
                dr[i] += dr[i - k * k];
            }
            self.response_se[i] = hypot(self.response_se[i], dr[i]);
        }
        Ok(())
    }
}

pub(super) fn standard_errors(
    request: &ShockSpec,
    model: &IdentificationSpec,
    values: &[f64],
    impact: &[f64],
) -> Result<(Vec<f64>, Vec<f64>)> {
    let spec = &request.spec;
    let k = spec.names.len();
    let width = spec.lags * k;
    let n = values.len() / k - spec.lags;
    let first = usize::from(spec.intercept);
    if !matches!(request.method, IdentificationMethod::Cholesky)
        || var::companion_radius(&model.coefficients, &model.covariance, spec)? >= var::ROOT_LIMIT
    {
        return Err(invalid(
            "theoretical bands require stable ordered Cholesky dynamics",
        ));
    }
    check_work(
        (spec.horizon + 1)
            .saturating_mul(k.saturating_pow(3))
            .saturating_mul(width.saturating_pow(2))
            .saturating_mul(2),
        "theoretical VAR response bands",
    )?;
    let design = var::lag_design(values, spec, n);
    let prepared = PreparedDesign::new(
        &design,
        n,
        width,
        None,
        DesignOptions::core_ols(spec.intercept),
    )?;
    let weights = prepared.coefficient_weights()?;
    let slopes = DMatrix::from_row_slice(width, n, &weights[first * n..]);
    let design_factor = (&slopes * slopes.transpose())
        .cholesky()
        .ok_or_else(|| Error::Computation("singular VAR slope covariance".into()))?
        .l();
    let raw = var::responses(
        &model.coefficients,
        &DMatrix::from_row_slice(k, k, impact),
        spec,
    )?;
    let shares = var::shares(&raw, spec)?;
    let multipliers = transform(request, &mut raw.clone())?;
    let mut delta = Delta {
        request,
        beta: &model.coefficients,
        response_se: vec![0.; raw.len()],
        share_se: vec![0.; shares.len()],
        raw,
        shares,
        multipliers,
    };
    let mut dbeta = vec![0.; model.coefficients.len()];
    let mut dl = vec![0.; k * k];
    // Gaussian coefficient covariance is Sigma tensor (X'X)^-1.
    for a in 0..k {
        for b in 0..width {
            for i in 0..k {
                for j in 0..width {
                    dbeta[i * (width + first) + first + j] =
                        impact[i * k + a] * design_factor[(j, b)];
                }
            }
            delta.accumulate(&dbeta, &dl)?;
        }
    }
    dbeta.fill(0.);
    // In whitened coordinates sqrt(n) dSigma has independent off-diagonals
    // of variance 1 and diagonals of variance 2. The Cholesky derivative
    // takes the lower triangle with half the diagonal and premultiplies by L.
    for i in 0..k {
        for j in 0..=i {
            dl.fill(0.);
            let denominator = if i == j {
                (2. * n as f64).sqrt()
            } else {
                (n as f64).sqrt()
            };
            for row in 0..k {
                dl[row * k + j] = impact[row * k + i] / denominator;
            }
            delta.accumulate(&dbeta, &dl)?;
        }
    }
    check_finite(delta.response_se.iter().chain(&delta.share_se))?;
    Ok((delta.response_se, delta.share_se))
}
