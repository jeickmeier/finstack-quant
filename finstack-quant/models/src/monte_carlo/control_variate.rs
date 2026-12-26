//! Monte Carlo variance reduction using a control with known expectation.
//!
//! The control variate estimator is:
//! ```text
//! X̂ = X̄ - β(Ȳ - E[Y])
//! ```
//! where `Y` is the simulated control payoff, `E[Y]` is known analytically,
//! and β is the optimal coefficient.
//!
//! # Online Covariance
//!
//! For large-scale simulations where storing all samples is impractical,
//! use [`OnlineCovariance`](finstack_quant_core::math::stats::OnlineCovariance)
//! to compute covariance incrementally:
//!
//! ```
//! use finstack_quant_core::math::stats::OnlineCovariance;
//!
//! let mut cov = OnlineCovariance::new();
//! // Update incrementally during simulation
//! for _ in 0..10000 {
//!     let mc_value = 10.0; // simulated payoff
//!     let control_value = 9.8; // simulated control payoff
//!     cov.update(mc_value, control_value)?;
//! }
//!
//! // Get optimal beta and statistics for control variate adjustment
//! let beta = cov.get_optimal_beta()?;
//! let mc_mean = cov.get_mean_x()?;
//! let control_mean = cov.get_mean_y()?;
//! # Ok::<(), finstack_quant_core::Error>(())
//! ```

use crate::monte_carlo::estimate::Estimate;

