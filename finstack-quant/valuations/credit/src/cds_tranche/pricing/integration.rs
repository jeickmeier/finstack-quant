//! Adaptive conditioning-factor integration for bounded pool expectations.

use super::pricer::{
    CdsTranchePricer, INTEGRATION_MAX_DEPTH, INTEGRATION_MAX_EVALS, INTEGRATION_TOLERANCE,
};
use finstack_quant_core::math::integration::{adaptive_simpson, adaptive_simpson_pair};
use finstack_quant_core::math::special_functions::{norm_pdf, norm_pdf_unchecked};
use finstack_quant_core::{Error, InputError, Result};
use finstack_quant_models::correlation::{CopulaSpec, FactorPairIntegrand, PreparedMarginal};

/// The omitted two-sided normal mass is below 1.524e-23. Every capped pool
/// integrand is bounded by one portfolio notional, so this is also a loss bound.
const NORMAL_LIMIT: f64 = 10.0;

// Adaptive 9-point Gauss-Lobatto quadrature (exact through degree 15) includes
// both panel endpoints and the midpoint, so a step transition where `f(left)`
// and `f(right)` differ cannot be silently accepted by matching whole and half
// panels. Cap evaluations per panel and fall back to adaptive Simpson when
// discontinuities or extreme tails exhaust the Lobatto budget.
const GAUSSIAN_QUADRATURE_BUDGET: f64 = INTEGRATION_TOLERANCE * 0.25;
const GAUSSIAN_GL_MAX_EVALS: usize = 512;

const LOBATTO9_X: [f64; 9] = [
    -1.0,
    -8.997_579_954_114_602e-1,
    -6.771_862_795_107_377e-1,
    -3.631_174_638_261_781_6e-1,
    0.0,
    3.631_174_638_261_781_6e-1,
    6.771_862_795_107_377e-1,
    8.997_579_954_114_602e-1,
    1.0,
];

const LOBATTO9_W: [f64; 9] = [
    2.777_777_777_777_777_6e-2,
    1.654_953_615_608_055_5e-1,
    2.745_387_125_001_616_5e-1,
    3.464_285_109_730_463_3e-1,
    3.715_192_743_764_172_4e-1,
    3.464_285_109_730_463_3e-1,
    2.745_387_125_001_616_5e-1,
    1.654_953_615_608_055_5e-1,
    2.777_777_777_777_777_6e-2,
];

fn lobatto9_rule<const N: usize, F>(
    f: &mut F,
    a: f64,
    b: f64,
    fa: [f64; N],
    fb: [f64; N],
    evals: &mut usize,
) -> Result<([f64; N], [f64; N])>
where
    F: FnMut(f64) -> Result<[f64; N]>,
{
    let mid = 0.5 * (a + b);
    let half = 0.5 * (b - a);
    let mut sum = [0.0; N];
    for j in 0..N {
        sum[j] = LOBATTO9_W[0] * (fa[j] + fb[j]);
    }
    let mut fm = [0.0; N];
    for idx in 1..8 {
        let val = f(mid + half * LOBATTO9_X[idx])?;
        *evals += 1;
        if idx == 4 {
            fm = val;
        }
        let w = LOBATTO9_W[idx];
        for j in 0..N {
            sum[j] += w * val[j];
        }
    }
    for slot in &mut sum {
        *slot *= half;
    }
    Ok((sum, fm))
}

struct Lobatto9Panel<const N: usize> {
    a: f64,
    b: f64,
    fa: [f64; N],
    fm: [f64; N],
    fb: [f64; N],
    whole: [f64; N],
    tol: f64,
    depth: usize,
}

fn lobatto9_adaptive_with_endpoints<const N: usize, F>(
    f: &mut F,
    panel: Lobatto9Panel<N>,
    evals: &mut usize,
) -> Result<[f64; N]>
where
    F: FnMut(f64) -> Result<[f64; N]>,
{
    let Lobatto9Panel {
        a,
        b,
        fa,
        fm,
        fb,
        whole,
        tol,
        depth,
    } = panel;
    if *evals > GAUSSIAN_GL_MAX_EVALS {
        return Err(Error::Input(InputError::SolverConvergenceFailed {
            iterations: *evals,
            residual: tol,
            last_x: 0.5 * (a + b),
            reason: "gauss_lobatto_9 evaluation limit exceeded".into(),
        }));
    }
    let mid = 0.5 * (a + b);
    let (left_est, left_mid) = lobatto9_rule(f, a, mid, fa, fm, evals)?;
    let (right_est, right_mid) = lobatto9_rule(f, mid, b, fm, fb, evals)?;
    let mut max_err = 0.0_f64;
    let mut combined = [0.0; N];
    for j in 0..N {
        let s = left_est[j] + right_est[j];
        combined[j] = s;
        max_err = max_err.max((s - whole[j]).abs());
    }
    if max_err <= tol {
        return Ok(combined);
    }
    if depth == 0 {
        return Err(Error::Input(InputError::SolverConvergenceFailed {
            iterations: *evals,
            residual: max_err,
            last_x: mid,
            reason: "gauss_lobatto_9 maximum recursion depth exceeded".into(),
        }));
    }
    let half_tol = 0.5 * tol;
    let left_val = lobatto9_adaptive_with_endpoints(
        f,
        Lobatto9Panel {
            a,
            b: mid,
            fa,
            fm: left_mid,
            fb: fm,
            whole: left_est,
            tol: half_tol,
            depth: depth - 1,
        },
        evals,
    )?;
    let right_val = lobatto9_adaptive_with_endpoints(
        f,
        Lobatto9Panel {
            a: mid,
            b,
            fa: fm,
            fm: right_mid,
            fb,
            whole: right_est,
            tol: half_tol,
            depth: depth - 1,
        },
        evals,
    )?;
    let mut out = [0.0; N];
    for j in 0..N {
        out[j] = left_val[j] + right_val[j];
    }
    Ok(out)
}

