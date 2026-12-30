//! Beta sampling from independent unit-scale Gamma draws.

use crate::math::random::Pcg64Rng;
use crate::math::summation::neumaier_sum;
use crate::{Error, Result};

const GAMMA_MAX_ATTEMPTS: usize = 100_000;

#[derive(Clone, Copy)]
enum DrawKind {
    Uniform,
    StandardNormal,
}

/// Draw a dimensionless Beta variate from independent unit-scale Gamma proposals.
///
/// # Arguments
///
/// * `rng` - Deterministic [`Pcg64Rng`] supplying uniform draws in `[0, 1)` and standard normal draws.
/// * `alpha` - Finite, strictly positive first shape parameter.
/// * `beta` - Finite, strictly positive second shape parameter.
///
/// # Returns
///
/// A finite sample in `[0, 1]`. For both shapes exactly one, returns one uniform.
/// Other shapes can produce rounded endpoints.
///
/// # Errors
///
/// Invalid shapes fail before consuming randomness. Malformed draws, an
/// unresolved Gamma ratio, or exhaustion of 100,000 proposals for either
/// shape return a computation error. Draws consumed before an error stay consumed.
///
/// # References
///
/// Marsaglia and Tsang (2000), *A Simple Method for Generating Gamma Variables*.
/// Devroye (1986), *Non-Uniform Random Variate Generation*, chapter IX.
pub fn sample_beta(rng: &mut Pcg64Rng, alpha: f64, beta: f64) -> Result<f64> {
    sample_beta_with(alpha, beta, &mut |kind| match kind {
        DrawKind::Uniform => Ok(rng.uniform()),
        DrawKind::StandardNormal => rng.normal(0.0, 1.0),
    })
}

fn sample_beta_with(
    alpha: f64,
    beta: f64,
    draw: &mut impl FnMut(DrawKind) -> Result<f64>,
) -> Result<f64> {
    for shape in [alpha, beta] {
        validate_shape(shape)?;
    }
    if alpha.to_bits() == 1.0_f64.to_bits() && beta.to_bits() == 1.0_f64.to_bits() {
        return uniform(draw, "Beta(1,1)");
    }
    let x = draw_gamma(draw, alpha, GAMMA_MAX_ATTEMPTS)?;
    let y = draw_gamma(draw, beta, GAMMA_MAX_ATTEMPTS)?;
    gamma_ratio(x, y)
}

fn validate_shape(shape: f64) -> Result<()> {
    if shape.is_finite() && shape > 0.0 {
        Ok(())
    } else {
        Err(Error::Validation(format!(
            "Beta shape must be finite and positive, got {shape}"
        )))
    }
}

fn uniform(draw: &mut impl FnMut(DrawKind) -> Result<f64>, stage: &str) -> Result<f64> {
    let u = draw(DrawKind::Uniform)?;
    if (0.0..1.0).contains(&u) {
        Ok(u)
    } else {
        Err(Error::Internal(format!(
            "{stage}: expected a uniform in [0, 1), got {u}"
        )))
    }
}

/// Store the proposal components so common scales cancel before restoring the ratio.
#[derive(Debug, Clone, Copy)]
struct GammaDraw {
    d: f64,
    t: f64,
    base: f64,
    boost: Option<Boost>,
}

#[derive(Debug, Clone, Copy)]
struct Boost {
    uniform: f64,
    shape: f64,
}

fn draw_gamma(
    draw: &mut impl FnMut(DrawKind) -> Result<f64>,
    shape: f64,
    attempts: usize,
) -> Result<GammaDraw> {
    let boost = if shape < 1.0 {
        Some(Boost {
            uniform: uniform(draw, "Gamma augmentation")?,
            shape,
        })
    } else {
        None
    };
    let base_shape = if boost.is_some() { shape + 1.0 } else { shape };
    let d = base_shape - 1.0 / 3.0;
    let c = (1.0 / d.sqrt()) / 3.0;
    for attempt in 1..=attempts {
        let x = draw(DrawKind::StandardNormal).map_err(|err| {
            Error::Internal(format!(
                "Gamma normal draw for shape {shape}, proposal {attempt}: {err}"
            ))
        })?;
        if !x.is_finite() {
            return Err(Error::Internal(format!(
                "Gamma normal draw for shape {shape}, proposal {attempt} must be finite, got {x}"
            )));
        }
        let t = c * x;
        let base = c.mul_add(x, 1.0);
        if base <= 0.0 {
            continue;
        }
        let u = uniform(draw, "Gamma rejection test")?;
        // Outside |x| < 3 the squeeze cannot accept. The restricted power
        // stays bounded even for a generator returning extreme finite normals.
        if u == 0.0
            || (x.abs() < 3.0 && 1.0 - u > 0.0331 * x.powi(4))
            || u.ln() < log_acceptance(d, t, base)?
        {
            return Ok(GammaDraw { d, t, base, boost });
        }
    }
    Err(Error::Internal(format!(
        "Gamma({shape}) rejection sampler exceeded {attempts} attempts"
    )))
}

