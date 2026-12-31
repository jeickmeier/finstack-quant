//! Open-node factor integration for bounded finite-pool expectations.

use super::pricer::CdsTranchePricer;
use finstack_quant_core::math::{
    integration::gauss_legendre_adaptive_components,
    special_functions::{norm_cdf, norm_pdf},
    summation::NeumaierAccumulator,
};
use finstack_quant_core::{Error, Result};
use finstack_quant_models::correlation::{CopulaSpec, FactorPairIntegrand, PreparedMarginal};

const LIMIT: f64 = 10.0;
// The two-sided omitted mass is <1.524e−23 for each normal axis. A
// portfolio-bounded integral loses at most 20*MIN_POSITIVE when a weighted
// subnormal sample cannot be carried into a checked quadrature panel.
type Pair = (f64, f64);

fn charge(remaining: &mut usize) -> Result<()> {
    *remaining = remaining
        .checked_sub(1)
        .ok_or_else(|| Error::Validation("tranche factor evaluation budget exhausted".into()))?;
    Ok(())
}

fn checked(value: Pair, z: f64) -> Result<Pair> {
    if !(value.0.is_finite() && value.1.is_finite()) {
        return Err(Error::Validation(format!(
            "non-finite tranche integrand at conditioning value {z}"
        )));
    }
    Ok(value)
}

fn knots(lower: f64, upper: f64) -> Vec<f64> {
    let mut nodes = vec![lower];
    nodes.extend((-9..=9).map(f64::from).filter(|&z| z > lower && z < upper));
    nodes.push(upper);
    nodes
}

// A bounded discontinuous payoff can have a jump just inside a panel and
// agree at every open quadrature node. Where the factor law supplies no
// thresholds, bracket two distinct constant levels using interior points.
// A third level means this is not an isolated step.
fn step_split(
    mut left: f64,
    mut right: f64,
    f: &mut impl FnMut(f64, &mut usize) -> Result<Pair>,
    remaining: &mut usize,
) -> Result<Option<f64>> {
    let mut sample = |z| {
        charge(remaining)?;
        checked(f(z, remaining)?, z)
    };
    left = left.next_up();
    right = right.next_down();
    let low = sample(left)?;
    let high = sample(right)?;
    if low == high {
        return Ok(None);
    }
    while right - left > 1e-14 {
        let mid = left.midpoint(right);
        let value = sample(mid)?;
        if value == low {
            left = mid;
        } else if value == high {
            right = mid;
        } else {
            return Ok(None);
        }
    }
    Ok(Some(left.midpoint(right)))
}

fn normal_axis(
    pricer: &CdsTranchePricer,
    mut nodes: Vec<f64>,
    tolerance: f64,
    remaining: &mut usize,
    unspecified_barriers: bool,
    smooth_upper: bool,
    mut f: impl FnMut(f64, &mut usize) -> Result<Pair>,
) -> Result<Pair> {
    if unspecified_barriers {
        let mut breaks = Vec::new();
        for pair in nodes.windows(2) {
            if let Some(split) = step_split(pair[0], pair[1], &mut f, remaining)? {
                breaks.push(split);
            }
        }
        nodes.extend(breaks);
    }
    nodes.sort_unstable_by(f64::total_cmp);
    nodes.dedup();
    let mut sums = [NeumaierAccumulator::new(); 2];
    let mut errors = [NeumaierAccumulator::new(); 2];
    for pair in nodes.windows(2) {
        let share = tolerance * (pair[1] - pair[0]) / (2.0 * LIMIT);
        let budget = *remaining;
        let estimate = gauss_legendre_adaptive_components(
            |z| {
                charge(remaining)?;
                // The conditional residual at unit loading vanishes as
                // sqrt(upper−η). On the final clipping interval substitute
                // η=upper−width*t² and include its Jacobian.
                let (factor, jacobian) =
                    if smooth_upper && pair[1].to_bits() == nodes[nodes.len() - 1].to_bits() {
                        let t = (pair[1] - z) / (pair[1] - pair[0]);
                        (pair[1] - (pair[1] - z) * t, 2.0 * t)
                    } else {
                        (z, 1.0)
                    };
                let (a, b) = checked(f(factor, remaining)?, factor)?;
                let density = norm_pdf(factor)? * jacobian;
                Ok([a * density, b * density].map(|v| if v.is_subnormal() { 0.0 } else { v }))
            },
            pair[0],
            pair[1],
            8,
            share,
            pricer.integration_depth(),
            budget,
        )?;
        for i in 0..2 {
            sums[i].add(estimate.values[i])?;
            errors[i].add(estimate.errors[i])?;
        }
    }
    for error in errors {
        let value = error.get_total()?;
        pricer.record_estimate(value);
        if value > tolerance {
            return Err(Error::Validation(
                "tranche normal integration exceeded the estimator budget".into(),
            ));
        }
    }
    Ok((sums[0].get_total()?, sums[1].get_total()?))
}

