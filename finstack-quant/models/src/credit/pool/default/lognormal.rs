//! Compensated one-month lognormal intensity. Persistence is product-owned.
use super::super::{MonthlyControls, MonthlyEstimate};
use super::traits::StochasticDefault;
use finstack_quant_core::math::{
    elementary,
    integration::gauss_legendre_adaptive_components,
    probability::hazard_to_pd,
    special_functions::{norm_cdf, norm_pdf},
};
use finstack_quant_core::{Error, Result, validation};

#[derive(Debug, Clone)]
pub(crate) struct LognormalIntensity {
    base_hazard: f64,
    log_loading: f64,
}

impl LognormalIntensity {
    pub(crate) fn new(base_hazard: f64, log_loading: f64) -> Result<Self> {
        validation::validate_f64_non_negative(base_hazard, "base_hazard")?;
        validation::validate_f64_finite(log_loading, "log_loading")?;
        Ok(Self {
            base_hazard,
            log_loading,
        })
    }

    fn log_shock(&self, z: f64) -> f64 {
        -self.log_loading * (z + 0.5 * self.log_loading)
    }

    fn integrated_hazard(&self, z: f64) -> f64 {
        if self.base_hazard == 0.0 {
            return 0.0;
        }
        let log_shock = self.log_shock(z);
        let baseline = self.base_hazard / 12.0;
        let scale = elementary::exp(log_shock);
        if baseline.is_normal() && scale.is_normal() {
            baseline * scale
        } else {
            elementary::exp(elementary::log(self.base_hazard) - elementary::log(12.0) + log_shock)
        }
    }

    fn monthly(&self, z: f64) -> Result<f64> {
        hazard_to_pd(self.integrated_hazard(z))
    }
}

impl StochasticDefault for LognormalIntensity {
    fn conditional_mdr(&self, _seasoning: u32, factors: &[f64]) -> Result<f64> {
        self.monthly(super::traits::factor(factors)?)
    }

