//! Adaptive conditioning-factor integration for bounded pool expectations.

use super::pricer::{
    CdsTranchePricer, INTEGRATION_MAX_DEPTH, INTEGRATION_MAX_EVALS, INTEGRATION_TOLERANCE,
};
use finstack_quant_core::math::integration::{adaptive_simpson, adaptive_simpson_pair};
use finstack_quant_core::math::special_functions::{norm_pdf, norm_pdf_unchecked};
use finstack_quant_core::{Error, Result};
use finstack_quant_models::correlation::{CopulaSpec, FactorPairIntegrand};

/// The omitted two-sided normal mass is below 1.524e-23. Every capped pool
/// integrand is bounded by one portfolio notional, so this is also a loss bound.
const NORMAL_LIMIT: f64 = 10.0;

// The estimated Simpson error can understate a Gaussian cap error when
// opposite curvatures cancel on a panel. Reserve half the existing
// quadrature share for estimator uncertainty. Keep the unit panels so
// subnormal tails remain representable at the initial mesh.
const GAUSSIAN_QUADRATURE_BUDGET: f64 = INTEGRATION_TOLERANCE * 0.25;

/// Reject a non-finite tranche integrand with its conditioning value.
fn finite_integrand(value: f64, x: f64) -> Result<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(Error::Validation(format!(
            "non-finite tranche integrand at conditioning value {x}"
        )))
    }
}

/// Partition the conditioning axis before refinement so an initially broad
/// interval cannot skip a localized transition. Each leaf receives a share
/// of the global budget and its own evaluation limit; the core integrator
/// fails if it cannot meet either.
fn integrate_interval(
    f: &dyn Fn(f64) -> Result<f64>,
    lower: f64,
    upper: f64,
    tolerance: f64,
) -> Result<f64> {
    let intervals = (upper - lower).ceil().max(1.0) as usize;
    let step = (upper - lower) / intervals as f64;
    let mut result = 0.0;
    for i in 0..intervals {
        let left = lower + i as f64 * step;
        let right = lower + (i + 1) as f64 * step;
        result += adaptive_simpson(
            |x| finite_integrand(f(x)?, x),
            left,
            right,
            tolerance / intervals as f64,
            INTEGRATION_MAX_DEPTH,
            INTEGRATION_MAX_EVALS,
        )?;
    }
    Ok(result)
}

fn integrate_normal(f: &dyn Fn(f64) -> Result<f64>, tolerance: f64) -> Result<f64> {
    integrate_interval(
        &|z| Ok(f(z)? * norm_pdf(z)?),
        -NORMAL_LIMIT,
        NORMAL_LIMIT,
        tolerance,
    )
}

/// Integrate two Gaussian expectations on shared nodes while preserving each
/// component's scalar error budget and the first callback error. Both
/// components are portfolio fractions, so they share one budget value.
fn integrate_normal_pair(
    f: &dyn Fn(f64) -> Result<(f64, f64)>,
    tolerance: f64,
) -> Result<(f64, f64)> {
    let lower = -NORMAL_LIMIT;
    let upper = NORMAL_LIMIT;
    let intervals = (upper - lower).ceil().max(1.0) as usize;
    let step = (upper - lower) / intervals as f64;
    let share = tolerance / intervals as f64;
    let mut result = (0.0, 0.0);
    for i in 0..intervals {
        let left = lower + i as f64 * step;
        let right = lower + (i + 1) as f64 * step;
        let (first, second) = adaptive_simpson_pair(
            |z| {
                let (first, second) = f(z)?;
                let density = norm_pdf_unchecked(z);
                Ok((
                    finite_integrand(first, z)? * density,
                    finite_integrand(second, z)? * density,
                ))
            },
            left,
            right,
            [share, share],
            INTEGRATION_MAX_DEPTH,
            INTEGRATION_MAX_EVALS,
        )?;
        result.0 += first;
        result.1 += second;
    }
    Ok(result)
}