// At unit loading, on the probability interval (p[i−1],p[i]] the same
// obligors default as at p[i] because the event comparison is inclusive.
// Using the already inverted threshold avoids another inverse-CDF call.
fn common_uniform(
    marginals: &[PreparedMarginal],
    remaining: &mut usize,
    mut payoff: impl FnMut(f64) -> Result<Pair>,
) -> Result<Pair> {
    let mut levels: Vec<_> = marginals
        .iter()
        .copied()
        .filter(|m| m.get_probability() > 0.0 && m.get_probability() < 1.0)
        .collect();
    levels.sort_unstable_by(|a, b| a.get_probability().total_cmp(&b.get_probability()));
    levels.dedup_by_key(|m| m.get_probability().to_bits());
    let mut sums = [NeumaierAccumulator::new(); 2];
    let mut previous = 0.0;
    let mut last = None;
    let mut add = |z, p| -> Result<()> {
        charge(remaining)?;
        let (a, b) = checked(payoff(z)?, z)?;
        sums[0].add((p - previous) * a)?;
        sums[1].add((p - previous) * b)?;
        previous = p;
        Ok(())
    };
    for m in levels {
        let threshold = m.get_threshold();
        if last.is_some_and(|t| t >= threshold) {
            return Err(Error::Validation(
                "unresolved common default thresholds".into(),
            ));
        }
        add(threshold, m.get_probability())?;
        last = Some(threshold);
    }
    add(last.map_or(0.0, f64::next_up), 1.0)?;
    Ok((sums[0].get_total()?, sums[1].get_total()?))
}

fn gaussian(
    pricer: &CdsTranchePricer,
    marginals: &[PreparedMarginal],
    loading: f64,
    residual: f64,
    tolerance: f64,
    remaining: &mut usize,
    payoff: impl Fn(f64) -> Result<Pair>,
) -> Result<Pair> {
    if !marginals.is_empty() {
        if loading == 0.0 {
            charge(remaining)?;
            return checked(payoff(0.0)?, 0.0);
        }
        if residual == 0.0 {
            return common_uniform(marginals, remaining, payoff);
        }
    }
    let mut nodes = knots(-LIMIT, LIMIT);
    for m in marginals {
        let threshold = m.get_threshold();
        if m.get_probability() == 0.0 || m.get_probability() >= 1.0 {
            continue;
        }
        let mut previous = f64::NEG_INFINITY;
        for offset in [-8.0 * residual, 0.0, 8.0 * residual] {
            let x = (threshold + offset) / loading;
            if x.abs() < LIMIT {
                if x <= previous {
                    return Err(Error::Validation(
                        "unresolved conditional normal transition".into(),
                    ));
                }
                nodes.push(x);
                previous = x;
            }
        }
    }
    normal_axis(
        pricer,
        nodes,
        tolerance,
        remaining,
        marginals.is_empty(),
        false,
        |z, _| payoff(z),
    )
}

impl CdsTranchePricer {
    pub(super) fn integrate_factors(
        &self,
        marginals: &[PreparedMarginal],
        correlation: f64,
        f: &dyn Fn(&[f64]) -> Result<f64>,
    ) -> Result<f64> {
        self.integrate_factors_pair(marginals, correlation, &|state| Ok((f(state)?, 0.0)))
            .map(|pair| pair.0)
    }