fn gaussian_breakpoints(
    lower: f64,
    upper: f64,
    marginals: &[PreparedMarginal],
    correlation: f64,
) -> Vec<(f64, bool)> {
    let intervals = (upper - lower).ceil().max(1.0) as usize;
    let step = (upper - lower) / intervals as f64;
    let mut points = Vec::with_capacity(intervals + 1);
    for i in 0..=intervals {
        points.push((lower + i as f64 * step, false));
    }
    if correlation >= 1.0 {
        for m in marginals {
            let t = m.get_threshold();
            if t.is_finite() && t > lower && t < upper {
                points.push((t, true));
            }
        }
        points.sort_by(|a, b| a.0.total_cmp(&b.0));
        points.dedup_by(|later, earlier| {
            if (later.0 - earlier.0).abs() <= 1e-15 {
                earlier.1 |= later.1;
                true
            } else {
                false
            }
        });
    }
    points
}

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
    integrate_interval_with_breakpoints(f, lower, upper, tolerance, &[], 0.0)
}

fn integrate_lobatto9_panels<const N: usize, F, S>(
    lower: f64,
    upper: f64,
    tolerance: f64,
    marginals: &[PreparedMarginal],
    correlation: f64,
    eval_fn: &mut F,
    mut simpson_fallback: S,
) -> Result<[f64; N]>
where
    F: FnMut(f64) -> Result<[f64; N]>,
    S: FnMut(f64, f64, f64) -> Result<[f64; N]>,
{
    let pts = gaussian_breakpoints(lower, upper, marginals, correlation);
    let span = upper - lower;
    let mut prev_val = eval_fn(pts[0].0)?;
    let mut result = [0.0; N];
    for window in pts.windows(2) {
        let (left, left_is_barrier) = window[0];
        let (right, _) = window[1];
        let share = tolerance * (right - left) / span;
        let left_val = if left_is_barrier {
            eval_fn(left.next_up().min(right))?
        } else {
            prev_val
        };
        let next_val = eval_fn(right)?;
        let mut evals = 2_usize;
        let attempt = lobatto9_rule(eval_fn, left, right, left_val, next_val, &mut evals).and_then(
            |(whole, fm)| {
                lobatto9_adaptive_with_endpoints(
                    eval_fn,
                    Lobatto9Panel {
                        a: left,
                        b: right,
                        fa: left_val,
                        fm,
                        fb: next_val,
                        whole,
                        tol: share,
                        depth: INTEGRATION_MAX_DEPTH,
                    },
                    &mut evals,
                )
            },
        );
        let est = match attempt {
            Ok(est) => est,
            Err(Error::Input(InputError::SolverConvergenceFailed { .. })) => {
                simpson_fallback(left, right, share)?
            }
            Err(err) => return Err(err),
        };
        for j in 0..N {
            result[j] += est[j];
        }
        prev_val = next_val;
    }
    Ok(result)
}

