//! Constant-coefficient Ornstein–Uhlenbeck transitions with integrated correlation.

use super::euler::validate_step;
use crate::monte_carlo::{
    process::multi_ou::{MultiOuParams, MultiOuProcess},
    traits::{Discretization, StepInterval},
};
use finstack_quant_core::{
    Error, Result,
    math::{
        linalg::{PsdFactor, factor_correlation_matrix},
        scaled::{ScaledFloat as Scale, scaled_float_sum},
        summation::scaled_dot,
        time_grid::TimeGrid,
    },
};

fn integral(a: f64, b: f64, h: f64) -> Scale {
    let k = Scale::new(a).add_scaled(Scale::new(b));
    let u = k.mul_scaled(Scale::new(h)).at_exponent(0);
    if u < 1e-16 {
        Scale::new(h)
    } else {
        Scale::new(-(-u).exp_m1()).div_scaled(k)
    }
}

#[derive(Debug, Clone)]
struct Transition {
    factor: Option<PsdFactor>,
    amplitudes: Vec<Scale>,
    decay: Vec<(Scale, Scale)>,
}

impl Transition {
    fn new(p: &MultiOuParams, h: f64) -> Result<Self> {
        let n = p.kappas.len();
        let roots = p
            .kappas
            .iter()
            .map(|&k| integral(k, k, h).sqrt())
            .collect::<Result<Vec<_>>>()?;
        let mut amplitudes: Vec<_> = roots
            .iter()
            .zip(&p.sigmas)
            .map(|(&root, &sigma)| root.mul_scaled(Scale::new(sigma)))
            .collect();
        let decay = p
            .kappas
            .iter()
            .map(|&k| {
                let u = k * h;
                let weight = if u < f64::MIN_POSITIVE {
                    Scale::new(k).mul_scaled(Scale::new(h))
                } else {
                    Scale::new(-(-u).exp_m1())
                };
                let half = Scale::new((-0.5 * u).exp());
                (half.mul_scaled(half), weight)
            })
            .collect();
        let factor = if let Some(corr) = &p.correlation {
            let tolerance = p.pivot_tolerance.ok_or_else(|| {
                finstack_quant_core::Error::Validation("OU driver requires pivot_tolerance".into())
            })?;
            let driver = factor_correlation_matrix(corr, n, tolerance)?;
            let mut active = p
                .kappas
                .iter()
                .zip(&p.sigmas)
                .filter(|(_, s)| **s != 0.0)
                .map(|(k, _)| *k);
            let first = active.next();
            if active.all(|k| Some(k) == first) {
                Some(driver)
            } else {
                let row = |i: usize| &driver.get_factor()[i * n..(i + 1) * n];
                let mut normalized = vec![0.; corr.len()];
                let mut norms = Vec::with_capacity(n);
                for i in 0..n {
                    let norm = scaled_dot(row(i), row(i))?.sqrt();
                    norms.push(norm);
                    amplitudes[i] = amplitudes[i].mul_scaled(Scale::new(norm));
                    normalized[i * n + i] = 1.;
                    for j in 0..i {
                        if p.sigmas[i] == 0. || p.sigmas[j] == 0. {
                            continue;
                        }
                        let rho = scaled_dot(row(i), row(j))? / (norm * norms[j]);
                        let c = integral(p.kappas[i], p.kappas[j], h)
                            .mul_scaled(Scale::new(rho))
                            .div_scaled(roots[i].mul_scaled(roots[j]))
                            .to_f64()?;
                        normalized[i * n + j] = c;
                        normalized[j * n + i] = c;
                    }
                }
                Some(factor_correlation_matrix(&normalized, n, tolerance)?)
            }
        } else {
            None
        };
        Ok(Self {
            factor,
            amplitudes,
            decay,
        })
    }
    fn apply(&self, p: &MultiOuParams, x: &mut [f64], z: &[f64], work: &mut [f64]) -> Result<()> {
        let n = x.len();
        let candidate = work
            .get_mut(..n)
            .ok_or_else(|| Error::Validation("OU workspace too small".into()))?;
        if let Some(factor) = &self.factor {
            factor.apply(z, candidate)?;
        } else {
            candidate.copy_from_slice(z);
        }
        for i in 0..n {
            let (remaining, weight) = self.decay[i];
            candidate[i] = scaled_float_sum([
                remaining.mul_scaled(Scale::new(x[i])),
                weight.mul_scaled(Scale::new(p.thetas[i])),
                self.amplitudes[i].mul_scaled(Scale::new(candidate[i])),
            ])?
            .to_f64()?;
        }
        x.copy_from_slice(candidate);
        Ok(())
    }
}

