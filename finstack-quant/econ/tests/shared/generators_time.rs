//! Time-series simulation checks track impulse responses, spectra and the interaction of
//! observation masks with burn-in.
//! Independent worked paths and R controls in tests/reference/generators_time.md.
use finstack_quant_econ::{
    GeneratorDesign, GeneratorFit, GeneratorSource, GeneratorSpec, TimeCycle, TimeDesign, TimePair,
    TimeTransition, TimeWeights, VarianceLaw, VarianceModel, generate_sample,
};

fn fixed(design: TimeDesign, rows: &[&[f64]]) -> GeneratorSpec {
    GeneratorSpec {
        design: GeneratorDesign::Time(design),
        observations: rows.len(),
        burn_in: 0,
        source: GeneratorSource::Fixed {
            innovations: rows.iter().map(|r| r.to_vec()).collect(),
        },
        mask: None,
    }
}
fn run(design: TimeDesign, rows: &[&[f64]]) -> GeneratorFit {
    generate_sample(&fixed(design, rows)).unwrap()
}
fn close(value: f64, target: f64) {
    assert!((value - target).abs() <= 2e-12, "{value} expected {target}");
}
fn path(actual: &[f64], expected: &[f64]) {
    assert_eq!(actual.len(), expected.len());
    for (&v, &target) in actual.iter().zip(expected) {
        close(v, target);
    }
}
fn observed(actual: &GeneratorFit, expected: &[&[f64]]) {
    assert_eq!(actual.values.len(), expected.len());
    for (row, target) in actual.values.iter().zip(expected) {
        assert_eq!(row.len(), target.len());
        for (v, &expectation) in row.iter().zip(*target) {
            close(v.unwrap(), expectation);
        }
    }
}

#[test]
fn integrated_arma_impulses_spectra_and_masked_burn() {
    let design = TimeDesign::Arima {
        ar: vec![0.5],
        ma: vec![0.25],
        d: 1,
        seasonal_ar: vec![],
        seasonal_ma: vec![],
        period: 1,
        intercept: 0.,
        sigma: 1.,
    };
    let mut spec = fixed(design, &[&[1.], &[0.], &[-1.], &[0.]]);
    let fit = generate_sample(&spec).unwrap();
    observed(&fit, &[&[1.], &[1.75], &[1.125], &[0.5625]]);
    path(&fit.truth["stationary"], &[1., 0.75, -0.625, -0.5625]);
    path(&fit.truth["impulse"], &[1., 0.75, 0.375, 0.1875]);
    close(fit.truth["frequency"][64], 0.25);
    close(fit.truth["spectrum"][0], 6.25);
    close(fit.truth["spectrum"][64], 0.85);
    close(fit.truth["spectrum"][128], 0.25);
    spec.burn_in = 2;
    spec.observations = 2;
    spec.mask = Some(vec![vec![false], vec![true]]);
    let fit = generate_sample(&spec).unwrap();
    assert_eq!(fit.values[0], [None]);
    close(fit.values[1][0].unwrap(), 0.5625);
    path(&fit.truth["stationary"], &[1., 0.75, -0.625, -0.5625]);
}

#[test]
fn multiplicative_cross_terms_and_nonfundamental_shocks() {
    let design = TimeDesign::Arima {
        ar: vec![0.5],
        ma: vec![0.25],
        d: 0,
        seasonal_ar: vec![0.25],
        seasonal_ma: vec![-0.5],
        period: 2,
        intercept: 0.,
        sigma: 1.,
    };
    let fit = run(design, &[&[1.], &[0.], &[0.], &[0.], &[0.]]);
    path(&fit.truth["ar"], &[0.5, 0.25, -0.125]);
    path(&fit.truth["ma"], &[0.25, -0.5, -0.125]);
    observed(&fit, &[&[1.], &[0.75], &[0.125], &[0.], &[-0.0625]]);
    let fit = run(
        TimeDesign::Arima {
            ar: vec![],
            ma: vec![2.],
            d: 0,
            seasonal_ar: vec![],
            seasonal_ma: vec![],
            period: 1,
            intercept: 0.,
            sigma: 1.,
        },
        &[&[1.], &[-1.]],
    );
    observed(&fit, &[&[1.], &[1.]]);
    close(fit.truth["spectrum"][0], 9.);
}