/// Apply control variate adjustment to a Monte Carlo estimate.
///
/// Forms the adjusted estimator
/// ```text
/// Ŷ = X̄ − β̂ · (C̄ − E[C])
/// ```
/// with `β̂ = Cov(X, C) / Var(C)` and returns its sample mean and standard
/// error.
///
/// # Variance caveat
///
/// With a *known* optimal `β`, `Var(Ŷ) = Var(X̄)(1 − ρ²)` exactly. In practice
/// `β̂` is estimated from the same paths, so the realised sampling variance
/// has an extra `O(1/n)` term. This routine returns the plug-in variance
/// `Var(X̄) + β̂² Var(C̄) − 2β̂ Cov(X̄, C̄)`, which **underestimates** the true
/// estimator variance at small `n`. The error is empirically negligible for
/// `n ≳ 1 000` but can matter for tight confidence-interval comparisons at
/// low path counts; compute `β̂` on an independent warm-up batch if exact
/// coverage is required. See Glasserman (2003), §4.1.
///
/// # Arguments
///
/// * `mc_mean` - Monte Carlo sample mean of the target payoff `X`
/// * `mc_var`  - Monte Carlo sample variance of `X`
/// * `control_mean` - Sample mean of the control variate `C`
/// * `control_var`  - Sample variance of `C`
/// * `covariance`   - Sample covariance between `X` and `C`
/// * `control_analytical` - Known closed-form value `E[C]`
/// * `num_samples`  - Number of Monte Carlo samples
///
/// # Returns
///
/// An [`Estimate`] carrying the adjusted mean, plug-in standard error, and
/// a normal-approximation 95% confidence interval. A constant control
/// contributes no adjustment and must have zero covariance.
///
/// # Errors
///
/// Rejects fewer than two observations, nonfinite or inconsistent sample
/// moments, and unresolved coefficients, prices or confidence bounds.
pub fn apply_control_variate(
    mc_mean: f64,
    mc_var: f64,
    control_mean: f64,
    control_var: f64,
    covariance: f64,
    control_analytical: f64,
    num_samples: usize,
) -> finstack_quant_core::Result<Estimate> {
    use finstack_quant_core::Error;

    if num_samples < 2
        || ![
            mc_mean,
            mc_var,
            control_mean,
            control_var,
            covariance,
            control_analytical,
        ]
        .into_iter()
        .all(f64::is_finite)
        || mc_var < 0.0
        || control_var < 0.0
        || (covariance != 0.0 && (control_var == 0.0 || mc_var == 0.0))
    {
        return Err(Error::Validation(
            "control variates require at least two observations and consistent finite moments"
                .into(),
        ));
    }

    let (adjusted_mean, adjusted_var) = if covariance == 0.0 {
        (mc_mean, mc_var)
    } else {
        let beta = covariance / control_var;
        // At the fitted beta the variance reduction equals beta * covariance.
        // This avoids squaring beta and the cancellation in the full quadratic.
        let explained = beta * covariance;
        if !beta.is_finite() || beta == 0.0 || !explained.is_finite() {
            return Err(Error::Validation(
                "unrepresentable control coefficient or variance reduction".into(),
            ));
        }
        let residual = mc_var - explained;
        // Allow only roundoff at the positive-semidefinite boundary.
        if residual < -32.0 * f64::EPSILON * mc_var {
            return Err(Error::Validation(
                "control covariance exceeds the bound from the sample variances".into(),
            ));
        }
        (
            beta.mul_add(control_analytical - control_mean, mc_mean),
            residual.max(0.0),
        )
    };

    let std_dev = adjusted_var.sqrt();
    let stderr = std_dev / (num_samples as f64).sqrt();
    let margin = 1.96 * stderr;
    let estimate = Estimate::new(
        adjusted_mean,
        stderr,
        (adjusted_mean - margin, adjusted_mean + margin),
        num_samples,
    )
    .with_std_dev(std_dev);
    estimate.validate()?;
    Ok(estimate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_control_variate_adjustment() {
        // Sample moments of [10, 12, 11, 13, 10.5] and
        // [9.8, 12.2, 10.9, 13.1, 10.4], using n-1 in NumPy.
        // The residual variance subtracts two nearly equal quantities.
        let result = apply_control_variate(11.3, 1.45, 11.28, 1.817, 1.62, 11.0, 5)
            .expect("valid sample moments");
        assert!((result.mean - 11.050357732526143).abs() < 1e-14);
        assert!((result.stderr - 0.03358918504040447).abs() < 1e-14);
    }

    #[test]
    /// Pins the covariance convention this module's control-variate maths
    /// depends on, now sourced from `core::math::stats` rather than a local copy.
    fn test_covariance() {
        let x = vec![1.0, 2.0, 3.0, 4.0, 5.0];
        let y = vec![2.0, 4.0, 6.0, 8.0, 10.0];

        let cov = finstack_quant_core::math::stats::covariance(&x, &y)
            .expect("finite aligned samples")
            .expect("at least 2 samples");

        // Perfect positive correlation: y = 2x
        // Var(x) = 2.5, Var(y) = 10, Cov(x,y) = 5
        assert!(cov > 0.0);
        assert!((cov - 5.0).abs() < 0.1);
    }

    #[test]
    /// Sample covariance is undefined for fewer than two aligned observations.
    fn covariance_returns_none_for_single_sample() {
        assert_eq!(
            finstack_quant_core::math::stats::covariance(&[1.0], &[2.0])
                .expect("valid singleton inputs"),
            None
        );
    }

    #[test]
    fn control_variate_rejects_missing_or_impossible_moments() {
        for n in [0, 1] {
            assert!(apply_control_variate(10.0, 1.0, 9.5, 0.5, 0.2, 9.0, n).is_err());
        }
        for (var_x, var_y, cov) in [
            (f64::NAN, 1.0, 0.0),
            (1.0, -1.0, 0.0),
            (1.0, 0.0, 0.1),
            (1e-20, 1e-20, 2e-20),
            (1.0, 1.0, f64::INFINITY),
        ] {
            assert!(apply_control_variate(1.0, var_x, 1.0, var_y, cov, 1.0, 100).is_err());
        }
    }

    #[test]
    fn control_variate_preserves_small_units_and_constant_controls() {
        // Unit control coefficient in three systems of units. Absolute
        // tolerances retain 14 digits relative to each input scale.
        for (mean, variance, control, cov, adjusted_mean, se, tol) in [
            (3e-100, 2e-200, 1e-100, 1e-200, 2e-100, 1e-101, 1e-114),
            (3., 2., 1., 1., 2., 0.1, 1e-14),
            (3e100, 2e200, 1e100, 1e200, 2e100, 1e99, 1e86),
        ] {
            let adjusted =
                apply_control_variate(mean, variance, control, cov, cov, 0.0, 100).unwrap();
            assert!((adjusted.mean - adjusted_mean).abs() < tol);
            assert!((adjusted.stderr - se).abs() < tol);
        }
        let fixed = apply_control_variate(1.0, 0.0, 2.0, 0.0, 0.0, 3.0, 100).unwrap();
        assert_eq!(fixed.mean, 1.0);
        assert_eq!(fixed.ci_95, (1.0, 1.0));
    }

    #[test]
    fn online_covariance_constant_control_leaves_variance_unreduced() {
        use finstack_quant_core::math::stats::OnlineCovariance;

        let mut const_ctrl = OnlineCovariance::new();
        for &(x, y) in &[(1.0, 5.0), (3.0, 5.0), (5.0, 5.0)] {
            const_ctrl.update(x, y).unwrap();
        }
        assert_eq!(const_ctrl.get_optimal_beta().unwrap(), None);
        let adj = apply_control_variate(
            const_ctrl.get_mean_x().unwrap().unwrap(),
            const_ctrl.get_variance_x().unwrap().unwrap(),
            const_ctrl.get_mean_y().unwrap().unwrap(),
            const_ctrl.get_variance_y().unwrap().unwrap(),
            const_ctrl.get_covariance().unwrap().unwrap(),
            5.0,
            3,
        )
        .unwrap();
        assert_eq!(adj.mean, 3.0);
    }
}