    pub(super) fn integrate_factors_pair(
        &self,
        marginals: &[PreparedMarginal],
        correlation: f64,
        f: &FactorPairIntegrand<'_>,
    ) -> Result<Pair> {
        let prepared = self.copula_spec.prepare(correlation)?;
        let loading = correlation.sqrt();
        let residual = (1.0 - correlation).sqrt();
        let initial = self.remaining_factors();
        let mut remaining = initial;
        let normal_budget = self.integration_tolerance() * 0.25;
        let nested_budget = normal_budget * 0.5;
        let result = match self.copula_spec {
            CopulaSpec::Gaussian => gaussian(
                self,
                marginals,
                loading,
                residual,
                normal_budget,
                &mut remaining,
                |z| f(&[z]),
            ),
            CopulaSpec::StudentT { .. } if correlation >= 1.0 && !marginals.is_empty() => {
                common_uniform(marginals, &mut remaining, |z| f(&[z, 1.0]))
            }
            CopulaSpec::StudentT { .. } => self.integrate_student_t(marginals, correlation, f),
            CopulaSpec::TwoFactorGaussian { .. } | CopulaSpec::RandomFactorLoading { .. }
                if marginals.is_empty() =>
            {
                // An opaque callback on two coordinates need not be a
                // function of the portfolio loading alone. Keep both axes.
                normal_axis(
                    self,
                    knots(-LIMIT, LIMIT),
                    nested_budget,
                    &mut remaining,
                    false,
                    false,
                    |eta, remaining| {
                        normal_axis(
                            self,
                            knots(-LIMIT, LIMIT),
                            nested_budget,
                            remaining,
                            false,
                            false,
                            |z, _| f(&[z, eta]),
                        )
                    },
                )
            }
            CopulaSpec::TwoFactorGaussian { sector_share } => {
                // Both coordinates are common to the whole pool. Rotate to
                // the sole direction along which its conditional PD varies.
                let global = (1.0 - sector_share).sqrt();
                let sector = sector_share.sqrt();
                gaussian(
                    self,
                    marginals,
                    loading,
                    residual,
                    normal_budget,
                    &mut remaining,
                    |z| f(&[global * z, sector * z]),
                )
            }
            CopulaSpec::RandomFactorLoading {
                loading_volatility: sigma,
            } => {
                let Some(mu) = prepared.get_loading_location() else {
                    let result = gaussian(
                        self,
                        marginals,
                        loading,
                        residual,
                        normal_budget,
                        &mut remaining,
                        |z| f(&[z, 0.0]),
                    )?;
                    self.charge_work(initial - remaining, 0)?;
                    return Ok(result);
                };
                // The tails outside the clipping boundaries are atoms of
                // the loading, including the part outside the normal cutoff.
                let lower = -mu / sigma;
                let upper = (1.0 - mu) / sigma;
                if lower >= upper {
                    return Err(Error::Validation(
                        "unresolved random loading support".into(),
                    ));
                }
                let mut sums = [NeumaierAccumulator::new(); 2];
                let low_mass = norm_cdf(lower)?;
                if low_mass > 0.0 {
                    charge(&mut remaining)?;
                    let (a, b) = checked(f(&[0.0, lower - 1.0])?, lower)?;
                    sums[0].add(low_mass * a)?;
                    sums[1].add(low_mass * b)?;
                }
                let high_mass = norm_cdf(-upper)?;
                if high_mass > 0.0 {
                    let (a, b) =
                        common_uniform(marginals, &mut remaining, |z| f(&[z, upper + 1.0]))?;
                    sums[0].add(high_mass * a)?;
                    sums[1].add(high_mass * b)?;
                }
                let left = lower.max(-LIMIT);
                let right = upper.min(LIMIT);
                if left < right {
                    let (a, b) = normal_axis(
                        self,
                        knots(left, right),
                        nested_budget,
                        &mut remaining,
                        false,
                        upper <= LIMIT,
                        |eta, remaining| {
                            let beta = sigma.mul_add(eta, mu);
                            let complement = (-sigma).mul_add(eta, 1.0 - mu);
                            if beta <= 0.0 || complement <= 0.0 {
                                return Err(Error::Validation(
                                    "unresolved random loading interior".into(),
                                ));
                            }
                            gaussian(
                                self,
                                marginals,
                                beta,
                                (complement * (1.0 + beta)).sqrt(),
                                nested_budget,
                                remaining,
                                |z| f(&[z, eta]),
                            )
                        },
                    )?;
                    sums[0].add(a)?;
                    sums[1].add(b)?;
                }
                Ok((sums[0].get_total()?, sums[1].get_total()?))
            }
        }?;
        self.charge_work(initial - remaining, 0)?;
        Ok(result)
    }
}
#[cfg(test)]
mod tests {
    use super::super::pricer::{INTEGRATION_MAX_DEPTH, INTEGRATION_MAX_EVALS};
    use super::*;
    use finstack_quant_core::InputError;
    use std::cell::Cell;