#[test]
fn damped_cycle_and_historical_components() {
    let cycle = TimeCycle {
        period: 4.,
        modulus: 0.5,
        sigma: 1.,
    };
    let peak = run(TimeDesign::Ar2Peak { cycle }, &[&[1.], &[0.], &[0.]]);
    observed(&peak, &[&[1.], &[0.], &[-0.25]]);
    close(peak.truth["spectrum"][0], 0.64);
    close(peak.truth["spectrum"][64], 1.7777777777777777);
    let components = run(
        TimeDesign::TrendCycle {
            drift: 0.25,
            trend_sigma: 0.5,
            cycle,
            noise_sigma: 0.125,
        },
        &[&[1., 1., 0.], &[-1., 0., 1.], &[0., 0., -1.]],
    );
    observed(&components, &[&[1.75], &[0.625], &[0.375]]);
    path(&components.truth["cycle"], &[1., 0., -0.25]);
    path(&components.truth["trend"], &[0.75, 0.5, 0.75]);
    path(&components.truth["noise"], &[0., 0.125, -0.125]);
    let delayed = run(
        TimeDesign::LaggedPair {
            lag: 1,
            gain: 2.,
            sigma: 0.5,
        },
        &[&[1., 1.], &[-1., 0.], &[0., -1.]],
    );
    observed(&delayed, &[&[1., 0.5], &[-1., 2.], &[0., -2.5]]);
    path(&delayed.truth["signal"], &[0., 2., -2.]);
}

#[test]
fn rank_one_process_and_observation_shocks() {
    let fit = run(
        TimeDesign::StateSpace {
            initial: vec![1., 0.],
            transition: vec![vec![1., 1.], vec![0., 1.]],
            process: vec![vec![1.], vec![0.5]],
            measurement: vec![vec![1., -1.], vec![1., 1.]],
            noise: vec![vec![0.5], vec![-1.]],
            drift: vec![1., 0.],
            offset: vec![0., 1.],
        },
        &[&[2., -1.], &[0., 1.]],
    );
    path(&fit.truth["state"], &[4., 1., 6., 1.]);
    observed(&fit, &[&[2.5, 7.], &[5.5, 7.]]);
}

#[test]
fn linear_asymmetric_and_pooled_long_run_effects() {
    let ardl = |negative| {
        run(
            TimeDesign::Ardl {
                ar: vec![0.5],
                weights: vec![1., 0.5],
                negative,
                rho: 1.,
                intercept: 0.,
                sigma: 1.,
            },
            &[&[2., 1.], &[-1., 0.], &[0., -1.]],
        )
    };
    let linear = ardl(None);
    observed(&linear, &[&[2., 3.], &[1., 3.5], &[1., 2.25]]);
    path(&linear.truth["long_run"], &[3.]);
    let asymmetric = ardl(Some(vec![0.25]));
    observed(&asymmetric, &[&[2., 3.], &[1., 4.25], &[1., 3.875]]);
    path(&asymmetric.truth["positive"], &[2., 2., 2.]);
    path(&asymmetric.truth["negative"], &[0., -1., -1.]);
    path(&asymmetric.truth["long_run"], &[3., 0.5]);
    let pmg = run(
        TimeDesign::Pmg {
            slope: 1.5,
            adjustment: vec![-0.5, -1.],
            impact: vec![0.5, 1.],
            sigma: vec![1., 0.5],
        },
        &[&[2., 1., -1., 1.], &[0., 0., 0., 0.]],
    );
    observed(&pmg, &[&[2., 2., -1., -0.5], &[2., 2.5, -1., -1.5]]);
    path(&pmg.truth["spread"], &[-1., 1., -0.5, 0.]);
}

