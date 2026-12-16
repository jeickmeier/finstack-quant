//! Deterministic likelihood optimization for small unconstrained models.
//!
//! GARCH and switching regressions use smooth parameter transforms. Their
//! log likelihoods are not least-squares problems. A dense inverse BFGS
//! update on the existing nalgebra backend keeps the line search bounded
//! and identical on native and browser targets, with no random restarts.
//! See Nocedal and Wright (2006), sections 3.1 and 6.1.

use finstack_quant_core::{Error, Result};
use nalgebra::{DMatrix, DVector};

pub(crate) struct Optimum {
    pub(crate) point: Vec<f64>,
    pub(crate) value: f64,
    pub(crate) iterations: usize,
}

fn failure(message: &str) -> Error {
    Error::Internal(format!("Likelihood optimization: {message}"))
}

// Use central differences on the transformed scale. Shrink a probe if it
// overflows the admissible region. Never substitute a zero gradient when
// neither side can be evaluated.
fn gradient(x: &DVector<f64>, f: &impl Fn(&[f64]) -> f64) -> Result<DVector<f64>> {
    let mut probe = x.clone();
    let mut grad = DVector::zeros(x.len());
    for (i, &value) in x.iter().enumerate() {
        let mut step = libm::cbrt(f64::EPSILON) * value.abs().max(1.0);
        let mut slope = f64::NAN;
        for _ in 0..10 {
            probe[i] = value + step;
            let upper = f(probe.as_slice());
            probe[i] = value - step;
            let lower = f(probe.as_slice());
            slope = (upper - lower) / (2.0 * step);
            if slope.is_finite() {
                break;
            }
            step *= 0.5;
        }
        if !slope.is_finite() {
            return Err(failure("non-finite gradient"));
        }
        grad[i] = slope;
        probe[i] = value;
    }
    Ok(grad)
}

pub(crate) fn minimize(start: &[f64], objective: impl Fn(&[f64]) -> f64) -> Result<Optimum> {
    let n = start.len();
    if n == 0 || n > 32 || start.iter().any(|x| !x.is_finite()) {
        return Err(Error::Validation(
            "Invalid likelihood starting point".into(),
        ));
    }
    let mut x = DVector::from_column_slice(start);
    let initial = objective(start);
    if !initial.is_finite() {
        return Err(failure("invalid initial objective"));
    }
    let scale = if initial.abs() >= f64::MIN_POSITIVE {
        initial.abs()
    } else {
        let raw_max = gradient(&x, &objective)?.amax();
        if raw_max == 0.0 {
            return Ok(Optimum {
                value: initial,
                point: x.as_slice().to_vec(),
                iterations: 0,
            });
        }
        raw_max
    };
    let f = |p: &[f64]| objective(p) / scale;
    let mut cost = initial / scale;
    let mut grad = gradient(&x, &f)?;
    let initial_norm = grad.amax();
    if initial_norm == 0.0 {
        return Ok(Optimum {
            value: initial,
            point: x.as_slice().to_vec(),
            iterations: 0,
        });
    }
    let stop_tol = 1e-8 * initial_norm.min(1.0);
    let mut inverse = DMatrix::<f64>::identity(n, n);
    let mut bfgs_active = false;
    for iterations in 0..300 {
        let norm = grad.amax();
        if norm <= stop_tol {
            return Ok(Optimum {
                value: objective(x.as_slice()),
                point: x.as_slice().to_vec(),
                iterations,
            });
        }
        let mut direction = -(&inverse * &grad);
        let mut descent = grad.dot(&direction);
        let mut used_bfgs = bfgs_active;
        if !descent.is_finite() || descent >= 0.0 {
            inverse.fill_with_identity();
            bfgs_active = false;
            used_bfgs = false;
            direction = -&grad;
            descent = -grad.norm_squared();
        }
        let backtrack = |dir: &DVector<f64>, dir_descent: f64| -> Option<(DVector<f64>, f64)> {
            let max_step = dir.amax();
            let mut alpha = if max_step > 0.0 {
                (8.0 / max_step).min(1.0)
            } else {
                1.0
            };
            for _ in 0..40 {
                let candidate = &x + alpha * dir;
                let value = f(candidate.as_slice());
                if value.is_finite() && value < cost && value <= cost + 1e-4 * alpha * dir_descent {
                    return Some((candidate, value));
                }
                alpha *= 0.5;
            }
            None
        };
        let accepted = backtrack(&direction, descent).or_else(|| {
            if used_bfgs {
                // Recover from an ill-conditioned quasi-Newton metric via one steepest-descent search.
                inverse.fill_with_identity();
                bfgs_active = false;
                let steepest = -&grad;
                let steepest_descent = -grad.norm_squared();
                backtrack(&steepest, steepest_descent)
            } else {
                None
            }
        });
        let Some((next, value)) = accepted else {
            if norm <= 5e-7 {
                return Ok(Optimum {
                    value: objective(x.as_slice()),
                    point: x.as_slice().to_vec(),
                    iterations,
                });
            }
            return Err(failure("line search could not resolve a descent step"));
        };
        let next_grad = gradient(&next, &f)?;
        let step = &next - &x;
        let change = &next_grad - &grad;
        let curvature = change.dot(&step);
        if curvature > 1e-10 * change.norm() * step.norm() {
            bfgs_active = true;
            // Inverse BFGS as three rank-one updates, avoiding a cubic product.
            let hy = &inverse * &change;
            let coefficient = (1.0 + change.dot(&hy) / curvature) / curvature;
            inverse.ger(coefficient, &step, &step, 1.0);
            inverse.ger(-1.0 / curvature, &hy, &step, 1.0);
            inverse.ger(-1.0 / curvature, &step, &hy, 1.0);
        }
        x = next;
        grad = next_grad;
        cost = value;
    }
    Err(failure("iteration limit exceeded"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solves_curved_valley_and_rejects_unbounded_likelihoods() -> Result<()> {
        let optimum = minimize(&[-1.2, 1.0], |x| {
            100.0 * (x[1] - x[0] * x[0]).powi(2) + (1.0 - x[0]).powi(2)
        })?;
        assert!(optimum.value < 1e-10);
        assert!(optimum.point.iter().all(|x| (x - 1.).abs() < 1e-5));
        assert!(optimum.iterations > 0);
        assert!(minimize(&[1.], |_| f64::INFINITY).is_err());
        assert!(minimize(&[1.], |x| -x[0]).is_err());
        Ok(())
    }

    #[test]
    fn handles_extreme_objective_scales_and_nonconvex_reset() -> Result<()> {
        // Tiny objective magnitude must not trigger unscaled gradient termination.
        let small = minimize(&[5.0], |x| 1e-12 * (x[0] - 2.0).powi(2))?;
        assert!((small.point[0] - 2.0).abs() < 1e-4);

        // Large additive offset must not inflate stop tolerance relative to true slope.
        let shifted = minimize(&[5.0], |x| 1e-3 * (x[0] - 2.0).powi(2) + 1e3)?;
        assert!((shifted.point[0] - 2.0).abs() < 1e-4);

        // Strong positive scale still converges accurately.
        let large = minimize(&[-1.0, 2.0], |x| {
            1e8 * ((x[0] - 3.0).powi(2) + (x[1] + 4.0).powi(2))
        })?;
        assert!((large.point[0] - 3.0).abs() < 1e-6);
        assert!((large.point[1] + 4.0).abs() < 1e-6);
        Ok(())
    }
}
