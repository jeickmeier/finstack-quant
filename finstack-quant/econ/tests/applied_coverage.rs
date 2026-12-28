//! Seeded repeated-sample checks on synthetic data with known nulls and slopes.
//!
//! For 800 samples allow four binomial Monte Carlo SEs plus one percentage
//! point for finite-sample effects. For 250 bootstrap experiments allow
//! three and a half SEs plus two points for percentile discretization and
//! finite samples. Bias must be within five Monte Carlo SEs. Compare mean
//! reported SE to empirical SD within 15% for panels, 25% for bootstraps.
//! Every sample must yield a fit and the requested inferential result.

use finstack_quant_core::{
    Result,
    math::random::{Pcg64Rng, path_stream},
};
use finstack_quant_econ::{
    BootstrapFit, BootstrapSpec, Covariance, FeSpec, ForecastActual, ForecastEvaluationSpec,
    ForecastLoss, ForecastPoint, ForecastSchedule, PanelIndex, QuantileSpec, ReleasePolicy,
    RobustSpec, evaluate_forecasts, fixed_effects, panel_dependence, quantile, robust,
};

const SAMPLES: usize = 800;
const SLOPE: f64 = 1.75;

fn check_size(name: &str, rejected: usize, detected: usize) {
    let n = SAMPLES as f64;
    let size = rejected as f64 / n;
    let power = detected as f64 / n;
    eprintln!("{name} size={size:.4} power={power:.4}");
    assert!((size - 0.05).abs() <= 4.0 * (0.05 * 0.95 / n).sqrt() + 0.01);
    assert!(power >= 0.90);
}

#[test]
fn calibrated_signals_have_equal_expected_loss_and_a_level_shift_breaks_both_nulls() -> Result<()> {
    // A and B are independent one-period signals. Each is the conditional
    // mean given its own information and each has expected squared error 2.
    const N: i32 = 360;
    let mut calibration = [0; 2];
    let mut accuracy = [0; 2];
    for stream in 0..SAMPLES {
        let mut rng = Pcg64Rng::new(41001, path_stream(stream as u64));
        let mut spec = ForecastEvaluationSpec {
            as_of: (N + 1) * 30,
            models: vec!["a".into(), "b".into()],
            loss: ForecastLoss::Squared,
            policy: ReleasePolicy::First,
            schedule: Vec::new(),
            bootstrap: None,
            forecasts: Vec::new(),
            actuals: Vec::new(),
        };
        for period in [0, 1] {
            spec.actuals.push(ForecastActual {
                id: format!("release-{period}"),
                issuer: "synthetic".into(),
                target: "cash".into(),
                period,
                available: period * 30,
                value: 0.,
            });
        }
        // Errors share one innovation across successive two-step projections.
        let mut previous = rng.normal(0., 1.)?;
        for origin in 1..=N {
            let a = rng.normal(0., 1.)?;
            let b = rng.normal(0., 1.)?;
            let id = origin.to_string();
            spec.schedule.push(ForecastSchedule {
                id: id.clone(),
                issuer: "synthetic".into(),
                target: "cash".into(),
                unit: "USD".into(),
                origin,
                origin_end: origin * 30,
                period: origin + 1,
                period_end: (origin + 1) * 30,
                decision: origin * 30,
                cutoff: origin * 30 - 1,
                slot: "end".into(),
                scenario: "base".into(),
                cohort: "simulation".into(),
            });
            for (model, value) in [("a", a), ("b", b)] {
                spec.forecasts.push(ForecastPoint {
                    schedule_id: id.clone(),
                    issued: origin * 30 - 1,
                    model: model.into(),
                    value: Some(value),
                    steps: Some(2),
                    base_period: Some(origin - 1),
                    base_id: Some(format!("release-{}", origin - 1)),
                    ..ForecastPoint::default()
                });
            }
            let innovation = rng.normal(0., 1.)?;
            spec.actuals.push(ForecastActual {
                id: format!("release-{}", origin + 1),
                issuer: "synthetic".into(),
                target: "cash".into(),
                period: origin + 1,
                available: (origin + 1) * 30,
                value: a + b + (innovation + previous) * std::f64::consts::FRAC_1_SQRT_2,
            });
            previous = innovation;
        }
        for (i, shift) in [0., 1.5].into_iter().enumerate() {
            for a in spec.forecasts.iter_mut().step_by(2) {
                *a.value.as_mut().unwrap() += shift;
            }
            let report = evaluate_forecasts(&spec)?;
            let summary = &report.summaries[0];
            assert_eq!(summary.matched, N as usize);
            assert_eq!(summary.tested_depth, Some(2));
            let mz = &summary.scores["a"].calibration;
            let dm = &summary.comparisons[0];
            calibration[i] += usize::from(mz.p_value.unwrap() < 0.05);
            accuracy[i] += usize::from(dm.p_value.unwrap() < 0.05);
        }
    }
    check_size("calibration", calibration[0], calibration[1]);
    check_size("equal accuracy", accuracy[0], accuracy[1]);
    Ok(())
}