#[test]
fn mixed_frequency_population_variance_and_carry_across_periods() {
    let midas = |weights| {
        run(
            TimeDesign::Midas {
                ratio: 3,
                rho: 0.5,
                weights,
                slope: 1.,
                sigma: 0.,
            },
            &[&[1., 0., 0., 0.], &[0., 0., 0., 0.]],
        )
    };
    let sum = midas(TimeWeights::Sum);
    observed(
        &sum,
        &[&[1., 0.5, 0.25, 1.75], &[0.125, 0.0625, 0.03125, 0.21875]],
    );
    path(&sum.truth["aggregate_variance"], &[7.333333333333333]);
    let average = midas(TimeWeights::Average);
    path(
        &average.truth["aggregate"],
        &[0.5833333333333333, 0.07291666666666666],
    );
    path(&average.truth["aggregate_variance"], &[0.8148148148148148]);
    let fixed = midas(TimeWeights::Fixed {
        values: vec![0.1, 0.8, 0.1],
    });
    path(&fixed.truth["aggregate"], &[0.525, 0.065625]);
    path(&fixed.truth["aggregate_variance"], &[1.1]);
    let almon = midas(TimeWeights::ExpAlmon {
        length: 4,
        coefficients: vec![-0.5],
    });
    path(
        &almon.truth["weights"],
        &[
            0.45505423392341127,
            0.27600434470659363,
            0.16740509727844333,
            0.1015363240915518,
        ],
    );
    path(
        &almon.truth["aggregate"],
        &[0.419170828112593, 0.07778043453696207],
    );
    path(&almon.truth["aggregate_variance"], &[0.7653847864395514]);
    let difference = run(
        TimeDesign::Midas {
            ratio: 2,
            rho: 0.999999999,
            weights: TimeWeights::Fixed {
                values: vec![1., -1.],
            },
            slope: 1.,
            sigma: 0.,
        },
        &[&[0., 1., 0.]],
    );
    path(&difference.truth["aggregate_variance"], &[1.0000000005]);
}

#[test]
fn nine_conditional_variance_responses_to_negative_news() {
    use VarianceModel::*;
    for (model, next) in [
        (Arch { alpha: vec![0.125] }, 0.625),
        (
            Garch {
                alpha: vec![0.125],
                beta: vec![0.5],
            },
            1.125,
        ),
        (
            Gjr {
                alpha: vec![0.125],
                gamma: vec![0.125],
                beta: vec![0.5],
            },
            1.625,
        ),
        (
            Egarch {
                alpha: vec![0.125],
                gamma: vec![-0.125],
                beta: vec![0.5],
            },
            1.690905915349049,
        ),
        (
            Aparch {
                alpha: vec![0.125],
                gamma: vec![0.5],
                beta: vec![0.5],
                delta: 2.,
            },
            1.75,
        ),
        (Igarch { alpha: 0.125 }, 1.5),
        (
            Component {
                alpha: 0.125,
                beta: 0.5,
                rho: 0.75,
                phi: 0.125,
                initial_component: 1.,
            },
            1.625,
        ),
        (
            Figarch {
                phi: 0.125,
                beta: 0.25,
                d: 0.5,
                truncation: 2,
            },
            1.8229166666666667,
        ),
        (
            Fiegarch {
                alpha: 0.125,
                gamma: -0.125,
                beta: 0.5,
                d: 0.25,
                truncation: 2,
            },
            1.588459104867474,
        ),
    ] {
        let fit = run(
            TimeDesign::Garch {
                mean: 0.25,
                initial_variance: 1.,
                omega: 0.125,
                model,
                distribution: VarianceLaw::Normal,
            },
            &[&[-2.], &[0.]],
        );
        path(&fit.truth["variance"], &[1., next]);
        observed(&fit, &[&[-1.75], &[0.25]]);
    }
}

