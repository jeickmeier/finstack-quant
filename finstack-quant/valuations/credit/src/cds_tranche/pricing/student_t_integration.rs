//! Checked common-scale integration for bounded Student-t tranche expectations.

use super::pricer::{CdsTranchePricer, INTEGRATION_MAX_EVALS, StudentTScaleRules};
use finstack_quant_core::math::integration::gauss_legendre_adaptive_components;
use finstack_quant_core::math::special_functions::{norm_cdf, norm_pdf};
use finstack_quant_core::math::summation::NeumaierAccumulator;
use finstack_quant_core::{Error, InputError, Result};
use finstack_quant_models::correlation::{
    CopulaSpec, FactorPairIntegrand, student_t_mixing_quadrature,
};

const NORMAL_LIMIT: i32 = 10;
// Every conditional tranche payoff is bounded by one original pool notional.
const OMITTED_NORMAL_MASS: f64 = 1.524e-23;
// A subnormal normal-density-weighted payoff discarded on [-10,10]
// contributes less than this amount over the entire normalized scale law.
const SUBNORMAL_ALLOWANCE: f64 = 20.0 * f64::MIN_POSITIVE;

struct ScaleEstimate {
    value: [f64; 2],
    inner_error: [f64; 2],
}

impl CdsTranchePricer {
    pub(super) fn integrate_student_t(
        &self,
        prepared: &[finstack_quant_models::correlation::PreparedMarginal],
        correlation: f64,
        payoff: &FactorPairIntegrand<'_>,
    ) -> Result<(f64, f64)> {
        if !(0.0..=1.0).contains(&correlation) {
            return Err(Error::Validation(
                "Student-t tranche correlation must be in [0, 1]".into(),
            ));
        }
        let CopulaSpec::StudentT {
            degrees_of_freedom: df,
        } = self.copula_spec
        else {
            return Err(Error::Internal(
                "Student-t integration requires a Student-t pricer".into(),
            ));
        };
        let rules = self
            .student_t_rules
            .get_or_init(|| {
                Ok(StudentTScaleRules {
                    coarse: student_t_mixing_quadrature(df, 32)?,
                    fine: student_t_mixing_quadrature(df, 64)?,
                })
            })
            .as_ref()
            .map_err(Clone::clone)?;
        let mut marginals: Vec<_> = prepared
            .iter()
            .map(|m| (m.get_threshold(), m.get_probability()))
            .collect();
        marginals.sort_unstable_by(|(a, p), (b, q)| a.total_cmp(b).then_with(|| p.total_cmp(q)));
        marginals.dedup();
        let initial = self.remaining_factors();
        let mut remaining = initial;
        let tolerance = self.integration_tolerance();
        for &(threshold, pd) in &marginals {
            check_marginal(threshold, pd, rules, &mut remaining, tolerance)?;
        }
        let thresholds: Vec<_> = marginals.iter().map(|&(threshold, _)| threshold).collect();
        let coarse = integrate_scale(
            self,
            &rules.coarse,
            &thresholds,
            correlation,
            payoff,
            &mut remaining,
        )?;
        let fine = integrate_scale(
            self,
            &rules.fine,
            &thresholds,
            correlation,
            payoff,
            &mut remaining,
        )?;
        for i in 0..2 {
            let order_difference = (coarse.value[i] - fine.value[i]).abs();
            let allowance = order_difference
                + coarse.inner_error[i]
                + 2.0 * fine.inner_error[i]
                + OMITTED_NORMAL_MASS
                + SUBNORMAL_ALLOWANCE;
            self.record_estimate(allowance);
            if order_difference > tolerance * 0.5 || allowance > tolerance {
                let reason = format!(
                    "Student-t tranche mixing quadrature unresolved for component {i}: orders 32 and 64 give {:.12e} and {:.12e}, order gap {order_difference:.3e} (limit {:.3e}), combined allowance {allowance:.3e} (limit {:.3e} of pool notional)",
                    coarse.value[i],
                    fine.value[i],
                    tolerance * 0.5,
                    tolerance,
                );
                return Err(InputError::SolverConvergenceFailed {
                    iterations: INTEGRATION_MAX_EVALS - remaining,
                    residual: allowance,
                    last_x: rules.fine.last().map_or(f64::NAN, |&(w, _)| w),
                    reason,
                }
                .into());
            }
        }
        self.charge_work(initial - remaining, 0)?;
        Ok((fine.value[0], fine.value[1]))
    }
}

