//! Prior-reference bridge iteration and a held-out Geweke reciprocal estimate.
//!
//! Pair each retained posterior state with a fresh prior proposal. Keep
//! infeasible proposals as zero likelihood for normalization and omit them
//! only from the conditional prior predictive average.
use super::{
    density::{LOG_TAU, Problem, invalid},
    measurements::Mat,
    types::ModelPosterior,
};
use crate::linear_states::state_likelihood;
use finstack_quant_core::{
    Result,
    math::{
        distributions::chi_squared_quantile,
        elementary::{exp, log},
        random::Pcg64Rng,
        special_functions::chi_squared_survival,
        summation::{log_add_exp, log_sum_exp},
    },
};
use nalgebra::DVector;

fn bridge(prior: &[f64], posterior: &[f64]) -> Option<f64> {
    // Equal counts. Cancel the prior analytically from the optimal bridge.
    let mut value = log_sum_exp(prior.iter().copied()) - log(prior.len() as f64);
    if !value.is_finite() {
        return None;
    }
    for _ in 0..128 {
        let denominator = |x: f64| log_add_exp(x, value);
        let top = log_sum_exp(prior.iter().map(|&x| x - denominator(x)));
        let bottom = log_sum_exp(posterior.iter().map(|&x| -denominator(x)));
        let updated = top - bottom;
        if (updated - value).abs() < 1e-9 {
            return Some(updated);
        }
        value = updated;
    }
    None
}

// Fit the proposal on the first half only. Normalize the ellipsoid by
// its exact chi-square probability rather than its empirical coverage.
fn geweke(z: &[DVector<f64>], densities: &[f64]) -> Result<Option<f64>> {
    let n = z.len() / 2;
    let d = z[0].len();
    if n < 10 * (d + 1) {
        return Ok(None);
    }
    let mut center = DVector::zeros(d);
    for point in &z[..n] {
        center += point;
    }
    center /= n as f64;
    let mut covariance = Mat::zeros(d, d);
    for point in &z[..n] {
        let diff = point - &center;
        covariance += &diff * diff.transpose();
    }
    let Some(chol) = (covariance / (n - 1) as f64).cholesky() else {
        return Ok(None);
    };
    let cutoff = chi_squared_quantile(0.5, d as f64)?;
    let constant = -0.5 * d as f64 * LOG_TAU
        - chol.l().diagonal().iter().map(|&x| log(x)).sum::<f64>()
        - log(0.5);
    let mut terms = Vec::new();
    for (point, &density) in z[n..].iter().zip(&densities[n..]) {
        let diff = point - &center;
        let distance = diff.dot(&chol.solve(&diff));
        if distance <= cutoff {
            terms.push(constant - 0.5 * distance - density);
        }
    }
    if terms.len() < 5 {
        return Ok(None);
    }
    let result = log((z.len() - n) as f64) - log_sum_exp(terms.iter().copied());
    Ok(result.is_finite().then_some(result))
}

fn predictive(problem: &Problem<'_>, x: &[f64]) -> Result<(f64, f64)> {
    let (_, mut states, _) = problem.realize(x)?;
    let ll = state_likelihood(&states)?;
    // Evaluating the same mask at the unconditional means leaves only
    // Gaussian normalizers. Twice the difference is the innovation distance.
    let offsets = &states.system.observation_offset;
    for row in states.y.chunks_exact_mut(offsets.len()) {
        row.copy_from_slice(offsets);
    }
    let ss = 2. * (state_likelihood(&states)? - ll);
    if ss < -1e-9 {
        return Err(invalid("invalid predictive discrepancy"));
    }
    let observed = states.observed.iter().filter(|&&v| v).count();
    Ok((ll, chi_squared_survival(ss.max(0.), observed)?))
}

#[derive(Default)]
pub(super) struct Evidence {
    prior: Vec<f64>,
    posterior: Vec<f64>,
    z: Vec<DVector<f64>>,
    densities: Vec<f64>,
    prior_check: f64,
    posterior_check: f64,
}

impl Evidence {
    pub(super) fn record(
        &mut self,
        problem: &Problem<'_>,
        x: &[f64],
        z: &DVector<f64>,
        density: f64,
        rng: &mut Pcg64Rng,
    ) -> Result<()> {
        let (ll, tail) = predictive(problem, x)?;
        self.posterior.push(ll);
        self.posterior_check += tail;
        self.densities.push(density);
        self.z.push(z.clone());
        let reference = problem.draw(rng)?;
        if let Ok((ll, tail)) = predictive(problem, &reference) {
            self.prior.push(ll);
            self.prior_check += tail;
        } else {
            // Feasibility is part of the likelihood. Keep such draws in the
            // evidence denominator with zero mass, never redraw or condition.
            self.prior.push(f64::NEG_INFINITY);
        }
        Ok(())
    }
    pub(super) fn finish(self, out: &mut ModelPosterior, laplace: Option<f64>) -> Result<()> {
        let count = self.prior.len() as f64;
        let feasible = self.prior.iter().filter(|v| v.is_finite()).count();
        let valid = feasible as f64;
        out.prior_feasible = valid / count;
        out.prior_predictive = (valid > 0.).then(|| self.prior_check / valid);
        out.posterior_predictive = self.posterior_check / count;
        let moving = out.move_rate.iter().all(|&v| v > 0.);
        if valid > 0. {
            let normalizer = log_sum_exp(self.prior.iter().copied());
            out.prior_overlap = 1.
                / (count
                    * self
                        .prior
                        .iter()
                        .map(|v| exp(2. * (v - normalizer)))
                        .sum::<f64>());
            if moving && count >= 20. {
                out.bridge = bridge(&self.prior, &self.posterior);
                if feasible == self.prior.len() {
                    out.geweke = geweke(&self.z, &self.densities)?;
                }
            }
        }
        if out.prior_overlap < 0.05 || valid < count * 0.9 {
            out.warnings
                .push("Low prior overlap or substantial infeasible prior mass".into());
        }
        if !moving
            || out.divergences.iter().any(|&n| n > 0)
            || out.summary.r_hat.iter().flatten().any(|&r| r > 1.1)
            || out.summary.ess.iter().any(|v| v.is_none_or(|n| n < 50.))
        {
            out.warnings
                .push("Unreliable chain diagnostics or low effective sample size".into());
        }
        if out.bridge.is_none()
            || out.geweke.is_none()
            || out.bridge.is_some_and(|b| {
                [out.geweke, laplace]
                    .into_iter()
                    .flatten()
                    .any(|other| (other - b).abs() > 1.)
            })
        {
            out.warnings
                .push("Evidence estimates unresolved or disagree by over one log unit".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::bridge;

    #[test]
    fn bridge_retains_zero_likelihood_prior_mass_at_extreme_scales() {
        // Two equally likely states, one impossible under the observation.
        // All posterior draws select the other state. The exact log evidence
        // is its log likelihood minus ln(2), even outside the range of exp.
        for (ll, expected) in [(1000., 999.3068528194401), (-1000., -1000.6931471805599)] {
            let mut prior = [ll; 20];
            prior[..10].fill(f64::NEG_INFINITY);
            let estimate = bridge(&prior, &[ll; 20]);
            assert!(estimate.is_some_and(|x| (x - expected).abs() < 5e-13));
        }
    }
}
