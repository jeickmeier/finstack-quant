//! Deterministic likelihood optimization for small unconstrained models.
//!
//! GARCH and switching regressions use smooth parameter transforms. Their
//! log likelihoods are not least-squares problems. A dense inverse BFGS
//! update on the existing nalgebra backend keeps the line search bounded
//! and identical on native and browser targets, with no random restarts.
//! See Nocedal and Wright (2006), [Numerical Optimization](https://doi.org/10.1007/978-0-387-40065-5),
//! sections 3.1 and 6.1.

use finstack_quant_core::{Error, Result, math::elementary};
use nalgebra::{DMatrix, DVector};

/// Maximum unconstrained parameter count accepted by [`minimize`].
pub(crate) const MAX_PARAMETERS: usize = 32;
const MAX_ITERATIONS: usize = 300;
const MAX_BACKTRACK: usize = 40;
const MAX_GRADIENT_SHRINKS: usize = 10;
const MAX_INITIAL_STEP: f64 = 8.0;
const ARMIJO_C1: f64 = 1e-4;
const STOP_TOL_SCALE: f64 = 1e-8;
const STALL_TOL_FACTOR: f64 = 50.0;
const CURVATURE_TOL: f64 = 1e-10;

/// Accepted local minimum in the caller's parameterization and objective units.
pub(crate) struct Optimum {
    pub(crate) point: Vec<f64>,
    pub(crate) value: f64,
    pub(crate) iterations: usize,
}

fn failure(message: &str) -> Error {
    Error::Computation(format!("Likelihood optimization: {message}"))
}

/// Store the direction and gradient at separate scales to keep the Armijo
/// descent test representable even when the unscaled dot product overflows.
struct SearchStep {
    unit_dir: DVector<f64>,
    max_step: f64,
    grad_scale: f64,
    scaled_unit_descent: f64,
}

impl SearchStep {
    fn new(grad: &DVector<f64>, grad_scale: f64, dir: &DVector<f64>) -> Option<Self> {
        let max_step = dir.amax();
        if !grad_scale.is_finite() || grad_scale == 0.0 || !max_step.is_finite() || max_step == 0.0
        {
            return None;
        }
        let unit_dir = dir / max_step;
        let scaled_grad = grad / grad_scale;
        let scaled_unit_descent = scaled_grad.dot(&unit_dir);
        if !scaled_unit_descent.is_finite() || scaled_unit_descent >= 0.0 {
            return None;
        }
        Some(Self {
            unit_dir,
            max_step,
            grad_scale,
            scaled_unit_descent,
        })
    }

    fn armijo_delta(&self, step_len: f64) -> f64 {
        if step_len <= 1.0 {
            (step_len * self.grad_scale) * (ARMIJO_C1 * self.scaled_unit_descent)
        } else {
            ((ARMIJO_C1 * step_len) * self.scaled_unit_descent) * self.grad_scale
        }
    }
}