#[test]
fn leverage_affects_the_next_date_and_returns_use_unit_variance_laws() {
    let fit = run(
        TimeDesign::Sv {
            mean: 0.,
            rho: 0.5,
            sigma: 0.5,
            leverage: -1.,
            distribution: VarianceLaw::Normal,
        },
        &[&[-1., 0.], &[0., 2.], &[1., 0.]],
    );
    path(&fit.truth["log_variance"], &[0., 0.5, 0.25]);
    path(
        &fit.truth["variance"],
        &[1., 1.6487212707001282, 1.2840254166877414],
    );
    observed(&fit, &[&[-1.], &[0.], &[1.1331484530668263]]);
    let laplace = run(
        TimeDesign::Garch {
            mean: 0.,
            initial_variance: 1.,
            omega: 0.5,
            model: VarianceModel::Arch { alpha: vec![0.25] },
            distribution: VarianceLaw::GeneralizedError { shape: 1. },
        },
        &[&[-1.], &[0.], &[1.]],
    );
    path(
        &laplace.truth["standardized"],
        &[-0.8116698177629894, 0., 0.8116698177629894],
    );
    let heavy = run(
        TimeDesign::Sv {
            mean: 0.,
            rho: 0.5,
            sigma: 0.5,
            leverage: 0.,
            distribution: VarianceLaw::GeneralizedError { shape: 0.5 },
        },
        &[&[-1., 0.], &[1., 0.]],
    );
    observed(&heavy, &[&[-0.5083193779778395], &[0.5083193779778395]]);
    let student = run(
        TimeDesign::UnitRootPair {
            pair: TimePair::NonGaussian { nu: 5. },
        },
        &[&[-1.], &[1.]],
    );
    observed(
        &student,
        &[&[-1., -0.8601946967691533], &[1., 0.8601946967691533]],
    );
    path(&student.truth["student_scale"], &[0.7745966692414834]);
}

#[test]
fn markov_threshold_and_smooth_membership_timing() {
    let switching = |transition| TimeDesign::Switching {
        intercept: [0., 1.],
        ar: [0., 0.],
        sigma: [1., 1.],
        transition,
    };
    let markov = run(
        switching(TimeTransition::Markov {
            upper: false,
            stay: [0.75, 0.5],
        }),
        &[&[1., 0.], &[-1., 1.], &[0., 0.]],
    );
    path(&markov.truth["upper"], &[1., 1., 0.]);
    observed(&markov, &[&[1.], &[2.], &[0.]]);
    let threshold = run(
        switching(TimeTransition::Threshold { threshold: 0. }),
        &[&[1.], &[0.], &[-1.]],
    );
    observed(&threshold, &[&[1.], &[1.], &[0.]]);
    for (exponential, target) in [(false, 0.7310585786300049), (true, 0.6321205588285577)] {
        let fit = run(
            switching(TimeTransition::Smooth {
                center: -1.,
                speed: 1.,
                exponential,
            }),
            &[&[0.]],
        );
        close(fit.values[0][0].unwrap(), target);
    }
}

#[test]
fn matched_walk_stationarity_break_seasonal_and_tail_pairs() {
    use TimePair::*;
    let pair = |pair| run(TimeDesign::UnitRootPair { pair }, &[&[1.], &[0.], &[-1.]]);
    let root = |stationary_null| {
        pair(Root {
            rho: 0.5,
            constant: 1.,
            trend: 0.25,
            stationary_null,
        })
    };
    let stationary_alternative = root(false);
    observed(
        &stationary_alternative,
        &[&[2.25, 2.25], &[2.5, 2.], &[1.75, 1.]],
    );
    path(
        &stationary_alternative.truth["deterministic"],
        &[1.25, 1.5, 1.75],
    );
    observed(&root(true), &[&[2.25, 2.25], &[2., 2.5], &[1., 1.75]]);
    let broken = pair(Break {
        rho: 0.5,
        at: 1,
        level: 1.,
        trend: 0.5,
    });
    path(&broken.truth["shift"], &[0., 1., 1.5]);
    observed(&broken, &[&[1., 1.], &[0.5, 1.5], &[-0.75, 0.75]]);
    let seasonal = pair(Seasonal {
        period: 2,
        rho: 0.5,
    });
    path(&seasonal.truth["null_mean"], &[0., 0., 1.]);
    path(&seasonal.truth["alternative_mean"], &[0., 0., 0.5]);
    observed(&seasonal, &[&[1., 1.], &[0., 0.], &[0., -0.5]]);
    let fourier = pair(Fourier {
        period: 4.,
        amplitude: 2.,
    });
    path(&fourier.truth["shift"], &[2., 0., -2.]);
    observed(&fourier, &[&[1., 3.], &[0., 0.], &[-1., -3.]]);
    let explosive = pair(Explosive { at: 1, rho: 2. });
    path(&explosive.truth["slope"], &[1., 2., 2.]);
    observed(&explosive, &[&[1., 1.], &[1., 2.], &[0., 3.]]);
    let shifted = pair(Heteroskedastic { at: 1, scale: 3. });
    path(&shifted.truth["scale"], &[1., 3., 3.]);
    observed(&shifted, &[&[1., 1.], &[0., 0.], &[-1., -3.]]);
}