    #[test]
    fn two_name_cap_matches_independent_normal_sign_laws() {
        use super::super::pricer::PoolExposure;
        // Two names at median PD, zero recovery and a one-name cap.
        // Independent bivariate normal quadrant formula at rho=.3.
        // For clipped random loading, separately integrate that formula
        // under beta=1−u² by composite Simpson (4096 subintervals, 2048
        // cross-check). Both atoms enter with exact normal tail mass.
        // Bisection of the second moment gave location .510926352096454.
        for (law, expected) in [
            (CopulaSpec::Gaussian, 0.3507533289948304),
            (
                CopulaSpec::TwoFactorGaussian { sector_share: 0.4 },
                0.3507533289948304,
            ),
            (
                CopulaSpec::RandomFactorLoading {
                    loading_volatility: 0.2,
                },
                0.34960798150796557,
            ),
        ] {
            let pricer = CdsTranchePricer::with_copula(law).unwrap();
            let result = pricer
                .homogeneous_capped_expectation(0.5, 2, 0.5, 0.0, 0.3, PoolExposure::Loss)
                .unwrap();
            assert!((result - expected).abs() < 1e-10, "{result}");
        }
    }

    #[test]
    fn gaussian_pair_matches_normal_mass_and_second_moment() {
        let pricer = CdsTranchePricer::gaussian();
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
        let pricer = CdsTranchePricer::gaussian();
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
        let pricer = CdsTranchePricer::gaussian();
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
        let result = CdsTranchePricer::gaussian().integrate_factors_pair(&[], 0.3, &|_| {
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
                    CdsTranchePricer::gaussian().integrate_factors_pair(&[], 0.3, &|_| Ok(pair));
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
            // Symmetry and the real characteristic function at frequency 1.
            assert!(pair.0.abs() < 1e-10);
            assert!((pair.1 - 0.606_530_659_712_633_4).abs() < 1e-10);
            assert_eq!(pair.0.to_bits(), first.to_bits());
            assert_eq!(pair.1.to_bits(), second.to_bits());
        }
    }

    #[test]
    fn production_credit_audit_non_finite_integrands_fail() {
        assert!(
            CdsTranchePricer::gaussian()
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

    #[test]
    fn open_legendre_integrates_polynomials_up_to_degree_14() {
        // Exact integrals of x^deg over [-1, 1] for deg = 0..=14.
        const EXACT_MONOMIAL_INTEGRALS: [f64; 15] = [
            2.0,
            0.0,
            0.666_666_666_666_666_6,
            0.0,
            0.4,
            0.0,
            0.285_714_285_714_285_7,
            0.0,
            0.222_222_222_222_222_2,
            0.0,
            0.181_818_181_818_181_82,
            0.0,
            0.153_846_153_846_153_85,
            0.0,
            0.133_333_333_333_333_33,
        ];
        for (deg, &exact) in EXACT_MONOMIAL_INTEGRALS.iter().enumerate() {
            let deg_i32 = deg as i32;
            let est = gauss_legendre_adaptive_components(
                |x| Ok([x.powi(deg_i32)]),
                -1.0,
                1.0,
                8,
                1e-14,
                INTEGRATION_MAX_DEPTH,
                INTEGRATION_MAX_EVALS,
            )
            .expect("open Gauss–Legendre")
            .values;
            assert!(
                (est[0] - exact).abs() < 1e-14,
                "deg {deg}: got {}, expected {exact}",
                est[0]
            );
        }
    }

    #[test]
    fn gaussian_quadrature_detects_step_near_panel_boundary() {
        let pricer = CdsTranchePricer::gaussian();

        // Resolvable localized step near panel boundary:
        // 1e-4 * P(Z <= -2.999) from the complementary error function.
        let expected_small = 1.354_336_533_727_106_2e-7;
        let small_loss = |z: f64| if z <= -2.999 { 1e-4 } else { 0.0 };
        let scalar_small = pricer
            .integrate_factors(&[], 0.3, &|factors| Ok(small_loss(factors[0])))
            .expect("resolvable scalar step integral");
        assert!(
            (scalar_small - expected_small).abs() < 1e-10,
            "scalar small step mismatch: got {scalar_small}, expected {expected_small}"
        );
        let (pair_small, pair_small_mass) = pricer
            .integrate_factors_pair(&[], 0.3, &|factors| Ok((small_loss(factors[0]), 1.0)))
            .expect("resolvable paired step integral");
        assert!(
            (pair_small - expected_small).abs() < 1e-10,
            "paired small step mismatch: got {pair_small}, expected {expected_small}"
        );
        assert!((pair_small_mass - 1.0).abs() < 1e-10);

        // Large step without barrier hint: must never silently omit the jump.
        // 0.03 * P(Z <= -2.999) from the complementary error function.
        let expected_large = 4.063_009_601_181_318e-5;
        let large_loss = |z: f64| if z <= -2.999 { 0.03 } else { 0.0 };
        match pricer.integrate_factors(&[], 0.3, &|factors| Ok(large_loss(factors[0]))) {
            Ok(val) => assert!(
                (val - expected_large).abs() < 1e-10,
                "scalar large step silently inaccurate: got {val}, expected {expected_large}"
            ),
            Err(Error::Input(InputError::SolverConvergenceFailed { .. })) => {}
            Err(other) => panic!("unexpected scalar error: {other:?}"),
        }
        match pricer.integrate_factors_pair(&[], 0.3, &|factors| Ok((large_loss(factors[0]), 1.0)))
        {
            Ok((val, mass)) => {
                assert!(
                    (val - expected_large).abs() < 1e-10,
                    "paired large step silently inaccurate: got {val}, expected {expected_large}"
                );
                assert!((mass - 1.0).abs() < 1e-10);
            }
            Err(Error::Input(InputError::SolverConvergenceFailed { .. })) => {}
            Err(other) => panic!("unexpected paired error: {other:?}"),
        }

        // Exact barrier splitting at rho = 1.0 resolves the 0.03 jump directly.
        let marginal = CopulaSpec::Gaussian
            .prepare_marginal(0.001_354_336_533_727_106_2)
            .expect("marginal");
        let barrier = marginal.get_threshold();
        let barrier_loss = |z: f64| if z <= barrier { 0.03 } else { 0.0 };
        let scalar_split = pricer
            .integrate_factors(&[marginal], 1.0, &|factors| Ok(barrier_loss(factors[0])))
            .expect("split scalar step integral");
        assert!(
            (scalar_split - expected_large).abs() < 1e-12,
            "split scalar step mismatch: got {scalar_split}, expected {expected_large}"
        );
        let (pair_split, pair_split_mass) = pricer
            .integrate_factors_pair(&[marginal], 1.0, &|factors| {
                Ok((barrier_loss(factors[0]), 1.0))
            })
            .expect("split paired step integral");
        assert!(
            (pair_split - expected_large).abs() < 1e-12,
            "split paired step mismatch: got {pair_split}, expected {expected_large}"
        );
        assert!((pair_split_mass - 1.0).abs() < 1e-12);
    }
}