// The unconditional latent normal at fixed W is standard normal for every rho.
// Recover the smaller tail directly to retain precision for PDs close to one.
fn check_marginal(
    threshold: f64,
    pd: f64,
    rules: &StudentTScaleRules,
    remaining: &mut usize,
    tolerance: f64,
) -> Result<()> {
    if threshold.is_nan()
        || !(0.0..=1.0).contains(&pd)
        || (pd > 0.0 && pd < 1.0 && !threshold.is_finite())
    {
        return Err(Error::Validation(
            "invalid Student-t tranche marginal".into(),
        ));
    }
    let tail = if threshold > 0.0 { 1.0 - pd } else { pd };
    for rule in [&rules.coarse, &rules.fine] {
        *remaining = remaining.checked_sub(rule.len()).ok_or_else(|| {
            Error::Internal("Student-t marginal checks exhausted the evaluation budget".into())
        })?;
        let mut sum = NeumaierAccumulator::new();
        for &(w, weight) in rule {
            sum.add(weight * norm_cdf(-threshold.abs() * w.sqrt())?)?;
        }
        let recovered = sum.get_total()?;
        if (recovered - tail).abs() > tolerance {
            let reason = format!(
                "Student-t tranche marginal quadrature unresolved at PD {pd:.12e}: order {} recovered tail {recovered:.12e}, expected {tail:.12e}, tolerance {tolerance:.3e}",
                rule.len(),
            );
            return Err(InputError::SolverConvergenceFailed {
                iterations: INTEGRATION_MAX_EVALS - *remaining,
                residual: (recovered - tail).abs(),
                last_x: rule.last().map_or(f64::NAN, |&(w, _)| w),
                reason,
            }
            .into());
        }
    }
    Ok(())
}

fn integrate_scale(
    pricer: &CdsTranchePricer,
    rule: &[(f64, f64)],
    thresholds: &[f64],
    correlation: f64,
    payoff: &FactorPairIntegrand<'_>,
    remaining: &mut usize,
) -> Result<ScaleEstimate> {
    let mut value = [NeumaierAccumulator::new(); 2];
    let mut errors = [NeumaierAccumulator::new(); 2];
    let loading = correlation.sqrt();
    let residual = (1.0 - correlation).sqrt();
    for &(w, weight) in rule {
        if correlation == 0.0 {
            *remaining = remaining.checked_sub(1).ok_or_else(|| {
                Error::Internal(
                    "Student-t tranche integration exhausted the evaluation budget".into(),
                )
            })?;
            let (a, b) = payoff(&[0.0, w])?;
            value[0].add(weight * a)?;
            value[1].add(weight * b)?;
            continue;
        }

        let mut knots: Vec<_> = (-NORMAL_LIMIT..=NORMAL_LIMIT).map(f64::from).collect();
        for &threshold in thresholds {
            if threshold.is_infinite() {
                // A literal PD endpoint has no finite normal transition.
                continue;
            }
            let center = threshold * w.sqrt();
            for offset in [-8.0 * residual, 0.0, 8.0 * residual] {
                let knot = (center + offset) / loading;
                if knot.abs() < f64::from(NORMAL_LIMIT) {
                    knots.push(knot);
                }
            }
        }
        knots.sort_unstable_by(f64::total_cmp);
        knots.dedup();
        for pair in knots.windows(2) {
            let width_fraction = (pair[1] - pair[0]) / (2.0 * f64::from(NORMAL_LIMIT));
            let estimate = gauss_legendre_adaptive_components(
                |z| {
                    let (loss, recovery) = payoff(&[z, w])?;
                    let density = norm_pdf(z)?;
                    Ok([loss * density, recovery * density]
                        .map(|value| if value.is_subnormal() { 0.0 } else { value }))
                },
                pair[0],
                pair[1],
                8,
                pricer.integration_tolerance() * width_fraction / 8.0,
                pricer.integration_depth(),
                *remaining,
            )?;
            *remaining -= estimate.evaluations;
            for i in 0..2 {
                value[i].add(estimate.values[i] * weight)?;
                errors[i].add(estimate.errors[i] * weight)?;
            }
        }
    }
    Ok(ScaleEstimate {
        value: [value[0].get_total()?, value[1].get_total()?],
        inner_error: [errors[0].get_total()?, errors[1].get_total()?],
    })
}