impl CdsTranchePricer {
    /// Integrate a bounded expectation over every copula conditioning factor.
    /// Nested quadrature and omitted factor tails consume separate shares of
    /// `INTEGRATION_TOLERANCE`. Conditional convolution discretization error
    /// is separate from this quadrature budget.
    pub(super) fn integrate_factors(
        &self,
        marginals: &[finstack_quant_models::correlation::PreparedMarginal],
        correlation: f64,
        f: &dyn Fn(&[f64]) -> Result<f64>,
    ) -> Result<f64> {
        let tolerance = INTEGRATION_TOLERANCE;
        match self.copula_spec {
            CopulaSpec::Gaussian => integrate_normal(&|z| f(&[z]), GAUSSIAN_QUADRATURE_BUDGET),
            CopulaSpec::StudentT { .. } => self
                .integrate_student_t(marginals, correlation, &|state| Ok((f(state)?, 0.0)))
                .map(|pair| pair.0),
            CopulaSpec::RandomFactorLoading { .. } | CopulaSpec::TwoFactorGaussian { .. } => {
                integrate_normal(
                    &|second| integrate_normal(&|z| f(&[z, second]), tolerance / 8.0),
                    tolerance / 8.0,
                )
            }
        }
    }

    /// Integrate a two-valued bounded expectation over the copula factors.
    ///
    /// Gaussian adaptive integration and Student-t product-Gauss pricing each
    /// accumulate both components on shared nodes. RFL and multifactor paths
    /// retain their established separate nested integrals.
    pub(super) fn integrate_factors_pair(
        &self,
        marginals: &[finstack_quant_models::correlation::PreparedMarginal],
        correlation: f64,
        f: &FactorPairIntegrand<'_>,
    ) -> Result<(f64, f64)> {
        match self.copula_spec {
            CopulaSpec::Gaussian => integrate_normal_pair(&|z| f(&[z]), GAUSSIAN_QUADRATURE_BUDGET),
            CopulaSpec::StudentT { .. } => self.integrate_student_t(marginals, correlation, f),
            CopulaSpec::RandomFactorLoading { .. } | CopulaSpec::TwoFactorGaussian { .. } => Ok((
                self.integrate_factors(marginals, correlation, &|factors| {
                    f(factors).map(|pair| pair.0)
                })?,
                self.integrate_factors(marginals, correlation, &|factors| {
                    f(factors).map(|pair| pair.1)
                })?,
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn gaussian_pair_matches_normal_mass_and_second_moment() {
        let pricer = CdsTranchePricer::new();
        for swapped in [false, true] {
            let (first, second) = pricer
                .integrate_factors_pair(&[], 0.3, &|factors| {
                    let square = factors[0] * factors[0];
                    Ok(if swapped {
                        (square, 1.0)
                    } else {
                        (1.0, square)
                    })
                })
                .expect("Gaussian moments");
            assert!((first - 1.0).abs() < 2e-10);
            assert!((second - 1.0).abs() < 2e-10);
        }
    }

    #[test]
    fn gaussian_pair_preserves_small_localized_component() {
        let pricer = CdsTranchePricer::new();
        let boundary = 0.123_456_7;
        let amplitude = 1e-4;
        // E[1e-4 1{Z >= 0.1234567}] from the complementary error function.
        let expected = 4.508_727_301_581_668e-5;
        for swapped in [false, true] {
            let (first, second) = pricer
                .integrate_factors_pair(&[], 0.3, &|factors| {
                    let small = if factors[0] >= boundary {
                        amplitude
                    } else {
                        0.0
                    };
                    Ok(if swapped { (small, 1.0) } else { (1.0, small) })
                })
                .expect("localized Gaussian integral");
            let (mass, small) = if swapped {
                (second, first)
            } else {
                (first, second)
            };
            assert!((mass - 1.0).abs() < 2e-10);
            assert!((small - expected).abs() < 2e-10);
        }
    }

    #[test]
    fn gaussian_pair_shares_conditional_evaluations() {
        let pricer = CdsTranchePricer::new();
        let paired_calls = Cell::new(0);
        let paired = pricer
            .integrate_factors_pair(&[], 0.3, &|factors| {
                paired_calls.set(paired_calls.get() + 1);
                let value = factors[0] * factors[0];
                Ok((value, value))
            })
            .expect("pair");
        let scalar_calls = Cell::new(0);
        for component in [paired.0, paired.1] {
            let scalar = pricer
                .integrate_factors(&[], 0.3, &|factors| {
                    scalar_calls.set(scalar_calls.get() + 1);
                    Ok(factors[0] * factors[0])
                })
                .expect("scalar");
            assert!((component - scalar).abs() < 2e-10);
        }
        assert!(paired_calls.get() < scalar_calls.get());
    }

    #[test]
    fn gaussian_pair_preserves_first_callback_error() {
        let calls = Cell::new(0);
        let result = CdsTranchePricer::new().integrate_factors_pair(&[], 0.3, &|_| {
            let call = calls.get();
            calls.set(call + 1);
            Err(Error::Validation(if call == 0 {
                "first domain failure".into()
            } else {
                "later domain failure".into()
            }))
        });
        assert_eq!(calls.get(), 1);
        assert!(
            matches!(result, Err(Error::Validation(message)) if message == "first domain failure")
        );
    }

    #[test]
    fn gaussian_pair_rejects_nonfinite_value_in_either_component() {
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            for pair in [(value, 1.0), (1.0, value)] {
                let result =
                    CdsTranchePricer::new().integrate_factors_pair(&[], 0.3, &|_| Ok(pair));
                assert!(
                    matches!(result, Err(Error::Validation(message)) if message.starts_with("non-finite tranche integrand"))
                );
            }
        }
    }

    #[test]
    fn other_gaussian_family_pairs_keep_scalar_results_bitwise() {
        for spec in [
            CopulaSpec::RandomFactorLoading {
                loading_volatility: 0.2,
            },
            CopulaSpec::TwoFactorGaussian { sector_share: 0.4 },
        ] {
            let pricer = CdsTranchePricer::with_copula(spec).expect("copula");
            let pair = pricer
                .integrate_factors_pair(&[], 0.3, &|factors| {
                    Ok((factors[0].sin(), factors[1].cos()))
                })
                .expect("pair");
            let first = pricer
                .integrate_factors(&[], 0.3, &|factors| Ok(factors[0].sin()))
                .expect("first scalar");
            let second = pricer
                .integrate_factors(&[], 0.3, &|factors| Ok(factors[1].cos()))
                .expect("second scalar");
            assert_eq!(pair.0.to_bits(), first.to_bits());
            assert_eq!(pair.1.to_bits(), second.to_bits());
        }
    }

    #[test]
    fn production_credit_audit_non_finite_integrands_fail() {
        assert!(
            CdsTranchePricer::new()
                .integrate_factors(&[], 0.3, &|_| Ok(f64::NAN))
                .is_err()
        );
    }

    #[test]
    fn production_credit_audit_all_factor_measures_preserve_mass() {
        for spec in [
            CopulaSpec::Gaussian,
            CopulaSpec::StudentT {
                degrees_of_freedom: 4.0,
            },
            CopulaSpec::RandomFactorLoading {
                loading_volatility: 0.2,
            },
            CopulaSpec::TwoFactorGaussian { sector_share: 0.4 },
        ] {
            let pricer = CdsTranchePricer::with_copula(spec.clone()).expect("copula");
            let mass = pricer
                .integrate_factors(&[], 0.3, &|_| Ok(1.0))
                .expect("mass");
            assert!((mass - 1.0).abs() < 1e-8, "{spec:?}: mass={mass}");
        }
    }

    #[test]
    fn student_t_checks_both_scale_orders_using_open_normal_panels() {
        let pricer = CdsTranchePricer::with_copula(CopulaSpec::student_t(6.0).expect("valid df"))
            .expect("copula");
        let evals = std::cell::Cell::new(0usize);
        let mass = pricer
            .integrate_factors(&[], 0.3, &|_| {
                evals.set(evals.get() + 1);
                Ok(1.0)
            })
            .expect("mass");
        assert!((mass - 1.0).abs() < 1e-8, "mass={mass}");
        let n = evals.get();
        assert!(
            n >= (32 + 64) * 20 * 24,
            "both scale rules must cover every normal panel, got {n}"
        );
    }

    #[test]
    fn student_t_pair_matches_two_scalar_integrals() {
        let pricer = CdsTranchePricer::with_copula(CopulaSpec::student_t(6.0).expect("valid df"))
            .expect("copula");
        let (first, second) = pricer
            .integrate_factors_pair(&[], 0.3, &|factors| {
                let z = factors[0];
                Ok((z * z, 1.0))
            })
            .expect("pair");
        let scalar_first = pricer
            .integrate_factors(&[], 0.3, &|factors| Ok(factors[0] * factors[0]))
            .expect("first");
        let scalar_second = pricer
            .integrate_factors(&[], 0.3, &|_| Ok(1.0))
            .expect("second");
        assert!((first - scalar_first).abs() < 1e-12);
        assert!((second - scalar_second).abs() < 1e-12);
    }
}