#[derive(Default)]
struct Intervals {
    estimates: Vec<f64>,
    standard_errors: Vec<f64>,
    covered: usize,
}

impl Intervals {
    fn record(&mut self, estimate: f64, se: f64, lower: f64, upper: f64) {
        assert!(
            se.is_finite() && se > 0. && lower.is_finite() && upper.is_finite() && lower <= upper
        );
        self.estimates.push(estimate);
        self.standard_errors.push(se);
        self.covered += usize::from(lower <= SLOPE && SLOPE <= upper);
    }

    fn check(&self, name: &str, level: f64, bootstrapped: bool) -> f64 {
        let n = self.estimates.len() as f64;
        use finstack_quant_core::math::stats::{mean, std_dev};
        let estimate = mean(&self.estimates).unwrap().unwrap();
        let sd = std_dev(&self.estimates).unwrap().unwrap();
        let se = mean(&self.standard_errors).unwrap().unwrap();
        let coverage = self.covered as f64 / n;
        eprintln!(
            "{name} samples={n} estimate={estimate:.5} sd={sd:.5} se={se:.5} coverage={coverage:.4}"
        );
        let mc = (level * (1. - level) / n).sqrt();
        let (width, scale) = if bootstrapped {
            (3.5 * mc + 0.02, 0.25)
        } else {
            (4. * mc + 0.01, 0.15)
        };
        assert!(
            sd > 0. && (estimate - SLOPE).abs() <= 5. * sd / n.sqrt(),
            "{name} estimate {estimate}"
        );
        assert!((se / sd - 1.).abs() <= scale, "{name} se {se} vs sd {sd}");
        assert!(
            (coverage - level).abs() <= width,
            "{name} coverage {coverage}"
        );
        sd
    }
}

fn panel_spec(n: i32, time_effects: bool, covariance: Covariance) -> FeSpec {
    FeSpec {
        names: vec!["x".into()],
        panel: PanelIndex {
            entities: (0..n).flat_map(|i| (0..n).map(move |_| i)).collect(),
            periods: (0..n).flat_map(|_| 0..n).collect(),
            time_effects,
        },
        covariance,
        level: 0.95,
    }
}

#[test]
fn two_way_intervals_capture_both_sources_of_dependence() -> Result<()> {
    // Alternating signs u_i and v_t each sum to zero. For x_it = u_i v_t,
    // disturbances A_i v_t + B_t u_i + e_it survive absorption. Slope error
    // is mean(u_i A_i) + mean(v_t B_t) + mean(x_it e_it) with independent
    // unit variance shocks, so its variance is exactly 2/N + 1/N².
    const N: usize = 40;
    let spec = panel_spec(N as i32, true, Covariance::Cr1TwoWay);
    let sign = |i: usize| if i.is_multiple_of(2) { 1. } else { -1. };
    let mut study = Intervals::default();
    for stream in 0..SAMPLES {
        let mut rng = Pcg64Rng::new(41002, path_stream(stream as u64));
        let mut x = Vec::with_capacity(N * N);
        let mut y = Vec::with_capacity(N * N);
        let mut b = [0.; N];
        for value in &mut b {
            *value = rng.normal(0., 1.)?;
        }
        for i in 0..N {
            let a = rng.normal(0., 1.)?;
            for (t, &period) in b.iter().enumerate() {
                let signal = sign(i) * sign(t);
                let noise = a * sign(t) + period * sign(i) + rng.normal(0., 1.)?;
                x.push(signal);
                y.push((i + t) as f64 + SLOPE * signal + noise);
            }
        }
        let fit = fixed_effects(&x, &y, &spec)?.fit;
        study.record(
            fit.coefficients[0],
            fit.std_errors[0],
            fit.lower[0].unwrap(),
            fit.upper[0].unwrap(),
        );
    }
    let sd = study.check("two-way CR1", spec.level, false);
    assert!((sd - 0.225).abs() < 0.03375);
    Ok(())
}