#[test]
fn matched_cointegration_predictability_and_panel_dependence() {
    let pair = |pair| {
        run(
            TimeDesign::UnitRootPair { pair },
            &[&[1., 1.], &[0., 0.], &[-1., 0.]],
        )
    };
    let cointegrated = pair(TimePair::Cointegrated {
        slope: 2.,
        rho: 0.5,
    });
    observed(
        &cointegrated,
        &[&[1., 1., 3.], &[1., 1., 2.5], &[0., 1., 0.25]],
    );
    path(&cointegrated.truth["spread"], &[1., 0.5, 0.25]);
    let predictive = pair(TimePair::Granger {
        slope: 2.,
        rho: 0.5,
    });
    path(&predictive.truth["predictive_effect"], &[0., 2., 1.]);
    observed(
        &predictive,
        &[&[1., 1., 1.], &[0.5, 0.5, 2.5], &[-0.75, 0.25, 2.25]],
    );
    let panel = run(
        TimeDesign::UnitRootPair {
            pair: TimePair::Panel {
                groups: 2,
                rho: 0.5,
                correlation: 0.25,
            },
        },
        &[&[1., 1., 0.], &[0., 0., 0.]],
    );
    path(&panel.truth["common"], &[0.5, 0.]);
    observed(
        &panel,
        &[
            &[1.3660254037844386, 1.3660254037844386, 0.5, 0.5],
            &[1.3660254037844386, 0.6830127018922193, 0.5, 0.25],
        ],
    );
}

#[test]
fn invalid_designs_fail_before_simulation() {
    for design in [
        TimeDesign::UnitRootPair {
            pair: TimePair::Panel {
                groups: usize::MAX,
                rho: 0.5,
                correlation: 0.5,
            },
        },
        TimeDesign::Midas {
            ratio: usize::MAX,
            rho: 0.5,
            weights: TimeWeights::Sum,
            slope: 1.,
            sigma: 1.,
        },
        TimeDesign::Arima {
            ar: vec![],
            ma: vec![],
            d: 0,
            seasonal_ar: vec![0.5],
            seasonal_ma: vec![],
            period: usize::MAX,
            intercept: 0.,
            sigma: 1.,
        },
        TimeDesign::Garch {
            mean: 0.,
            initial_variance: 1.,
            omega: 0.5,
            model: VarianceModel::Figarch {
                phi: 0.125,
                beta: 0.25,
                d: 0.5,
                truncation: usize::MAX,
            },
            distribution: VarianceLaw::Normal,
        },
    ] {
        let spec = GeneratorSpec {
            design: GeneratorDesign::Time(design),
            observations: 1,
            burn_in: 0,
            source: GeneratorSource::Seeded {
                seed: "7".into(),
                replicate: 0,
            },
            mask: None,
        };
        assert!(generate_sample(&spec).is_err());
    }
    for design in [
        TimeDesign::Arima {
            ar: vec![1.],
            ma: vec![],
            d: 0,
            seasonal_ar: vec![],
            seasonal_ma: vec![],
            period: 1,
            intercept: 0.,
            sigma: 1.,
        },
        TimeDesign::Garch {
            mean: 0.,
            initial_variance: 1.,
            omega: 0.5,
            model: VarianceModel::Arch { alpha: vec![1.] },
            distribution: VarianceLaw::Normal,
        },
        TimeDesign::UnitRootPair {
            pair: TimePair::Break {
                rho: 0.5,
                at: 0,
                level: 1.,
                trend: 0.,
            },
        },
    ] {
        assert!(generate_sample(&fixed(design, &[&[1.]])).is_err());
    }
}