#[cfg(test)]
mod tests {
    use super::super::pool::PoolPayoff;
    use super::*;

    // With two equal names at zero recovery the upper half of the
    // capital structure takes a loss only on the second default.
    const SECOND_TO_DEFAULT: PoolPayoff = PoolPayoff::Band {
        attach_pct: 50.0,
        width_pct: 50.0,
    };

    #[test]
    fn nonlinear_joint_default_at_the_median_matches_the_elliptical_sign_law() {
        let spec = CopulaSpec::student_t(4.0).expect("valid df");
        let pricer = CdsTranchePricer::with_copula(spec).expect("pricer");
        let rho = 0.30_f64;
        let pair = pricer
            .integrate_student_t(
                &[pricer.copula_spec.prepare_marginal(0.5).unwrap()],
                rho,
                &|state| {
                    let p = pricer
                        .copula()
                        .conditional_default_prob(0.5, state, rho)
                        .expect("valid copula inputs");
                    let joint =
                        pricer.conditional_pool_expectation(2, SECOND_TO_DEFAULT, p, 1.0)?;
                    Ok((joint, p))
                },
            )
            .expect("zero-threshold payoffs are independent of the mixing scale");
        // Elliptical sign law at correlation 0.30 and median marginals.
        let joint = 0.298_493_342_010_339_17;
        assert!((pair.0 - joint).abs() < 1e-10);
        assert!((pair.1 - 0.5).abs() < 1e-10);
    }

    #[test]
    fn low_pd_mixing_error_is_reported_on_a_nonlinear_claim() {
        let spec = CopulaSpec::student_t(4.0).expect("valid df");
        let pricer = CdsTranchePricer::with_copula(spec.clone()).expect("pricer");
        let threshold = spec.prepare_marginal(0.001).expect("valid PD");
        // The second-to-default loss fraction of two equal names has expectation
        // 0.00017037016940365038 from the independent bivariate-t CDF.
        let err = pricer
            .integrate_student_t(&[threshold], 0.30, &|state| {
                let p = pricer
                    .copula()
                    .conditional_default_prob_prepared(threshold, state, 0.30)
                    .expect("valid copula inputs");
                let joint = pricer.conditional_pool_expectation(2, SECOND_TO_DEFAULT, p, 1.0)?;
                Ok((joint, 0.0))
            })
            .expect_err("32 and 64 nodes disagree beyond the tranche budget");
        assert!(err.to_string().contains("quadrature unresolved"), "{err}");
    }
    #[test]
    fn fixed_payoff_agreement_cannot_hide_an_unresolved_marginal() {
        let spec = CopulaSpec::student_t(4.0).expect("valid df");
        let threshold = spec.prepare_marginal(1e-6).expect("PD");
        let pricer = CdsTranchePricer::with_copula(spec).expect("pricer");
        let err = pricer
            .integrate_student_t(&[threshold], 0.3, &|_| Ok((0.0, 0.0)))
            .expect_err("even identical payoff estimates require a qualified marginal");
        assert!(
            err.to_string().contains("marginal quadrature unresolved"),
            "{err}"
        );
    }

    #[test]
    fn qualified_marginals_do_not_admit_an_unresolved_joint_default() {
        let spec = CopulaSpec::student_t(14.0).expect("valid df");
        let threshold = spec.prepare_marginal(0.14).expect("PD");
        let pricer = CdsTranchePricer::with_copula(spec).expect("pricer");
        // At zero normal loading the two names still share W. The marginal
        // residual is 9.40e-11, but the joint-default order gap (9.33e-11)
        // exceeds the half budget allocated to the outer comparison.
        for swap in [false, true] {
            let err = pricer
                .integrate_student_t(&[threshold], 0.0, &|state| {
                    let p = pricer
                        .copula()
                        .conditional_default_prob_prepared(threshold, state, 0.0)
                        .expect("valid copula inputs");
                    let joint =
                        pricer.conditional_pool_expectation(2, SECOND_TO_DEFAULT, p, 1.0)?;
                    Ok(if swap { (0.0, joint) } else { (joint, 0.0) })
                })
                .expect_err("both payoff components need agreement");
            assert!(
                matches!(err, Error::Input(InputError::SolverConvergenceFailed { ref reason, .. })
                if reason.contains("mixing quadrature unresolved")),
                "{err}"
            );
        }
    }
}