// Use central differences on the transformed scale. Shrink a probe if it
// overflows the admissible region. Never substitute a zero gradient when
// neither side can be evaluated.
fn gradient(x: &DVector<f64>, f: &impl Fn(&[f64]) -> Result<f64>) -> Result<DVector<f64>> {
    let mut probe = x.clone();
    let mut grad = DVector::zeros(x.len());
    for (i, &value) in x.iter().enumerate() {
        let mut step = elementary::cbrt(f64::EPSILON) * value.abs().max(1.0);
        let mut slope = f64::NAN;
        for _ in 0..MAX_GRADIENT_SHRINKS {
            probe[i] = value + step;
            let upper = f(probe.as_slice())?;
            probe[i] = value - step;
            let lower = f(probe.as_slice())?;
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

/// Effect of a curvature pair on the inverse Hessian approximation.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum BfgsOutcome {
    /// Accepted a finite symmetric update.
    Updated,
    /// Retained the previous approximation because the pair was unusable.
    Skipped,
    /// Restored the identity after an update overflowed.
    Reset,
}

/// Update in place from the accepted displacement and gradient change.
/// Nonpositive or numerically weak curvature cannot support the update.
pub(crate) fn bfgs_update(
    inverse: &mut DMatrix<f64>,
    step: &DVector<f64>,
    change: &DVector<f64>,
) -> BfgsOutcome {
    let change_scale = change.amax();
    let step_scale = step.amax();
    if !change_scale.is_finite()
        || !step_scale.is_finite()
        || change_scale == 0.0
        || step_scale == 0.0
    {
        return BfgsOutcome::Skipped;
    }
    let unit_change = change / change_scale;
    let unit_step = step / step_scale;
    let unit_curvature = unit_change.dot(&unit_step);
    if !unit_curvature.is_finite()
        || unit_curvature <= CURVATURE_TOL * unit_change.norm() * unit_step.norm()
    {
        return BfgsOutcome::Skipped;
    }
    // Inverse BFGS in unit-scaled step/change coordinates avoids overflow when
    // gradient differences exceed sqrt(f64::MAX).
    let hy = &*inverse * &unit_change;
    let inv_curv = 1.0 / unit_curvature;
    let coefficient = (step_scale / change_scale + unit_change.dot(&hy) * inv_curv) * inv_curv;
    if !inv_curv.is_finite() || !coefficient.is_finite() || hy.iter().any(|v| !v.is_finite()) {
        return BfgsOutcome::Skipped;
    }
    inverse.ger(coefficient, &unit_step, &unit_step, 1.0);
    inverse.ger(-inv_curv, &hy, &unit_step, 1.0);
    inverse.ger(-inv_curv, &unit_step, &hy, 1.0);
    for r in 0..inverse.nrows() {
        for c in 0..r {
            let avg = 0.5 * inverse[(r, c)] + 0.5 * inverse[(c, r)];
            inverse[(r, c)] = avg;
            inverse[(c, r)] = avg;
        }
    }
    if inverse.iter().any(|v| !v.is_finite()) {
        inverse.fill_with_identity();
        return BfgsOutcome::Reset;
    }
    BfgsOutcome::Updated
}

/// Minimize a scalar objective with central differences in the supplied coordinates.
pub(crate) fn minimize(start: &[f64], objective: impl Fn(&[f64]) -> f64) -> Result<Optimum> {
    minimize_checked(start, |p| Ok(objective(p)))
}

/// Out-of-domain trials use `Ok(INFINITY)` so backtracking can shrink the
/// step. Errors from the checked objective propagate unchanged.
pub(crate) fn minimize_checked(
    start: &[f64],
    objective: impl Fn(&[f64]) -> Result<f64>,
) -> Result<Optimum> {
    solve(start, objective, None)
}

type Score<'a> = &'a dyn Fn(&[f64]) -> Result<Vec<f64>>;

/// An analytic score, when supplied, is the gradient of the unscaled objective.
pub(crate) fn minimize_with_gradient(
    start: &[f64],
    objective: impl Fn(&[f64]) -> f64,
    score: Option<Score<'_>>,
) -> Result<Optimum> {
    solve(start, |p| Ok(objective(p)), score)
}

fn solve(
    start: &[f64],
    objective: impl Fn(&[f64]) -> Result<f64>,
    score: Option<Score<'_>>,
) -> Result<Optimum> {
    let n = start.len();
    let derivative = |at: &DVector<f64>, scale: f64| {
        if let Some(score) = score {
            let g = DVector::from_vec(score(at.as_slice())?) / scale;
            if g.len() != n || g.iter().any(|v| !v.is_finite()) {
                return Err(failure("invalid analytic gradient"));
            }
            Ok(g)
        } else {
            gradient(at, &|p| Ok(objective(p)? / scale))
        }
    };
    if n == 0 || n > MAX_PARAMETERS || start.iter().any(|x| !x.is_finite()) {
        return Err(Error::Validation(
            "Invalid likelihood starting point".into(),
        ));
    }
    let mut x = DVector::from_column_slice(start);
    let initial = objective(start)?;
    if !initial.is_finite() {
        return Err(failure("invalid initial objective"));
    }
    let scale = if initial.abs() >= f64::MIN_POSITIVE {
        initial.abs()
    } else {
        let raw_max = derivative(&x, 1.)?.amax();
        if raw_max == 0.0 {
            return Ok(Optimum {
                value: initial,
                point: x.as_slice().to_vec(),
                iterations: 0,
            });
        }
        raw_max.max(f64::MIN_POSITIVE)
    };
    let f = |p: &[f64]| -> Result<f64> { Ok(objective(p)? / scale) };
    let mut cost = initial / scale;
    let mut grad = derivative(&x, scale)?;
    let initial_norm = grad.amax();
    if initial_norm == 0.0 {
        return Ok(Optimum {
            value: initial,
            point: x.as_slice().to_vec(),
            iterations: 0,
        });
    }
    let stop_tol = STOP_TOL_SCALE * initial_norm.min(1.0);
    let mut inverse = DMatrix::<f64>::identity(n, n);
    let mut bfgs_active = false;
    for iterations in 0..MAX_ITERATIONS {
        let norm = grad.amax();
        if norm <= stop_tol {
            return Ok(Optimum {
                value: objective(x.as_slice())?,
                point: x.as_slice().to_vec(),
                iterations,
            });
        }
        let bfgs_dir = -(&inverse * &grad);
        let mut used_bfgs = bfgs_active;
        let search = if let Some(step) = SearchStep::new(&grad, norm, &bfgs_dir) {
            step
        } else {
            inverse.fill_with_identity();
            bfgs_active = false;
            used_bfgs = false;
            let steepest = -&grad;
            SearchStep::new(&grad, norm, &steepest)
                .ok_or_else(|| failure("non-finite descent direction"))?
        };
        let backtrack = |search: &SearchStep| -> Result<Option<(DVector<f64>, f64)>> {
            let mut step_len = search.max_step.min(MAX_INITIAL_STEP);
            for _ in 0..MAX_BACKTRACK {
                let candidate = &x + step_len * &search.unit_dir;
                let value = f(candidate.as_slice())?;
                if value.is_finite()
                    && value < cost
                    && value <= cost + search.armijo_delta(step_len)
                {
                    return Ok(Some((candidate, value)));
                }
                step_len *= 0.5;
            }
            Ok(None)
        };
        let mut accepted = backtrack(&search)?;
        if accepted.is_none() && used_bfgs {
            // Recover from an ill-conditioned quasi-Newton metric via one steepest-descent search.
            inverse.fill_with_identity();
            bfgs_active = false;
            let steepest = -&grad;
            if let Some(step) = SearchStep::new(&grad, norm, &steepest) {
                accepted = backtrack(&step)?;
            }
        }
        let Some((next, value)) = accepted else {
            let stall_tol = STALL_TOL_FACTOR * stop_tol;
            if norm <= stall_tol {
                return Ok(Optimum {
                    value: objective(x.as_slice())?,
                    point: x.as_slice().to_vec(),
                    iterations,
                });
            }
            // Central differences with step_i = cbrt(eps) * max(|x_i|, 1) have a
            // roundoff floor of (eps / step_i) * |cost| per coordinate when
            // objective evaluation and scaling each contribute up to 0.5 ULP,
            // totaling up to 1 ULP <= eps * |cost| per side. Exact smooth MLE
            // starts can stall inside this band; accept only when every
            // coordinate lies within its own noise floor and probing along the
            // normalized negative gradient finds no lower objective.
            let fd_step = elementary::cbrt(f64::EPSILON);
            let within_fd_noise = score.is_none()
                && x.iter().zip(grad.iter()).all(|(&xi, &gi)| {
                    let step_i = fd_step * xi.abs().max(1.0);
                    let fd_noise_i = (f64::EPSILON / step_i) * cost.abs();
                    gi.abs() <= stall_tol.max(fd_noise_i)
                });
            if within_fd_noise {
                let unit_grad = -&grad / norm;
                let mut probe = x.clone();
                for alpha in [fd_step, 1e-3, 1e-1, 1.0] {
                    for (dst, (&xi, &ui)) in probe.iter_mut().zip(x.iter().zip(unit_grad.iter())) {
                        *dst = xi + alpha * ui;
                    }
                    let probe_value = f(probe.as_slice())?;
                    if probe_value.is_finite() && probe_value < cost {
                        return Err(failure("line search could not resolve a descent step"));
                    }
                }
                return Ok(Optimum {
                    value: objective(x.as_slice())?,
                    point: x.as_slice().to_vec(),
                    iterations,
                });
            }
            return Err(failure("line search could not resolve a descent step"));
        };
        let next_grad = derivative(&next, scale)?;
        let step = &next - &x;
        let change = &next_grad - &grad;
        match bfgs_update(&mut inverse, &step, &change) {
            BfgsOutcome::Updated => bfgs_active = true,
            BfgsOutcome::Skipped => {}
            BfgsOutcome::Reset => bfgs_active = false,
        }
        x = next;
        grad = next_grad;
        cost = value;
    }
    if grad.amax() <= stop_tol {
        return Ok(Optimum {
            value: objective(x.as_slice())?,
            point: x.as_slice().to_vec(),
            iterations: MAX_ITERATIONS,
        });
    }
    Err(failure("iteration limit exceeded"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checked_objective_propagates_initial_and_probe_errors() {
        use finstack_quant_core::{
            InputError,
            math::{special_functions::ln_gamma, summation::scaled_dot},
        };

        let mismatch = minimize_checked(&[0.], |p| scaled_dot(p, &[1., 2.]));
        assert!(matches!(
            mismatch,
            Err(Error::Input(InputError::DimensionMismatch))
        ));

        // The start is positive, but the first lower central-difference
        // probe is outside the positive domain of Core's log Gamma.
        let probe = minimize_checked(&[f64::EPSILON], |p| ln_gamma(p[0]));
        assert!(matches!(probe, Err(Error::Validation(_))));
    }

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
    fn handles_extreme_objective_scales() -> Result<()> {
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

    #[test]
    fn steep_gradient_descends_without_directional_derivative_overflow() -> Result<()> {
        // f(x) = 1 + 1e160 * x / (1 + x^2) has f(0) = 1, f'(0) = 1e160, and
        // global minimum -0.5e160 + 1 at x = -1. Before normalizing direction,
        // -grad.norm_squared() overflowed to -inf and rejected every finite step.
        let opt = minimize(&[0.0], |x| 1.0 + 1e160 * x[0] / (1.0 + x[0] * x[0]))?;
        assert!((opt.point[0] + 1.0).abs() < 1e-6);
        assert!(opt.value < -1e159);
        Ok(())
    }

    #[test]
    fn rejects_stalled_offset_shifted_objective_far_from_optimum() {
        // At x = 5.0, f(5) ≈ 10.0 and central differences straddle the narrow
        // 1e-5 collar so the scaled gradient is ~6.0e-8 (strictly below the old
        // unscaled 5e-7 fallback and well above the ~7.3e-12 FD roundoff floor),
        // while every backtracking step inside the collar increases the objective.
        // Stalling at x = 5.0 (far from x = 2.0) must return Error::Computation.
        let err = match minimize(&[5.0], |x| {
            1e-7 * (x[0] - 2.0).powi(2) + 10.0 + 1e-5 * (x[0] - 5.0).abs().min(1e-5)
        }) {
            Ok(opt) => panic!(
                "expected computation error for stalled objective, got point {:?}",
                opt.point
            ),
            Err(err) => err,
        };
        assert!(matches!(err, Error::Computation(_)), "got {err:?}");
    }

    #[test]
    fn rejects_stalled_large_x_quadratic_and_collar() {
        type StallCase = (&'static str, f64, fn(&[f64]) -> f64);
        let cases: [StallCase; 4] = [
            ("large-x offset quadratic", 10_000.0, |x| {
                1e12 + 5e-3 * (x[0] - 11_000.0).powi(2)
            }),
            ("large-x collar", 1e6, |x| {
                1.0 + 1e-11 * (x[0] - 1e6) + 1e-9 * (x[0] - 1e6).abs().min(1e-3)
            }),
            ("offset 1e6 collar at x=5", 5.0, |x| {
                1e-6 * (x[0] - 2.0).powi(2) + 1e6 + 1e-5 * (x[0] - 5.0).abs().min(1e-5)
            }),
            ("offset 1e12 quadratic at x=0", 0.0, |x| {
                1e12 + (x[0] - 10.0).powi(2)
            }),
        ];
        for (label, start, objective) in cases {
            let err = match minimize(&[start], objective) {
                Ok(opt) => panic!(
                    "{label}: expected computation error, got point {:?} at it={}",
                    opt.point, opt.iterations
                ),
                Err(err) => err,
            };
            assert!(
                matches!(err, Error::Computation(_)),
                "{label}: expected Error::Computation, got {err:?}"
            );
        }
    }

    #[test]
    fn rejects_stalled_tilted_2d_valley() {
        let cases = [
            (
                "C=1e12 A=1e9 k_y=1.0",
                1e12,
                1e9,
                1.0,
                [9_999.900_000_000_001, 0.0],
            ),
            ("C=1e12 A=1e8 k_y=1.0", 1e12, 1e8, 1.0, [9_999.9, 0.0]),
            (
                "C=1e6 A=1e3 k_y=1.375e-6",
                1e6,
                1e3,
                1.375e-6,
                [9_999.900_000_000_001, 0.0],
            ),
        ];
        for (label, offset, steep, along, start) in cases {
            let err = match minimize(&start, |p| {
                let ridge = (p[0] - 1e4) - 0.01 * (p[1] - 10.0);
                let valley = p[1] - 10.0;
                offset + steep * ridge * ridge + along * valley * valley
            }) {
                Ok(opt) => panic!(
                    "{label}: expected computation error, got point {:?} at it={}",
                    opt.point, opt.iterations
                ),
                Err(err) => err,
            };
            assert!(
                matches!(err, Error::Computation(_)),
                "{label}: expected Error::Computation, got {err:?}"
            );
        }
    }

    #[test]
    fn handles_nonconvex_objective_with_negative_curvature_and_reset() -> Result<()> {
        // Double-well starts in strictly concave region (f''(0.1) = -3.88 < 0)
        // where initial steps encounter negative curvature, then converges to x = 1.
        let well = minimize(&[0.1], |x| (x[0] * x[0] - 1.0).powi(2))?;
        assert!((well.point[0] - 1.0).abs() < 1e-6);
        assert!(well.value < 1e-12);

        // Directly verify that bfgs_update rejects a negative-curvature pair
        // without modifying the existing inverse-Hessian approximation.
        let mut h = DMatrix::<f64>::identity(2, 2);
        let step = DVector::from_column_slice(&[1.0, 0.0]);
        let neg_change = DVector::from_column_slice(&[-2.0, 0.5]);
        assert_eq!(
            bfgs_update(&mut h, &step, &neg_change),
            BfgsOutcome::Skipped
        );
        assert_eq!(h, DMatrix::<f64>::identity(2, 2));

        // Verify SearchStep rejects a non-descent direction (triggering reset)
        // and accepts normalized steepest descent on gradients > sqrt(f64::MAX).
        let grad = DVector::from_column_slice(&[1e160, 1e160]);
        let ascent = DVector::from_column_slice(&[1.0, 1.0]);
        assert!(SearchStep::new(&grad, grad.amax(), &ascent).is_none());
        let steepest = SearchStep::new(&grad, grad.amax(), &(-&grad)).expect("finite steepest");
        assert!(steepest.scaled_unit_descent.is_finite());
        assert!(steepest.scaled_unit_descent < 0.0);
        Ok(())
    }

    #[test]
    fn subnormal_initial_gradient_scaling_stays_finite() -> Result<()> {
        // initial = 9e-309 < f64::MIN_POSITIVE, raw_max = 6e-309 < f64::MIN_POSITIVE,
        // while central-difference step changes (~3.6e-313) remain well above 5e-324.
        // Clamping scale to f64::MIN_POSITIVE avoids overflow on 1 / raw_max.
        let opt = minimize(&[5.0], |x| {
            let v = 1e-309 * (x[0] - 2.0).powi(2);
            if x[0].abs() > 1e3 { 1.0 } else { v }
        })?;
        assert!((opt.point[0] - 2.0).abs() < 1e-4);
        Ok(())
    }

    #[test]
    fn bfgs_update_resets_on_ger_overflow_and_symmetrizes_without_midpoint_overflow() {
        // Overflow in inverse.ger() while inv_curv, coefficient, and hy stay finite
        // triggers BfgsOutcome::Reset and restores the identity matrix.
        let mut h = DMatrix::from_row_slice(2, 2, &[1.2e308, 0.0, 0.0, 1.0]);
        let step = DVector::from_column_slice(&[1e308, 1e308]);
        let change = DVector::from_column_slice(&[0.0, 1.0]);
        assert_eq!(bfgs_update(&mut h, &step, &change), BfgsOutcome::Reset);
        assert_eq!(h, DMatrix::<f64>::identity(2, 2));

        // Large off-diagonal entries near f64::MAX / 1.5 survive 0.5 * a + 0.5 * b
        // symmetrization (whereas (a + b) * 0.5 would overflow to +inf and reset).
        let huge = 1.2e308;
        let mut sym =
            DMatrix::from_row_slice(3, 3, &[1.0, huge, 0.0, huge, 1.0, 0.0, 0.0, 0.0, 1.0]);
        let step3 = DVector::from_column_slice(&[0.0, 0.0, 1.0]);
        let change3 = DVector::from_column_slice(&[0.0, 0.0, 1.0]);
        assert_eq!(
            bfgs_update(&mut sym, &step3, &change3),
            BfgsOutcome::Updated
        );
        assert_eq!(sym[(0, 1)], huge);
        assert_eq!(sym[(1, 0)], huge);
        assert!(sym.iter().all(|v| v.is_finite()));
    }
}