#[test]
fn dependence_statistic_detects_a_shared_shock() -> Result<()> {
    let spec = panel_spec(24, false, Covariance::Classical);
    let mut rejected = [0; 2];
    for stream in 0..SAMPLES {
        let mut rng = Pcg64Rng::new(41003, path_stream(stream as u64));
        let mut common = [0.; 24];
        for shock in &mut common {
            *shock = rng.normal(0., 1.)?;
        }
        let mut x = Vec::new();
        let mut y = Vec::new();
        for &entity in &spec.panel.entities {
            let signal = rng.normal(0., 1.)?;
            x.push(signal);
            y.push(f64::from(entity) + SLOPE * signal + rng.normal(0., 1.)?);
        }
        for (i, scale) in [0., 1.].into_iter().enumerate() {
            for (value, &period) in y.iter_mut().zip(&spec.panel.periods) {
                *value += scale * common[period as usize];
            }
            let fit = fixed_effects(&x, &y, &spec)?;
            let report = panel_dependence(&fit)?;
            rejected[i] += usize::from(report.p_value.unwrap() < 0.05);
        }
    }
    check_size("Pesaran CD", rejected[0], rejected[1]);
    Ok(())
}

fn bootstrap_study(clustered: bool) -> Result<()> {
    // In the clustered design each issuer supplies three observations with
    // nearly the same predictor and a shared shock. The conditional quartile
    // shifts the intercept only. The population Huber and quartile slopes agree.
    let mut huber = Intervals::default();
    let mut quartile = Intervals::default();
    for stream in 0..250_u32 {
        let mut rng = Pcg64Rng::new(41004 + u64::from(clustered), path_stream(u64::from(stream)));
        let mut x = Vec::new();
        let mut y = Vec::new();
        for _ in 0..32 {
            let driver = rng.normal(0., 1.)?;
            let shock = rng.normal(0., 1.)?;
            for _ in 0..3 {
                let (signal, noise) = if clustered {
                    (driver + rng.normal(0., 0.1)?, shock + rng.normal(0., 0.4)?)
                } else {
                    (rng.normal(0., 1.)?, rng.normal(0., 1.)?)
                };
                x.push(signal);
                y.push(2. + SLOPE * signal + noise);
            }
        }
        let bootstrap = BootstrapSpec {
            seed: 70000 + stream,
            replications: 99,
            level: 0.90,
            clusters: clustered.then(|| (0..32).flat_map(|i| [i; 3]).collect()),
        };
        let h = robust(
            &x,
            &y,
            &RobustSpec {
                names: vec!["x".into()],
                intercept: true,
                tuning: 1.345,
                tolerance: 1e-8,
                max_iterations: 100,
                bootstrap: Some(bootstrap.clone()),
            },
        )?;
        let q = quantile(
            &x,
            &y,
            &QuantileSpec {
                names: vec!["x".into()],
                intercept: true,
                quantiles: vec![0.25],
                bootstrap: Some(bootstrap),
            },
        )?;
        let record = |study: &mut Intervals, slope, report: BootstrapFit| {
            assert_eq!(report.cluster_count, clustered.then_some(32));
            study.record(
                slope,
                report.std_errors.unwrap()[1],
                report.lower.unwrap()[1],
                report.upper.unwrap()[1],
            );
        };
        record(&mut huber, h.coefficients[1], h.uncertainty.unwrap());
        record(&mut quartile, q.coefficients[0][1], q.uncertainty.unwrap());
    }
    let unit = if clustered { "issuer" } else { "row" };
    huber.check(&format!("Huber {unit}"), 0.90, true);
    quartile.check(&format!("quartile {unit}"), 0.90, true);
    Ok(())
}

#[test]
#[ignore = "50,000 fits for independent-row bootstrap coverage"]
fn row_bootstrap_covers_the_planted_slopes() -> Result<()> {
    bootstrap_study(false)
}

#[test]
#[ignore = "50,000 fits for issuer bootstrap coverage"]
fn issuer_bootstrap_covers_the_planted_slopes() -> Result<()> {
    bootstrap_study(true)
}
