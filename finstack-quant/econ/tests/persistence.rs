//! Persistence diagnostics for stationarity, variance ratios and half-life intervals.
//! Checks distinguish a change in measurement units from a change in the time step.

use finstack_quant_econ::{
    HalfLifeSpec, KpssBound, KpssRegression, KpssSpec, half_life_interval, kpss, ou_fit,
    variance_ratio,
};

const LEVELS: [f64; 16] = [
    10., 12., 13., 17., 15., 19., 22., 21., 24., 22., 20., 23., 17., 19., 15., 16.,
];
const BOOT: HalfLifeSpec = HalfLifeSpec {
    seed: 42,
    replications: 99,
    level: 0.95,
};

fn close(actual: f64, reference: f64) {
    assert!(
        (actual - reference).abs() <= 1e-11 * reference.abs().max(1.),
        "{actual} vs {reference}"
    );
}

#[test]
fn stationary_null_matches_statsmodels_and_labels_clipped_tails() {
    // statsmodels 0.15.0 kpss(LEVELS, regression="c" or "ct", nlags=bandwidth).
    use KpssRegression::{Constant, Trend};
    for (regression, bandwidth, stat, p, bound) in [
        (Constant, 0, 0.5993404216427005, 0.022696325305209042, None),
        (
            Constant,
            2,
            0.27939484746918136,
            0.1,
            Some(KpssBound::Above),
        ),
        (Trend, 0, 0.3513026583923233, 0.01, Some(KpssBound::Below)),
        (Trend, 2, 0.17143905012395289, 0.02880079156337259, None),
    ] {
        let test = kpss(
            &LEVELS,
            &KpssSpec {
                bandwidth,
                regression,
            },
        )
        .unwrap();
        close(test.statistic, stat);
        close(test.p_value, p);
        assert_eq!(test.p_bound, bound);
    }
    // For [1, -1, 1, -1], the partial sums have two ones and two zeroes.
    let fit = kpss(
        &[1., -1., 1., -1.],
        &KpssSpec {
            regression: Constant,
            bandwidth: 0,
        },
    )
    .unwrap();
    close(fit.statistic, 0.125);
}

#[test]
fn overlapping_robust_variances_match_arch_and_keep_horizon_order() {
    // arch 9.0.0 VarianceRatio(LEVELS, lags=q, trend="c",
    //     robust=True, debiased=True, overlap=True) and statsmodels Holm.
    let test = variance_ratio(&LEVELS, &[4, 2, 6]).unwrap();
    assert_eq!(test.n_obs, 16);
    assert_eq!(test.tests.len(), 3);
    let same_adjusted = 2. * 0.4113761846627585;
    for (row, (h, q, z, p, adj)) in test.tests.iter().zip([
        (
            4,
            1.1596953578336555,
            0.35700650760581615,
            0.7210869339781816,
            same_adjusted,
        ),
        (
            2,
            0.6556581716156185,
            -1.5840992536414384,
            0.11317113421770758,
            3. * 0.11317113421770758,
        ),
        (
            6,
            1.478723404255319,
            0.8214742515750583,
            0.4113761846627585,
            same_adjusted,
        ),
    ]) {
        assert_eq!(row.horizon, h);
        close(row.ratio, q);
        close(row.statistic, z);
        close(row.p_value, p);
        close(row.adjusted_p_value, adj);
    }
    // At horizon 2 every change is zero even though one-step changes alternate.
    let test = variance_ratio(&[1., 0., 1., 0., 1.], &[2]).unwrap();
    close(test.tests[0].ratio, 0.);
    close(test.tests[0].statistic, -2.3094010767585034);
}

#[test]
fn exact_ou_transition_has_consistent_diffusion_and_time_units() {
    // NumPy polyfit on adjacent levels, then std(ddof=0) of innovations.
    let fit = ou_fit(&LEVELS, 0.25).unwrap();
    close(fit.phi, 0.6180811808118081);
    close(fit.equilibrium, 18.980676328502415);
    close(fit.speed, 1.9245418784583195);
    close(fit.stationary_std, 3.1963836965039647);
    close(fit.diffusion, 6.271011361455314);
    close(fit.half_life, 0.360162170705893);
    let periods = ou_fit(&LEVELS, 1.).unwrap();
    // Same transition estimated in periods instead of years.
    close(periods.diffusion, 3.135505680727657);
    close(periods.speed, 0.48113546961457987);
    close(periods.half_life, 1.440648682823572);
    close(periods.phi, 0.6180811808118081);
}