fn integrate_interval_with_breakpoints(
    f: &dyn Fn(f64) -> Result<f64>,
    lower: f64,
    upper: f64,
    tolerance: f64,
    marginals: &[PreparedMarginal],
    correlation: f64,
) -> Result<f64> {
    // The core rule rejects a panel lost to underflow. Subnormal samples add
    // less than 20 * f64::MIN_POSITIVE over the whole axis, so drop them.
    let eval_scalar = |x: f64| {
        finite_integrand(f(x)?, x).map(|value| if value.is_subnormal() { 0.0 } else { value })
    };
    let [result] = integrate_lobatto9_panels::<1, _, _>(
        lower,
        upper,
        tolerance,
        marginals,
        correlation,
        &mut |x| Ok([eval_scalar(x)?]),
        |left, right, share| {
            adaptive_simpson(
                eval_scalar,
                left,
                right,
                share,
                INTEGRATION_MAX_DEPTH,
                INTEGRATION_MAX_EVALS,
            )
            .map(|est| [est])
        },
    )?;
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
    marginals: &[PreparedMarginal],
    correlation: f64,
) -> Result<(f64, f64)> {
    let eval_pair = |z: f64| -> Result<(f64, f64)> {
        let (first, second) = f(z)?;
        let density = norm_pdf_unchecked(z);
        Ok((
            finite_integrand(first, z)? * density,
            finite_integrand(second, z)? * density,
        ))
    };
    let [first, second] = integrate_lobatto9_panels::<2, _, _>(
        -NORMAL_LIMIT,
        NORMAL_LIMIT,
        tolerance,
        marginals,
        correlation,
        &mut |z| eval_pair(z).map(|(a, b)| [a, b]),
        |left, right, share| {
            adaptive_simpson_pair(
                eval_pair,
                left,
                right,
                [share, share],
                INTEGRATION_MAX_DEPTH,
                INTEGRATION_MAX_EVALS,
            )
            .map(|(a, b)| [a, b])
        },
    )?;
    Ok((first, second))
}

impl CdsTranchePricer {
    /// Integrate a bounded expectation over every copula conditioning factor.
    /// Nested quadrature and omitted factor tails consume separate shares of
    /// `INTEGRATION_TOLERANCE`. Conditional convolution discretization error
    /// is separate from this quadrature budget.
    pub(super) fn integrate_factors(
        &self,
        marginals: &[PreparedMarginal],
        correlation: f64,
        f: &dyn Fn(&[f64]) -> Result<f64>,
    ) -> Result<f64> {
        let tolerance = INTEGRATION_TOLERANCE;
        match self.copula_spec {
            CopulaSpec::Gaussian => integrate_interval_with_breakpoints(
                &|z| Ok(f(&[z])? * norm_pdf(z)?),
                -NORMAL_LIMIT,
                NORMAL_LIMIT,
                GAUSSIAN_QUADRATURE_BUDGET,
                marginals,
                correlation,
            ),
            CopulaSpec::StudentT { .. } => self
                .integrate_student_t(marginals, correlation, &|state| Ok((f(state)?, 0.0)))
                .map(|pair| pair.0),
            CopulaSpec::RandomFactorLoading { .. } => {
                let law = self.copula_spec.prepare(correlation)?;
                integrate_normal(
                    &|shock| {
                        // A loading clipped at one makes default a step at its
                        // threshold, exactly as correlation one does.
                        let realized = if law.condition(&[0.0, shock])?.needs_residual() {
                            correlation
                        } else {
                            1.0
                        };
                        integrate_interval_with_breakpoints(
                            &|z| Ok(f(&[z, shock])? * norm_pdf(z)?),
                            -NORMAL_LIMIT,
                            NORMAL_LIMIT,
                            tolerance / 8.0,
                            marginals,
                            realized,
                        )
                    },
                    tolerance / 8.0,
                )
            }
            CopulaSpec::TwoFactorGaussian { .. } => integrate_normal(
                &|second| integrate_normal(&|z| f(&[z, second]), tolerance / 8.0),
                tolerance / 8.0,
            ),
        }
    }

    /// Integrate a two-valued bounded expectation over the copula factors.
    ///
    /// Gaussian adaptive integration and Student-t product-Gauss pricing each
    /// accumulate both components on shared nodes. RFL and multifactor paths
    /// retain their established separate nested integrals.
    pub(super) fn integrate_factors_pair(
        &self,
        marginals: &[PreparedMarginal],
        correlation: f64,
        f: &FactorPairIntegrand<'_>,
    ) -> Result<(f64, f64)> {
        match self.copula_spec {
            CopulaSpec::Gaussian => integrate_normal_pair(
                &|z| f(&[z]),
                GAUSSIAN_QUADRATURE_BUDGET,
                marginals,
                correlation,
            ),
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

    #[test]
    fn lobatto9_integrates_polynomials_up_to_degree_14() {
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
            let mut f = |x: f64| -> Result<[f64; 1]> { Ok([x.powi(deg_i32)]) };
            let mut evals = 2_usize;
            let (est, _) = lobatto9_rule(
                &mut f,
                -1.0,
                1.0,
                [(-1.0_f64).powi(deg_i32)],
                [1.0],
                &mut evals,
            )
            .expect("lobatto9");
            assert!(
                (est[0] - exact).abs() < 1e-14,
                "deg {deg}: got {}, expected {exact}",
                est[0]
            );
        }
    }

    #[test]
    fn gaussian_quadrature_detects_step_near_panel_boundary() {
        let pricer = CdsTranchePricer::new();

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