#[derive(Debug, Clone)]
struct Prepared {
    params: MultiOuParams,
    steps: Vec<(StepInterval, usize)>,
    transitions: Vec<Transition>,
}
impl Prepared {
    fn new(p: &MultiOuParams, grid: &TimeGrid) -> Result<Self> {
        p.validate()?;
        let steps_bytes = grid.get_num_steps() as u128 * size_of::<(StepInterval, usize)>() as u128;
        let per_width = (size_of::<Transition>() + 2 * size_of::<usize>()) as u128
            + p.kappas.len() as u128 * 3 * size_of::<Scale>() as u128
            + p.correlation
                .as_ref()
                .map_or(0, |x| size_of_val(x.as_slice())) as u128;
        let limit = finstack_quant_core::math::MAX_WORKSPACE_BYTES as u128;
        let too_large =
            || Error::Validation("multi-OU preparation exceeds workspace budget".into());
        if steps_bytes > limit {
            return Err(too_large());
        }
        let mut widths = std::collections::BTreeMap::new();
        let mut steps = Vec::with_capacity(grid.get_num_steps());
        let mut transitions = Vec::new();
        for (index, w) in grid.get_times().windows(2).enumerate() {
            let dt = w[1] - w[0];
            let key = *widths.entry(dt.to_bits()).or_insert(transitions.len());
            if key == transitions.len() {
                if steps_bytes + (transitions.len() as u128 + 1) * per_width > limit {
                    return Err(too_large());
                }
                transitions.push(Transition::new(p, dt)?);
            }
            steps.push((StepInterval { index, t: w[0], dt }, key));
        }
        Ok(Self {
            params: p.clone(),
            steps,
            transitions,
        })
    }
}

/// Exact multi-OU scheme with one independent draw per original coordinate.
#[derive(Debug, Clone, Default)]
pub struct ExactMultiOu {
    prepared: Option<std::result::Result<Prepared, String>>,
}
impl ExactMultiOu {
    /// Create an unprepared scheme.
    pub fn new() -> Self {
        Self::default()
    }
}
impl Discretization<MultiOuProcess> for ExactMultiOu {
    fn scheme_id(&self) -> &'static str {
        "exact_multi_ou"
    }
    fn applies_correlation_internally(&self) -> bool {
        true
    }
    fn work_size(&self, p: &MultiOuProcess) -> usize {
        p.dim()
    }
    fn prepare(&mut self, p: &MultiOuProcess, grid: &TimeGrid) {
        self.prepared = Some(Prepared::new(&p.params, grid).map_err(|e| e.to_string()));
    }
    fn validate_grid(&self, p: &MultiOuProcess, grid: &TimeGrid) -> Result<()> {
        if let Some(Err(message)) = &self.prepared {
            return Err(Error::Validation(message.clone()));
        }
        if self.prepared.is_none() {
            Prepared::new(&p.params, grid)?;
        }
        Ok(())
    }
    fn step_at(
        &self,
        iv: StepInterval,
        p: &MultiOuProcess,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> Result<()> {
        let Some(prepared) = &self.prepared else {
            return self.step(p, iv.t, iv.dt, x, z, work);
        };
        let prep = prepared
            .as_ref()
            .map_err(|s| Error::Validation(s.clone()))?;
        let (_, key) = prep
            .steps
            .get(iv.index)
            .filter(|(stored, _)| *stored == iv && p.params == prep.params)
            .ok_or_else(|| Error::Validation("OU process or grid mismatch".into()))?;
        validate_step(p.dim(), iv.t, iv.dt, x, z)?;
        prep.transitions[*key].apply(&p.params, x, z, work)
    }
    fn step(
        &self,
        p: &MultiOuProcess,
        t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> Result<()> {
        p.params.validate()?;
        validate_step(p.dim(), t, dt, x, z)?;
        Transition::new(&p.params, dt)?.apply(&p.params, x, z, work)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rank_one_driver_gives_two_endpoint_innovations() {
        // MC-05: integrated Q11=1, Q12=1-exp(-1), Q22=(1-exp(-2))/2.
        let p = MultiOuProcess::new(
            MultiOuParams::new(
                vec![0., 1.],
                vec![0.; 2],
                vec![1.; 2],
                Some(vec![1.; 4]),
                Some(0.0),
            )
            .unwrap(),
        );
        let mut state = [0.; 2];
        ExactMultiOu::new()
            .step(&p, 0., 1., &mut state, &[1., 0.], &mut [0.; 2])
            .unwrap();
        assert_eq!(state[0], 1.);
        assert!((state[1] - 0.6321205588285577).abs() < 1e-14);
        let mut state = [0.; 2];
        ExactMultiOu::new()
            .step(&p, 0., 1., &mut state, &[0., 1.], &mut [0.; 2])
            .unwrap();
        assert_eq!(state[0], 0.);
        assert!(state[1] > 0.);
    }
}
