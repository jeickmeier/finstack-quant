//! Checked coordinatewise Itô increments and the typed local-volatility scheme.

use crate::monte_carlo::process::{
    brownian::{BrownianProcess, MultiBrownianProcess},
    local_vol::LocalVolProcess,
};
use crate::monte_carlo::traits::{Discretization, StochasticProcess};
use finstack_quant_core::math::scaled::{ScaledFloat as Scale, scaled_float_sum};
use finstack_quant_core::{Error, Result};

pub(crate) fn validate_step(n: usize, t: f64, dt: f64, x: &[f64], z: &[f64]) -> Result<()> {
    if n == 0
        || x.len() != n
        || z.len() != n
        || !t.is_finite()
        || t < 0.0
        || !dt.is_finite()
        || dt <= 0.0
        || x.iter().chain(z).any(|v| !v.is_finite())
    {
        return Err(Error::Validation(
            "step requires a valid interval and one finite state and innovation per coordinate"
                .into(),
        ));
    }
    Ok(())
}

fn additive<P: StochasticProcess>(
    p: &P,
    t: f64,
    dt: f64,
    x: &mut [f64],
    z: &[f64],
    work: &mut [f64],
) -> Result<()> {
    let n = p.dim();
    validate_step(n, t, dt, x, z)?;
    if p.num_factors() != n || work.len() / 2 < n {
        return Err(Error::Validation(
            "invalid diagonal diffusion or workspace shape".into(),
        ));
    }
    let work = &mut work[..2 * n];
    work.fill(f64::NAN);
    let (candidate, sigma) = work.split_at_mut(n);
    p.drift(t, x, candidate)?;
    p.diffusion(t, x, sigma)?;
    let width = Scale::new(dt);
    let root = Scale::new(dt.sqrt());
    for i in 0..n {
        if !candidate[i].is_finite() || !sigma[i].is_finite() {
            return Err(Error::Validation(format!(
                "incomplete or invalid coefficients at coordinate {i}"
            )));
        }
        let [drift, error] = Scale::new(candidate[i]).mul_exact(width);
        let [noise, remainder] = Scale::new(sigma[i])
            .mul_scaled(root)
            .mul_exact(Scale::new(z[i]));
        candidate[i] =
            scaled_float_sum([Scale::new(x[i]), drift, error, noise, remainder])?.to_f64()?;
    }
    p.validate_initial_domain(candidate)?;
    x.copy_from_slice(candidate);
    Ok(())
}

/// Diagonal Euler–Maruyama for processes explicitly declaring coordinatewise diffusion.
#[derive(Debug, Clone, Copy, Default)]
pub struct EulerMaruyama;
impl EulerMaruyama {
    /// Construct a stateless Euler stepper.
    pub fn new() -> Self {
        Self
    }
}
impl<P: StochasticProcess> Discretization<P> for EulerMaruyama {
    fn scheme_id(&self) -> &'static str {
        "euler"
    }
    fn step(
        &self,
        p: &P,
        t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> Result<()> {
        if !p.coordinatewise_euler() || p.dedicated_scheme().is_some() {
            return Err(Error::Validation(
                "process does not admit coordinatewise Euler".into(),
            ));
        }
        additive(p, t, dt, x, z, work)
    }
    fn work_size(&self, p: &P) -> usize {
        p.dim().saturating_mul(2)
    }
}

/// Exact additive Gaussian increments with engine-owned instantaneous correlation.
#[derive(Debug, Clone, Copy, Default)]
pub struct ExactBrownian;

macro_rules! exact_brownian {
    ($process:ty) => {
        impl Discretization<$process> for ExactBrownian {
            fn scheme_id(&self) -> &'static str {
                "exact_brownian"
            }
            fn step(
                &self,
                p: &$process,
                t: f64,
                dt: f64,
                x: &mut [f64],
                z: &[f64],
                work: &mut [f64],
            ) -> Result<()> {
                additive(p, t, dt, x, z, work)
            }
            fn work_size(&self, p: &$process) -> usize {
                p.dim().saturating_mul(2)
            }
        }
    };
}
exact_brownian!(BrownianProcess);
exact_brownian!(MultiBrownianProcess);

/// Left-node log-Euler step using the relative local volatility directly.
#[derive(Debug, Clone, Copy, Default)]
pub struct LogEuler;
impl LogEuler {
    /// Construct the local-volatility scheme.
    pub fn new() -> Self {
        Self
    }
}
impl Discretization<LocalVolProcess> for LogEuler {
    fn scheme_id(&self) -> &'static str {
        "local_vol_log_euler"
    }
    fn step(
        &self,
        p: &LocalVolProcess,
        t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        _work: &mut [f64],
    ) -> Result<()> {
        validate_step(1, t, dt, x, z)?;
        let (r, q, sigma) = p.coefficients(t, x[0])?;
        x[0] = super::exact::flat_spot(x[0], r, q, sigma, dt, z[0])?;
        Ok(())
    }
    fn work_size(&self, _p: &LocalVolProcess) -> usize {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monte_carlo::process::brownian::BrownianParams;

    #[test]
    fn additive_retains_extreme_intermediate_products() {
        // Binary power cases in decision 05, complete sums are representable.
        for (mu, sigma, start, h, expected) in [
            (
                8.98846567431158e307,
                0.0,
                -8.98846567431158e307,
                2.0,
                8.98846567431158e307,
            ),
            (
                f64::from_bits(1),
                f64::from_bits(1),
                0.0,
                0.25,
                f64::from_bits(1),
            ),
        ] {
            let process = BrownianProcess::new(BrownianParams::new(mu, sigma).unwrap());
            let mut x = [start];
            ExactBrownian
                .step(&process, 0., h, &mut x, &[1.], &mut [0.; 2])
                .unwrap();
            assert_eq!(x, [expected]);
        }
    }

    #[test]
    fn late_overflow_is_atomic() {
        let p = MultiBrownianProcess::new(vec![2., f64::MAX], vec![1., 0.], None, None).unwrap();
        let mut x = [1., 1.];
        assert!(
            ExactBrownian
                .step(&p, 0., 2., &mut x, &[0.; 2], &mut [0.; 4])
                .is_err()
        );
        assert_eq!(x, [1., 1.]);
    }
}