#[test]
fn grid_t_matches_independent_path_regressions_and_includes_unit_roots() {
    // Independent NumPy implementation, PCG XSL-RR (42, 0), 99 x 15 indices.
    // Build full paths for each rho, regress resampled innovations on lagged
    // levels with a constant by centered products, and use residual SSE/(N-2).
    // Invert both empirical tails on the same grid and bisect 12 times.
    let short = half_life_interval(&LEVELS, &BOOT).unwrap();
    close(short.phi_lower, 0.33616253646560357);
    close(short.phi_upper, 1.);
    close(short.lower.unwrap(), 0.6358212233739203);
    assert_eq!(short.upper, None);
    assert!(short.unbounded);
    let long = half_life_interval(&LEVELS.repeat(5), &BOOT).unwrap();
    close(long.phi_lower, 0.5059529762313582);
    close(long.phi_upper, 0.8667574757494989);
    close(long.lower.unwrap(), 1.0173718385676795);
    close(long.upper.unwrap(), 4.847316316997915);
    assert!(!long.unbounded);
    let oscillating: Vec<_> = LEVELS
        .iter()
        .enumerate()
        .map(|(j, x)| if j % 2 == 1 { -x } else { *x })
        .collect();
    let negative = half_life_interval(&oscillating, &BOOT).unwrap();
    close(negative.phi_lower, -1.);
    close(negative.phi_upper, -0.9072312362294797);
    close(negative.lower.unwrap(), 7.119577074176475);
    assert!(negative.unbounded);
    assert_eq!(negative.half_life, None);
    let noise: Vec<_> = (0..50)
        .map(|i| f64::from((19 * i * i + 13 * i) % 37))
        .collect();
    let zero = half_life_interval(&noise, &BOOT).unwrap();
    assert_eq!(zero.lower, Some(0.));
    close(zero.upper.unwrap(), 0.6985469658313553);
}

#[test]
fn baseline_and_unit_changes_preserve_dimensionless_results() {
    let spec = KpssSpec {
        regression: KpssRegression::Trend,
        bandwidth: 2,
    };
    for (scale, shift, diffusion) in [
        (1e200, 0., 6.271011361455314e200_f64),
        (1e-200, 0., 6.271011361455315e-200),
        (-1., 1e15, 6.271011361455314),
    ] {
        let y = LEVELS.map(|v| v * scale + shift);
        close(kpss(&y, &spec).unwrap().statistic, 0.17143905012395289);
        close(
            variance_ratio(&y, &[2]).unwrap().tests[0].ratio,
            0.6556581716156185,
        );
        assert!((ou_fit(&y, 0.25).unwrap().diffusion - diffusion).abs() <= 1e-11 * diffusion);
        close(
            half_life_interval(&y, &BOOT).unwrap().phi_lower,
            0.33616253646560357,
        );
    }
}

#[test]
fn reject_unidentified_models_and_impossible_requests() {
    let spec = KpssSpec {
        regression: KpssRegression::Trend,
        bandwidth: 1,
    };
    for series in [
        &[][..],
        &[3.; 10],
        &[1., 2., 3., 4.],
        &[1., 2., 3., f64::NAN],
    ] {
        assert!(kpss(series, &spec).is_err());
        assert!(half_life_interval(series, &BOOT).is_err());
        assert!(ou_fit(series, 1.).is_err());
        assert!(variance_ratio(series, &[2]).is_err());
    }
    for horizons in [&[][..], &[1], &[3, 3], &[15], &[usize::MAX]] {
        assert!(variance_ratio(&LEVELS, horizons).is_err());
    }
    for step in [0., -1., f64::INFINITY] {
        assert!(ou_fit(&LEVELS, step).is_err());
    }
    for series in [[18., 14., 12., 11.], [3., 1., 6., 0.], [1., 2., 4., 8.]] {
        assert!(ou_fit(&series, 1.).is_err());
    }
    for reps in [0, 38, usize::MAX] {
        assert!(
            half_life_interval(
                &LEVELS,
                &HalfLifeSpec {
                    replications: reps,
                    ..BOOT
                }
            )
            .is_err()
        );
    }
    assert!(
        kpss(
            &LEVELS,
            &KpssSpec {
                bandwidth: usize::MAX,
                ..spec
            }
        )
        .is_err()
    );
}

#[test]
fn half_life_interval_requires_eight_levels_and_skips_rare_degenerate_draws() {
    assert!(half_life_interval(&LEVELS[..7], &BOOT).is_err());
    let sparse = [
        0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.5,
    ];
    let spec = HalfLifeSpec {
        seed: 7,
        replications: 99,
        level: 0.9,
    };
    // Independent Python PCG64 XSL-RR (seed=7, stream=0, 99 draws, 12 bisection steps)
    // grid-t bootstrap reference; matches close() 1e-11 relative tolerance.
    let interval = half_life_interval(&sparse, &spec).unwrap();
    close(interval.phi_lower, -1.0);
    close(interval.phi_upper, -0.970_319_441_568_044_1);
    close(interval.lower.unwrap(), 23.005_262_180_258_21);
    assert_eq!(interval.upper, None);
    assert!(interval.unbounded);
}