/// MT's exact log threshold d * (3 log(1+t) - 3t + 1.5t² - t³).
fn log_acceptance(d: f64, t: f64, base: f64) -> Result<f64> {
    let result = if t.abs() <= 0.5 {
        // After all terms through cubic cancel, the remaining series starts
        // at -3t^4/4. Scaling by d first preserves tiny t at large shapes.
        let mut power = 1.0;
        let terms = (4..68).map(|k| {
            let term = power / f64::from(k);
            power *= -t;
            term
        });
        let h = -3.0 * neumaier_sum(terms)?;
        (((d * t) * t) * t) * t * h
    } else {
        let polynomial = t * t.mul_add(1.5 - t, -3.0);
        d * 3.0_f64.mul_add(base.ln(), polynomial)
    };
    if result.is_finite() && result <= 0.0 {
        Ok(result)
    } else {
        Err(Error::Internal(format!(
            "unresolved Gamma acceptance for scale {d}, displacement {t}"
        )))
    }
}

/// Log of a positive ratio, with a relative difference for neighbouring operands.
fn log_ratio(x: f64, y: f64) -> f64 {
    if x * 0.5 <= y && y * 0.5 <= x {
        ((x - y) / y).ln_1p()
    } else {
        let ratio = x / y;
        if ratio.is_normal() {
            ratio.ln()
        } else {
            x.ln() - y.ln()
        }
    }
}

fn gamma_ratio(x: GammaDraw, y: GammaDraw) -> Result<f64> {
    let zero = |draw: GammaDraw| draw.boost.is_some_and(|b| b.uniform == 0.0);
    match (zero(x), zero(y)) {
        (true, true) => {
            return Err(Error::Internal(
                "Beta ratio has two exact-zero Gamma draws".into(),
            ));
        }
        (true, false) => return Ok(0.0),
        (false, true) => return Ok(1.0),
        (false, false) => {}
    }
    let boost = match (x.boost, y.boost) {
        (Some(a), Some(b)) => boost_difference(a, b)?,
        (Some(a), None) => a.uniform.ln() / a.shape,
        (None, Some(b)) => -b.uniform.ln() / b.shape,
        (None, None) => 0.0,
    };
    // A restored boost can exceed the binary64 range. Both base terms
    // are bounded logs of finite operands, so its sign determines the result.
    if boost.is_infinite() {
        return Ok(if boost.is_sign_positive() { 1.0 } else { 0.0 });
    }
    let local = if x.t.abs() <= 0.5 && y.t.abs() <= 0.5 {
        ((x.t - y.t) / (1.0 + y.t)).ln_1p()
    } else {
        log_ratio(x.base, y.base)
    };
    let delta = neumaier_sum([log_ratio(x.d, y.d), 3.0 * local, boost])?;
    crate::math::special_functions::logistic(delta)
}