    fn expected_mdr(
        &self,
        _seasoning: u32,
        controls: Option<MonthlyControls>,
    ) -> Result<MonthlyEstimate> {
        if self.base_hazard == 0.0 || self.log_loading == 0.0 {
            return Ok(MonthlyEstimate::exact(self.monthly(0.0)?));
        }
        let c = controls.ok_or_else(|| {
            Error::Validation(
                "stochastic intensity expectation requires integration controls".into(),
            )
        })?;
        let omitted_mass = c.omitted_mass()?;
        let crossing = (elementary::log(self.base_hazard) - elementary::log(12.0))
            / self.log_loading
            - 0.5 * self.log_loading;
        let mut knots = vec![-c.cutoff, 0.0, c.cutoff];
        if crossing.abs() < c.cutoff && crossing != 0.0 {
            knots.insert(if crossing < 0.0 { 1 } else { 2 }, crossing);
        }
        // Below unit integrated hazard on the entire retained interval,
        // isolate the linear term analytically. h(z)φ(z) = h₀φ(z+b).
        // The shifted mean must lie inside the cutoff so that the normal
        // mass is well resolved. The adaptive integral of q−h retains
        // the nonlinear survival correction without quadrature error on
        // the much larger leading term of a rare event.
        let b = self.log_loading;
        let linear = if b.abs() <= c.cutoff && self.integrated_hazard(-c.cutoff.copysign(b)) <= 1.0
        {
            Some((self.base_hazard / 12.0) * (norm_cdf(c.cutoff + b)? - norm_cdf(b - c.cutoff)?))
        } else {
            None
        };
        let mut result = MonthlyEstimate {
            omitted_mass,
            ..MonthlyEstimate::exact(linear.unwrap_or(0.0))
        };
        for pair in knots.windows(2) {
            let report = gauss_legendre_adaptive_components(
                |z| {
                    let h = self.integrated_hazard(z);
                    let value = if linear.is_none() {
                        hazard_to_pd(h)?
                    } else if h < 1e-3 {
                        // Alternating expansion of 1−exp(−h)−h. The first
                        // discarded term is bounded by h⁷/5040.
                        -h * h
                            * (0.5
                                - h * (1.0 / 6.0
                                    - h * (1.0 / 24.0 - h * (1.0 / 120.0 - h / 720.0))))
                    } else {
                        hazard_to_pd(h)? - h
                    };
                    Ok([value * norm_pdf(z)?])
                },
                pair[0],
                pair[1],
                c.order,
                c.tolerance / (knots.len() - 1) as f64,
                c.max_depth,
                c.max_evaluations - result.evaluations,
            )?;
            result.rate += report.values[0];
            result.estimator += report.errors[0];
            result.evaluations += report.evaluations;
        }
        validation::validate_f64_unit_interval(result.rate, "integrated MDR")?;
        if result.estimator > c.tolerance {
            return Err(Error::Validation("unresolved intensity expectation".into()));
        }
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTROLS: MonthlyControls = MonthlyControls {
        cutoff: 10.0,
        tail_budget: 1e-20,
        order: 16,
        tolerance: 1e-15,
        max_depth: 20,
        max_evaluations: 10_000,
    };

    #[test]
    fn integrated_intensity_requires_a_sufficient_shared_budget() {
        let model = LognormalIntensity::new(0.9, 2.0).unwrap();
        assert!(model.expected_mdr(0, None).is_err());
        for controls in [
            MonthlyControls {
                cutoff: 2.0,
                ..CONTROLS
            },
            MonthlyControls {
                max_evaluations: 50,
                ..CONTROLS
            },
        ] {
            assert!(model.expected_mdr(0, Some(controls)).is_err());
        }
        let estimate = model.expected_mdr(0, Some(CONTROLS)).unwrap();
        // Credit 07 Simpson example, cross-checked offline at step .005 on [-10,10].
        assert!((estimate.rate - 0.049348777233732224).abs() < 1e-14);
        assert!(estimate.omitted_mass > 0.0 && estimate.omitted_mass <= CONTROLS.tail_budget);
        assert!(estimate.evaluations > 0 && estimate.evaluations <= CONTROLS.max_evaluations);
        assert!(estimate.estimator <= CONTROLS.tolerance);
        let large = LognormalIntensity::new(0.12, 1e200).unwrap();
        assert_eq!(
            large.conditional_mdr(1, &[-5e199]).unwrap(),
            0.009950166250831947
        );
        assert!(large.conditional_mdr(1, &[]).is_err());
    }

    #[test]
    fn production_credit_audit_intensity_has_no_implicit_seasoning() {
        let model = LognormalIntensity::new(0.12, 0.0).expect("valid intensity");
        let expected = 0.009950166250831947;
        for month in [0, 1, 12, 24, 60] {
            assert!(
                (model.conditional_mdr(month, &[0.0]).unwrap() - expected).abs() < 1e-14,
                "base intensity must apply at month {month}"
            );
            assert!((model.expected_mdr(month, None).unwrap().rate - expected).abs() < 1e-14);
        }
    }

    #[test]
    fn test_conditional_mdr_at_zero_factor() {
        let model = LognormalIntensity::new(0.02, 0.15).expect("valid intensity");
        let mdr = model.conditional_mdr(12, &[0.0]).unwrap();

        // At Z=0 the compensated shock is exp(−½β²σ²), so the intensity is
        // base_hazard × exp(−½β²σ²) (the shock has unit MEAN, not unit mode).
        let expected = 0.0016466644988798551;
        assert!(
            (mdr - expected).abs() < 1e-6,
            "MDR {} should equal expected {}",
            mdr,
            expected
        );
    }

    /// Offline compensated lognormal shocks and monthly survival complements
    /// at six Gauss-Hermite abscissae. Check model outputs before aggregation.
    #[test]
    fn compensated_shocks_match_the_unit_mean_law() {
        let model = LognormalIntensity::new(0.05, 0.32).unwrap();
        for (z, log_shock, mdr) in [
            (
                -3.3242574335521193,
                1.0125623787366782,
                0.011403833122929474,
            ),
            (
                -1.8891758777537109,
                0.5533362808811875,
                0.007219832933216078,
            ),
            (
                -0.6167065901925942,
                0.14614610886163015,
                0.004810746433722823,
            ),
            (
                0.6167065901925942,
                -0.24854610886163014,
                0.003244449935938139,
            ),
            (
                1.8891758777537109,
                -0.6557362808811875,
                0.0021604118939902634,
            ),
            (
                3.3242574335521193,
                -1.114962378736678,
                0.0013654320137599849,
            ),
        ] {
            assert!((model.log_shock(z) - log_shock).abs() < 1e-14);
            assert!((model.conditional_mdr(0, &[z]).unwrap() - mdr).abs() < 1e-14);
        }
        assert!(
            (model.expected_mdr(0, Some(CONTROLS)).unwrap().rate - 0.004157066485819709).abs()
                < 1e-14
        );
    }

    #[test]
    fn test_negative_factor_increases_mdr() {
        let model = LognormalIntensity::new(0.02, 0.15).expect("valid intensity");
        let mdr_neg = model.conditional_mdr(12, &[-2.0]).unwrap();
        let mdr_zero = model.conditional_mdr(12, &[0.0]).unwrap();
        let mdr_pos = model.conditional_mdr(12, &[2.0]).unwrap();

        // Canonical convention: low latent factor = stress.
        // Negative factor increases intensity -> higher MDR
        // Positive factor decreases intensity -> lower MDR
        assert!(mdr_neg > mdr_zero, "Negative factor should increase MDR");
        assert!(mdr_pos < mdr_zero, "Positive factor should decrease MDR");
    }

    #[test]
    fn monthly_hazard_preserves_rare_defaults_and_rejects_invalid_shocks() {
        // At annual intensity 1.2e-19, the monthly probability differs
        // from 1e-20 by less than a binary64 rounding unit.
        let model = LognormalIntensity::new(1.2e-19, 0.5).unwrap();
        assert!(
            (model
                .expected_mdr(
                    0,
                    Some(MonthlyControls {
                        tolerance: 1e-34,
                        ..CONTROLS
                    })
                )
                .unwrap()
                .rate
                - 1e-20)
                .abs()
                < 2e-36
        );
        assert!((model.conditional_mdr(0, &[-0.25]).unwrap() - 1e-20).abs() < 2e-36);
        assert!(model.conditional_mdr(0, &[f64::NAN]).is_err());
    }

    #[test]
    fn test_intensity_calculation() {
        let model = LognormalIntensity::new(0.02, 1.0).expect("valid intensity");

        // At Z=0: intensity = base × exp(−½β²σ²) (compensated shock)
        assert!((model.conditional_mdr(0, &[0.0]).unwrap() - 0.001010373661310927).abs() < 1e-16);
        assert!((model.conditional_mdr(0, &[-1.0]).unwrap() - 0.002744096848790925).abs() < 1e-16);
    }
}