/// Difference of log(U)/shape terms, expressed over the smaller shape.
/// Common enormous boosts cancel before division.
fn boost_difference(a: Boost, b: Boost) -> Result<f64> {
    if a.shape > b.shape {
        return Ok(-boost_difference(b, a)?);
    }
    let log_u_ratio = log_ratio(a.uniform, b.uniform);
    if a.shape.to_bits() == b.shape.to_bits() {
        return Ok(log_u_ratio / a.shape);
    }
    let (coefficient, log_b, direct) = if a.shape >= 0.5 * b.shape {
        ((b.shape - a.shape) / b.shape, b.uniform.ln(), log_u_ratio)
    } else {
        (-a.shape / b.shape, b.uniform.ln(), a.uniform.ln())
    };
    let numerator = coefficient.mul_add(log_b, direct);
    // When the two terms nearly cancel, their transcendental and division
    // rounding can hide the sign. Error if the small shape amplifies it.
    let uncertainty = (coefficient * log_b).abs().max(direct.abs()) * (8.0 * f64::EPSILON);
    if numerator.abs() <= uncertainty && uncertainty / a.shape > 8.0 * f64::EPSILON {
        return Err(Error::Internal(
            "Beta log ratio is unresolved after boost cancellation".into(),
        ));
    }
    Ok(numerator / a.shape)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::math::stats::{mean, mean_var, quantile};
    #[derive(Clone, Copy)]
    enum Draw {
        Normal(f64),
        Uniform(f64),
    }

    struct Script(std::collections::VecDeque<Draw>);

    impl Script {
        fn next(&mut self, kind: DrawKind) -> Result<f64> {
            match (kind, self.0.pop_front()) {
                (DrawKind::StandardNormal, Some(Draw::Normal(x))) => Ok(x),
                (DrawKind::Uniform, Some(Draw::Uniform(u))) => Ok(u),
                (DrawKind::StandardNormal, _) => panic!("unexpected normal request"),
                (DrawKind::Uniform, _) => panic!("unexpected uniform request"),
            }
        }
    }

    fn scripted(alpha: f64, beta: f64, draws: &[Draw]) -> Result<f64> {
        let mut script = Script(draws.iter().copied().collect());
        let result = sample_beta_with(alpha, beta, &mut |kind| script.next(kind));
        assert!(
            script.0.is_empty(),
            "sampler did not consume the expected sequence"
        );
        result
    }

    #[test]
    fn rejects_malformed_draws_at_each_stage_and_checks_shapes_before_drawing() {
        use Draw::{Normal, Uniform};
        assert!(scripted(1.0, f64::NAN, &[]).is_err());
        for bad in [1.0, -0.01, f64::INFINITY, f64::NAN] {
            assert!(scripted(1.0, 1.0, &[Uniform(bad)]).is_err());
            assert!(scripted(0.5, 2.0, &[Uniform(bad)]).is_err());
            assert!(scripted(2.0, 2.0, &[Normal(0.0), Uniform(bad)]).is_err());
        }
        assert!(scripted(2.0, 2.0, &[Normal(f64::NAN)]).is_err());
        assert_eq!(scripted(1.0, 1.0, &[Uniform(0.0)]).unwrap(), 0.0);
    }

    #[test]
    fn valid_zero_boosts_consume_both_base_draws() {
        use Draw::{Normal, Uniform};
        for (u, v, expected) in [
            (0.0, 0.5, Some(0.0)),
            (0.5, 0.0, Some(1.0)),
            (0.0, 0.0, None),
        ] {
            let draws = [
                Uniform(u),
                Normal(0.0),
                Uniform(0.0),
                Uniform(v),
                Normal(0.0),
                Uniform(0.0),
            ];
            let result = scripted(0.5, 0.5, &draws);
            match expected {
                Some(value) => assert_eq!(result.unwrap(), value),
                None => assert!(
                    matches!(result, Err(Error::Internal(message)) if message.contains("two exact-zero Gamma draws"))
                ),
            }
        }
    }

    #[test]
    fn extreme_shapes_preserve_scale_and_boost_differences() {
        use Draw::{Normal, Uniform};
        let draws = [Normal(0.0), Uniform(0.5), Normal(0.0), Uniform(0.5)];
        assert_eq!(scripted(1e308, 1e308, &draws).unwrap(), 0.5);
        assert!(
            (scripted(1e308, 5e307, &draws).unwrap() - 0.6666666666666666).abs() < f64::EPSILON
        );

        // Choose the first accepted cubic proposal twice the second. Even
        // identical unrepresentably large log-boosts must cancel exactly.
        let x = 0.6366739456509265;
        for shape in [9.332636185032189e-302, f64::from_bits(1)] {
            let draws = [
                Uniform(0.5),
                Normal(x),
                Uniform(0.0),
                Uniform(0.5),
                Normal(0.0),
                Uniform(0.0),
            ];
            assert!((scripted(shape, shape, &draws).unwrap() - 0.6666666666666666).abs() < 3e-16);
        }
    }

    #[test]
    fn logistic_restores_subnormal_tail_and_last_bit_below_one() {
        let base = GammaDraw {
            d: 1.0,
            t: 0.0,
            base: 1.0,
            boost: None,
        };
        // Offline logistic tails for log boosts −37, −710, −745, −746.
        for (shape, low, high, tol) in [
            (
                0.02702702702702703,
                8.533047625744066e-17,
                0.9999999999999999,
                8.533047625744066e-31,
            ),
            (0.0014084507042253522, 4.47628622567513e-309, 1.0, 8.9e-322),
            (0.0013422818791946308, f64::from_bits(1), 1.0, 0.0),
            (0.0013404825737265416, 0.0, 1.0, 0.0),
        ] {
            let boosted = GammaDraw {
                boost: Some(Boost {
                    uniform: 0.36787944117144233,
                    shape,
                }),
                ..base
            };
            let small = gamma_ratio(boosted, base).unwrap();
            let large = gamma_ratio(base, boosted).unwrap();
            assert!((small - low).abs() <= tol);
            assert_eq!(large, high);
        }
    }

    #[test]
    fn positive_fused_base_survives_rounded_minus_one() {
        use Draw::{Normal, Uniform};
        // Binary64 normal just inside the positive proposal region.
        // The ordinary product rounds to -1. Decimal fusion retains the residue.
        let x = -2.4494897427831783;
        let mut script = Script([Normal(x), Uniform(0.0)].into());
        let draw = draw_gamma(&mut |kind| script.next(kind), 1.0, 1).unwrap();
        assert_eq!(draw.t, -1.0);
        assert_eq!(draw.base, 4.1092801686417236e-17);
        assert!(script.0.is_empty());
    }

    #[test]
    fn small_displacement_rejection_is_resolved_before_retrying() {
        use Draw::{Normal, Uniform};
        let x = 1e16;
        let d = 1e64_f64;
        let t = 3.3333333333333335e-17;
        assert!((log_acceptance(d, t, 1.0).unwrap() + 0.00925925925925926).abs() < 1e-16);
        let mut script = Script([Normal(x), Uniform(0.999), Normal(0.0), Uniform(0.1)].into());
        let g = draw_gamma(&mut |kind| script.next(kind), d, 2).unwrap();
        assert_eq!(g.t, 0.0);
        assert!(script.0.is_empty());
        // Independent 50-digit Marsaglia-Tsang log thresholds on
        // both sides of the small-displacement expansion boundary.
        for (t, base, expected) in [
            (-0.5000000001, 0.4999999999, -0.07944154175483593),
            (-0.5, 0.5, -0.07944154167983593),
            (0.5, 1.5, -0.03360467567550685),
            (0.5000000001, 1.5000000001, -0.033604675700506854),
        ] {
            assert!((log_acceptance(1.0, t, base).unwrap() - expected).abs() < 5e-16);
        }
    }

    #[test]
    fn beta_two_one_cdf_across_seeds() {
        use crate::math::random::Pcg64Rng;
        const N: usize = 8192;
        for seed in [41, 735, 2019] {
            let mut rng = Pcg64Rng::new(seed, 0);
            let mut draws: Vec<_> = (0..N)
                .map(|_| sample_beta(&mut rng, 2.0, 1.0).unwrap())
                .collect();
            // Offline Beta(2,1) binomial count limits at six standard
            // errors. Interior R-7 ranks bracket each x without computing
            // either the CDF or sampling error during the test.
            for (x, lower, upper) in [
                (0.1, 0.0033573434257111465, 0.016420461482114516),
                (0.45, 0.17586375289952386, 0.2290929068489806),
                (0.9, 0.7840922964229032, 0.8359785130020755),
            ] {
                assert!(
                    quantile(&mut draws, lower).unwrap().expect("nonempty") <= x,
                    "seed={seed}, x={x}"
                );
                assert!(
                    quantile(&mut draws, upper).unwrap().expect("nonempty") > x,
                    "seed={seed}, x={x}"
                );
            }
        }
    }

    #[test]
    fn beta_extreme_shapes_match_independent_cdf_bands() -> Result<()> {
        // F(x)=x^a for Beta(a,1). Offline 80-digit Decimal CDFs, with
        // six binomial standard errors and one rank for R-7 interpolation.
        // The small shape exercises boosts through the subnormal range.
        for (a, cases) in [
            (
                0.0078125,
                [
                    (2.938735877055719e-39, 0.47650146484375, 0.52349853515625),
                    (
                        7.458340731200207e-155,
                        0.05109233394665796,
                        0.07390766605334204,
                    ),
                    (
                        5.562684646268003e-309,
                        0.0009212549885245403,
                        0.00689124501147546,
                    ),
                ],
            ),
            (
                1e6,
                [
                    (0.999999, 0.3452137716684531, 0.39054474277367984),
                    (0.999995, 0.0028421019373551784, 0.010633623612190675),
                    (0.9999993068530597, 0.4765014648, 0.5234985352),
                ],
            ),
        ] {
            for seed in [41, 735, 2019] {
                let mut rng = Pcg64Rng::new(seed, 0);
                let mut draws = (0..16384)
                    .map(|_| sample_beta(&mut rng, a, 1.0))
                    .collect::<Result<Vec<_>>>()?;
                for (x, lower, upper) in cases {
                    let lo = quantile(&mut draws, lower)?.expect("nonempty sample");
                    let hi = quantile(&mut draws, upper)?.expect("nonempty sample");
                    assert!(lo <= x && x < hi, "a={a}, seed={seed}, x={x}");
                }
            }
        }
        Ok(())
    }

    #[test]
    fn beta_failure_preserves_the_actual_rng_position() {
        // Independent NumPy PCG64 XSL-RR stream 0, seed 42. Bad shapes
        // consume nothing. For the second draw request, the shape ratio
        // equals log(U1)/log(U5) to binary64 precision. Both Gamma proposals
        // pass the squeeze, but their boost difference is unresolved.
        let mut invalid = Pcg64Rng::new(42, 0);
        assert!(sample_beta(&mut invalid, 2., f64::NAN).is_err());
        assert_eq!(invalid.uniform(), 0.24615760998905478);
        let mut cancelled = Pcg64Rng::new(42, 0);
        let error = sample_beta(
            &mut cancelled,
            1.0850455109331654e-12,
            9.149102456265916e-13,
        )
        .expect_err("unresolved boost ratio");
        assert_eq!(error.kind(), crate::ErrorKind::Computation);
        assert_eq!(cancelled.uniform(), 0.698504815130556);
    }

    #[test]
    fn gamma_rejection_loop_has_a_hard_limit() {
        let error = draw_gamma(
            &mut |kind| {
                Ok(match kind {
                    DrawKind::Uniform => 0.5,
                    DrawKind::StandardNormal => -10.0,
                })
            },
            1.0,
            3,
        )
        .expect_err("deterministic rejection must terminate");
        assert!(error.to_string().contains("attempt"));
    }

    #[test]
    fn test_sample_beta() {
        use crate::math::random::Pcg64Rng;

        let mut rng = Pcg64Rng::new(42, 0);

        // Test uniform case (alpha=1, beta=1)
        let uniform_sample = sample_beta(&mut rng, 1.0, 1.0).expect("Beta(1,1) should succeed");
        assert!((0.0..=1.0).contains(&uniform_sample));

        // Test that samples are in [0, 1]
        let samples: Vec<f64> = (0..100)
            .map(|_| sample_beta(&mut rng, 2.0, 2.0).expect("Beta(2,2) should succeed"))
            .collect();
        for sample in samples {
            assert!((0.0..=1.0).contains(&sample));
        }
    }

    #[test]
    fn test_sample_beta_statistics() {
        use crate::math::random::Pcg64Rng;

        let mut rng = Pcg64Rng::new(12345, 0);
        let n_samples = 10_000;

        // Test Beta(4, 2) - expected mean = 4/(4+2) = 0.6667
        let alpha: f64 = 4.0;
        let beta_param: f64 = 2.0;
        // Beta(4,2) moments are 2/3 and 2/63.
        let expected_mean = 0.6666666666666666;
        let expected_var = 0.031746031746031744;

        let samples: Vec<f64> = (0..n_samples)
            .map(|_| sample_beta(&mut rng, alpha, beta_param).expect("Beta(4,2) should succeed"))
            .collect();

        let (sample_mean, sample_var) = mean_var(&samples).unwrap();
        let sample_mean = sample_mean.expect("nonempty sample");
        let sample_var = sample_var.expect("at least two draws");

        // Allow 5% relative error for mean (statistical tolerance)
        assert!(
            (sample_mean - expected_mean).abs() < 0.05 * expected_mean,
            "Beta(4,2) mean: expected {:.4}, got {:.4}",
            expected_mean,
            sample_mean
        );

        // Allow 20% relative error for variance (higher tolerance due to sampling variance)
        assert!(
            (sample_var - expected_var).abs() < 0.20 * expected_var,
            "Beta(4,2) variance: expected {:.4}, got {:.4}",
            expected_var,
            sample_var
        );
    }

    #[test]
    fn test_sample_beta_small_shape() {
        use crate::math::random::Pcg64Rng;

        // Test with shape parameters < 1 (uses shape augmentation)
        let mut rng = Pcg64Rng::new(9999, 0);
        let samples: Vec<f64> = (0..1000)
            .map(|_| sample_beta(&mut rng, 0.5, 0.5).expect("Beta(0.5,0.5) should succeed"))
            .collect();

        // All samples should be in [0, 1]
        for sample in &samples {
            assert!(
                (0.0..=1.0).contains(sample),
                "Beta(0.5, 0.5) sample {} out of bounds",
                sample
            );
        }

        // Beta(0.5, 0.5) is the arcsine distribution with mean = 0.5
        let sample_mean = mean(&samples).unwrap().expect("nonempty sample");
        assert!(
            (sample_mean - 0.5).abs() < 0.1,
            "Beta(0.5, 0.5) mean: expected ~0.5, got {:.4}",
            sample_mean
        );
    }

    #[test]
    fn test_sample_beta_validation() {
        use crate::math::random::Pcg64Rng;

        let mut rng = Pcg64Rng::new(42, 0);

        // Invalid alpha
        assert!(sample_beta(&mut rng, 0.0, 1.0).is_err());
        assert!(sample_beta(&mut rng, -1.0, 1.0).is_err());

        // Invalid beta
        assert!(sample_beta(&mut rng, 1.0, 0.0).is_err());
        assert!(sample_beta(&mut rng, 1.0, -1.0).is_err());
    }

    // Production retains accepted proposal components to avoid overflow.
    // Check those fields directly for the standard and augmented cases.
    #[test]
    fn gamma_proposals_preserve_scale_and_boost() {
        for (shape, scale, boosted) in [
            (2.0, 1.6666666666666667, false),
            (0.5, 1.1666666666666667, true),
        ] {
            let mut rng = Pcg64Rng::new(42, 0);
            for _ in 0..100 {
                let draw = draw_gamma(
                    &mut |kind| match kind {
                        DrawKind::Uniform => Ok(rng.uniform()),
                        DrawKind::StandardNormal => rng.normal(0.0, 1.0),
                    },
                    shape,
                    GAMMA_MAX_ATTEMPTS,
                )
                .unwrap();
                assert_eq!(draw.d, scale);
                assert!(draw.base.is_finite() && draw.base > 0.0);
                assert_eq!(draw.boost.is_some(), boosted);
                if boosted {
                    let boost = draw.boost.unwrap();
                    assert_eq!(boost.shape, 0.5);
                    assert!((0.0..1.0).contains(&boost.uniform));
                }
            }
        }
    }

    #[test]
    fn accepted_gamma_base_matches_its_population_mean() {
        // The proposal's base is the cube root of a Gamma(3,1)
        // divided by the cube root of 8/3. The independent gamma-function
        // moment is 1.001699468664276. A 1% band is about five standard errors.
        let mut rng = Pcg64Rng::new(12345, 0);
        let samples: Vec<_> = (0..10_000)
            .map(|_| {
                draw_gamma(
                    &mut |kind| match kind {
                        DrawKind::Uniform => Ok(rng.uniform()),
                        DrawKind::StandardNormal => rng.normal(0.0, 1.0),
                    },
                    3.0,
                    GAMMA_MAX_ATTEMPTS,
                )
                .unwrap()
                .base
            })
            .collect();
        let actual = mean(&samples).unwrap().expect("nonempty proposals");
        assert!((actual - 1.001699468664276).abs() < 0.01);
    }

    #[test]
    fn invalid_gamma_shapes_fail_before_sampling() {
        let mut rng = Pcg64Rng::new(42, 0);
        for invalid in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert!(validate_shape(invalid).is_err());
            assert!(sample_beta(&mut rng, invalid, 1.0).is_err());
            assert!(sample_beta(&mut rng, 1.0, invalid).is_err());
        }
    }
}
